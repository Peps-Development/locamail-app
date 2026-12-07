<?php

/**
 * Exemple de configuration privée de locamail.fr (LOT-33, avenant D-030).
 *
 * À COPIER (jamais à renseigner dans le dépôt) vers
 *   <racine du compte OVH>/locamail-private/config.php
 * soit HORS de la racine web (`www/`) : ce dossier n'est jamais servi. Les
 * valeurs ci-dessous sont des exemples sans valeur réelle ; la vraie clé
 * secrète se saisit uniquement sur le serveur.
 *
 * Le même dossier reçoit :
 *   - LocaMail.dmg          l'application notarisée (téléversée au déploiement) ;
 *   - install-count.txt     le compteur d'installation, créé par install-ping.php.
 */

return [
    // Clé SECRÈTE du widget Turnstile (tableau de bord Cloudflare). Obligatoire :
    // absente, /verify-turnstile refuse tout (503). Peut aussi venir de la
    // variable d'environnement TURNSTILE_SECRET_KEY.
    'turnstile_secret' => 'REMPLACER_PAR_LA_CLE_SECRETE_TURNSTILE',

    // Recommandé en production : le nom d'hôte du site. Défini, `hostname` doit
    // figurer dans la réponse de Cloudflare et être égal à cette valeur.
    'expected_hostname' => 'locamail.fr',

    // Optionnel : nom de fichier proposé au téléchargement (lettres ASCII,
    // chiffres, `.`, `_`, `-`, 128 caractères au plus, sans point initial).
    // Défaut : LocaMail.dmg. Le fichier est lu dans le dossier privé sous ce nom.
    // 'artifact_filename' => 'LocaMail.dmg',

    // Optionnel : chemin absolu du .dmg si différent de
    // <dossier privé>/<artifact_filename>.
    // 'artifact_path' => '/chemin/absolu/LocaMail.dmg',

    // Réservé aux tests (faux serveur siteverify) : ne jamais renseigner en production.
    // 'siteverify_url' => 'http://127.0.0.1:8081/siteverify',
];
