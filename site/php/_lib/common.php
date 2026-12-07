<?php

declare(strict_types=1);

/**
 * Socle commun des deux endpoints PHP du site (LOT-33, avenant D-030).
 *
 * `verify-turnstile.php` et `install-ping.php` remplacent les Pages Functions
 * `site/functions/*.ts` (même contrat : méthodes, corps acceptés, codes et
 * corps de réponse) sur l'hébergement mutualisé OVH (Apache, PHP 8, sans
 * Composer). Ce fichier ne contient que ce que les deux partagent : la
 * réponse JSON d'erreur, la lecture bornée du corps, la configuration privée.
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

/** Refuse (405) toute méthode autre que POST, sans rien lire de la requête. */
function lm_require_post(): void
{
    $method = $_SERVER['REQUEST_METHOD'] ?? '';
    if ($method !== 'POST') {
        lm_json_error(405, 'methode_non_autorisee', 'Méthode non autorisée.', ['Allow: POST']);
    }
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
 * Dossier privé (hors de la racine web) : fichier de configuration, compteur
 * d'installation, artefact de téléchargement. `LOCAMAIL_PRIVATE_DIR` le fixe ;
 * à défaut, `locamail-private/` à la racine du compte d'hébergement, soit trois
 * niveaux au-dessus de ce fichier (`~/www/<site>/_lib/` → `~/locamail-private/`).
 */
function lm_private_dir(): string
{
    $fromEnv = getenv('LOCAMAIL_PRIVATE_DIR');
    if (is_string($fromEnv) && $fromEnv !== '') {
        return rtrim($fromEnv, '/');
    }
    return dirname(__DIR__, 3) . '/locamail-private';
}

/**
 * Charge `<dossier privé>/config.php` (un `return [...]`). Absent ou invalide
 * → tableau vide : chaque endpoint refuse alors en fail-closed. Le secret
 * Turnstile peut aussi venir de la variable d'environnement
 * `TURNSTILE_SECRET_KEY` (le fichier prime).
 *
 * @return array<string, mixed>
 */
function lm_load_config(): array
{
    $config = [];
    $file = lm_private_dir() . '/config.php';
    if (is_file($file) && is_readable($file)) {
        $loaded = (static function (string $path): mixed {
            return include $path;
        })($file);
        if (is_array($loaded)) {
            $config = $loaded;
        }
    }
    if (!isset($config['turnstile_secret']) || !is_string($config['turnstile_secret']) || $config['turnstile_secret'] === '') {
        $fromEnv = getenv('TURNSTILE_SECRET_KEY');
        if (is_string($fromEnv) && $fromEnv !== '') {
            $config['turnstile_secret'] = $fromEnv;
        }
    }
    return $config;
}

/**
 * Valeur de configuration de type chaîne non vide, sinon null.
 *
 * @param array<string, mixed> $config
 */
function lm_config_string(array $config, string $key): ?string
{
    $value = $config[$key] ?? null;
    return is_string($value) && $value !== '' ? $value : null;
}
