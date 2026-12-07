# locamail.fr — site vitrine statique

Projet **autonome**, séparé de l'app desktop LocaMail (racine du dépôt). Son propre
`package.json`, ses propres dépendances, son propre pipeline CI. Il ne modifie et ne
dépend d'aucun fichier de l'app (`../package.json`, `../src/`).

**Hébergement : OVH (mutualisé, Apache + PHP 8), décision D-030.** Les deux fonctions
serveur sont des scripts PHP (`php/`), `public/.htaccess` porte les routes et les
en-têtes, `../scripts/build-site-ovh.sh` produit le dossier à téléverser. Les
Pages Functions Cloudflare (`functions/`) et `public/_headers` sont conservés comme
**ancienne cible** (leurs tests restent verts) ; rien n'est déployé depuis ce dépôt.

Couvre **REQ-038** (vitrine, téléchargement direct, lien source) et **REQ-042**
(séparation stricte des données du site et des mails) de `../SPEC-V2.md`. Lot :
`../execution-v2/LOT-V2-12-site-locamail.md`.

## Démarrer

```bash
cd site
npm ci
npm run dev        # http://localhost:5173
npm run lint       # eslint .
npm run build      # tsc --noEmit && vite build → site/dist
npm test           # vitest run
npm run test:php   # endpoints PHP : vrais serveurs php -S + faux siteverify (php requis)
```

## Pages

| Route | Fichier | Contenu |
|---|---|---|
| `/` | `src/pages/Home.tsx` | Vitrine : hero illustré, comparatif « IA en ligne / LocaMail », 3 étapes, démo interactive (mails fictifs), engagements, vérificateur « Mon Mac est-il compatible ? », FAQ |
| `/telechargement` | `src/pages/Download.tsx` | Téléchargement direct, sans compte ni paiement, derrière un défi Turnstile invisible et cookieless (LOT-V2-13) |
| `/confidentialite` | `src/pages/Privacy.tsx` | Contenu minimal honnête ; la politique complète arrive au LOT-V2-16 |
| `*` | `src/pages/NotFound.tsx` | 404 |

## Flux de données du site — garantie de séparation stricte (REQ-042)

**Aucune donnée ne part au chargement d'une page.** Le site est statique : aucun appel
réseau tiers au chargement, aucun cookie, aucun outil d'analyse d'audience, aucune police
distante (polices self-hébergées via `@fontsource`, bundlées au build). Le choix
Jour / Nuit, s'il est fait, est gardé en `localStorage` (`locamail-theme`) : jamais
transmis, et ce n'est pas un cookie. Seule exception,
**au clic** sur « Télécharger » (`/telechargement`) : le script Cloudflare Turnstile
(`challenges.cloudflare.com/turnstile/v0/api.js`) est chargé à la demande, puis le jeton
obtenu est envoyé au script serveur de même origine `/verify-turnstile`
(`php/verify-turnstile.php`, LOT-33 ; Pages Function d'origine :
`functions/verify-turnstile.ts`), avec `credentials: "omit"`. Ce script ne reçoit que le
jeton (et transmet l'IP de la connexion à Cloudflare pour la vérification), ne journalise
ni l'un ni l'autre, et sert l'artefact si le jeton est valide. Le lien « Code source » reste la seule autre URL externe — voir
§ Configuration ci-dessous.

**Garantie transverse, pour aujourd'hui et pour les lots suivants** : aucun composant du
site, et aucune fonction edge ajoutée par un lot ultérieur, ne reçoit, ne lit ni ne
transmet le contenu d'un mail, une métadonnée de mail (expéditeur, sujet, date, libellé
Gmail…) ou le `style_profile` dérivé de l'app. Ces données vivent exclusivement sur le
poste de l'utilisateur (`SPEC-V2.md` §5.2/5.4) et ne transitent, côté réseau, que par
l'API Gmail et le téléchargement initial du modèle (REQ-042 crit. 2) — jamais par un
domaine contrôlé par l'éditeur. Le site et l'app n'ont **aucun canal de communication
l'un vers l'autre**, à une exception près, désactivée par défaut : si l'utilisateur
active le ping d'installation anonyme dans les Réglages (LOT-V2-14, REQ-040), l'app
envoie **au plus une fois** `POST https://locamail.fr/install-ping` avec le corps
constant `{"v":1}` (version du schéma du ping) — aucun contenu de mail, aucune PII,
aucun identifiant d'appareil ou d'utilisateur. Le script `php/install-ping.php`
rejette tout autre corps (400), ne lit aucun en-tête (ni IP, ni User-Agent, ni cookie) et
ajoute 1 à un compteur dans un fichier privé hors de la racine web.

### Données futures côté site, et comment elles restent séparées

Deux catégories de données côté site, et deux seulement (le site ne collecte **aucune**
adresse email — la newsletter initialement prévue a été retirée du projet le 2026-10-23) ;
la première existe depuis LOT-V2-13, la seconde depuis LOT-V2-14, dans des fichiers disjoints, et restent strictement séparées des
données de mail (même principe : stockage et service distincts de tout ce qui touche au
contenu des boîtes Gmail) :

| Donnée | Lot | Où elle vit | Séparation |
|---|---|---|---|
| Jeton de vérification Turnstile (implémenté) | LOT-V2-13, LOT-33 | `site/php/verify-turnstile.php` | Vérifie un jeton anti-bot ; ne reçoit aucun identifiant de mail. Base légale : intérêt légitime ; tiers : Cloudflare (DPA), pour Turnstile seulement. |
| Compteur d'installation anonyme (opt-in, désactivé par défaut — implémenté) | LOT-V2-14, LOT-33 | `site/php/install-ping.php` → fichier `install-count.txt` du dossier privé (hors racine web) | Accepte uniquement `{"v":1}` ; n'écrit qu'un entier (aucune valeur issue de la requête, ni IP ni User-Agent) ; aucun identifiant de mail, aucun identifiant utilisateur. |

Chacun de ces deux scripts est un fichier **disjoint** sous `site/php/`, jamais
partagé avec un composant de rendu des mails (qui n'existe pas côté site). Le détail des
bases légales et des tiers nommés est consigné dans la politique de confidentialité
complète (`PRIVACY.md` + `/confidentialite`), publiée au LOT-V2-16.

### Vérifier l'absence d'appel réseau tiers

```bash
npm run build
grep -rEoh --exclude=_headers --exclude=.htaccess 'https?://[^"'"'"'<> )`]+' dist/ | sort -u
```
(`dist/_headers` et `dist/.htaccess`, qui portent la CSP, sont audités à part — § En-têtes HTTP de sécurité.)
**Construire avec une clé de site renseignée** (`VITE_TURNSTILE_SITE_KEY=…`, une valeur
factice suffit) : sans clé, le build de production élimine tout le flux Turnstile comme
code mort et l'audit ne verrait pas ce qui est réellement livré. Seules doivent alors
apparaître : des namespaces XML/SVG/MathML (`www.w3.org/...`, attributs, pas des
requêtes), des liens de doc embarqués par React/React Router dans leurs propres messages
d'erreur (`react.dev/errors/…`, `reactrouter.com/…`), `http://localhost` (chaîne interne
de React Router, pas une requête), le placeholder `.invalid` de `src/config.ts`
(§ ci-dessous, s'il redevenait un placeholder), l'URL du dépôt public
`https://github.com/Peps-Development/locamail-app` (lien « Code source ») et
`https://challenges.cloudflare.com/turnstile/v0/api.js`. Ne doivent
**jamais** apparaître : `siteverify`, le nom d'une variable serveur
(`TURNSTILE_SECRET_KEY`, `turnstile_secret`, `ARTIFACT_BUCKET`, `DOWNLOAD_ARTIFACT_URL`) ni la clé de test
`1x00000000000000000000AA`. Le job CI `site` (`.github/workflows/ci.yml`) construit avec
une clé factice et applique ces deux contrôles.

## Configuration à renseigner au déploiement

**`src/config.ts` centralise les URL et le contact publics du site** : lien « Code source »
(`https://github.com/Peps-Development/locamail-app`, dépôt public dédié, D-030) et
contact (`aleksander@peps-development.com`). L'emplacement de l'artefact n'est **jamais**
côté client (il serait lisible dans le bundle et rendrait le défi anti-robot contournable) :
le `.dmg` vit dans le dossier privé de l'hébergement et n'est lu que par
`php/verify-turnstile.php`.

## Déploiement — OVH mutualisé (checkpoint humain, LOT-33 / D-030)

Ce lot **ne déploie rien**. Cible : hébergement mutualisé OVH de `aleksander.fr` (Apache 2.4,
PHP 8, multisite), où `locamail.fr` est ajouté comme domaine rattaché à un dossier propre.

### Ce qui est produit

`bash scripts/build-site-ovh.sh` (avec `VITE_TURNSTILE_SITE_KEY=<clé de site>`, voir
étape 2) construit le site et assemble, dans `dist-ovh/` (ignoré par git) :

| Dossier | Contenu | Où le mettre |
|---|---|---|
| `dist-ovh/public/` | `index.html`, `assets/`, `theme-init.js`, `.htaccess`, `verify-turnstile.php`, `install-ping.php`, `_lib/` | dans le dossier du site `locamail.fr`, ex. `www/locamail/` |
| `dist-ovh/private/` | `config.example.php` | un dossier `locamail-private/` créé **à côté de `www/`**, jamais dedans |

Le script refuse de construire sans clé de site (le téléchargement serait inopérant), vérifie
la syntaxe PHP, l'absence de `.dmg`, `config.php`, `.env`, `_headers` dans `public/`, et que le
bundle ne mentionne ni `siteverify` ni un secret.

### Procédure

1. **Domaine (multisite, SSL).** Espace client OVH → Hébergements → Multisite → ajouter
   `locamail.fr` avec un dossier racine dédié (ex. `locamail`, soit `www/locamail/`), PHP
   en version 8.x, **SSL activé** (Let's Encrypt, option gratuite) et **« Forcer le HTTPS »**
   (le site envoie `Strict-Transport-Security`). DNS : pointer `locamail.fr` (et `www`)
   vers l'hébergement, selon la procédure OVH affichée.
2. **Widget Turnstile** (tableau de bord Cloudflare → Turnstile) : mode **Invisible**, nom
   d'hôte `locamail.fr`. **Ne pas activer « Pre-Clearance »** (elle pose le cookie
   `cf_clearance`, ce qui viole le critère cookieless, AC-V2-064). Récupérer la **clé de
   site** (publique, bundlée au build) et la **clé secrète** (privée, jamais dans le dépôt).
3. **Construire** : `VITE_TURNSTILE_SITE_KEY=<clé de site> bash scripts/build-site-ovh.sh`.
4. **Dossier privé.** Par FTP/SFTP, créer `locamail-private/` à la racine du compte (au même
   niveau que `www/`) :
   - copier `dist-ovh/private/config.example.php` en `locamail-private/config.php` et y saisir
     **sur le serveur** la clé secrète (`turnstile_secret`) ; garder
     `expected_hostname => 'locamail.fr'` ;
   - téléverser le `.dmg` notarisé sous le nom `locamail-private/LocaMail.dmg`
     (autre nom : `artifact_filename`, voir l'exemple). Le fichier ne doit **jamais** être
     placé sous `www/` : il serait téléchargeable sans passer par Turnstile (le
     `.htaccess` refuse malgré tout les `.dmg` de la racine web).
   - `locamail-private/install-count.txt` (le compteur) est créé au premier ping ; le
     dossier doit être accessible en écriture par PHP (le défaut d'OVH convient).
5. **Téléverser** le contenu de `dist-ovh/public/` dans `www/locamail/` (en conservant les
   fichiers cachés `.htaccess` et `_lib/.htaccess`).
6. **Emplacement du dossier privé.** Par défaut, les scripts cherchent
   `locamail-private/` trois niveaux au-dessus de `_lib/`, soit la racine du compte quand
   le site est dans `www/<dossier>/`. Si le dossier du site est ailleurs, définir la variable
   d'environnement `LOCAMAIL_PRIVATE_DIR` (chemin absolu) ou déplacer le dossier privé.
7. **Limitation de débit.** Il n'y en a pas côté application (la version Cloudflare s'appuyait
   sur une règle WAF et un binding optionnel) ; la stocker par IP contredirait REQ-042.
   Chaque téléchargement exige un jeton Turnstile à usage unique (un défi résolu par appel),
   ce qui borne l'abus ; surveiller la bande passante dans l'espace client OVH au lancement.
   Une limite plus stricte, si nécessaire, se règle côté OVH et non dans ce code.
8. **Vérifier** (à faire par l'utilisateur après le téléversement) :
   - `https://locamail.fr/telechargement` → « Télécharger » : aucun CAPTCHA visible, le
     fichier se télécharge ; DevTools → Application → Cookies : **aucun** cookie ;
     Network : en-tête `Content-Security-Policy` présent, aucune violation en console ;
   - `curl -i -X POST https://locamail.fr/install-ping -H 'content-type: application/json' -d '{"v":1}'`
     → `204` ; `-d '{"v":1,"x":1}'` → `400` ;
   - `https://locamail.fr/_lib/common.php` et `https://locamail.fr/.htaccess` → `403`.

### Réglages du fichier privé `config.php`

| Clé | Nature | Rôle |
|---|---|---|
| `turnstile_secret` | **secret** (jamais dans le dépôt) | clé secrète du widget ; absente → 503. Peut aussi venir de la variable d'environnement `TURNSTILE_SECRET_KEY` (le fichier prime). |
| `expected_hostname` | **recommandée** : `locamail.fr` | définie → `hostname` DOIT figurer dans la réponse siteverify ET être égal (sinon 403). Non définie (essais avec les clés de test, qui ne renvoient pas toujours `hostname`) → contrôlé contre l'hôte de la requête seulement s'il est présent. |
| `artifact_filename` | optionnelle | nom de fichier proposé et lu dans le dossier privé (défaut `LocaMail.dmg`) ; allowlist `[A-Za-z0-9._-]` (128 caractères max., pas de point initial) — toute autre valeur est ignorée (repli sur le défaut + journal d'erreur). |
| `artifact_path` | optionnelle | chemin absolu du `.dmg` s'il n'est pas dans le dossier privé. |
| `siteverify_url` | **tests seulement** | adresse d'un faux siteverify ; ne jamais renseigner en production. |

Aucun fichier → 503 `configuration_manquante` (fail-closed) ; fichier PHP invalide → 500
`erreur_interne` sans détail. Les erreurs PHP ne sont jamais affichées (réglé dans le code,
pas par `php_value`, qui provoquerait une erreur 500 hors mod_php).

### Contrat des endpoints (identique aux Pages Functions d'origine)

| Chemin public | Script | Méthode | Réponses |
|---|---|---|---|
| `/verify-turnstile` | `verify-turnstile.php` | POST `{"token": "…"}` | 200 + `.dmg` ; 400 `corps_invalide` / `jeton_absent` ; 403 `jeton_invalide` ; 502 `verification_indisponible` ; 503 `configuration_manquante` / `artefact_non_configure` / `artefact_indisponible` ; autre méthode : 405 |
| `/install-ping` | `install-ping.php` | POST exactement `{"v":1}` | 204 ; 400 `corps_invalide` ; 413 `corps_trop_gros` (> 64 octets) ; 503 `compteur_non_configure` / `compteur_indisponible` ; autre méthode : 405 |

Le site appelle `/verify-turnstile` et l'app `/install-ping` (`src-tauri/src/install_ping.rs`)
sur ces chemins : `.htaccess` les réécrit vers les scripts, ni le site ni l'app ne changent.
Lire le compteur : `cat locamail-private/install-count.txt` (un entier).

### Tests de cette cible

```bash
brew install php httpd                                    # une fois (httpd : pour le test Apache)
npm run test:php                                          # php php/tests/run-tests.php
VITE_TURNSTILE_SITE_KEY=cle-de-test bash ../scripts/build-site-ovh.sh /tmp/paquet-ovh
bash php/tests/apache/test-apache.sh /tmp/paquet-ovh      # vrai Apache 2.4 + PHP-FPM, local
```

`run-tests.php` démarre de vrais serveurs HTTP (`php -S`) dont un **faux siteverify** et rejoue
chaque cas de `functions/*.test.ts` ; `test-apache.sh` sert le paquet réel (`.htaccess`
compris) derrière Apache et PHP-FPM sur 127.0.0.1. Seul ce qui ne peut pas être prouvé
localement reste à vérifier chez OVH (version d'Apache et modules du mutualisé, `Header` et
`RewriteRule` honorés dans `.htaccess`, SSL, permissions du dossier privé) : étape 8.

### Défi interactif et délai maximal côté client

Le widget est rendu avec `appearance: "interaction-only"` et `execution: "execute"`
(`src/download/obtainTurnstileToken.ts`) : invisible dans le cas nominal ; si Cloudflare
exige une interaction (possible avec une clé en mode Managed ; jamais avec une clé en mode
Invisible, qui n'affiche aucun widget), le défi apparaît **sous le bouton**, visible et
cliquable, avec une consigne affichée et annoncée (`aria-live`). Le conteneur n'est plus
`sr-only` (finding H-01 : un défi inséré dans un conteneur clippé à 0×0 était impossible à
résoudre). Toutes les voies de non-résolution (`error-callback`, `expired-callback`,
`timeout-callback`, `unsupported-callback`, exception) rejettent la vérification, et un
**délai maximal côté client** (20 s, réarmé à 120 s quand une interaction est exigée)
garantit que le bouton n'est jamais bloqué sur « Vérification en cours… » : message
d'erreur annoncé, bouton réactivé, nouveau clic = widget neuf.

## En-têtes HTTP de sécurité (CSP)

`public/.htaccess` (copié tel quel dans `dist/` par Vite, appliqué par Apache à toutes les
réponses, erreurs et endpoints PHP compris, via `Header always set`) pose la même politique
que `public/_headers` (Cloudflare Pages, ancienne cible) ; `test-apache.sh` vérifie l'égalité
caractère pour caractère de la CSP :

| Directive | Valeur | Pourquoi |
|---|---|---|
| `default-src` | `'self'` | rien d'autre que la même origine par défaut |
| `script-src` | `'self' https://challenges.cloudflare.com` | bundle Vite + `/theme-init.js` (thème posé avant le rendu, même origine ; aucun script inline dans `index.html`) + script Turnstile, directives requises par Cloudflare |
| `frame-src` | `https://challenges.cloudflare.com` | iframe du défi Turnstile |
| `style-src` | `'self' 'unsafe-inline'` | feuille Vite + styles posés à l'exécution : `'unsafe-inline'` conservé car le comportement du widget en mode interactif (styles injectés) n'est pas vérifiable sans clé réelle ; risque faible (pas d'exécution de script) — à resserrer à `'self'` après le contrôle navigateur de l'étape 8 si aucune violation n'apparaît |
| `img-src` | `'self' data:` | favicon inline en `data:` (`index.html`) |
| `font-src` | `'self'` | polices `@fontsource` empaquetées dans `dist/assets/` (aucune police distante, aucune police en `data:`) |
| `connect-src` | `'self'` | seul `fetch` : `/verify-turnstile` (même origine) ; Turnstile n'en exige pas hors Pre-Clearance (désactivée) |
| `object-src` / `base-uri` / `form-action` / `frame-ancestors` | `'none'` / `'self'` / `'self'` / `'none'` | durcissement standard ; `X-Frame-Options: DENY` en doublon pour les anciens navigateurs |

S'y ajoutent `X-Content-Type-Options: nosniff`, `Referrer-Policy:
strict-origin-when-cross-origin` et `Strict-Transport-Security: max-age=31536000` (sans
`includeSubDomains`). Le job CI `site` vérifie que `dist/_headers` existe, contient la CSP et
ne cite **aucune** autre origine tierce que `https://challenges.cloudflare.com` (ni joker).

Le même `.htaccess` : réécrit `/verify-turnstile` et `/install-ping` vers leurs scripts ;
renvoie `index.html` pour toute route sans extension qui n'est ni un fichier ni un dossier
(`/telechargement`, `/confidentialite`…), un fichier à extension introuvable restant un 404 ;
met en cache un an les fichiers à empreinte de `assets/` et jamais `index.html` ni
`theme-init.js` ; déclare le type MIME du `.dmg` ; refuse l'accès direct à `_lib/`, aux
fichiers cachés et aux `.dmg` de la racine web ; désactive le listing des dossiers.

En développement (`npm run dev`, sans `.env`), la clé de test Cloudflare « passe
toujours » `1x00000000000000000000AA` est utilisée (aucune interaction requise : avec
`interaction-only`, rien ne doit s'afficher) ; la clé de test « force un défi
interactif » `3x00000000000000000000FF` permet de vérifier à la main l'affichage du défi
sous le bouton (`VITE_TURNSTILE_SITE_KEY=3x00000000000000000000FF npm run dev`) ; les scripts
PHP ne sont pas servis par Vite (utiliser `php -S` ou `test-apache.sh` pour un essai de bout
en bout).

## Ancienne cible : Cloudflare Pages (conservée, non utilisée)

`functions/` (Pages Functions TypeScript, tests Vitest) et `public/_headers` restent dans le
dépôt avec leurs tests, mais ne sont plus déployés (D-030). Leur contrat est celui des scripts
PHP ci-dessus ; en cas de retour à Cloudflare Pages, racine `site`, build `npm ci && npm run build`,
sortie `dist`, variables : voir l'historique du lot LOT-V2-13/14.


## Accessibilité

`lang="fr"` sur `<html>` ; landmarks `banner`/`navigation`/`main`/`contentinfo` ; lien
d'évitement vers le contenu principal ; focus visible (`:focus-visible`, anneau
`--ring`) ; `prefers-reduced-motion` respecté (`src/index.css`) ; aucune information
portée par la seule couleur ; texte courant 18 px ; cibles ≥ 44 px ; thème Jour / Nuit
/ Auto (suit l'appareil par défaut). Visé : WCAG 2.2 AA.

## Système visuel

Voir `DESIGN.md` : identité « Courrier fait maison », tokens OKLCH Jour/Nuit, paire
de polices nommée (Fraunces / Atkinson Hyperlegible Next), motifs, anti-patterns évités.

## Ce que LOT-33 n'implémente pas (volontairement)

- Aucun déploiement, aucun appel réseau vers OVH, Cloudflare ou GitHub : le paquet est
  produit localement, le téléversement et le DNS sont l'affaire de l'utilisateur.
- Pas de limitation de débit applicative par IP (la Pages Function d'origine n'en avait
  une que si un binding Cloudflare optionnel était déclaré) : elle exigerait de stocker
  des adresses IP, ce que REQ-042 écarte. Voir § Déploiement — OVH, étape 7.
