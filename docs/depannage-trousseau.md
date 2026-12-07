# Dépannage — le Trousseau macOS refuse le mot de passe et bloque LocaMail

**Public : vous**, qui installez ou recettez LocaMail (consultant /
éditeur, ou utilisateur final accompagné). Aucune étape ci-dessous ne
modifie le code de l'app — c'est un réglage macOS, pas un bug à corriger
dans LocaMail. Suivi : `pipeline-state.json`, point F16.

## Le symptôme

LocaMail stocke des secrets (jeton Google, clé de chiffrement de la base
locale) dans le **Trousseau macOS** (REQ-008, REQ-028). Au lancement de
l'app, ou à la connexion Gmail, une popup système apparaît :

> « LocaMail » veut utiliser votre mot de passe confidentiel enregistré
> dans votre porte-clés.

Normalement, un clic sur **« Toujours autoriser »** (ou la saisie du mot
de passe de session) suffit. Le symptôme de ce dépannage est **différent** :
la popup réapparaît en boucle, **refuse le mot de passe de session habituel**
(celui qui ouvre pourtant votre Mac), et bloque l'app qui n'arrive plus à
lire ni écrire ses secrets.

## Pourquoi cela arrive

Le Trousseau « de connexion » (_login keychain_) a, par défaut, le **même**
mot de passe que votre compte macOS. Si ce mot de passe a changé **sans
mettre à jour le Trousseau en même temps** (ex. réinitialisation du mot de
passe par un profil MDM, changement de mot de passe à distance, migration
d'identité), le Trousseau garde l'ancien mot de passe en mémoire : les deux
sont désynchronisés. macOS continue de proposer la popup, mais aucun des
deux mots de passe (ancien ou nouveau) ne fonctionne de façon fiable, selon
ce que l'app demande.

C'est un scénario plus probable en M0/M1 : l'app est en **signature ad-hoc
non notarisée** (`docs/gatekeeper-workaround.md`, décision D3) — un build
ad-hoc change de signature à chaque recompilation locale, ce qui peut
amener macOS à redemander une autorisation Trousseau plus souvent que pour
une app notariée stable (friction documentée comme transitoire, risque
R-01 du cahier des charges).

## Procédure 1 — Réinitialiser le mot de passe du Trousseau par défaut (recommandée)

Sans terminal, entièrement à la souris :

1. Ouvrez l'app **Trousseaux d'accès** (Spotlight : ⌘+Espace, tapez
   « Trousseaux d'accès »).
2. Dans la barre de menus, allez dans **Trousseaux d'accès → Réglages…**
   (ou **Préférences…** selon la version de macOS).
3. Cliquez sur **« Réinitialiser mon trousseau par défaut »** (le libellé
   exact peut varier légèrement selon la version macOS : cherchez un bouton
   mentionnant la réinitialisation du trousseau de connexion).
4. macOS vous demande votre mot de passe de session **actuel** (celui qui
   déverrouille le Mac aujourd'hui) pour créer un nouveau Trousseau de
   connexion aligné sur ce mot de passe.
5. Relancez LocaMail : la popup doit maintenant accepter le mot de passe de
   session normalement.

**Conséquence à connaître** : réinitialiser le Trousseau par défaut peut
faire perdre les mots de passe Wi-Fi et autres identifiants déjà enregistrés
dans l'ancien Trousseau de connexion (pas seulement ceux de LocaMail).
Prévenez l'utilisateur avant de lancer cette manipulation si ce n'est pas
vous-même l'utilisateur du poste.

## Procédure 2 — En ligne de commande (si la procédure 1 ne suffit pas)

_Réservée à l'éditeur/consultant — demande un terminal, donc jamais à faire
réaliser par l'utilisateur final sans accompagnement (voir
`docs/gatekeeper-workaround.md` § Ce document n'ouvre jamais de terminal,
qui s'applique au parcours d'installation, pas à ce dépannage technique
ponctuel)._

Déverrouiller explicitement le Trousseau de connexion avec l'ancien ou le
nouveau mot de passe (selon celui qui fonctionne) :

```bash
security unlock-keychain ~/Library/Keychains/login.keychain-db
```

Si le Trousseau se déverrouille mais avec un mot de passe différent de
celui de la session, alignez les deux pour éviter que le problème ne
revienne à chaque redémarrage :

```bash
security set-keychain-password ~/Library/Keychains/login.keychain-db
```

(la commande demande l'ancien mot de passe du Trousseau, puis le nouveau —
indiquez le mot de passe de session actuel comme nouveau mot de passe pour
les resynchroniser).

En recette ad-hoc sur un build debug uniquement, `LOCAMAIL_DEV_FILE_SECRETS=1`
(`scripts/recette-dev.sh`, voir `README.md` § Modes recette) contourne
temporairement le Trousseau en stockant les secrets dans des fichiers 0600
— **jamais en build release**, et uniquement pour éviter les popups
répétées pendant le développement, pas comme solution au problème décrit
ici (qui doit être corrigé au niveau du Trousseau macOS lui-même avant toute
recette release).

## Si rien ne fonctionne

- Vérifiez qu'aucun profil de gestion d'appareil (MDM) ne verrouille le
  Trousseau indépendamment du mot de passe de session (politique
  d'entreprise) — dans ce cas, le dépannage relève de l'administrateur du
  parc, pas de LocaMail.
- En dernier recours, la suppression complète de l'ancien Trousseau de
  connexion (`~/Library/Keychains/login.keychain-db`, après sauvegarde) et
  la création d'un Trousseau neuf par macOS au prochain déverrouillage de
  session résout le désalignement, au prix de la perte de tous les
  identifiants déjà enregistrés sur ce Mac (pas seulement LocaMail).
