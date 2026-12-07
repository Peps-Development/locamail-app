<?php

declare(strict_types=1);

/**
 * `POST /verify-turnstile` — REQ-039, REQ-042 (LOT-33, avenant D-030).
 *
 * Réécriture PHP de `site/functions/verify-turnstile.ts`, même contrat :
 * vérifie le jeton Cloudflare Turnstile **côté serveur** avant de servir le
 * téléchargement. Fail-closed à chaque étape : secret absent, corps/jeton
 * invalide, échec réseau vers siteverify, `success: false`, `hostname` ou
 * `action` incohérents → refus (4xx/5xx), jamais de téléchargement.
 *
 * Séparation stricte (REQ-042) : ne reçoit que le jeton du client ; seule
 * donnée ajoutée pour la vérification, l'adresse IP de la connexion, transmise
 * à siteverify — ni stockée ni journalisée. Aucun contenu de mail ici.
 *
 * L'emplacement de l'artefact n'est jamais exposé : le `.dmg` vit dans le
 * dossier privé (hors racine web) et est diffusé par ce script seulement.
 *
 * Non repris de la version Cloudflare : la limitation de débit par IP (429),
 * qui reposait sur un binding Cloudflare optionnel ; ici elle exigerait de
 * stocker des adresses IP, ce que REQ-042 écarte (voir `site/README.md`).
 */

require __DIR__ . '/_lib/common.php';

const LM_TURNSTILE_SITEVERIFY_URL = 'https://challenges.cloudflare.com/turnstile/v0/siteverify';
const LM_TURNSTILE_ACTION = 'download';
const LM_SITEVERIFY_TIMEOUT_S = 5;
const LM_DEFAULT_ARTIFACT_FILENAME = 'LocaMail.dmg';
/** Plafond de lecture du corps : un jeton fait au plus 4096 caractères. */
const LM_MAX_BODY_BYTES = 65536;
const LM_MAX_TOKEN_LENGTH = 4096;

const LM_MESSAGE_VERIFICATION_INDISPONIBLE =
    'La vérification anti-robot est momentanément indisponible. Rechargez la page et réessayez.';
const LM_MESSAGE_JETON_INVALIDE = 'Vérification anti-robot échouée. Rechargez la page et réessayez.';
const LM_MESSAGE_JETON_ABSENT = 'Jeton de vérification manquant ou invalide.';
const LM_MESSAGE_ARTEFACT_INDISPONIBLE =
    "Le fichier à télécharger n'est pas disponible pour le moment. Réessayez plus tard.";

lm_bootstrap();

try {
    lm_handle_verify_turnstile();
} catch (Throwable $e) {
    // Détail jamais renvoyé au client (code-quality.md) ; type seulement dans le journal.
    error_log('verify-turnstile: erreur interne (' . get_class($e) . ') — refus fail-closed');
    lm_json_error(500, 'erreur_interne', LM_MESSAGE_VERIFICATION_INDISPONIBLE);
}

function lm_handle_verify_turnstile(): void
{
    lm_require_post();

    $config = lm_load_config();
    $secret = lm_config_string($config, 'turnstile_secret');
    if ($secret === null) {
        error_log('verify-turnstile: secret Turnstile manquant — refus fail-closed');
        lm_json_error(503, 'configuration_manquante', LM_MESSAGE_VERIFICATION_INDISPONIBLE);
    }

    $token = lm_read_token();

    $verdict = lm_call_siteverify($config, $token, lm_remote_ip(), $secret);
    if ($verdict['success'] !== true) {
        lm_json_error(403, 'jeton_invalide', LM_MESSAGE_JETON_INVALIDE);
    }
    if (!lm_is_hostname_accepted($verdict['hostname'], $config)) {
        lm_json_error(403, 'jeton_invalide', LM_MESSAGE_JETON_INVALIDE);
    }
    if ($verdict['action'] !== null && $verdict['action'] !== LM_TURNSTILE_ACTION) {
        lm_json_error(403, 'jeton_invalide', LM_MESSAGE_JETON_INVALIDE);
    }

    lm_serve_artifact($config);
}

/** Lit et valide le corps `{ "token": string(1..4096) }` ; sinon 400. */
function lm_read_token(): string
{
    $raw = lm_read_body(LM_MAX_BODY_BYTES);
    if ($raw === null) {
        lm_json_error(400, 'jeton_absent', LM_MESSAGE_JETON_ABSENT);
    }
    $payload = json_decode($raw, false, 16);
    if (json_last_error() !== JSON_ERROR_NONE) {
        lm_json_error(400, 'corps_invalide', 'Requête invalide.');
    }
    $token = is_object($payload) ? ($payload->token ?? null) : null;
    if (!is_string($token)) {
        lm_json_error(400, 'jeton_absent', LM_MESSAGE_JETON_ABSENT);
    }
    $length = function_exists('mb_strlen') ? mb_strlen($token, 'UTF-8') : strlen($token);
    if ($length < 1 || $length > LM_MAX_TOKEN_LENGTH) {
        lm_json_error(400, 'jeton_absent', LM_MESSAGE_JETON_ABSENT);
    }
    return $token;
}

/** Adresse IP de la connexion, transmise à siteverify seulement (REQ-042) ; null si illisible. */
function lm_remote_ip(): ?string
{
    $ip = $_SERVER['REMOTE_ADDR'] ?? null;
    return is_string($ip) && filter_var($ip, FILTER_VALIDATE_IP) !== false ? $ip : null;
}

/**
 * Appel siteverify borné (timeout). Toute anomalie réseau/format → 502 ou 403,
 * jamais d'acceptation. Pas de retry : un jeton Turnstile est à usage unique.
 *
 * @param array<string, mixed> $config
 * @return array{success: bool, hostname: ?string, action: ?string}
 */
function lm_call_siteverify(array $config, string $token, ?string $remoteIp, string $secret): array
{
    $url = lm_config_string($config, 'siteverify_url') ?? LM_TURNSTILE_SITEVERIFY_URL;
    $payload = ['secret' => $secret, 'response' => $token];
    if ($remoteIp !== null) {
        $payload['remoteip'] = $remoteIp;
    }

    if (!function_exists('curl_init')) {
        error_log('verify-turnstile: extension curl absente — refus fail-closed');
        lm_json_error(502, 'verification_indisponible', LM_MESSAGE_VERIFICATION_INDISPONIBLE);
    }
    $curl = curl_init($url);
    curl_setopt_array($curl, [
        CURLOPT_POST => true,
        CURLOPT_POSTFIELDS => json_encode($payload),
        CURLOPT_HTTPHEADER => ['Content-Type: application/json'],
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_CONNECTTIMEOUT => LM_SITEVERIFY_TIMEOUT_S,
        CURLOPT_TIMEOUT => LM_SITEVERIFY_TIMEOUT_S,
        CURLOPT_FOLLOWLOCATION => false,
        CURLOPT_PROTOCOLS => CURLPROTO_HTTP | CURLPROTO_HTTPS,
    ]);
    $response = curl_exec($curl);
    $status = (int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE);
    unset($curl); // libéré en sortie de portée (curl_close() est sans effet depuis PHP 8.0, obsolète en 8.5)

    if (!is_string($response) || $status < 200 || $status > 299) {
        lm_json_error(502, 'verification_indisponible', LM_MESSAGE_VERIFICATION_INDISPONIBLE);
    }
    $json = json_decode($response, false, 16);
    if (json_last_error() !== JSON_ERROR_NONE) {
        lm_json_error(502, 'verification_indisponible', LM_MESSAGE_VERIFICATION_INDISPONIBLE);
    }
    return lm_parse_siteverify($json);
}

/**
 * Valide la forme de la réponse siteverify (équivalent du schéma Zod d'origine) :
 * `success` booléen ; `hostname` et `action` chaînes si présents ; `error-codes`
 * liste de chaînes si présent. Forme invalide → 403.
 *
 * @return array{success: bool, hostname: ?string, action: ?string}
 */
function lm_parse_siteverify(mixed $json): array
{
    if (!is_object($json)) {
        lm_json_error(403, 'jeton_invalide', LM_MESSAGE_JETON_INVALIDE);
    }
    $fields = get_object_vars($json);
    $shapeOk = array_key_exists('success', $fields) && is_bool($fields['success']);
    foreach (['hostname', 'action'] as $key) {
        if (array_key_exists($key, $fields) && !is_string($fields[$key])) {
            $shapeOk = false;
        }
    }
    if (array_key_exists('error-codes', $fields)) {
        $codes = $fields['error-codes'];
        $shapeOk = $shapeOk && is_array($codes) && count(array_filter($codes, 'is_string')) === count($codes);
    }
    if (!$shapeOk) {
        lm_json_error(403, 'jeton_invalide', LM_MESSAGE_JETON_INVALIDE);
    }
    return [
        'success' => $fields['success'],
        'hostname' => $fields['hostname'] ?? null,
        'action' => $fields['action'] ?? null,
    ];
}

/**
 * Contrôle `hostname` (L-01), comme la fonction d'origine :
 * - `expected_hostname` configuré (production) → `hostname` DOIT être présent
 *   dans la réponse siteverify ET égal ;
 * - non configuré (préproduction, clés de test) → contrôlé seulement s'il est
 *   présent, contre l'hôte de la requête.
 *
 * @param array<string, mixed> $config
 */
function lm_is_hostname_accepted(?string $hostname, array $config): bool
{
    $expected = lm_config_string($config, 'expected_hostname');
    if ($expected !== null) {
        return $hostname === $expected;
    }
    if ($hostname === null) {
        return true;
    }
    $host = $_SERVER['HTTP_HOST'] ?? ($_SERVER['SERVER_NAME'] ?? '');
    $host = is_string($host) ? (string) preg_replace('/:\d+\z/', '', $host) : '';
    return $hostname === $host;
}

/**
 * Nom de fichier annoncé (L-02) : allowlist stricte, sinon le nom par défaut.
 *
 * @param array<string, mixed> $config
 */
function lm_resolve_artifact_filename(array $config): string
{
    $configured = $config['artifact_filename'] ?? null;
    if ($configured === null) {
        return LM_DEFAULT_ARTIFACT_FILENAME;
    }
    // `\A…\z` (et non `^…$`) : `$` accepterait un saut de ligne final.
    if (is_string($configured) && preg_match('/\A[A-Za-z0-9_-][A-Za-z0-9._-]{0,127}\z/', $configured) === 1) {
        return $configured;
    }
    error_log('verify-turnstile: artifact_filename hors allowlist — repli sur le nom par défaut');
    return LM_DEFAULT_ARTIFACT_FILENAME;
}

/**
 * Diffuse le `.dmg` du dossier privé (jamais une redirection : l'emplacement
 * réel ne transite pas par le navigateur). Fichier non configuré → 503
 * `artefact_non_configure` ; configuré mais illisible → 503 `artefact_indisponible`.
 *
 * @param array<string, mixed> $config
 */
function lm_serve_artifact(array $config): never
{
    $filename = lm_resolve_artifact_filename($config);
    $explicit = lm_config_string($config, 'artifact_path');
    $path = $explicit ?? (lm_private_dir() . '/' . $filename);

    if ($explicit === null && !is_file($path)) {
        error_log('verify-turnstile: aucun artefact configuré — refus fail-closed');
        lm_json_error(503, 'artefact_non_configure', LM_MESSAGE_ARTEFACT_INDISPONIBLE);
    }
    $size = is_file($path) && is_readable($path) ? filesize($path) : false;
    $handle = $size === false ? false : fopen($path, 'rb');
    if ($size === false || $handle === false) {
        error_log('verify-turnstile: artefact illisible — refus fail-closed');
        lm_json_error(503, 'artefact_indisponible', LM_MESSAGE_ARTEFACT_INDISPONIBLE);
    }

    while (ob_get_level() > 0) {
        ob_end_clean();
    }
    @set_time_limit(0);
    http_response_code(200);
    header('Content-Type: ' . (str_ends_with($filename, '.dmg') ? 'application/x-apple-diskimage' : 'application/octet-stream'));
    header('Content-Disposition: attachment; filename="' . $filename . '"');
    header('Cache-Control: no-store');
    header('Content-Length: ' . $size);

    while (!feof($handle) && connection_aborted() === 0) {
        $chunk = fread($handle, 1048576);
        if ($chunk === false) {
            break;
        }
        echo $chunk;
        flush();
    }
    fclose($handle);
    exit;
}
