//! Accès au Trousseau macOS. Propriétaire : LOT-04.
//!
//! - [`SecretStore`] : abstraction du Trousseau (injectable en test, pour ne
//!   jamais écrire dans le vrai Trousseau de la CI).
//! - [`MacKeychain`] : implémentation réelle (items « mot de passe générique »,
//!   service [`KEYCHAIN_SERVICE`]).
//! - [`MemorySecretStore`] : implémentation en mémoire, pour les tests.
//! - [`get_or_create_db_key_in`] : clé SQLCipher aléatoire (256 bits) générée
//!   au premier lancement et conservée **uniquement** dans le `SecretStore`
//!   injecté (REQ-028), typiquement `crate::store::system_secrets` (Trousseau,
//!   sauf bascule de repli — voir ci-dessous).
//! - [`FileSecretStore`] / [`FallbackSecretStore`] (LOT-V2-04b) : le
//!   Trousseau reste le backend par défaut, mais à la première erreur
//!   Trousseau autre que « item absent » (refus, annulation, échec
//!   d'authentification, interaction impossible — un Trousseau utilisateur
//!   cassé en boucle), l'app bascule **définitivement** sur un stockage
//!   fichier protégé sous `data_dir()/secrets/` et n'interroge plus jamais le
//!   Trousseau sur cette machine (marqueur persistant,
//!   [`FALLBACK_MARKER_FILE_NAME`]). Utilisé en production via
//!   `crate::store::system_secrets`.
//!
//! Les messages d'erreur ne contiennent jamais de secret (REQ-029).

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use zeroize::{Zeroize, Zeroizing};

use crate::error::{AppError, AppResult};

/// Service Trousseau de tous les items LocaMail.
pub const KEYCHAIN_SERVICE: &str = "fr.locamail.app";

/// Compte (nom d'item) de la clé SQLCipher dans le Trousseau.
pub const DB_KEY_ITEM: &str = "fr.locamail.app.dbkey";

/// Longueur de la clé SQLCipher brute, en octets (AES-256).
pub const DB_KEY_LEN: usize = 32;

/// Stockage de secrets (abstraction du Trousseau).
pub trait SecretStore: Send + Sync {
    /// Crée ou remplace le secret `item`.
    fn store(&self, item: &str, secret: &[u8]) -> AppResult<()>;
    /// Lit le secret `item` ; `None` s'il n'existe pas.
    fn get(&self, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>>;
    /// Supprime le secret `item` (idempotent : absent = succès).
    fn delete(&self, item: &str) -> AppResult<()>;

    /// Suppression de **purge** (désinstallation / RGPD, droit à
    /// l'effacement) : par défaut équivalente à [`delete`](Self::delete).
    /// [`FallbackSecretStore`] la redéfinit pour tenter en plus, en
    /// best-effort et sans jamais afficher d'invite, le backend primaire
    /// (Trousseau) même après la bascule — voir sa documentation (H1, revue
    /// LOT-V2-04b). Les autres implémentations (Trousseau direct, mémoire,
    /// fichier) n'ont qu'un seul backend : `purge` s'y réduit à `delete`.
    fn purge(&self, item: &str) -> AppResult<()> {
        self.delete(item)
    }
}

/// Trousseau macOS réel (items « mot de passe générique »).
#[derive(Debug, Clone)]
pub struct MacKeychain {
    service: String,
}

impl MacKeychain {
    /// Trousseau sous un service donné (les tests réels utilisent un service dédié).
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    /// Trousseau de production (service [`KEYCHAIN_SERVICE`]).
    pub fn system() -> Self {
        Self::new(KEYCHAIN_SERVICE)
    }
}

impl Default for MacKeychain {
    fn default() -> Self {
        Self::system()
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use security_framework::base::Error;

    /// `errSecItemNotFound`.
    pub const ITEM_NOT_FOUND: i32 = -25300;

    pub fn is_not_found(e: &Error) -> bool {
        e.code() == ITEM_NOT_FOUND
    }
}

/// Stockage de secrets sur disque : un fichier par item sous un dossier
/// dédié. Dossier `0700`, fichier `0600`, écriture **atomique** (fichier
/// temporaire `0600` dans le même dossier, puis renommage — jamais de
/// fichier partiel visible sous le nom final), secret relu en [`Zeroizing`].
/// Jamais de secret dans un message d'erreur (REQ-029) : toujours un texte
/// générique fixe.
///
/// Réutilisé par :
/// - [`dev_file`] (mode développeur, `LOCAMAIL_DEV_FILE_SECRETS=1`, builds
///   debug uniquement) ;
/// - [`FallbackSecretStore`] (repli permanent Trousseau → fichier protégé,
///   LOT-V2-04b, toutes configurations).
#[derive(Debug, Clone)]
pub struct FileSecretStore {
    dir: PathBuf,
}

impl FileSecretStore {
    /// Stockage sous `dir` (créé à la première écriture, pas ici).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Dossier racine de ce stockage (ex. pour localiser le marqueur de
    /// bascule de [`FallbackSecretStore`], qui vit à côté des items).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn item_path(&self, item: &str) -> PathBuf {
        self.dir.join(item.replace(['/', '\\'], "_"))
    }

    /// Crée le dossier `0700` s'il n'existe pas encore ; resserre les
    /// permissions d'un dossier préexistant trop ouvert (restauration, umask
    /// — même logique que `store::create_private_dir`).
    ///
    /// M1, revue LOT-V2-04b : `metadata`/`set_permissions` suivent les liens
    /// symboliques par défaut. Si `secrets/` est en réalité un lien
    /// symbolique (planté par un attaquant disposant déjà d'un accès local
    /// en écriture sur le dossier de données, avant la première bascule), on
    /// ne doit jamais le suivre pour y resserrer des permissions ou y écrire
    /// un secret — on refuse (erreur générique) plutôt que de faire
    /// confiance à un dossier préexistant sans vérifier son type via
    /// [`std::fs::symlink_metadata`] (qui ne suit pas les liens, contrairement
    /// à `metadata`).
    fn ensure_dir(&self) -> AppResult<()> {
        let err = || keychain_err("Impossible de créer le dossier de secrets protégé.");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            match std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&self.dir)
            {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(err()),
            }
            let link_meta = std::fs::symlink_metadata(&self.dir).map_err(|_| err())?;
            if link_meta.file_type().is_symlink() {
                return Err(err());
            }
            if link_meta.permissions().mode() & 0o077 != 0 {
                let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir_all(&self.dir).map_err(|_| err())
        }
    }

    /// Écrit `bytes` dans un fichier temporaire `0600` du même dossier puis
    /// le renomme vers `path` (renommage atomique sur un même système de
    /// fichiers) : jamais de fichier partiel visible sous le nom final.
    fn write_atomic(&self, path: &Path, bytes: &[u8]) -> AppResult<()> {
        let err = || keychain_err("Impossible d'enregistrer un secret (stockage fichier protégé).");
        let mut nonce = [0u8; 8];
        getrandom::getrandom(&mut nonce).map_err(|_| err())?;
        let nonce_hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("secret");
        let tmp_path = self.dir.join(format!(".{file_name}.tmp-{nonce_hex}"));

        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp_path)
                .map_err(|_| err())?;
            f.write_all(bytes).map_err(|_| err())?;
            f.sync_all().map_err(|_| err())?;
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&tmp_path, bytes).map_err(|_| err())?;
        }

        std::fs::rename(&tmp_path, path).map_err(|_| {
            let _ = std::fs::remove_file(&tmp_path);
            err()
        })
    }
}

impl SecretStore for FileSecretStore {
    fn store(&self, item: &str, secret: &[u8]) -> AppResult<()> {
        self.ensure_dir()?;
        self.write_atomic(&self.item_path(item), secret)
    }

    fn get(&self, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        match std::fs::read(self.item_path(item)) {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(keychain_err(
                "Impossible de lire un secret (stockage fichier protégé).",
            )),
        }
    }

    fn delete(&self, item: &str) -> AppResult<()> {
        match std::fs::remove_file(self.item_path(item)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(keychain_err(
                "Impossible de supprimer un secret (stockage fichier protégé).",
            )),
        }
    }
}

/// Nom du fichier marqueur de bascule (LOT-V2-04b), déposé dans le même
/// dossier que les items du stockage fichier de repli. Sa présence seule
/// fait foi : plus jamais d'appel au Trousseau sur cette machine tant qu'il
/// existe.
pub const FALLBACK_MARKER_FILE_NAME: &str = "keychain-disabled";

/// Repli permanent Trousseau → fichier protégé (LOT-V2-04b, hotfix).
///
/// Le Trousseau (`primary`) reste le backend par défaut. À la **première**
/// erreur qu'il renvoie — refus, annulation, échec d'authentification,
/// interaction impossible ; `errSecItemNotFound` est déjà filtré par
/// [`MacKeychain`] et ne ressort jamais comme une `Err` ici, donc une
/// absence simple ne déclenche jamais la bascule — l'app bascule
/// **définitivement** sur [`FileSecretStore`] et n'interroge plus jamais le
/// Trousseau sur cette machine : un fichier marqueur
/// ([`FALLBACK_MARKER_FILE_NAME`]) persiste la décision à travers les
/// redémarrages. L'appel qui déclenche la bascule n'échoue pas pour autant :
/// il est rejoué contre le stockage fichier, comme s'il avait réussi dès la
/// première tentative (transparent pour l'appelant — c'est ce qui évite
/// l'erreur bloquante « impossible de lire un secret dans le Trousseau » au
/// premier lancement sur un Trousseau cassé).
///
/// Aucun secret ni détail de l'erreur Trousseau d'origine n'est journalisé —
/// seule la bascule elle-même (`tracing::warn!`, texte fixe).
pub struct FallbackSecretStore {
    primary: Box<dyn SecretStore>,
    file: FileSecretStore,
    marker_path: PathBuf,
}

impl FallbackSecretStore {
    /// `primary` est interrogé en premier (le Trousseau en production, un
    /// faux en test) ; `dir` est le dossier du stockage fichier de repli — il
    /// contient aussi le marqueur de bascule.
    pub fn new(primary: Box<dyn SecretStore>, dir: impl Into<PathBuf>) -> Self {
        let file = FileSecretStore::new(dir);
        let marker_path = file.dir().join(FALLBACK_MARKER_FILE_NAME);
        Self {
            primary,
            file,
            marker_path,
        }
    }

    /// Trousseau macOS système comme primaire ; stockage fichier de repli
    /// sous `dir` (production : `crate::store::system_secrets`).
    pub fn system(dir: impl Into<PathBuf>) -> Self {
        Self::new(Box::new(MacKeychain::system()), dir)
    }

    /// `true` si la bascule a déjà eu lieu sur cette machine (le Trousseau
    /// n'est alors plus jamais interrogé).
    pub fn is_disabled(&self) -> bool {
        self.marker_path.exists()
    }

    /// Écrit le marqueur de bascule (idempotent) et journalise le motif —
    /// jamais le détail de l'erreur Trousseau d'origine (REQ-029), seulement
    /// un texte fixe.
    fn disable_keychain(&self) -> AppResult<()> {
        self.file.ensure_dir()?;
        self.file
            .write_atomic(&self.marker_path, b"keychain disabled")?;
        tracing::warn!(
            target: "keychain",
            "trousseau indisponible (refus, annulation ou échec d'authentification) : \
             bascule permanente sur le stockage fichier protégé pour cette machine"
        );
        Ok(())
    }

    /// Tente de supprimer `item` du backend primaire (Trousseau en
    /// production) **même si la bascule a déjà eu lieu** — H1, revue
    /// LOT-V2-04b : sans ceci, une entrée Trousseau créée *avant* la panne
    /// (clé SQLCipher, refresh token) survit indéfiniment à toute purge
    /// (désinstallation, RGPD) une fois le marqueur posé, puisque `delete`
    /// respecte alors exclusivement le fichier.
    ///
    /// **Jamais d'invite** : sur macOS, l'appel est encadré par
    /// `SecKeychainSetUserInteractionAllowed(false)` (restauré par le garde
    /// RAII même en cas de panique) — aucune fenêtre système ne peut
    /// apparaître pendant cette purge, qu'il s'agisse d'un Trousseau
    /// fonctionnel, cassé en lecture seule (il peut très bien accepter une
    /// suppression), ou totalement indisponible.
    ///
    /// Best-effort à tous égards : l'échec est ignoré (seulement journalisé,
    /// sans valeur ni détail — REQ-029) et **ne redéclenche jamais**
    /// [`disable_keychain`](Self::disable_keychain) — un résidu Trousseau
    /// possible n'est jamais bloquant pour l'utilisateur, et cette tentative
    /// de purge ne doit pas être interprétée comme un nouvel échec Trousseau
    /// « normal » (lecture/écriture applicative).
    fn best_effort_primary_purge(&self, item: &str) {
        #[cfg(target_os = "macos")]
        {
            // L'interaction Trousseau est un état global au processus, non
            // réentrant : on sérialise les purges pour qu'un garde abandonné
            // ne réactive pas l'interaction pendant l'appel d'une autre purge.
            static PURGE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _purge = PURGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            // `disable_user_interaction` renvoie un garde RAII qui restaure
            // l'interaction utilisateur à son abandon (`Drop`), y compris si
            // `self.primary.delete` panique. Si la désactivation échoue, on
            // renonce à la suppression : jamais d'invite, quitte à laisser
            // un résidu.
            let Ok(_guard) =
                security_framework::os::macos::keychain::SecKeychain::disable_user_interaction()
            else {
                tracing::warn!(
                    target: "keychain",
                    "purge : interaction Trousseau non désactivable, suppression ignorée, un résidu peut subsister"
                );
                return;
            };
            if self.primary.delete(item).is_err() {
                tracing::warn!(
                    target: "keychain",
                    "purge : suppression best-effort du Trousseau réel échouée, un résidu peut subsister"
                );
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = self.primary.delete(item);
        }
    }
}

impl SecretStore for FallbackSecretStore {
    fn store(&self, item: &str, secret: &[u8]) -> AppResult<()> {
        if self.is_disabled() {
            return self.file.store(item, secret);
        }
        match self.primary.store(item, secret) {
            Ok(()) => Ok(()),
            Err(_) => {
                self.disable_keychain()?;
                self.file.store(item, secret)
            }
        }
    }

    fn get(&self, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        if self.is_disabled() {
            return self.file.get(item);
        }
        match self.primary.get(item) {
            Ok(value) => Ok(value),
            Err(_) => {
                self.disable_keychain()?;
                self.file.get(item)
            }
        }
    }

    fn delete(&self, item: &str) -> AppResult<()> {
        if self.is_disabled() {
            return self.file.delete(item);
        }
        match self.primary.delete(item) {
            Ok(()) => Ok(()),
            Err(_) => {
                self.disable_keychain()?;
                self.file.delete(item)
            }
        }
    }

    /// Purge (désinstallation / RGPD, H1) : supprime toujours la copie
    /// fichier (échec réel — hors absence — remonté, comme pour n'importe
    /// quelle autre purge) **et** tente toujours, en best-effort et sans
    /// jamais afficher d'invite, de supprimer aussi l'entrée Trousseau
    /// réelle — y compris quand la bascule a déjà eu lieu, pour ne pas
    /// laisser un résidu indéfiniment. Voir
    /// [`best_effort_primary_purge`](Self::best_effort_primary_purge).
    fn purge(&self, item: &str) -> AppResult<()> {
        self.file.delete(item)?;
        self.best_effort_primary_purge(item);
        Ok(())
    }
}

/// Mode dev (builds **debug uniquement**, jamais compilé en release) : si
/// `LOCAMAIL_DEV_FILE_SECRETS=1`, les secrets vont dans des fichiers 0600 sous
/// `~/Library/Application Support/fr.locamail.app/dev-secrets/` au lieu du
/// Trousseau (réutilise [`FileSecretStore`]). Évite les demandes
/// d'autorisation du Trousseau à chaque recompilation (signature ad-hoc qui
/// change). Recette réelle : sans la variable.
///
/// Sans rapport avec [`FallbackSecretStore`] (repli *production*, toutes
/// configurations) : ceci est un confort développeur, jamais compilé en
/// release (`cfg(debug_assertions)`), et son dossier (`dev-secrets/`) est
/// distinct de celui du repli production (`secrets/`).
#[cfg(debug_assertions)]
mod dev_file {
    use std::path::PathBuf;

    use zeroize::Zeroizing;

    use crate::error::AppResult;

    use super::{FileSecretStore, SecretStore};

    pub const ENV_VAR: &str = "LOCAMAIL_DEV_FILE_SECRETS";

    pub fn enabled() -> bool {
        std::env::var(ENV_VAR).as_deref() == Ok("1")
    }

    fn store_for(service: &str) -> AppResult<FileSecretStore> {
        let home = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .ok_or_else(|| super::keychain_err("Répertoire utilisateur introuvable."))?;
        let safe_service = service.replace(['/', '\\'], "_");
        Ok(FileSecretStore::new(
            PathBuf::from(home)
                .join("Library/Application Support/fr.locamail.app/dev-secrets")
                .join(safe_service),
        ))
    }

    pub fn store(service: &str, item: &str, secret: &[u8]) -> AppResult<()> {
        store_for(service)?.store(item, secret)
    }

    pub fn get(service: &str, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        store_for(service)?.get(item)
    }

    pub fn delete(service: &str, item: &str) -> AppResult<()> {
        store_for(service)?.delete(item)
    }
}

#[cfg(target_os = "macos")]
impl SecretStore for MacKeychain {
    fn store(&self, item: &str, secret: &[u8]) -> AppResult<()> {
        #[cfg(debug_assertions)]
        if dev_file::enabled() {
            return dev_file::store(&self.service, item, secret);
        }
        security_framework::passwords::set_generic_password(&self.service, item, secret)
            .map_err(|_| keychain_err("Impossible d'enregistrer un secret dans le Trousseau."))
    }

    fn get(&self, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        #[cfg(debug_assertions)]
        if dev_file::enabled() {
            return dev_file::get(&self.service, item);
        }
        match security_framework::passwords::get_generic_password(&self.service, item) {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(e) if mac::is_not_found(&e) => Ok(None),
            Err(_) => Err(keychain_err(
                "Impossible de lire un secret dans le Trousseau.",
            )),
        }
    }

    fn delete(&self, item: &str) -> AppResult<()> {
        #[cfg(debug_assertions)]
        if dev_file::enabled() {
            return dev_file::delete(&self.service, item);
        }
        match security_framework::passwords::delete_generic_password(&self.service, item) {
            Ok(()) => Ok(()),
            Err(e) if mac::is_not_found(&e) => Ok(()),
            Err(_) => Err(keychain_err(
                "Impossible de supprimer un secret du Trousseau.",
            )),
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl SecretStore for MacKeychain {
    fn store(&self, _item: &str, _secret: &[u8]) -> AppResult<()> {
        Err(unsupported())
    }
    fn get(&self, _item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        Err(unsupported())
    }
    fn delete(&self, _item: &str) -> AppResult<()> {
        Err(unsupported())
    }
}

#[cfg(not(target_os = "macos"))]
fn unsupported() -> AppError {
    keychain_err("Le Trousseau n'est disponible que sur macOS.")
}

fn keychain_err(msg: &str) -> AppError {
    AppError::Keychain(msg.to_owned())
}

/// Stockage de secrets en mémoire (tests : aucune écriture dans le vrai Trousseau).
#[derive(Default)]
pub struct MemorySecretStore {
    items: Mutex<HashMap<String, Zeroizing<Vec<u8>>>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nombre d'items présents (assertions de purge).
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Zeroizing<Vec<u8>>>> {
        self.items.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl fmt::Debug for MemorySecretStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemorySecretStore")
            .field("items", &self.len())
            .finish()
    }
}

impl SecretStore for MemorySecretStore {
    fn store(&self, item: &str, secret: &[u8]) -> AppResult<()> {
        self.lock()
            .insert(item.to_owned(), Zeroizing::new(secret.to_vec()));
        Ok(())
    }

    fn get(&self, item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
        Ok(self.lock().get(item).cloned())
    }

    fn delete(&self, item: &str) -> AppResult<()> {
        self.lock().remove(item);
        Ok(())
    }
}

/// Clé SQLCipher brute (256 bits). Effacée de la mémoire à la destruction,
/// jamais affichée par `Debug`.
#[derive(Clone)]
pub struct DbKey([u8; DB_KEY_LEN]);

impl DbKey {
    /// Génère une clé aléatoire via le CSPRNG du système.
    pub fn generate() -> AppResult<Self> {
        let mut bytes = [0u8; DB_KEY_LEN];
        getrandom::getrandom(&mut bytes).map_err(|_| {
            keychain_err("Impossible de générer la clé de chiffrement de la base locale.")
        })?;
        Ok(Self(bytes))
    }

    /// Construit une clé depuis des octets bruts (clé de test injectée).
    pub fn from_bytes(bytes: [u8; DB_KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// Octets bruts de la clé.
    pub fn as_bytes(&self) -> &[u8; DB_KEY_LEN] {
        &self.0
    }

    /// Représentation hexadécimale (forme stockée au Trousseau et passée à
    /// `PRAGMA key = "x'…'"`).
    pub fn to_hex(&self) -> Zeroizing<String> {
        let mut s = Zeroizing::new(String::with_capacity(DB_KEY_LEN * 2));
        for b in self.0 {
            s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
            s.push(char::from_digit(u32::from(b & 0x0f), 16).unwrap_or('0'));
        }
        s
    }

    /// Décode la forme hexadécimale stockée au Trousseau.
    pub fn from_hex(hex: &[u8]) -> AppResult<Self> {
        let invalid = || keychain_err("La clé de chiffrement du Trousseau est invalide.");
        if hex.len() != DB_KEY_LEN * 2 {
            return Err(invalid());
        }
        let mut bytes = [0u8; DB_KEY_LEN];
        for (i, [hi, lo]) in hex.as_chunks::<2>().0.iter().enumerate() {
            let hi = (*hi as char).to_digit(16).ok_or_else(invalid)?;
            let lo = (*lo as char).to_digit(16).ok_or_else(invalid)?;
            bytes[i] = u8::try_from((hi << 4) | lo).map_err(|_| invalid())?;
        }
        Ok(Self(bytes))
    }
}

impl Drop for DbKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for DbKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DbKey(<redacted>)")
    }
}

/// Clé SQLCipher : lue dans `store`, ou générée puis enregistrée au premier
/// lancement. La clé n'est jamais écrite ailleurs que dans `store`.
pub fn get_or_create_db_key_in(store: &dyn SecretStore) -> AppResult<DbKey> {
    if let Some(hex) = store.get(DB_KEY_ITEM)? {
        return DbKey::from_hex(&hex);
    }
    let key = DbKey::generate()?;
    store.store(DB_KEY_ITEM, key.to_hex().as_bytes())?;
    Ok(key)
}

/// Clé SQLCipher existante, sans en créer (None = base jamais initialisée).
pub fn get_db_key_in(store: &dyn SecretStore) -> AppResult<Option<DbKey>> {
    store
        .get(DB_KEY_ITEM)?
        .map(|hex| DbKey::from_hex(&hex))
        .transpose()
}

/// Supprime la clé SQLCipher (purge complète : la base devient irrécupérable).
pub fn delete_db_key_in(store: &dyn SecretStore) -> AppResult<()> {
    store.delete(DB_KEY_ITEM)
}

/// Purge la clé SQLCipher (désinstallation / RGPD, H1) : comme
/// [`delete_db_key_in`], mais via [`SecretStore::purge`] — sur
/// [`FallbackSecretStore`], tente aussi, en best-effort et sans jamais
/// afficher d'invite, de supprimer l'entrée Trousseau réelle même si la
/// bascule a déjà eu lieu.
pub fn purge_db_key_in(store: &dyn SecretStore) -> AppResult<()> {
    store.purge(DB_KEY_ITEM)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SecKeychain::disable_user_interaction` (H1) agit sur un état
    /// **global au processus**, pas thread-local. `cargo test` exécute les
    /// tests en parallèle par défaut : sans ce verrou, deux des tests
    /// `purge_*` ci-dessous (ou tout futur test équivalent) pourraient
    /// s'entrelacer et l'un réactiverait l'interaction pendant que l'autre
    /// vérifie qu'elle est désactivée — un faux échec intermittent, pas un
    /// bug du code testé. Chaque test `purge_*` prend ce verrou pour toute sa
    /// durée.
    static PURGE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn cle_generee_une_seule_fois_puis_relue() {
        let store = MemorySecretStore::new();
        let k1 = get_or_create_db_key_in(&store).unwrap();
        let k2 = get_or_create_db_key_in(&store).unwrap();
        assert_eq!(k1.as_bytes(), k2.as_bytes());
        assert_eq!(store.len(), 1);
        let stored = store.get(DB_KEY_ITEM).unwrap().unwrap();
        assert_eq!(stored.as_slice(), k1.to_hex().as_bytes());
    }

    #[test]
    fn cles_aleatoires_distinctes() {
        let a = DbKey::generate().unwrap();
        let b = DbKey::generate().unwrap();
        assert_ne!(a.as_bytes(), b.as_bytes());
        assert_ne!(a.as_bytes(), &[0u8; DB_KEY_LEN]);
    }

    #[test]
    fn hex_aller_retour_et_rejet() {
        let k = DbKey::generate().unwrap();
        let back = DbKey::from_hex(k.to_hex().as_bytes()).unwrap();
        assert_eq!(k.as_bytes(), back.as_bytes());
        assert!(matches!(DbKey::from_hex(b"zz"), Err(AppError::Keychain(_))));
        assert!(DbKey::from_hex(&[b'g'; 64]).is_err());
    }

    #[test]
    fn debug_ne_revele_pas_la_cle() {
        let k = DbKey::from_bytes([0xab; DB_KEY_LEN]);
        let dbg = format!("{k:?}");
        assert!(!dbg.contains("ab"));
        assert!(dbg.contains("redacted"));
    }

    #[test]
    fn memory_store_crud_et_suppression_idempotente() {
        let s = MemorySecretStore::new();
        assert!(s.get("x").unwrap().is_none());
        s.store("x", b"secret").unwrap();
        assert_eq!(s.get("x").unwrap().unwrap().as_slice(), b"secret");
        s.delete("x").unwrap();
        s.delete("x").unwrap();
        assert!(s.is_empty());
        assert!(get_db_key_in(&s).unwrap().is_none());
    }

    // -- LOT-V2-04b : repli Trousseau → fichier protégé ---------------------

    /// Faux Trousseau qui échoue sur chaque appel (refus/annulation/échec
    /// d'authentification simulés) — jamais `errSecItemNotFound` : ce cas-là
    /// est déjà traduit en `Ok(None)`/`Ok(())` côté [`MacKeychain`] réel et
    /// ne ressort jamais comme une `Err` ici.
    #[derive(Default)]
    struct FakeDenied;

    impl SecretStore for FakeDenied {
        fn store(&self, _item: &str, _secret: &[u8]) -> AppResult<()> {
            Err(keychain_err("Trousseau refusé (test)."))
        }
        fn get(&self, _item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
            Err(keychain_err("Trousseau refusé (test)."))
        }
        fn delete(&self, _item: &str) -> AppResult<()> {
            Err(keychain_err("Trousseau refusé (test)."))
        }
    }

    /// Même faux Trousseau, mais qui **panique** si une de ses méthodes est
    /// appelée une seconde fois — preuve déterministe que, après la
    /// bascule, le Trousseau n'est plus jamais interrogé (plutôt qu'un
    /// compteur partagé à travers la `Box<dyn SecretStore>` possédée par
    /// [`FallbackSecretStore`]).
    #[derive(Default)]
    struct FakeDeniedOnce {
        used: std::sync::atomic::AtomicBool,
    }

    impl FakeDeniedOnce {
        fn mark_used(&self) {
            assert!(
                !self.used.swap(true, std::sync::atomic::Ordering::SeqCst),
                "le Trousseau ne doit plus jamais être interrogé après le premier échec"
            );
        }
    }

    impl SecretStore for FakeDeniedOnce {
        fn store(&self, _item: &str, _secret: &[u8]) -> AppResult<()> {
            self.mark_used();
            Err(keychain_err("Trousseau refusé (test)."))
        }
        fn get(&self, _item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
            self.mark_used();
            Err(keychain_err("Trousseau refusé (test)."))
        }
        fn delete(&self, _item: &str) -> AppResult<()> {
            self.mark_used();
            Err(keychain_err("Trousseau refusé (test)."))
        }
    }

    /// Faux Trousseau qui simule une absence simple (`errSecItemNotFound`),
    /// exactement comme [`MacKeychain::get`] la traduit déjà en `Ok(None)`.
    struct FakeNotFound;

    impl SecretStore for FakeNotFound {
        fn store(&self, _item: &str, _secret: &[u8]) -> AppResult<()> {
            Ok(())
        }
        fn get(&self, _item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
            Ok(None)
        }
        fn delete(&self, _item: &str) -> AppResult<()> {
            Ok(())
        }
    }

    #[test]
    fn absence_simple_ne_declenche_jamais_la_bascule() {
        let dir = tempfile::TempDir::new().unwrap();
        let fallback = FallbackSecretStore::new(Box::new(FakeNotFound), dir.path().join("secrets"));

        assert_eq!(fallback.get(DB_KEY_ITEM).unwrap(), None);
        assert!(
            !fallback.is_disabled(),
            "une absence simple (item non trouvé) ne doit jamais déclencher le repli fichier"
        );
        assert!(
            !dir.path().join("secrets").exists(),
            "aucun dossier de repli ne doit être créé sans échec réel"
        );
    }

    #[test]
    fn premier_echec_bascule_de_facon_transparente_sur_le_fichier() {
        let dir = tempfile::TempDir::new().unwrap();
        let secrets_dir = dir.path().join("secrets");
        let fallback = FallbackSecretStore::new(Box::new(FakeDenied), secrets_dir.clone());

        assert!(!fallback.is_disabled());
        // L'appel qui subit l'échec Trousseau réussit tout de même (rejoué
        // contre le fichier) : jamais d'erreur bloquante pour l'appelant.
        fallback.store("item", b"valeur-secrete").unwrap();
        assert!(
            fallback.is_disabled(),
            "le marqueur de bascule doit être écrit après le premier échec non-absent"
        );
        assert_eq!(
            fallback.get("item").unwrap().unwrap().as_slice(),
            b"valeur-secrete"
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&secrets_dir)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
            let file_mode = std::fs::metadata(secrets_dir.join("item"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
        }
    }

    #[test]
    fn trousseau_plus_jamais_interroge_apres_le_premier_echec() {
        let dir = tempfile::TempDir::new().unwrap();
        let fallback = FallbackSecretStore::new(
            Box::new(FakeDeniedOnce::default()),
            dir.path().join("secrets"),
        );

        fallback.store("a", b"1").unwrap();
        assert!(fallback.is_disabled());

        // Si le repli n'était pas permanent, ces appels retomberaient sur le
        // Trousseau simulé, qui panique sur un second appel (`mark_used`).
        fallback.store("b", b"2").unwrap();
        assert_eq!(fallback.get("a").unwrap().unwrap().as_slice(), b"1");
        fallback.delete("a").unwrap();
        assert!(fallback.get("a").unwrap().is_none());
    }

    #[test]
    fn suppression_idempotente_sur_le_stockage_fichier() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = FileSecretStore::new(dir.path().join("secrets"));
        assert!(file.get("x").unwrap().is_none());
        file.delete("x").unwrap(); // idempotent, item jamais créé
        file.store("x", b"y").unwrap();
        file.delete("x").unwrap();
        file.delete("x").unwrap();
        assert!(file.get("x").unwrap().is_none());
    }

    // -- H1, revue LOT-V2-04b : purge best-effort du Trousseau réel --------

    /// H1 : après la bascule, `purge` tente toujours de supprimer l'entrée
    /// du backend primaire (Trousseau), mais tolère son échec — la purge
    /// réussit malgré un Trousseau qui échoue systématiquement (`FakeDenied`).
    #[test]
    fn purge_tente_toujours_le_trousseau_meme_apres_bascule_et_tolere_son_echec() {
        let _guard = PURGE_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::TempDir::new().unwrap();
        let fallback = FallbackSecretStore::new(Box::new(FakeDenied), dir.path().join("secrets"));

        // Déclenche la bascule par un échec applicatif normal.
        fallback.store("a", b"1").unwrap();
        assert!(fallback.is_disabled());

        // La purge réussit (le fichier est bien supprimé) même si le faux
        // Trousseau échoue systématiquement sur `delete` : son échec est
        // ignoré (best-effort), jamais remonté à l'appelant.
        fallback.purge("a").unwrap();
        assert!(fallback.get("a").unwrap().is_none());

        // La purge best-effort du primaire ne redéclenche jamais
        // `disable_keychain` (le marqueur reste simplement déjà posé).
        assert!(fallback.is_disabled());
    }

    /// H1 : `purge` sur un item déjà absent du fichier réussit aussi (idempotent),
    /// malgré l'échec systématique du primaire — jamais bloquant.
    #[test]
    fn purge_idempotente_malgre_un_trousseau_qui_echoue() {
        let _guard = PURGE_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::TempDir::new().unwrap();
        let fallback = FallbackSecretStore::new(Box::new(FakeDenied), dir.path().join("secrets"));
        assert!(!fallback.is_disabled());

        // Rien n'existe encore nulle part : la purge réussit sans jamais
        // déclencher la bascule (le fichier n'a pas d'item à supprimer, donc
        // pas d'échec réel côté fichier ; seul le primaire échoue, et c'est
        // ignoré).
        fallback.purge("jamais-cree").unwrap();
        assert!(!fallback.is_disabled());
    }

    /// H1 : la suppression best-effort du Trousseau réel pendant `purge` se
    /// fait **sans jamais afficher d'invite** — l'interaction utilisateur est
    /// désactivée pour la durée de l'appel au primaire, puis restaurée.
    #[cfg(target_os = "macos")]
    #[test]
    fn purge_desactive_l_interaction_trousseau_et_la_restaure() {
        let _guard = PURGE_TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        use security_framework::os::macos::keychain::SecKeychain;

        /// Faux Trousseau qui vérifie, au moment même de sa suppression,
        /// que l'interaction utilisateur est désactivée (aucune invite
        /// possible), puis échoue (simulant un Trousseau cassé en boucle).
        struct FakeDeniedAssertingNoInteraction;

        impl SecretStore for FakeDeniedAssertingNoInteraction {
            fn store(&self, _item: &str, _secret: &[u8]) -> AppResult<()> {
                unreachable!("non utilisé par ce test")
            }
            fn get(&self, _item: &str) -> AppResult<Option<Zeroizing<Vec<u8>>>> {
                unreachable!("non utilisé par ce test")
            }
            fn delete(&self, _item: &str) -> AppResult<()> {
                assert!(
                    !SecKeychain::user_interaction_allowed().unwrap(),
                    "la purge Trousseau ne doit jamais pouvoir afficher d'invite"
                );
                Err(keychain_err("Trousseau refusé (test)."))
            }
        }

        // Précondition : l'interaction est autorisée avant l'appel (sinon
        // l'assertion dans `delete` ne prouverait rien).
        assert!(SecKeychain::user_interaction_allowed().unwrap());

        let dir = tempfile::TempDir::new().unwrap();
        let fallback = FallbackSecretStore::new(
            Box::new(FakeDeniedAssertingNoInteraction),
            dir.path().join("secrets"),
        );

        fallback.purge("item").unwrap();

        // Restaurée après l'appel (le garde RAII a été détruit).
        assert!(SecKeychain::user_interaction_allowed().unwrap());
        // La purge best-effort ne déclenche jamais la bascule à elle seule.
        assert!(!fallback.is_disabled());
    }

    /// Test contre le vrai Trousseau macOS (service dédié, nettoyé en fin de test).
    /// Ignoré par défaut : `cargo test keychain -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "écrit dans le vrai Trousseau macOS"]
    fn trousseau_reel_aller_retour() {
        let kc = MacKeychain::new("fr.locamail.app.test");
        let item = "lot04-integration";
        kc.delete(item).unwrap();
        assert!(kc.get(item).unwrap().is_none());
        kc.store(item, b"valeur-de-test").unwrap();
        assert_eq!(kc.get(item).unwrap().unwrap().as_slice(), b"valeur-de-test");
        let key = get_or_create_db_key_in(&kc).unwrap();
        assert_eq!(
            get_db_key_in(&kc).unwrap().unwrap().as_bytes(),
            key.as_bytes()
        );
        delete_db_key_in(&kc).unwrap();
        kc.delete(item).unwrap();
        assert!(kc.get(item).unwrap().is_none());
    }
}
