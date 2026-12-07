<?php

declare(strict_types=1);

/**
 * `GET|POST /altcha` — REQ-039, REQ-042 (LOT-34, avenant D-032).
 *
 * Sans compte ni tiers : une épreuve de calcul que le navigateur résout et que
 * ce script vérifie (protocole ALTCHA, voir `_lib/altcha.php`).
 *
 *   GET   → émet une épreuve `{algorithm, challenge, maxnumber, salt, signature}` ;
 *   POST  → `{ "payload": "<solution en base64>" }` : si la solution est bonne,
 *           signée par la clé du serveur, non expirée et jamais utilisée,
 *           répond `200 { "url": LM_DOWNLOAD_URL }` ; sinon `{ error, message }`.
 *
 * Le `.dmg` n'est plus servi par le site : l'adresse renvoyée est celle de la
 * Release GitHub du dépôt public. Limite connue et acceptée (D-032) : cette
 * adresse reste trouvable sur GitHub, l'épreuve ne protège que le bouton du site.
 *
 * Séparation stricte (REQ-042) : ne lit que la méthode et le corps ; ni l'adresse
 * IP, ni `User-Agent`, ni cookie. Rien n'est écrit qui provienne de la requête
 * hormis l'identifiant (haché) d'une épreuve utilisée et son échéance. Aucun
 * contenu de mail ici, aucune requête sortante.
 */

require __DIR__ . '/_lib/common.php';
require __DIR__ . '/_lib/altcha.php';

/** Adresse du `.dmg` joint à la dernière Release du dépôt public (D-032). */
const LM_DOWNLOAD_URL = 'https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg';
/** Plafond de lecture du corps : une solution encodée fait environ 400 caractères. */
const LM_MAX_BODY_BYTES = 8192;
const LM_MAX_PAYLOAD_LENGTH = 4096;

const LM_MESSAGE_SERVICE_INDISPONIBLE =
    'La vérification anti-robot est momentanément indisponible. Rechargez la page et réessayez.';
const LM_MESSAGE_SOLUTION_ABSENTE = 'Résultat de vérification manquant ou invalide. Rechargez la page et réessayez.';
const LM_MESSAGE_SOLUTION_INVALIDE = 'Vérification anti-robot échouée. Rechargez la page et réessayez.';
const LM_MESSAGE_EPREUVE_EXPIREE =
    'La vérification a expiré. Cliquez de nouveau sur « Télécharger » pour réessayer.';
const LM_MESSAGE_EPREUVE_DEJA_UTILISEE =
    'Cette vérification a déjà servi. Cliquez de nouveau sur « Télécharger » pour réessayer.';

lm_bootstrap();

try {
    lm_handle_altcha();
} catch (Throwable $e) {
    // Détail jamais renvoyé au client (code-quality.md) ; type seulement dans le journal.
    error_log('altcha: erreur interne (' . get_class($e) . ') — refus fail-closed');
    lm_json_error(500, 'erreur_interne', LM_MESSAGE_SERVICE_INDISPONIBLE);
}

function lm_handle_altcha(): void
{
    $method = lm_require_method(['GET', 'POST']);

    $dir = lm_ensure_private_dir();
    $key = $dir === null ? null : lm_altcha_key($dir);
    if ($dir === null || $key === null) {
        error_log('altcha: dossier privé ou clé inutilisable — refus fail-closed');
        lm_json_error(503, 'configuration_manquante', LM_MESSAGE_SERVICE_INDISPONIBLE);
    }

    if ($method === 'GET') {
        http_response_code(200);
        header('Content-Type: application/json; charset=utf-8');
        header('Cache-Control: no-store');
        echo json_encode(lm_altcha_create($key, time()), JSON_UNESCAPED_SLASHES);
        return;
    }

    $solution = lm_read_solution();
    $now = time();
    [$verdict, $expires] = lm_altcha_check($key, $solution, $now);
    if ($verdict === 'expiree') {
        lm_json_error(403, 'epreuve_expiree', LM_MESSAGE_EPREUVE_EXPIREE);
    }
    if ($verdict !== 'ok') {
        lm_json_error(403, 'solution_invalide', LM_MESSAGE_SOLUTION_INVALIDE);
    }

    $used = lm_altcha_consume($dir, $solution['challenge'], $expires, $now);
    if ($used === 'rejouee') {
        lm_json_error(403, 'epreuve_deja_utilisee', LM_MESSAGE_EPREUVE_DEJA_UTILISEE);
    }
    if ($used !== 'ok') {
        error_log('altcha: registre des épreuves utilisées inutilisable — refus fail-closed');
        lm_json_error(503, 'configuration_manquante', LM_MESSAGE_SERVICE_INDISPONIBLE);
    }

    http_response_code(200);
    header('Content-Type: application/json; charset=utf-8');
    header('Cache-Control: no-store');
    echo json_encode(['url' => LM_DOWNLOAD_URL], JSON_UNESCAPED_SLASHES);
}

/**
 * Lit et décode le corps `{ "payload": string(1..4096) }` ; sinon 400 (413 si
 * le corps dépasse le plafond).
 *
 * @return array{algorithm: string, challenge: string, number: int, salt: string, signature: string}
 */
function lm_read_solution(): array
{
    $raw = lm_read_body(LM_MAX_BODY_BYTES);
    if ($raw === null) {
        lm_json_error(413, 'corps_trop_gros', LM_MESSAGE_SOLUTION_ABSENTE);
    }
    $body = json_decode($raw, false, 16);
    if (json_last_error() !== JSON_ERROR_NONE) {
        lm_json_error(400, 'corps_invalide', 'Requête invalide.');
    }
    $payload = is_object($body) ? ($body->payload ?? null) : null;
    if (!is_string($payload) || $payload === '' || strlen($payload) > LM_MAX_PAYLOAD_LENGTH) {
        lm_json_error(400, 'solution_absente', LM_MESSAGE_SOLUTION_ABSENTE);
    }
    $solution = lm_altcha_parse_payload($payload);
    if ($solution === null) {
        lm_json_error(400, 'solution_absente', LM_MESSAGE_SOLUTION_ABSENTE);
    }
    return $solution;
}
