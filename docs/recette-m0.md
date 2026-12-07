# Recette matérielle M0 — Mac mini 16 Go

**Public : vous**, qui exécutez cette recette sur le Mac mini 16 Go réel
(LOT-21, `execution/LOT-21-recette-hardware.md`). Ce document est un
protocole pas-à-pas : vous n'avez qu'à suivre les étapes dans l'ordre et
remplir les cases de mesure. Aucune étape de la recette elle-même n'ouvre de
terminal — le seul moment où un terminal apparaît est la préparation
(prérequis ci-dessous) et, en option à la fin, le script d'aide à la mesure
(§ Script d'aide optionnel).

Ce protocole couvre les 3 étapes et les 5 critères de validation de
`execution/LOT-21-recette-hardware.md`, et s'appuie sur
`docs/runbook-onboarding-tenant.md` (étapes 4 à 6) et
`docs/gatekeeper-workaround.md` pour le détail des procédures déjà rédigées.

---

## 0. Prérequis — à faire AVANT de commencer la recette

Ces trois points sont des actions de préparation, pas des étapes de la
recette chronométrée. Cochez-les avant de démarrer le chronomètre à
l'étape 1.

- [ ] **Build release.** L'app installée est un build `npm run tauri build`
      (release), **pas** un `npm run tauri dev` lancé avec
      `scripts/recette-dev.sh`. Les trois variables `LOCAMAIL_DEV_FILE_SECRETS`,
      `LOCAMAIL_DEV_NO_HD_HINT` et `LOCAMAIL_DEV_ALLOW_CONSUMER` n'existent qu'en
      build debug (voir `README.md` § Modes recette) : elles ne doivent **pas**
      être actives ici, sous peine de fausser le critère REQ-009 (refus d'un
      compte hors domaine) et le stockage des secrets (REQ-028).
- [ ] **F17 — client_secret OAuth dev régénéré et config re-signée.** Le
      `client_secret` OAuth de dev utilisé jusqu'ici a été exposé en
      conversation (suivi `pipeline-state.json` F17) : avant la recette,
      régénérez-en un nouveau dans la console Google Cloud (étape 2.3 du
      runbook, « ID client OAuth »), puis re-signez la config tenant avec
      `tenant_tool` en suivant l'étape 4.2 du runbook
      (`docs/runbook-onboarding-tenant.md`) :
  ```bash
  cargo run --example tenant_tool -- sign \
      --key ~/locamail-keys/tenant-signing-key.json \
      --google-json ~/Downloads/client_secret_XXX.json \
      --domain <votre-domaine-de-test> \
      --out ~/Desktop/tenant-dev.json
  ```
  Supprimez ensuite tout ancien fichier de config/export sous
  `~/Desktop/locamail` (dossier de travail où l'ancien secret a pu être
  copié) avant d'importer la nouvelle config dans l'app.
- [ ] **F18 — deux comptes de test prêts.** Un compte **Google Workspace du
      domaine** (celui de la config tenant re-signée ci-dessus) pour le
      parcours de connexion réel, **et** un compte **hors domaine**
      (`@gmail.com` grand public ou un autre domaine Workspace) pour le test de
      refus de l'étape 2.2.

---

## Étape 1 — Installation réelle

_Correspond à l'étape 1 de `execution/LOT-21-recette-hardware.md` et à
l'étape 5 de `docs/runbook-onboarding-tenant.md`._

1. Avant de lancer l'app, **vérifiez qu'aucune fenêtre de Terminal n'est
   ouverte** sur le Mac mini (le préflight et les 6 étapes ne doivent jamais
   nécessiter de terminal — c'est la promesse REQ-002).
2. Premier lancement de l'app : si l'avertissement Gatekeeper apparaît,
   appliquez la procédure de `docs/gatekeeper-workaround.md` (choisissez la
   variante correspondant à la version macOS du Mac mini — notez ci-dessous
   laquelle a été utilisée et si elle a fonctionné telle que décrite).
   - [ ] Variante appliquée : ☐ macOS 14 (clic droit → Ouvrir) ☐ macOS 15+
         (Réglages Système → Confidentialité et sécurité)
   - [ ] La procédure décrite dans le document a fonctionné **sans écart** : ☐ Oui ☐ Non (si Non, notez l'écart ici : ____________________)
3. Cliquez « Installer mon IA » et **démarrez le chronomètre** au clic.
   Arrêtez-le quand le test final (étape 5 du pipeline, test d'inférence
   JSON) passe au vert. Ce temps exclut le téléchargement du modèle lui-même
   (vous pouvez démarrer un second chronomètre juste pour l'étape 3 du
   pipeline — téléchargement — et le soustraire, ou simplement démarrer le
   chronomètre d'install juste après que la barre de téléchargement affiche
   100 %).
4. Une fois le test final vert, notez le temps affiché par l'app pour le
   test d'inférence JSON lui-même (étape 5 du pipeline) — c'est une mesure
   séparée du temps total d'installation.
5. Ouvrez un terminal **uniquement pour la mesure**, et lancez :
   ```bash
   bash scripts/recette-m0-measure.sh
   ```
   (voir § Script d'aide optionnel ci-dessous) pour obtenir la part du
   modèle en VRAM via `/api/ps`, ou relevez-la manuellement si vous
   préférez ne pas utiliser le script.

### Critères de validation — Étape 1

| Critère (SPEC §6.1)                                                   | Cible    | Valeur mesurée | OK / KO   |
| --------------------------------------------------------------------- | -------- | -------------- | --------- |
| Installation hors téléchargement, sans terminal ouvert (REQ-002 / O1) | < 30 min | ______ min     | ☐ OK ☐ KO |
| Test d'inférence JSON final (REQ-005 / O4)                            | < 60 s   | ______ s       | ☐ OK ☐ KO |
| Part du modèle en VRAM, `/api/ps` (REQ-005 / O5)                      | ≥ 95 %   | ______ %       | ☐ OK ☐ KO |
| Aucun terminal ouvert pendant les 6 étapes du pipeline                | Oui      | ☐ Oui ☐ Non    | ☐ OK ☐ KO |

---

## Étape 2 — OAuth & session réels

_Correspond à l'étape 2 de `execution/LOT-21-recette-hardware.md` et à
l'étape 6 (points 1-2) de `docs/runbook-onboarding-tenant.md`._

1. Cliquez « Connecter ma boîte » avec le **compte Workspace du domaine**
   (prérequis F18) et **démarrez le chronomètre** au clic. Arrêtez-le
   quand l'app affiche la connexion confirmée (retour du navigateur système
   dans l'app).
2. **Test de refus (REQ-009)** : déconnectez ce compte, puis tentez une
   connexion avec le **compte hors domaine** (prérequis F18). Vérifiez que
   l'app affiche un message de refus clair et qu'elle ne conserve aucun
   jeton pour ce compte (le compte reste non connecté après la tentative).
3. **Mise en observation de la persistance de session (REQ-008, ≥ 8 jours)**
   : reconnectez le compte Workspace du domaine. Notez la date et l'heure de
   connexion ci-dessous. Cette case ne pourra être cochée qu'à J+8 — ne
   bloquez pas le reste de la recette sur ce point : revenez-y plus tard.
   - [ ] Date/heure de connexion initiale : ______________________
   - [ ] Contrôle à J+8 (date : ______________) : la session est toujours
         valide sans action de l'utilisateur ☐ Oui ☐ Non

### Critères de validation — Étape 2

| Critère (SPEC §6.1)                                       | Cible                    | Valeur mesurée                | OK / KO                    |
| --------------------------------------------------------- | ------------------------ | ----------------------------- | -------------------------- |
| Parcours « Connecter ma boîte » (REQ-008 / O2)            | < 2 min                  | ______ min                    | ☐ OK ☐ KO                  |
| Refus effectif d'un compte hors domaine (REQ-009)         | Refus + 0 jeton conservé | ☐ Refusé ☐ Accepté (anomalie) | ☐ OK ☐ KO                  |
| Session ≥ 8 jours sans action (REQ-008, contrôle différé) | ≥ 8 jours                | Voir case J+8 ci-dessus       | ☐ OK ☐ KO ☐ En observation |

---

## Étape 3 — Mini-simulation réelle

_Correspond à l'étape 3 de `execution/LOT-21-recette-hardware.md` et à
l'étape 6 (points 3-4) de `docs/runbook-onboarding-tenant.md`._

1. Lancez la mini-simulation (20 à 50 mails réels du compte Workspace
   connecté). **Démarrez le chronomètre** au lancement, arrêtez-le quand
   l'app affiche les mails classés. Notez aussi le nombre exact de mails
   traités (20 à 50, au choix de l'app ou du compte).
2. Pendant l'attente, rappelez-vous que l'UI n'affiche pas encore de barre
   de progression en M0 (suivi F19, prévu M1) : ~8 s/mail est normal, ne
   considérez pas l'app comme bloquée avant plusieurs minutes.
3. Une fois les résultats affichés dans l'app, vérifiez **dans Gmail
   lui-même** (interface web ou app Gmail, pas dans LocaMail) qu'**aucune
   écriture n'a eu lieu**. Cette vérification doit porter sur chacun des
   points suivants, pas seulement sur les libellés :

   | Vérification dans Gmail                                                                                                       | Attendu                                                                                                   | Constaté           |
   | ----------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- | ------------------ |
   | Libellés (panneau de gauche, et libellés affichés sur chaque mail traité)                                                     | Aucun nouveau libellé (pas de `IA/…` ni autre)                                                            | ☐ Conforme ☐ Écart |
   | Brouillons (dossier « Brouillons »)                                                                                           | Aucun nouveau brouillon créé                                                                              | ☐ Conforme ☐ Écart |
   | Statut lu / non lu des mails traités                                                                                          | Inchangé par rapport à avant la simulation (notez l'état avant si possible)                               | ☐ Conforme ☐ Écart |
   | Corbeille / Archivage                                                                                                         | Aucun mail traité déplacé en corbeille ou archivé                                                         | ☐ Conforme ☐ Écart |
   | Activité du compte Google (`myaccount.google.com/security` → « Accès des applications tiers » / activité récente de sécurité) | L'accès LocaMail apparaît en lecture seule (`gmail.readonly`) uniquement, aucune action d'écriture listée | ☐ Conforme ☐ Écart |

   Si un écart est constaté sur n'importe quelle ligne, ne cochez pas le
   critère « 0 écriture Gmail » ci-dessous et notez le détail de l'écart
   (quel mail, quel champ) avant de poursuivre — c'est un signal de
   sécurité (REQ-013) à remonter, pas un détail cosmétique.

### Critères de validation — Étape 3

| Critère (SPEC §6.1)                                                   | Cible                    | Valeur mesurée                      | OK / KO   |
| --------------------------------------------------------------------- | ------------------------ | ----------------------------------- | --------- |
| Mini-simulation : mails classés et affichés dans l'app (REQ-013 / O3) | 20 à 50 mails            | ______ mails en ______ min ______ s | ☐ OK ☐ KO |
| 0 écriture Gmail confirmée par inspection (tableau ci-dessus)         | 0 écart sur les 5 lignes | ______ / 5 lignes conformes         | ☐ OK ☐ KO |

---

## F22 — Débit de traitement (mesure, pas une cible imposée)

`SPEC.md` ne fixe **aucun budget chiffré** pour le débit de traitement des
mails (§6.1 : « Traitement des mails — en tâche de fond, non bloquant pour
l'UI », sans seuil de durée). Les mesures déjà connues, obtenues sur un Mac
mini 16 Go identique au matériel cible (`pipeline-state.json`, suivi F22,
checkpoint-4) :

- ~8 s / mail
- ~7 minutes pour 50 mails

Sur **votre** Mac mini 16 Go, reportez la mesure de l'étape 3 ci-dessus
(durée totale et nombre de mails) et calculez le débit par mail :

| Mesure                                        | Valeur              |
| --------------------------------------------- | ------------------- |
| Durée totale mini-simulation (étape 3)        | ______ min ______ s |
| Nombre de mails traités                       | ______              |
| Débit calculé (durée / nombre de mails)       | ______ s/mail       |
| Écart avec la mesure de référence (~8 s/mail) | ______              |

- [ ] **Budget décidé par l'utilisateur pour ce débit** (aucun budget n'est
      imposé par la spec — c'est à vous de trancher s'il est acceptable pour
      l'usage prévu) : ______________________________________________
      (ex. « acceptable en l'état pour une simulation ponctuelle de 20-50 mails,
      à revisiter si le mode observation continu M1 traite des volumes plus
      grands »)

---

## Script d'aide optionnel

`scripts/recette-m0-measure.sh` est un outil **optionnel, en lecture
seule**, à lancer après la recette (ou entre les étapes) pour obtenir
automatiquement :

- le port du moteur Ollama embarqué et la part du modèle en VRAM
  (`/api/ps`, pour le critère REQ-005 de l'étape 1) ;
- la version macOS, la puce et la RAM du Mac mini, pour le contexte du
  rapport.

```bash
bash scripts/recette-m0-measure.sh
```

Le script affiche un tableau Markdown à coller directement dans ce document
ou dans `outputs/quality-gates/recette-m0.md`. Il ne modifie rien (pas
d'appel réseau hors `127.0.0.1`, aucune action sur l'app ni sur Gmail). Si
le moteur n'est pas démarré, il l'indique clairement et ne plante pas.

---

## Dépannage pendant la recette

Si la popup du Trousseau macOS refuse le mot de passe et bloque l'app
pendant la recette (mot de passe du trousseau de session désynchronisé),
voir **`docs/depannage-trousseau.md`** — procédure complète sans toucher au
code.

---

## Récapitulatif des 5 critères de validation (fiche de lot)

| #   | Critère                                                                                | Résultat  |
| --- | -------------------------------------------------------------------------------------- | --------- |
| 1   | Installation hors téléchargement < 30 min, sans terminal (REQ-002/O1)                  | ☐ OK ☐ KO |
| 2   | Test JSON < 60 s ; `/api/ps` ≥ 95 % VRAM (REQ-005/O4,O5)                               | ☐ OK ☐ KO |
| 3   | Connexion < 2 min ; refus compte hors domaine réel (REQ-008/009/O2)                    | ☐ OK ☐ KO |
| 4   | Mini-simulation réelle : mails classés, 0 écriture Gmail (REQ-013/O3)                  | ☐ OK ☐ KO |
| 5   | Rapport de recette signé + verdict consigné dans `outputs/quality-gates/recette-m0.md` | ☐ Fait    |

Une fois ce document rempli, reportez le verdict global dans
`outputs/quality-gates/recette-m0.md` (gabarit déjà prêt, à compléter avec
les résultats ci-dessus).

> **Hors périmètre de ce protocole** : le benchmark modèle 100–200 mails
> (précision par catégorie, Qwen3.8-27B Q2_K en référence) décrit dans la
> section « Notes pour l'Agent » de `execution/LOT-21-recette-hardware.md`
> est une activité distincte, plus longue, qui nécessite un corpus de mails
> réels anonymisés étiquetés à la main. Elle n'est pas couverte par ce
> document pas-à-pas (pensé pour la démo interne chronométrée) ; si vous
> souhaitez la mener, traitez-la comme une session séparée et consignez ses
> résultats directement dans `outputs/quality-gates/recette-m0.md` (section
> dédiée) plutôt que d'étendre ce protocole.
