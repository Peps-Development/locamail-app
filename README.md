# LocaMail

App desktop macOS (Apple Silicon) de tri de boîte mail assisté par une IA
locale — aucune donnée mail n'est envoyée à un serveur tiers. Orchestrateur
Rust (Tauri 2), webview React/TypeScript, LLM local (Ollama embarqué,
Qwen3.5-9B Q4_K_M), stockage SQLite chiffré (SQLCipher) + Trousseau macOS.

> **Aucun backend serveur.** Pas de Supabase, pas de Vercel — dérogation
> assumée au standard Metamorphosia (voir `BRIEF-ORCHESTRATOR.md`).

## Stack

| Couche        | Techno                                                                                              |
| ------------- | --------------------------------------------------------------------------------------------------- |
| App           | Tauri 2 (macOS Apple Silicon, `aarch64-apple-darwin`)                                               |
| UI            | React 19 + TypeScript + Vite + Tailwind CSS + shadcn/ui                                             |
| Orchestrateur | Rust (édition 2021)                                                                                 |
| LLM           | Ollama embarqué (binaire figé 0.34.4) + Qwen3.5-9B Q4_K_M, `num_ctx` 16 384 (profil unique, ADR-04) |
| Stockage      | SQLite chiffrée (SQLCipher) + Trousseau macOS                                                       |

## Prérequis

- Mac **Apple Silicon** (`arm64`), macOS **14.0 (Sonoma)** ou supérieur
- **16 Go de RAM minimum** — l'installation est refusée en dessous (REQ-001)
- **15 Go d'espace disque libre minimum** (GGUF ~5,7 Go + copie dans le magasin
  Ollama + marge ; voir `src-tauri/src/preflight.rs::MIN_FREE_DISK_GB`)
- **FileVault activé** — exigé au préflight, avant tout téléchargement
- Node.js 20+ et npm
- Rust stable ≥ 1.99 + cible `aarch64-apple-darwin` (`rustup target add aarch64-apple-darwin`) — sur macOS 27, les macros compilées par rustc ≤ 1.93 sont refusées par `dyld` (« mis-aligned LINKEDIT string pool ») et le build échoue
- Xcode Command Line Tools (`xcode-select --install`)

Ces quatre premiers points sont vérifiés par l'app elle-même au lancement de
l'installation (préflight, `src-tauri/src/preflight.rs`) — rien n'est
téléchargé tant qu'ils ne sont pas tous satisfaits. Les points suivants
(Node, Rust, Xcode CLT) ne concernent que le poste de build (développeur ou
éditeur), jamais le poste de l'utilisateur final qui installe un `.app`
déjà construit.

## Démarrage (développeur)

```bash
npm install
bash scripts/fetch-ollama.sh   # télécharge le binaire Ollama figé (0.34.4),
                                # vérifié SHA256, placé dans
                                # src-tauri/resources/ollama/bin/ (jamais commité)
npm run tauri dev               # lance l'app desktop en mode dev (front + Rust)
```

`scripts/fetch-ollama.sh` est idempotent (`--force` pour réinstaller) et
refuse de continuer si la version du script diverge de
`src-tauri/resources/ollama/VERSION`. Le binaire est retiré de la
quarantaine Gatekeeper (`xattr -dr com.apple.quarantine`) après extraction :
c'est une ressource de build locale, pas un artefact distribué séparément —
la signature ad-hoc de l'app complète (voir § Build de production) couvre le
bundle entier au lancement.

### Modes recette (debug uniquement)

`scripts/recette-dev.sh` lance `npm run tauri dev` avec trois variables
d'environnement qui **n'existent qu'en build debug** (jamais compilées en
release) :

| Variable                        | Effet                                                                                                                                                       |
| ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `LOCAMAIL_DEV_FILE_SECRETS=1`   | Secrets dans des fichiers 0600 au lieu du Trousseau macOS — évite le popup Trousseau à chaque recompilation                                                 |
| `LOCAMAIL_DEV_NO_HD_HINT=1`     | Google ne filtre pas les comptes par domaine au consentement (`hd` non transmis)                                                                            |
| `LOCAMAIL_DEV_ALLOW_CONSUMER=1` | Un compte `@gmail.com` grand public est accepté au contrôle de domaine (REQ-009), en attendant un compte Google Workspace réel (recette matérielle, LOT-21) |

```bash
scripts/recette-dev.sh            # les trois modes actifs
scripts/recette-dev.sh --strict   # sans ALLOW_CONSUMER : un @gmail.com est refusé, comme en production
```

Ces modes servent exclusivement au développement et aux recettes internes
sur un poste qui n'a pas encore de compte Workspace de test ; ils ne doivent
jamais apparaître dans un build livré à un client.

## Scripts npm

| Script   | Commande                 | Description                                |
| -------- | ------------------------ | ------------------------------------------ |
| `dev`    | `npm run dev`            | Serveur Vite seul (sans la coquille Tauri) |
| `build`  | `npm run build`          | Type-check + build front (`dist/`)         |
| `test`   | `npm run test`           | Tests unitaires front (Vitest)             |
| `lint`   | `npm run lint`           | ESLint sur `src/`                          |
| `format` | `npm run format`         | Formatage Prettier                         |
| `tauri`  | `npm run tauri -- <cmd>` | CLI Tauri (ex. `npm run tauri build`)      |

Côté Rust (`src-tauri/`) :

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --target aarch64-apple-darwin -- -D warnings
cargo test --target aarch64-apple-darwin
cargo build --target aarch64-apple-darwin
```

## Build de production (bundle `.app`)

```bash
npm run tauri build
```

Sans identité de signature, le build est signé **ad-hoc** (`signingIdentity: "-"` dans
`src-tauri/tauri.conf.json`) et Gatekeeper avertit au premier lancement
(`docs/gatekeeper-workaround.md`). Les builds distribués sur <https://locamail.fr>
sont signés Developer ID et notarisés par Apple : `scripts/release-local.sh`
(`--dry-run` pour tout faire sauf l'envoi à Apple).

Le binaire Ollama est embarqué comme **ressource** du bundle
(`src-tauri/tauri.conf.json` → `bundle.resources`), pas en sidecar Tauri
(R-02 : un sidecar est tué en ~550 ms sur un build signé).

### Client OAuth Google (`LOCAMAIL_OAUTH_CLIENT_ID` / `LOCAMAIL_OAUTH_CLIENT_SECRET`)

Un seul client OAuth Desktop « External », publié par IArche, sert tous les
utilisateurs de l'app (REQ-034 — remplace la config tenant par client, retirée
en V2). `src-tauri/build.rs` lit ces deux variables dans l'environnement du
build et les fige dans le binaire à la compilation (`src-tauri/src/oauth/client_config.rs`) :

```bash
LOCAMAIL_OAUTH_CLIENT_ID=<client_id>.apps.googleusercontent.com \
LOCAMAIL_OAUTH_CLIENT_SECRET=<secret de client public PKCE> \
npm run tauri build
```

- **Build release** sans ces deux variables → le build **échoue
  explicitement** (jamais de valeur par défaut factice livrée).
- **Build debug / `cargo test` / `npm run tauri dev`** sans injection → un
  placeholder sûr est utilisé, aucune connexion Google réelle n'est
  possible : rien à renseigner pour développer ou lancer les tests.
- Voir `docs/oauth-client-public.md` pour pourquoi ce « secret » de client
  Desktop est sûr à embarquer (ce n'est pas un vrai secret serveur) et pour
  la procédure de création du client dans la console Google Cloud.
- Template des variables (placeholders, jamais de valeur réelle) :
  `.env.example` à la racine du dépôt.

## Outil éditeur (`tenant_tool`)

Outil en ligne de commande réservé au poste de l'**éditeur**, jamais livré
dans l'app (`src-tauri/examples/tenant_tool.rs`). Depuis `src-tauri/` :

```bash
# 1. Une fois par éditeur : génère la paire de clés Ed25519 de signature
#    (privée en 0600, à garder hors dépôt)
cargo run --example tenant_tool -- keygen ~/locamail-keys

# 2. Par client : signe une config à partir du JSON « client OAuth Desktop »
#    téléchargé dans la console Google Cloud
cargo run --example tenant_tool -- sign \
    --key ~/locamail-keys/tenant-signing-key.json \
    --google-json ~/Downloads/client_secret_XXX.json \
    --domain client.fr \
    --out ~/Desktop/tenant-client.json
```

Détails du format signé et du parcours complet (GCP, consentement, remise de
la config au client) dans `docs/runbook-onboarding-tenant.md`.

## Licence

LocaMail est un logiciel **source-available**, pas open source : le code est
publié sous **PolyForm Internal Use 1.0.0**, avec une permission additionnelle
pour l'usage personnel et non commercial d'une personne physique. Toute autre
utilisation (redistribution, revente, service hébergé pour des tiers…)
demande une licence commerciale : aleksander@peps-development.com. Texte complet :
[`LICENSE`](LICENSE). Les poids du modèle Qwen3.5-9B (Apache-2.0) ne font pas
partie du logiciel ; ils sont téléchargés à l'installation.

Politique de confidentialité : [`PRIVACY.md`](PRIVACY.md), publiée sur
<https://locamail.fr/confidentialite>.
