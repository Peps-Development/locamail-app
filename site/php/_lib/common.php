<?php

declare(strict_types=1);

/**
 * Socle commun des endpoints PHP du site (LOT-33 D-030, révisé LOT-34 D-032).
 *
 * `altcha.php` (épreuve de calcul avant téléchargement) et `install-ping.php`
 * (compteur d'installations) tournent sur l'hébergement mutualisé OVH (Apache,
 * PHP 8, sans Composer). Ce fichier ne contient que ce que les deux partagent :
 * la réponse JSON d'erreur, la lecture bornée du corps, le dossier privé.
 *
 * Séparation (REQ-042) : rien ici ne lit ni n'écrit de contenu de mail ; les
 * deux endpoints ne communiquent ni entre eux ni avec l'app autrement que
 * par HTTP.
 */

/** Réglages PHP communs : aucune erreur n'est jamais affichée dans une réponse. */
function lm_bootstrap(): void
{
    error_reporting(E_ALL);
    ini_set('display_errors', '0');
    ini_set('display_startup_errors', '0');
    ini_set('html_errors', '0');
    ini_set('log_errors', '1');
    header_remove('X-Powered-By'); // pas de version de PHP dans les réponses
}

/**
 * Envoie une réponse JSON d'erreur `{ "error": code, "message": … }` (ou
 * `{ "error": code }` si le message est null) et termine le script.
 *
 * @param list<string> $extraHeaders
 */
function lm_json_error(int $status, string $error, ?string $message = null, array $extraHeaders = []): never
{
    $body = $message === null ? ['error' => $error] : ['error' => $error, 'message' => $message];
    http_response_code($status);
    header('Content-Type: application/json; charset=utf-8');
    header('Cache-Control: no-store');
    foreach ($extraHeaders as $header) {
        header($header);
    }
    echo json_encode($body, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
    exit;
}

/**
 * Refuse (405) toute méthode hors de la liste, sans rien lire de la requête.
 *
 * @param list<string> $allowed
 */
function lm_require_method(array $allowed): string
{
    $method = $_SERVER['REQUEST_METHOD'] ?? '';
    if (!in_array($method, $allowed, true)) {
        lm_json_error(405, 'methode_non_autorisee', 'Méthode non autorisée.', ['Allow: ' . implode(', ', $allowed)]);
    }
    return $method;
}

/** Refuse (405) toute méthode autre que POST, sans rien lire de la requête. */
function lm_require_post(): void
{
    lm_require_method(['POST']);
}

/**
 * Lit le corps de la requête en s'arrêtant dès que `$maxBytes` est dépassé
 * (un `Content-Length` peut mentir ou manquer) ; `null` = trop gros.
 */
function lm_read_body(int $maxBytes): ?string
{
    $stream = fopen('php://input', 'rb');
    if ($stream === false) {
        return '';
    }
    $data = stream_get_contents($stream, $maxBytes + 1);
    fclose($stream);
    if ($data === false) {
        return '';
    }
    return strlen($data) > $maxBytes ? null : $data;
}

/**
 * Dossier privé (hors de la racine web) : clé de l'épreuve, épreuves déjà
 * utilisées, compteur d'installations. `LOCAMAIL_PRIVATE_DIR` le fixe (tests) ;
 * à défaut, c'est le VOISIN du dossier du site : avec l'intégration Git du
 * multisite OVH, le site vit dans `~/locamail-www/` (donc ce fichier dans
 * `~/locamail-www/_lib/`) et le dossier privé est `~/locamail-private/`, jamais
 * dans la racine web ni au-dessus du compte.
 */
function lm_private_dir(): string
{
    $fromEnv = getenv('LOCAMAIL_PRIVATE_DIR');
    if (is_string($fromEnv) && $fromEnv !== '') {
        return rtrim($fromEnv, '/');
    }
    return dirname(__DIR__, 2) . '/locamail-private';
}

/**
 * Le dossier privé, créé en 0700 s'il manque (le déploiement par Git ne le
 * contient pas) ; `null` s'il est impossible à créer ou à écrire (les
 * endpoints refusent alors, en fail-closed).
 */
function lm_ensure_private_dir(): ?string
{
    $dir = lm_private_dir();
    if (!is_dir($dir)) {
        $previous = umask(0077);
        @mkdir($dir, 0700, true);
        umask($previous);
        clearstatcache(true, $dir);
    }
    return is_dir($dir) && is_writable($dir) ? $dir : null;
}
