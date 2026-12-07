# Politique de confidentialité de LocaMail

Dernière mise à jour : 7 décembre 2026. Cette politique couvre l'application macOS LocaMail et le site locamail.fr.

## En bref

- Le tri, le résumé et la rédaction de brouillons ont lieu **entièrement sur votre Mac**, avec un modèle d'IA installé localement. **Le contenu de vos mails ne quitte jamais votre poste.**
- L'éditeur de LocaMail **ne reçoit, ne stocke et ne lit jamais** vos mails, leurs métadonnées, ni le profil de style appris de vos mails envoyés.
- LocaMail ne demande **ni compte, ni paiement**, et **n'envoie jamais de mail** à votre place : il ne fait que créer des brouillons que vous relisez et envoyez vous-même depuis Gmail.
- Le site locamail.fr ne pose **aucun cookie** et n'utilise **aucun outil de mesure d'audience**.

## Qui est responsable

LocaMail est édité par **Aleksander Brogowski**, personne physique établie en France (« l'éditeur », « nous »). Contact pour toute question relative à vos données : **aleksander@peps-development.com**.

L'éditeur publie l'application et l'application OAuth Google qu'elle utilise ; il est responsable des traitements liés au site locamail.fr et au comptage d'installation décrits ci-dessous. Il n'est **pas** sous-traitant du contenu de vos mails : ce contenu est traité par l'application, sur votre Mac, sous votre seul contrôle, sans jamais nous être transmis.

## Ce qui reste sur votre Mac

L'application conserve localement, dans une base **chiffrée (SQLCipher)** dont la clé est rangée dans le **Trousseau macOS** :

- les métadonnées utiles au tri de chaque mail analysé : expéditeur, objet, date, taille, noms et types des pièces jointes ;
- la catégorie attribuée, un résumé court et les actions suggérées ;
- vos corrections de catégorie, vos règles, vos exclusions et le journal des actions ;
- le profil de style rédactionnel, appris une seule fois à partir de vos derniers mails envoyés ;
- les brouillons générés et leur historique.

Les jetons d'accès Google sont stockés **uniquement dans le Trousseau macOS**, jamais en clair sur le disque. Le corps complet d'un mail, affiché à la demande, est tenu en mémoire et **n'est jamais enregistré**.

Vous gardez la main sur ces données depuis les Réglages de l'app :

- **Export** de vos données dans un fichier JSON (droit d'accès et de portabilité) ;
- **Effacement** de toutes vos données locales ;
- **Durée de conservation** réglable (90 jours par défaut) : les données plus anciennes sont supprimées automatiquement ;
- **Désinstallation** complète : arrêt du moteur local, suppression des modèles, de la base, du profil de style, des brouillons et des entrées du Trousseau.

## Accès à votre compte Google

LocaMail se connecte à Gmail avec l'autorisation que vous donnez via Google (OAuth). Les accès demandés sont exactement :

| Accès             | Pourquoi                                                                                           |
| ----------------- | -------------------------------------------------------------------------------------------------- |
| `openid`, `email` | Identifier le compte connecté (votre adresse email)                                                |
| `gmail.readonly`  | Lire vos mails pour les trier et les résumer, et lire vos mails envoyés pour apprendre votre style |
| `gmail.compose`   | Créer des **brouillons** de réponse dans votre Gmail                                               |

L'accès `gmail.compose` permet techniquement l'envoi de mails ; LocaMail **bloque l'envoi dans son code** (seules la lecture et la création de brouillons sont autorisées) et ne modifie, ne déplace, n'archive ni ne supprime aucun mail.

Les données obtenues de Google sont utilisées uniquement pour fournir les fonctions visibles de l'app, sur votre Mac. Elles ne sont jamais transférées à l'éditeur ni à un tiers, jamais lues par un humain, et jamais utilisées à des fins publicitaires.

LocaMail's use and transfer to any other app of information received from Google APIs will adhere to the [Google API Services User Data Policy](https://developers.google.com/terms/api-services-user-data-policy), including the Limited Use requirements.

(Traduction : l'utilisation et le transfert vers toute autre application, par LocaMail, des informations reçues des API Google respectent le Règlement sur les données utilisateur des services d'API Google, y compris les exigences d'usage limité.)

Vous pouvez révoquer l'accès à tout moment depuis l'app (« Déconnecter ») ou depuis les paramètres de sécurité de votre compte Google.

## Connexions réseau de l'application

L'application ne se connecte qu'aux destinations suivantes :

| Destination                                            | Quand                                                     | Ce qui est transmis                                                                                           |
| ------------------------------------------------------ | --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Google (OAuth et API Gmail)                            | Connexion, récupération des mails, création de brouillons | Vos requêtes Gmail, directement entre votre Mac et Google                                                     |
| Registre de modèles Ollama, et en secours Hugging Face | Une fois, à l'installation                                | Le téléchargement du modèle Qwen3.5-9B ; ces services voient votre adresse IP, comme pour tout téléchargement |
| locamail.fr                                            | Au plus une fois, seulement si vous l'avez activé         | Le comptage d'installation anonyme (voir ci-dessous)                                                          |

Google, Ollama et Hugging Face agissent alors selon leurs propres politiques de confidentialité ; aucun contenu de mail ne leur est transmis par LocaMail en dehors de vos propres requêtes à Gmail.

## Comptage d'installation (optionnel)

Si vous activez « Signaler mon installation » dans les Réglages — réglage **désactivé par défaut** —, l'app envoie **une seule fois** à locamail.fr le message `{"v":1}`. Il ne contient aucun contenu de mail, aucune adresse email, aucun identifiant d'appareil ou d'utilisateur.

Le programme qui le reçoit ne lit ni votre adresse IP, ni votre navigateur, ni aucun cookie : il ajoute **1** à un compteur, un simple nombre (le total des installations signalées) enregistré dans un fichier privé sur l'hébergement OVH du site, sans date ni identifiant. Base légale : votre **consentement**, que vous pouvez retirer à tout moment en désactivant le réglage.

## Le site locamail.fr

Le site est hébergé par **OVH SAS** (hébergement mutualisé, données traitées en France). Pour afficher les pages, OVH traite techniquement votre adresse IP et tient les journaux techniques d'accès que la loi impose aux hébergeurs ; l'éditeur ne les exploite pas, n'active aucune mesure d'audience, et le site ne pose aucun cookie.

**Vérification anti-robot (Cloudflare Turnstile).** Avant le téléchargement, un défi invisible vérifie que la demande ne vient pas d'un robot. Finalité : lutter contre les téléchargements automatisés abusifs. Base légale : notre **intérêt légitime** à protéger le service. Le défi fonctionne **sans cookie** (l'option « Pre-Clearance », qui poserait le cookie `cf_clearance`, n'est pas activée). Cloudflare n'intervient que pour cette vérification : le jeton produit par votre navigateur et votre adresse IP lui sont transmis (par votre navigateur, puis par le serveur du site pour contrôler le jeton) pour cette seule vérification, puis ne sont pas conservés par l'éditeur. Cloudflare n'héberge ni le site, ni le téléchargement, ni le compteur.

## Sous-traitants et destinataires

| Tiers                     | Rôle                                                                                    | Données                                                    | Garanties                                                                                                                              |
| ------------------------- | --------------------------------------------------------------------------------------- | ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| OVH SAS (Roubaix, France) | Sous-traitant : hébergement du site, service du téléchargement, compteur d'installation | Adresse IP (technique), journaux d'accès, compteur anonyme | Hébergement en France, soumis au droit de l'Union européenne ; contrat d'hébergement OVH incluant son accord de traitement des données |
| Cloudflare, Inc.          | Sous-traitant : vérification Turnstile uniquement                                       | Adresse IP (technique), jeton Turnstile                    | [Accord de traitement des données Cloudflare (DPA)](https://www.cloudflare.com/cloudflare-customer-dpa/)                               |

Aucun autre destinataire ne reçoit de données de la part de l'éditeur. Aucune donnée n'est vendue, louée ni utilisée à des fins publicitaires.

## Transferts hors de l'Union européenne

Le site, le téléchargement et le compteur d'installation sont hébergés en France. Pour la seule vérification Turnstile, Cloudflare peut traiter le jeton et l'adresse IP hors de l'Union européenne, notamment aux États-Unis. Ces transferts sont encadrés par le **Data Privacy Framework UE–États-Unis**, auquel Cloudflare est certifié, et à défaut par les **clauses contractuelles types** de la Commission européenne intégrées à son DPA.

## Durées de conservation

| Donnée                                        | Durée                                                                                             |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| Données de l'app sur votre Mac                | Sous votre contrôle : 90 jours par défaut (réglable), effacement ou désinstallation à tout moment |
| Jeton Turnstile et adresse IP de vérification | Le temps de la vérification ; non conservés par l'éditeur                                         |
| Journaux techniques d'accès du site           | Tenus par OVH selon les obligations légales des hébergeurs ; non exploités par l'éditeur          |
| Compteur d'installation                       | Un seul nombre cumulé, sans date ni identifiant, conservé tant que le site existe                 |

## Vos droits

Conformément au RGPD et à la loi Informatique et Libertés, vous disposez d'un droit d'accès, de rectification, d'effacement, de limitation, d'opposition et de portabilité, et du droit de retirer votre consentement à tout moment.

- Pour les données de l'app, ces droits s'exercent **directement depuis l'app** (export, effacement, désinstallation) : l'éditeur ne détient aucune copie de vos mails ni de votre profil de style, et ne peut donc ni les consulter ni les restituer.
- Pour toute autre demande, écrivez à **aleksander@peps-development.com**. Nous répondons dans un délai d'un mois.

Vous pouvez également introduire une réclamation auprès de la **CNIL** (Commission nationale de l'informatique et des libertés), [www.cnil.fr](https://www.cnil.fr).

## Sécurité

Base locale chiffrée, secrets uniquement dans le Trousseau macOS, aucun port réseau ouvert par l'app hors du moteur d'IA local (accessible uniquement depuis votre Mac), envoi de mails bloqué dans le code. Les versions publiées sur locamail.fr sont signées et notarisées par Apple.

## Modifications

En cas de modification de cette politique, la nouvelle version est publiée sur locamail.fr avec sa date de mise à jour. Toute modification de l'usage des données Google vous serait présentée dans l'app, et votre accord vous serait demandé avant d'entrer en vigueur.

## Licence du logiciel

LocaMail est un logiciel **source-available** (code source consultable), distribué sous licence PolyForm Internal Use 1.0.0 avec une permission additionnelle d'usage personnel ; ce n'est pas un logiciel open source. Licence commerciale sur demande : aleksander@peps-development.com.
