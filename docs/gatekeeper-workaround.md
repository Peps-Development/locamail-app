# Ouvrir LocaMail la première fois (avertissement de sécurité macOS)

**Ce document s'adresse à vous, utilisateur de LocaMail.** Aucune étape
ci-dessous n'ouvre de terminal ni ne demande de commande à taper : tout se
fait avec la souris, dans les réglages de votre Mac.

## Pourquoi cet avertissement apparaît

À son premier lancement, votre Mac peut afficher un message du type :

> « LocaMail » ne peut pas être ouvert car l'éditeur ne peut pas être
> vérifié.

Ce n'est **pas** un signe que l'app est dangereuse. LocaMail est pour
l'instant distribuée dans sa version pilote, avant l'étape de
« notarisation » officielle auprès d'Apple — une démarche en cours, prévue
pour une prochaine version. En attendant, macOS affiche cet avertissement
par prudence pour toute app qui n'est pas encore passée par cette étape.
Votre consultant LocaMail vous accompagne lors de l'installation et peut
réaliser cette manipulation avec vous si besoin.

La procédure à suivre dépend de la version de votre Mac. Si vous ne savez
pas quelle version vous avez : menu Pomme (en haut à gauche de l'écran) →
« À propos de ce Mac ».

---

## macOS 15 (Sequoia) et versions plus récentes

Sur les versions récentes de macOS, un simple clic droit ne suffit plus. La
procédure est la suivante :

1. **Ouvrez LocaMail normalement** (double-clic sur l'icône, comme pour
   n'importe quelle app). Le message d'avertissement apparaît et l'app ne
   s'ouvre pas — c'est normal, continuez à l'étape 2.
2. Ouvrez les **Réglages Système** (icône en forme d'engrenage dans le Dock,
   ou menu Pomme → Réglages Système).
3. Dans la colonne de gauche, cliquez sur **Confidentialité et sécurité**.
4. Faites défiler la page jusqu'à la section **Sécurité**. Vous devriez y
   voir une ligne mentionnant que « LocaMail » a été bloqué, avec un bouton
   **« Ouvrir quand même »**.
   - Si cette ligne n'apparaît pas tout de suite, refermez les Réglages,
     refaites l'étape 1 (double-clic sur LocaMail), puis revenez à cette
     section : le message n'apparaît qu'après une tentative d'ouverture.
5. Cliquez sur **« Ouvrir quand même »**. Votre Mac peut vous demander votre
   mot de passe ou Touch ID pour confirmer : c'est normal, il s'agit d'une
   vérification de sécurité standard de macOS, pas d'une demande de
   LocaMail.
6. Une nouvelle fenêtre de confirmation apparaît avec le nom de l'app et un
   bouton **« Ouvrir »**. Cliquez dessus : LocaMail démarre.

Cette manipulation n'est à faire **qu'une seule fois**. Les lancements
suivants de LocaMail se feront normalement, par simple double-clic.

---

## macOS 14 (Sonoma)

Sur macOS 14, la procédure est plus directe, par clic droit :

1. Dans le dossier **Applications**, repérez l'icône de **LocaMail**.
2. **Clic droit** (ou contrôle-clic si vous n'avez pas de clic droit) sur
   l'icône, puis choisissez **« Ouvrir »** dans le menu qui apparaît.
   N'ouvrez pas l'app par un simple double-clic pour cette première fois —
   c'est ce clic droit qui permet à macOS de proposer l'ouverture malgré
   l'avertissement.
3. Une fenêtre apparaît avec un avertissement et, cette fois, un bouton
   **« Ouvrir »** (en plus du bouton « Annuler »). Cliquez sur **« Ouvrir »**.
4. Si macOS demande votre mot de passe ou Touch ID, confirmez : LocaMail
   démarre.

Là encore, cette manipulation n'est nécessaire qu'au tout premier
lancement.

---

## Si rien de tout cela ne fonctionne

- Vérifiez que vous ouvrez bien l'app depuis le dossier **Applications**, et
  non depuis un dossier de téléchargements ou une clé USB.
- Si le bouton « Ouvrir quand même » n'apparaît pas du tout dans
  Confidentialité et sécurité, patientez quelques secondes après avoir
  tenté d'ouvrir LocaMail puis réessayez de faire défiler la page des
  réglages.
- Contactez votre consultant LocaMail : il peut réaliser cette manipulation
  avec vous, à distance ou sur place, lors de l'installation.

## Ce document n'ouvre jamais de terminal

Aucune étape ci-dessus ne demande d'ouvrir l'app Terminal ni de taper une
commande. Si un écran vous y invite, ce n'est pas une étape officielle de
l'installation de LocaMail — contactez votre consultant avant de continuer.

---

_Note pour l'équipe LocaMail (non destinée à l'utilisateur final) : cette
procédure est **transitoire**. Elle ne sera plus nécessaire à partir de la
notarisation Apple prévue au jalon M2 (`SPEC.md`, décision D3, risque R-01).
Les deux variantes ci-dessus (macOS 14 et macOS 15+) doivent être testées
sur un poste non-développeur, non notarisé : ce test est reporté à
**LOT-21** (recette matérielle) et n'a pas été exécuté lors de la rédaction
de ce document._
