<?php

declare(strict_types=1);

/**
 * `POST /install-ping` — REQ-040, REQ-042 (LOT-33, avenant D-030 ; LOT-34, D-032).
 *
 * Contrat de l'ancienne fonction Pages `install-ping.ts` (supprimée au LOT-34) : reçoit le
 * ping d'installation anonyme, opt-in, émis au plus une fois par installation
 * par l'app (`src-tauri/src/install_ping.rs`) et incrémente un compteur dans un
 * fichier hors de la racine web (verrou `flock` exclusif).
 *
 * Séparation stricte (REQ-042) — ce que le script lit, et rien d'autre :
 * - la méthode (POST seulement) ;
 * - le corps, accepté SEULEMENT s'il vaut exactement `{"v":1}` ; tout champ
 *   supplémentaire → 400, rien n'est compté.
 * Il ne lit ni l'adresse IP de la connexion, ni `User-Agent`, ni cookie, ni
 * aucun en-tête ; il n'écrit aucune valeur issue de la requête : le fichier
 * ne contient qu'un entier (le total). Le test `tests/run-tests.php` vérifie
 * ces deux propriétés (comportement + absence de lecture dans le source).
 *
 * Best-effort côté app : la réponse n'est jamais lue (échec silencieux) ; les
 * codes d'erreur servent au diagnostic.
 */

require __DIR__ . '/_lib/common.php';

/** `{"v":1}` fait 7 octets ; tout corps plus gros est rejeté sans être lu en entier. */
const LM_MAX_PING_BODY_BYTES = 64;
const LM_COUNTER_FILENAME = 'install-count.txt';

lm_bootstrap();

try {
    lm_handle_install_ping();
} catch (Throwable $e) {
    error_log('install-ping: erreur interne (' . get_class($e) . ') — ping non compté');
    lm_json_error(503, 'compteur_indisponible');
}

function lm_handle_install_ping(): void
{
    lm_require_post();

    $body = lm_read_body(LM_MAX_PING_BODY_BYTES);
    if ($body === null) {
        lm_json_error(413, 'corps_trop_gros');
    }
    if (!lm_is_exact_ping($body)) {
        lm_json_error(400, 'corps_invalide');
    }

    $dir = lm_ensure_private_dir();
    if ($dir === null) {
        error_log('install-ping: dossier privé introuvable ou non inscriptible — ping non compté');
        lm_json_error(503, 'compteur_non_configure');
    }
    if (!lm_increment_counter($dir . '/' . LM_COUNTER_FILENAME)) {
        error_log('install-ping: écriture du compteur en erreur — ping non compté');
        lm_json_error(503, 'compteur_indisponible');
    }

    http_response_code(204);
    header('Cache-Control: no-store');
}

/** Vrai seulement pour un objet JSON dont l'unique clé est `v`, valant 1. */
function lm_is_exact_ping(string $body): bool
{
    $payload = json_decode($body, false, 8);
    if (json_last_error() !== JSON_ERROR_NONE || !is_object($payload)) {
        return false;
    }
    $fields = get_object_vars($payload);
    if (count($fields) !== 1 || !array_key_exists('v', $fields)) {
        return false;
    }
    // JSON.parse d'origine : `1`, `1.0` et `1e0` valent tous le nombre 1.
    return $fields['v'] === 1 || $fields['v'] === 1.0;
}

/**
 * Ajoute 1 au compteur sous verrou exclusif (lecture-incrément-écriture
 * atomique entre requêtes concurrentes). Crée le fichier au besoin.
 */
function lm_increment_counter(string $file): bool
{
    $handle = @fopen($file, 'c+');
    if ($handle === false) {
        return false;
    }
    try {
        if (!flock($handle, LOCK_EX)) {
            return false;
        }
        $current = trim((string) stream_get_contents($handle));
        $count = ctype_digit($current) ? (int) $current : 0;
        $written = ftruncate($handle, 0) && rewind($handle) && fwrite($handle, (string) ($count + 1) . "\n") !== false && fflush($handle);
        flock($handle, LOCK_UN);
        return $written;
    } finally {
        fclose($handle);
    }
}
