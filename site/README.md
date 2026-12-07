# locamail.fr — site vitrine

Projet **autonome**, séparé de l'app desktop LocaMail (racine du dépôt). Son propre
`package.json`, ses propres dépendances. Il ne modifie et ne dépend d'aucun fichier de
l'app (`../package.json`, `../src/`).

**Hébergement : OVH (mutualisé, Apache + PHP 8), publié par git — décisions D-030 et
D-032.** Aucun service tiers : ni Cloudflare, ni CDN, ni police distante. Les deux
endpoints serveur sont des scripts PHP sans Composer (`php/`), `public/.htaccess` porte les
routes et les en-têtes, `../scripts/build-site-ovh.sh` assemble le paquet et
`../scripts/deploy-site.sh` le publie sur la branche `locamail` du dépôt privé
`Peps-Development/peps-site-internet`, que l'hébergement OVH tire. Le `.dmg` n'est **plus
sur le site** : il est dans les Releases GitHub du dépôt public
`Peps-Development/locamail-app`.

Couvre **REQ-038** (vitrine, téléchargement direct, lien source), **REQ-039**
(téléchargement derrière une épreuve anti-robot, sans compte), **REQ-042** (séparation
stricte des données du site et des mails) et **REQ-044** (publication).

## Démarrer

```bash
cd site
npm ci
npm run dev        # http://localhost:5173
npm run lint       # eslint .
npm run build      # tsc --noEmit && vite build → site/dist
npm test           # vitest run
npm run test:php   # endpoints PHP : vrais serveurs php -S (php requis)
```

## Pages

| Route | Fichier | Contenu |
|---|---|---|
| `/` | `src/pages/Home.tsx` | Vitrine : hero illustré, comparatif « IA en ligne / LocaMail », 3 étapes, démo interactive (mails fictifs), engagements, vérificateur « Mon Mac est-il compatible ? », FAQ |
| `/telechargement` | `src/pages/Download.tsx` | Téléchargement direct, sans compte ni paiement, derrière une épreuve de calcul invisible, auto-hébergée et sans cookie |
| `/confidentialite` | `src/pages/Privacy.tsx` | Politique de confidentialité (`../PRIVACY.md`) |
| `/mentions-legales` | `src/pages/LegalNotice.tsx` | Mentions légales : hébergeur OVH, GitHub Inc. pour le fichier |
| `*` | `src/pages/NotFound.tsx` | 404 |

## Flux de données du site — garantie de séparation stricte (REQ-042)

**Aucune donnée ne part au chargement d'une page.** Le site est statique : aucun appel
réseau tiers au chargement, aucun cookie, aucun outil d'analyse d'audience, aucune police
distante (polices self-hébergées via `@fontsource`, bundlées au build). Le choix
Jour / Nuit, s'il est fait, est gardé en `localStorage` (`locamail-theme`) : jamais
transmis, et ce n'est pas un cookie.

**Au clic** sur « Télécharger » (`/telechargement`), et seulement alors :

1. le code du widget ALTCHA (paquet npm `altcha`, bundlé, **même origine**) est chargé à
   la demande, avec son worker de calcul (`worker-src 'self'`, aucun `blob:`) ;
2. le navigateur demande une épreuve à `GET /altcha` (même origine, sans cookie), la
   résout par calcul (preuve de travail, quelques centaines de millisecondes) puis envoie
   la solution à `POST /altcha` ;
3. si la solution est bonne, le serveur répond l'adresse de la Release GitHub ; le client
   n'y navigue que si elle commence par l'adresse du dépôt public. **C'est GitHub qui sert
   le fichier** : à ce moment seulement, l'adresse IP du visiteur est vue par GitHub Inc.
   (la page de confidentialité le dit).

`php/altcha.php` ne lit que la méthode et le corps : ni IP, ni `User-Agent`, ni cookie,
aucune requête sortante. Il n'écrit rien qui provienne de la requête, hormis
l'identifiant haché d'une épreuve déjà utilisée et son échéance. Le lien « Code source »
reste la seule autre URL externe.

**Garantie transverse, pour aujourd'hui et pour les lots suivants** : aucun composant du
site ne reçoit, ne lit ni ne transmet le contenu d'un mail, une métadonnée de mail
(expéditeur, sujet, date, libellé Gmail…) ou le `style_profile` dérivé de l'app. Ces
données vivent exclusivement sur le poste de l'utilisateur et ne transitent, côté réseau,
que par l'API Gmail et le téléchargement initial du modèle (REQ-042 crit. 2) — jamais par
un domaine contrôlé par l'éditeur. Le site et l'app n'ont **aucun canal de communication
l'un vers l'autre**, à une exception près, désactivée par défaut : si l'utilisateur
active le ping d'installation anonyme dans les Réglages (REQ-040), l'app envoie **au plus
une fois** `POST https://locamail.fr/install-ping` avec le corps constant `{"v":1}` —
aucun contenu de mail, aucune PII, aucun identifiant d'appareil ou d'utilisateur. Le
script `php/install-ping.php` rejette tout autre corps (400), ne lit aucun en-tête (ni IP,
ni User-Agent, ni cookie) et ajoute 1 à un compteur dans un fichier privé hors de la
racine web.

### Données côté site, et comment elles restent séparées

Deux catégories de données, et deux seulement (le site ne collecte **aucune** adresse
email), dans des fichiers disjoints :

| Donnée | Où elle vit | Séparation |
|---|---|---|
| Épreuve anti-robot (clé HMAC, registre des épreuves utilisées) | `php/altcha.php` + `php/_lib/altcha.php` → `altcha.key` et `altcha-used.txt` du dossier privé | La clé est générée par le serveur (`random_bytes(32)`, mode 0600) et n'existe dans aucun dépôt ; le registre ne contient que des empreintes d'épreuves et leur échéance. Aucun identifiant de mail, aucune donnée de visiteur. |
| Compteur d'installation anonyme (opt-in, désactivé par défaut) | `php/install-ping.php` → `install-count.txt` du dossier privé | N'accepte que `{"v":1}` ; n'écrit qu'un entier ; ni IP ni User-Agent. |

### Vérifier l'absence d'appel réseau tiers

```bash
npm run build
grep -rEoh --exclude=_headers --exclude=.htaccess 'https?://[^"'"'"'<> )`]+' dist/ | sort -u
grep -rIi cloudflare dist/            # doit ne rien afficher
```

Seules doivent apparaître : des namespaces XML/SVG/MathML (`www.w3.org/...`, attributs,
pas des requêtes), des liens de doc embarqués par React et React Router dans leurs
propres messages d'erreur (`react.dev/errors/…`, `reactrouter.com/…`, `svelte.dev/e/…`), le
lien « Protégé par ALTCHA » (`altcha.org`) du pied du widget, jamais affiché en mode
invisible et qui n'est pas une requête, les liens de la politique de confidentialité
(`developers.google.com`, `github.com/customer-terms/…`, `www.cnil.fr`, `www.ovhcloud.com`),
`http://localhost` (chaîne interne de React Router), l'adresse du dépôt public
`https://github.com/Peps-Development/locamail-app` (lien « Code source » et préfixe de
l'adresse de téléchargement). `dist/.htaccess` et `dist/_headers`, qui portent la CSP,
sont audités à part (§ En-têtes HTTP de sécurité).

## Configuration

`src/config.ts` centralise les URL et le contact publics : lien « Code source »
(`https://github.com/Peps-Development/locamail-app`, dépôt public dédié, D-030) et contact.
L'adresse du `.dmg` n'est **pas** dans le bundle : elle est renvoyée par `/altcha` à une
épreuve résolue (constante `LM_DOWNLOAD_URL` de `php/altcha.php`, comparée au préfixe côté
client par `src/download/altchaConfig.test.ts`).

## Publication — OVH par git (checkpoint humain, LOT-34 / D-032)

```
npm run build  →  scripts/build-site-ovh.sh  →  scripts/deploy-site.sh  →  branche `locamail`
                                                                         de peps-site-internet
                                                                         →  OVH (tirage git)
```

Ce lot **ne publie rien** et n'appelle ni GitHub ni OVH : il livre les scripts et les
prouve sur des dépôts locaux jetables.

### Ce que produit `bash scripts/build-site-ovh.sh [DOSSIER]`

Construit le site et assemble, dans `dist-ovh/` (ignoré par git), le paquet **à plat** :

| Chemin | Contenu |
|---|---|
| `dist-ovh/site/` | `index.html`, `assets/`, `theme-init.js`, `.htaccess`, `altcha.php`, `install-ping.php`, `_lib/` — c'est exactement la racine de la branche `locamail`, donc le dossier du site chez OVH |
| `dist-ovh/.locamail-site-ovh` | repère qui autorise la reconstruction par-dessus |

Le script vérifie la syntaxe PHP et refuse un paquet qui contient un `.dmg`, `config.php`,
`.env`, une clé, un registre ou un compteur, ou une mention de Cloudflare.

### Ce que fait `bash scripts/deploy-site.sh`

| Mode | Effet |
|---|---|
| `--rehearse` | Répétition complète sur un **dépôt nu local jetable** : construit le paquet, le contrôle, crée le commit, le « pousse » vers ce dépôt local et vérifie que la racine de la branche égale le paquet. Aucun réseau, aucun remote touché. |
| (sans option) | Publication réelle : demande une confirmation dans un terminal, puis `git push` normal vers la branche `locamail`. |

Garde-fous (chacun est un refus, code 65, avant toute écriture distante) : arbre source
propre (ni modification ni fichier non suivi) ; remote `site` = `Peps-Development/peps-site-internet`
sur `github.com`, pour la lecture **et** pour l'envoi ; paquet sans `.dmg`, `.env`, clé,
`config.php`, registre, compteur, dépôt imbriqué, bloc de clé privée, jeton d'accès, ni
mention de Cloudflare. Le commit est un commit « plomberie » dont la racine est le paquet,
avec la trace `Source-Commit: <sha du commit source>` ; la première publication est
**orpheline** (aucun parent), les suivantes s'ajoutent au sommet existant. **Jamais
d'envoi forcé.** Les identifiants d'une adresse de remote sont retirés de toute sortie.
Même paquet que le sommet de la branche → « Rien à publier ».

Preuves : `bash scripts/test-deploy-site.sh` (contrôles sur dépôts temporaires, sans
réseau) et `python3 -I scripts/mutate-deploy-site.py` (mutations du script).

### Procédure, à faire par l'utilisateur

1. **Dépôt privé.** Créer `Peps-Development/peps-site-internet` (privé, vide) sur GitHub.
2. **Remote.** Depuis ce dépôt : `git remote add site https://github.com/Peps-Development/peps-site-internet.git`,
   avec un identifiant git qui peut écrire dans ce dépôt (le script n'en lit ni n'en écrit
   aucun).
3. **Release du `.dmg`** (dépôt public `Peps-Development/locamail-app`), fichier nommé
   exactement `LocaMail.dmg` :
   `gh release create vX.Y.Z dist/LocaMail.dmg --repo Peps-Development/locamail-app --title "LocaMail X.Y.Z"`.
   L'adresse `…/releases/latest/download/LocaMail.dmg` suit alors la dernière release.
4. **Publier** : `bash scripts/deploy-site.sh` (répéter d'abord avec `--rehearse`).
5. **Domaine chez OVH.** Espace client → Hébergements → Multisite → ajouter `locamail.fr`
   avec le dossier racine `locamail-www`, PHP 8.x, **SSL activé** (Let's Encrypt) et
   **« Forcer le HTTPS »** (le site envoie `Strict-Transport-Security`). DNS : pointer
   `locamail.fr` (et `www`) vers l'hébergement.
6. **Intégration git d'OVH.** Sur le dossier `locamail-www`, associer le dépôt
   `peps-site-internet` sur la branche **`locamail`**, avec la clé de déploiement (lecture
   seule) fournie par OVH, ajoutée dans les réglages du dépôt GitHub. Déclencher le
   déploiement depuis le Manager OVH après chaque publication.
7. **Dossier privé.** Rien à créer à la main : au premier appel, le PHP crée
   `locamail-private/` (mode 0700) **à côté** du dossier du site, jamais dedans, y génère
   la clé `altcha.key` (0600) puis les fichiers `altcha-used.txt` et `install-count.txt`.
   Si le dossier du site est ailleurs que `~/locamail-www/`, définir la variable
   d'environnement `LOCAMAIL_PRIVATE_DIR` (chemin absolu, prioritaire) ou déplacer le
   dossier. La clé n'est dans aucun dépôt : si elle est perdue, une nouvelle est générée
   (les épreuves en cours deviennent invalides, sans autre conséquence).
8. **Vérifier** (par l'utilisateur, une fois en ligne) :
   - `https://locamail.fr/telechargement` → « Télécharger » : aucun CAPTCHA visible, le
     fichier se télécharge depuis GitHub ; DevTools → Application → Cookies : **aucun** ;
     Network : en-tête `Content-Security-Policy` présent, aucune violation en console ;
   - `curl -s https://locamail.fr/altcha` → un JSON d'épreuve (`algorithm`, `challenge`,
     `maxnumber`, `salt`, `signature`) ;
   - `curl -i -X POST https://locamail.fr/install-ping -H 'content-type: application/json' -d '{"v":1}'`
     → `204` ; `-d '{"v":1,"x":1}'` → `400` ;
   - `https://locamail.fr/_lib/common.php` et `https://locamail.fr/.htaccess` → `403` ;
   - le dossier `locamail-private/` n'est pas joignable depuis le web.
9. **Point humain** : vérifier sur le site de GitHub que GitHub Inc. est certifié au
   *Data Privacy Framework* et retrouver le lien de son accord de traitement (DPA), puis
   confirmer que `/confidentialite` et `/mentions-legales` les citent correctement.

### Contrat des endpoints

| Chemin public | Script | Méthode | Réponses |
|---|---|---|---|
| `/altcha` | `altcha.php` | GET | 200 + épreuve JSON (`Cache-Control: no-store`) ; 503 `configuration_manquante` si le dossier privé ou la clé est inutilisable |
| `/altcha` | `altcha.php` | POST `{"payload":"<base64>"}` | 200 `{"url": …}` ; 400 `corps_invalide` / `solution_absente` ; 403 `solution_invalide` / `epreuve_expiree` / `epreuve_deja_utilisee` ; 413 `corps_trop_gros` (> 8192 octets) ; 503 `configuration_manquante` (dont registre plein, fail-closed) ; 500 `erreur_interne` ; autre méthode : 405 |
| `/install-ping` | `install-ping.php` | POST exactement `{"v":1}` | 204 ; 400 `corps_invalide` ; 413 `corps_trop_gros` (> 64 octets) ; 503 `compteur_non_configure` / `compteur_indisponible` ; autre méthode : 405 |

Le site appelle `/altcha` et l'app `/install-ping` (`src-tauri/src/install_ping.rs`) :
`.htaccess` réécrit ces chemins vers les scripts. Lire le compteur :
`cat ~/locamail-private/install-count.txt` (un entier).

**Protocole de l'épreuve.** ALTCHA v1 : `challenge = SHA-256(salt + N)` avec `N` tiré
dans `[0, 200000]`, `signature = HMAC-SHA256(clé, salt "\n" challenge)`, échéance dans le
`salt` (`?expires=<horodatage>`, 5 minutes). Le serveur refuse une épreuve expirée, une
signature fausse, une solution fausse et une épreuve **déjà utilisée** (registre sous
verrou `flock`, purgé des échéances passées, plafonné à 20 000 entrées). Limite connue et
acceptée (D-032) : l'adresse de la Release étant publique sur GitHub, l'épreuve ne protège
que le bouton du site, pas le fichier.

### Tests de cette cible

```bash
brew install php httpd                                    # une fois (httpd : pour le test Apache)
npm run test:php                                          # php php/tests/run-tests.php (300 contrôles)
python3 -I php/tests/mutate.py                            # 55 mutations des endpoints PHP
bash ../scripts/build-site-ovh.sh /tmp/paquet-ovh
bash php/tests/apache/test-apache.sh /tmp/paquet-ovh/site # vrai Apache 2.4 + PHP-FPM, local
python3 -I php/tests/apache/mutate-apache.py              # mutations du .htaccess et de la config
bash ../scripts/test-deploy-site.sh                       # script de publication
python3 -I ../scripts/mutate-deploy-site.py               # mutations du script de publication
```

`run-tests.php` démarre de vrais serveurs HTTP (`php -S`) et résout de vraies épreuves ;
`test-apache.sh` sert le paquet réel (`.htaccess` compris) derrière Apache et PHP-FPM sur
127.0.0.1. Seul ce qui ne peut pas être prouvé localement reste à vérifier chez OVH
(version d'Apache et modules du mutualisé, `Header` et `RewriteRule` honorés dans
`.htaccess`, SSL, permissions du dossier privé, tirage git) : étape 8.

### Épreuve côté client et délai maximal

Le widget est créé par programme au clic (`src/download/loadAltcha.ts`), en mode
invisible, sans cookie (`credentials: "omit"`), avec l'algorithme SHA-256 exécuté dans un
worker de même origine. Un **délai maximal de 60 s** (`AbortController`) garantit que le
bouton n'est jamais bloqué sur « Vérification en cours… » : message d'erreur annoncé,
bouton réactivé, nouveau clic = nouvelle épreuve. Un contexte sécurisé (HTTPS) est requis
pour le calcul (`crypto.subtle`) : message dédié sinon.

## En-têtes HTTP de sécurité (CSP)

`public/.htaccess` (copié tel quel dans `dist/` par Vite, appliqué par Apache à toutes les
réponses, erreurs et endpoints PHP compris, via `Header always set`) pose la même politique
que `public/_headers` (fichier d'en-têtes d'un hébergeur statique, non publié) ;
`test-apache.sh` vérifie l'égalité caractère pour caractère de la CSP :

| Directive | Valeur | Pourquoi |
|---|---|---|
| `default-src` | `'self'` | rien d'autre que la même origine par défaut |
| `script-src` | `'self'` | bundle Vite, `/theme-init.js` (thème posé avant le rendu) et widget ALTCHA, tous de même origine ; aucun script inline, aucun tiers |
| `worker-src` | `'self'` | worker de calcul de l'épreuve, de même origine ; aucun `blob:` |
| `style-src` | `'self' 'unsafe-inline'` | feuille Vite + styles posés à l'exécution par le widget ; risque faible (pas d'exécution de script) |
| `img-src` | `'self' data:` | favicon inline en `data:` (`index.html`) |
| `font-src` | `'self'` | polices `@fontsource` empaquetées dans `dist/assets/` |
| `connect-src` | `'self'` | seuls `fetch` : `/altcha` (même origine) |
| `object-src` / `base-uri` / `form-action` / `frame-ancestors` | `'none'` / `'self'` / `'self'` / `'none'` | durcissement standard ; `X-Frame-Options: DENY` en doublon pour les anciens navigateurs |

S'y ajoutent `X-Content-Type-Options: nosniff`, `Referrer-Policy:
strict-origin-when-cross-origin` et `Strict-Transport-Security: max-age=31536000` (sans
`includeSubDomains`). La navigation vers `github.com` pour télécharger n'est pas une
ressource chargée par la page : elle n'entre dans aucune directive.

Le même `.htaccess` : réécrit `/altcha` et `/install-ping` vers leurs scripts ; renvoie
`index.html` pour toute route sans extension qui n'est ni un fichier ni un dossier
(`/telechargement`, `/confidentialite`…), un fichier à extension introuvable restant un
404 ; met en cache un an les fichiers à empreinte de `assets/` et jamais `index.html` ni
`theme-init.js` ; refuse l'accès direct à `_lib/`, aux fichiers cachés, aux `.dmg`, à la
clé, au registre et au compteur ; désactive le listing des dossiers.

En développement (`npm run dev`), Vite ne sert pas les scripts PHP : pour un essai de
bout en bout, utiliser `php -S` sur un paquet construit ou `test-apache.sh`.

## Accessibilité

`lang="fr"` sur `<html>` ; landmarks `banner`/`navigation`/`main`/`contentinfo` ; lien
d'évitement vers le contenu principal ; focus visible (`:focus-visible`, anneau
`--ring`) ; `prefers-reduced-motion` respecté (`src/index.css`) ; aucune information
portée par la seule couleur ; texte courant 18 px ; cibles ≥ 44 px ; thème Jour / Nuit
/ Auto (suit l'appareil par défaut). Visé : WCAG 2.2 AA.

## Système visuel

Voir `DESIGN.md` : identité « Courrier fait maison », tokens OKLCH Jour/Nuit, paire
de polices nommée (Fraunces / Atkinson Hyperlegible Next), motifs, anti-patterns évités.

## Ce que le lot n'implémente pas (volontairement)

- Aucune publication, aucun appel réseau vers OVH ni GitHub : les scripts sont livrés et
  répétés en local, la publication, le DNS et l'association git d'OVH sont l'affaire de
  l'utilisateur.
- Pas de limitation de débit applicative par IP : elle exigerait de stocker des adresses
  IP, ce que REQ-042 écarte. L'épreuve (à usage unique, expirante) borne l'abus du bouton ;
  une limite plus stricte se règle côté OVH.
