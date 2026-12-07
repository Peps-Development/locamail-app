# Runbook d'onboarding tenant — LocaMail (M0)

**Public** : consultant / éditeur LocaMail, assisté du super-admin Google
Workspace du client. Aucune étape de ce runbook ne s'adresse à l'utilisateur
final (voir `docs/gatekeeper-workaround.md` pour son parcours).

**Statut de validation** : procédure rédigée à partir du code livré M0
(`src-tauri/src/config_tenant.rs`, `src-tauri/examples/tenant_tool.rs`,
`SPEC.md` §4, §5.2, §5.3) et de l'outillage réel du dépôt. **Non encore
exécutée de bout en bout sur un Workspace client ni sur le Workspace de
l'éditeur** : la case correspondante du critère de validation du LOT-20
n'est pas cochée — ce point est reporté à **LOT-21 (recette Mac mini +
compte Workspace réel)**, qui exécutera ce runbook et consignera les
écarts éventuels.

## Les trois rôles (SPEC §4.1)

| Rôle                             | Qui                                                       | Fait quoi dans cet onboarding                                                                                                                                                               |
| -------------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Super-admin Workspace client** | Administrateur Google Workspace de l'organisation cliente | Crée le projet GCP, active l'API Gmail, configure le consentement OAuth **Internal**, crée le client OAuth **Application de bureau**, marque l'app de confiance                             |
| **Éditeur**                      | Consultant LocaMail qui déploie l'app chez le client      | Détient la clé de signature Ed25519 ; génère la config tenant signée à partir des identifiants fournis par le super-admin ; installe l'app + la config sur le(s) poste(s) ; mène la recette |
| **Utilisateur final**            | Collaborateur du client, propriétaire de la boîte Gmail   | N'intervient qu'à partir de l'étape 5 (connexion de sa propre boîte) ; n'ouvre jamais de terminal                                                                                           |

## Vue d'ensemble du parcours

```
1. Projet GCP + API Gmail (super-admin)
2. Consentement OAuth Internal + client Desktop (super-admin)
3. Contrôles API : marquer l'app de confiance (super-admin)
4. Génération de la config tenant signée (éditeur, tenant_tool)
5. Installation app + import config sur le(s) poste(s) (éditeur)
6. Recette : compte test + mini-simulation (éditeur, avec l'utilisateur final)
```

Seule l'étape 4 (outil `tenant_tool`) demande un terminal — sur le poste de
**l'éditeur**, jamais sur celui du client.

---

## Étape 1 — Projet GCP et activation de l'API Gmail

_Effectué par le super-admin Workspace du client, dans la console Google
Cloud (`console.cloud.google.com`), avec l'éditeur en support._

1. Créer (ou réutiliser) un projet Google Cloud dédié à LocaMail pour ce
   client — **un projet GCP par client** (SPEC §9.1 : « OAuth Internal par
   tenant → un projet GCP par client »).
2. Dans **API & Services → Bibliothèque**, rechercher « Gmail API » et
   l'activer pour ce projet.

## Étape 2 — Écran de consentement OAuth Internal + client Desktop

_Super-admin, toujours dans la console GCP du projet créé à l'étape 1._

1. **API & Services → Écran de consentement OAuth** : choisir le type
   **Internal** (réservé aux comptes du domaine Workspace du client — pas
   de vérification Google/CASA requise, pas d'expiration à 7 jours du
   refresh token, ADR-05). Renseigner le nom de l'app (« LocaMail »), un
   email de support et les informations de contact.
2. **Scopes** : ajouter `openid`, `email` et
   `https://www.googleapis.com/auth/gmail.readonly`. **Ne jamais ajouter**
   `gmail.send` ni `https://mail.google.com/` — l'app ne les demande jamais
   en M0 (SPEC §6.2, REQ-013).
3. **API & Services → Identifiants → Créer des identifiants → ID client
   OAuth** : type **Application de bureau** (« Desktop app »). Noter le nom
   donné au client (ex. « LocaMail — <nom du client> »).
4. Télécharger le JSON du client créé (bouton de téléchargement en regard
   du client dans la liste des identifiants). C'est ce fichier
   (`client_secret_XXX.json`, section `"installed"`) qui sera fourni à
   l'éditeur pour l'étape 4 — **jamais partagé par un canal non sécurisé** :
   il contient le `client_secret` du tenant.

## Étape 3 — Contrôles API : marquer l'app de confiance (R-07)

_Super-admin, console Admin Google Workspace (`admin.google.com`)._

Certaines politiques Workspace bloquent par défaut les apps tierces non
vérifiées par Google (risque identifié R-07 du cahier des charges). Pour
éviter ce blocage :

1. Dans la console Admin, **Sécurité → Accès et contrôle des données →
   Commandes des API** (libellés susceptibles de varier selon la version
   de la console).
2. Le plus simple : cocher **« Faire confiance aux applications internes
   appartenant au domaine »**. Le projet GCP de l'étape 1 appartient au
   domaine du client, donc LocaMail est couvert.
3. Si le client préfère une liste blanche : **Gérer l'accès des
   applications tierces → Configurer une nouvelle application**, rechercher
   le `client_id` du client OAuth créé à l'étape 2, puis choisir l'accès
   **« Approuvée »** (Trusted).
4. Consigner la décision prise (applications internes approuvées / app
   ajoutée en liste blanche) dans les notes d'onboarding du client — utile en cas de
   ticket de support ultérieur.

Si le super-admin n'a pas les droits ou l'autonomie pour cette étape,
c'est le facteur de risque R-06 (« client sans admin Workspace
disponible ») : prévoir la session guidée (~45 min, SPEC R-06) avant la
date d'onboarding plutôt que le jour même.

## Étape 4 — Génération de la config tenant signée (éditeur)

_Effectué par l'éditeur, sur son propre poste, dans `src-tauri/` du dépôt
LocaMail._

### 4.1 Une seule fois : la paire de clés de l'éditeur

```bash
cargo run --example tenant_tool -- keygen ~/locamail-keys
```

Produit `~/locamail-keys/tenant-signing-key.json` (droits 0600, **ne jamais
commiter ni transmettre** — c'est la clé privée de signature de tous les
clients de l'éditeur) et affiche la clé publique correspondante. C'est
**cette clé publique** qui doit être embarquée dans le build de release de
l'app avant toute livraison client (README § Clé de signature de la config
tenant, `LOCAMAIL_TENANT_PUBLIC_KEY_B64`) — suivi F9, sujet de fin de
projet avant release, distinct de la démo interne M0 qui utilise la clé de
DEV embarquée par défaut.

### 4.2 Par client : signer la config à partir du JSON Google

```bash
cargo run --example tenant_tool -- sign \
    --key ~/locamail-keys/tenant-signing-key.json \
    --google-json ~/Downloads/client_secret_XXX.json \
    --domain client.fr \
    --out ~/Desktop/tenant-client.json
```

- `--google-json` : le fichier téléchargé à l'étape 2.4 (section
  `"installed"` attendue — si la console a créé un autre type de client,
  l'outil refuse avec un message explicite).
- `--domain` : le domaine Workspace du client (ex. `client.fr`), normalisé
  en minuscules par l'app au moment de l'import (REQ-009 : tout compte hors
  de ce domaine sera refusé).
- `--out` : chemin du fichier de config signée, que l'éditeur importera
  sur le poste du client à l'étape 5 (droits 0600, contient le
  `client_secret` : à ne pas laisser sur un poste partagé).

L'outil **re-vérifie la signature avec le même code que l'app** avant
d'écrire le fichier (`config_tenant::verify_config`), et affiche un
avertissement si la clé publique utilisée n'est pas celle embarquée dans le
build de l'app en cours de livraison (`LOCAMAIL_TENANT_PUBLIC_KEY_B64`) — en
M0, c'est attendu : la démo tourne avec la clé de DEV, pas avec la clé
définitive de l'éditeur.

**Garantie de sécurité (REQ-007)** : l'app refuse toute config non signée ou
à signature invalide, avec un message clair, sans charger le moindre
`client_id`. Le modèle de distribution est un **build unique** : le même
binaire sert tous les clients, seule la config signée importée change le
tenant actif — aucune recompilation par client.

## Étape 5 — Installation de l'app et import de la config

_Éditeur, sur le poste du client (ou en visio avec le super-admin/l'utilisateur
final s'ils sont autonomes à partir d'ici)._

1. Installer le bundle `.app` LocaMail sur le Mac cible (Apple Silicon,
   16 Go RAM mini, 15 Go disque libre, FileVault activé — voir
   `README.md` § Prérequis ; l'app bloque elle-même l'installation si l'un
   de ces critères n'est pas rempli, **avant tout téléchargement**,
   REQ-001).
2. Premier lancement : l'app affiche l'avertissement Gatekeeper (build ad-hoc
   non notarisé, D3). Appliquer la procédure de
   `docs/gatekeeper-workaround.md` — c'est la **seule** friction attendue
   côté poste client en M0/M1, documentée comme transitoire jusqu'à la
   notarisation M2 (R-01).
3. Dans l'app, importer le fichier de config tenant signée produit à
   l'étape 4.2. L'app affiche le domaine autorisé si l'import réussit ; en
   cas de refus (fichier non signé, signature invalide, fichier altéré),
   le message est explicite et aucune config précédente n'est perdue.
4. Lancer l'installation de l'IA locale (« Installer mon IA ») : les six
   étapes du pipeline (préflight, moteur, modèle, alias, test, GPU)
   s'exécutent sans ouvrir de terminal.

## Étape 6 — Recette : compte test + mini-simulation

_Éditeur, avec un compte test du domaine du client (ou le compte de
l'utilisateur final si disponible)._

1. Cliquer « Connecter ma boîte » : le navigateur système s'ouvre, le
   consentement Google (scope `gmail.readonly` uniquement) s'affiche, puis
   le retour dans l'app confirme la connexion.
2. Vérifier le refus d'un compte **hors domaine** (ex. un `@gmail.com`
   grand public) : l'app doit révoquer l'accès et afficher un message clair
   (REQ-009) — test rapide de non-régression avant de passer au compte réel.
3. Lancer la mini-simulation : 20 à 50 mails sont classés et affichés
   **dans l'app**, sans aucune écriture dans Gmail (REQ-013). Sur un Mac
   mini 16 Go, compter environ **7 minutes pour 50 mails** (~8 s/mail) ;
   l'UI n'affiche pas encore de barre de progression en M0 (ce point arrive
   en M1, suivi F19) — prévenir l'utilisateur présent pour qu'il ne pense
   pas l'app bloquée pendant cette attente.
4. Inspecter la boîte Gmail du compte testé pour confirmer qu'aucun
   libellé n'a été posé et qu'aucune donnée n'a été écrite.

À l'issue de cette étape, le client dispose d'une démonstration de bout en
bout fonctionnelle. La validation chronométrée sur cibles de performance
(install < 30 min, test JSON < 60 s, connexion < 2 min, session ≥ 8 jours)
est traitée par LOT-21 sur matériel réel, pas par ce runbook.

---

## Récapitulatif des points reportés à LOT-21

| Point                                                                             | Pourquoi reporté                                                                                                      |
| --------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| Exécution de bout en bout de ce runbook sur un vrai Workspace (éditeur ou client) | Nécessite un accès réel à la console GCP/Admin et un compte Workspace — non exécutable depuis ce lot de documentation |
| Validation des cibles chronométrées (§6.1 de `SPEC.md`)                           | Nécessite le matériel réel (Mac mini 16 Go) et le vrai binaire Ollama en conditions de production                     |
| Test effectif de la procédure Gatekeeper sur un poste non notarisé                | Nécessite un Mac physique non développeur ; voir `docs/gatekeeper-workaround.md`                                      |
| Persistance de session ≥ 8 jours (REQ-008)                                        | Ne peut être observée qu'à J+8 après connexion réelle                                                                 |
