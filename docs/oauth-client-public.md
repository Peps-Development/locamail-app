# Client OAuth Google — client public, pas un secret serveur

(REQ-034, LOT-V2-02 ; remplace REQ-007/config tenant, retirée au LOT-V2-00.)

## Un seul client, embarqué, pour toute l'app

V2 abandonne la config tenant importée par chaque client (REQ-007 retiré) :
IArche crée **un seul** client OAuth **Desktop** (« application de bureau »),
type de consentement **External**, dans sa propre console Google Cloud. Ce
client est embarqué dans le build publié et sert **tous** les utilisateurs
de l'app, quel que soit leur compte Google (grand public `@gmail.com` ou
Google Workspace) — aucune garde de domaine, aucune configuration par
client (REQ-009 également retiré).

Le parcours de création de ce client (projet GCP dédié, écran de
consentement External en statut Test, comptes testeurs, scopes exacts) est
le prérequis utilisateur documenté dans
`execution-v2/LOT-V2-02-oauth-external-client.md` (§ Prérequis utilisateur)
et reste hors du périmètre de ce lot : le code et les tests automatiques
n'en dépendent pas (mocks loopback). La publication/vérification Google de
l'app est traitée séparément au LOT-V2-18.

## Pourquoi le « secret » du client Desktop est sûr à embarquer

Google distingue deux familles de clients OAuth :

- **Client confidentiel** (serveur web classique) : le `client_secret` est un
  véritable secret — sa fuite permet d'usurper l'app auprès de Google. Il ne
  doit jamais quitter un serveur de confiance.
- **Client public** (application native/Desktop, mobile, SPA) : OAuth 2.0
  pour les applications natives ([RFC 8252](https://www.rfc-editor.org/rfc/rfc8252))
  part du principe que **tout binaire distribué peut être décompilé** —
  n'importe quel utilisateur du client Desktop généré par Google Cloud peut
  en extraire le `client_id`/`client_secret`. Google les fournit malgré tout
  (convention historique de l'API), mais ce « secret » **n'authentifie pas
  un serveur de confiance** : il identifie seulement _quelle application_
  initie le flux, exactement comme le `client_id`, qui lui est public par
  construction.
- La sécurité réelle du flux Desktop LocaMail repose sur **PKCE**
  ([RFC 7636](https://www.rfc-editor.org/rfc/rfc7636)) — `code_verifier`/
  `code_challenge` générés par session (`src-tauri/src/oauth/pkce.rs`) — et
  sur le `state` anti-CSRF, pas sur la confidentialité du `client_secret`.
  Un attaquant qui connaît le `client_id`/`client_secret` **mais pas** le
  `code_verifier` de la session en cours ne peut pas échanger un code
  d'autorisation volé.

**Conséquence pratique** : embarquer ce « secret » dans le binaire
distribué (constante figée à la compilation, cf. `client_config.rs`) n'est
**pas une fuite de secret** au sens habituel. Il est malgré tout tenu hors
des sources du dépôt et injecté au build (plutôt que codé en dur) — bonne
hygiène générale, cohérence avec le traitement d'un vrai secret, et parce
que Google peut révoquer/régénérer un client sans qu'il faille retoucher le
code source.

## Injection au build

Deux variables d'environnement, lues par `src-tauri/build.rs` et propagées
à la compilation (`cargo:rustc-env`) :

| Variable                       | Contenu                                                                             |
| ------------------------------ | ----------------------------------------------------------------------------------- |
| `LOCAMAIL_OAUTH_CLIENT_ID`     | `client_id` du JSON "Application de bureau" téléchargé dans la console Google Cloud |
| `LOCAMAIL_OAUTH_CLIENT_SECRET` | `client_secret` du même JSON (secret de client public, voir ci-dessus)              |

- `.env.example` (versionné, placeholders vides) documente ces deux
  variables ; `.env` (gitignored) ou les secrets du CI/dépôt de build
  portent les vraies valeurs.
- **Build release** (`cargo build --release`, `npm run tauri build`) : si
  l'une des deux variables est absente ou vide, `build.rs` fait échouer le
  build immédiatement, avec un message qui ne révèle jamais la valeur
  attendue — seulement si elle est présente ou non.
- **Build debug / `cargo test`** sans injection : `build.rs` injecte un
  placeholder explicitement invalide (`TODO-LOT-V2-02…`), jamais un
  identifiant Google réel. `oauth::client_config::is_configured(...)`
  détecte ce préfixe et `oauth::connect_gmail` refuse de joindre Google tant
  qu'il est présent — aucune connexion réelle n'est possible sans injection
  explicite.
- Le binaire distribué ne lit **jamais** ces variables au runtime : les
  valeurs sont figées à la compilation (`env!(...)` dans
  `client_config.rs`), l'app ne contient donc aucun mécanisme permettant à
  l'utilisateur final de changer ou d'exfiltrer le client au lancement.

## Un fork recompilé doit enregistrer son propre client

L'app vérifiée par Google (icône, nom, description, écran de consentement)
appartient à IArche — elle **n'est pas partageable**. Toute personne qui
forke LocaMail et recompile le binaire doit :

1. Créer son propre projet Google Cloud et son propre client OAuth Desktop
   External (même procédure que le prérequis utilisateur ci-dessus).
2. Injecter son propre `LOCAMAIL_OAUTH_CLIENT_ID`/`LOCAMAIL_OAUTH_CLIENT_SECRET`
   au build — jamais réutiliser ceux d'IArche, qui refuseraient d'ailleurs
   silencieusement les comptes non ajoutés comme testeurs tant que l'app
   d'IArche reste en statut Test et n'est de toute façon pas vérifiée pour
   un usage tiers.
3. Tant que son propre client reste en statut **Test**, l'expiration du
   refresh token à 7 jours s'applique (REQ-008) — seule une app **vérifiée**
   et passée en **In Production** obtient une session durable.
