<?php

declare(strict_types=1);

/**
 * Épreuve de calcul auto-hébergée, protocole ALTCHA (LOT-34, avenant D-032,
 * REQ-039) : épreuve émise et vérifiée par le site lui-même, sans compte ni tiers.
 *
 * Protocole (le « v1 » d'ALTCHA, que le widget `altcha` 3.x sait résoudre) :
 *   - le serveur tire un nombre N dans [0, LM_ALTCHA_MAX_NUMBER] et un sel
 *     `<24 hex aléatoires>?expires=<horodatage Unix>` ; il publie
 *     `challenge = SHA-256(sel . N)` (hexadécimal) sans N ;
 *   - le navigateur retrouve N par essais successifs (preuve de travail) et
 *     renvoie `{algorithm, challenge, number, salt, signature, took}` ;
 *   - le serveur vérifie : algorithme, forme, signature HMAC (calculée avec la
 *     clé du serveur sur le sel et le défi : un sel ou une échéance modifiés
 *     invalident la signature), solution (`SHA-256(sel . number) == challenge`),
 *     échéance, et que l'épreuve n'a jamais servi (fichier sous verrou, purgé
 *     des entrées échues).
 *
 * La clé HMAC est tirée par le serveur à la première utilisation (`random_bytes`),
 * écrite dans le dossier privé en 0600 ; elle n'est ni dans git, ni dans une
 * réponse, ni dans un journal. Aucune requête sortante : ce fichier ne contacte
 * personne.
 */

const LM_ALTCHA_ALGORITHM = 'SHA-256';
/** Plafond du nombre à retrouver : quelques secondes de calcul au plus pour un navigateur. */
const LM_ALTCHA_MAX_NUMBER = 200000;
/** Durée de vie d'une épreuve, en secondes (dans le sel, donc signée). */
const LM_ALTCHA_TTL_S = 300;
const LM_ALTCHA_KEY_FILE = 'altcha.key';
const LM_ALTCHA_USED_FILE = 'altcha-used.txt';
/** Garde-fou : au-delà, le service refuse (fail-closed) plutôt que de laisser le fichier grossir. */
const LM_ALTCHA_MAX_USED = 20000;
const LM_ALTCHA_SALT_PATTERN = '/\A[0-9a-f]{24}\?expires=([0-9]{1,12})\z/';

/** Ouvre un fichier du dossier privé en lecture-écriture, créé en 0600 s'il manque. */
function lm_altcha_open_private_file(string $file): mixed
{
    $previous = umask(0077);
    $handle = @fopen($file, 'c+');
    umask($previous);
    return $handle;
}

/**
 * La clé HMAC (64 caractères hexadécimaux), générée à la première utilisation
 * sous verrou exclusif ; `null` si elle ne peut être ni lue ni écrite.
 */
function lm_altcha_key(string $dir): ?string
{
    $file = $dir . '/' . LM_ALTCHA_KEY_FILE;
    $existing = is_file($file) ? trim((string) @file_get_contents($file)) : '';
    if (preg_match('/\A[0-9a-f]{64}\z/', $existing) === 1) {
        if ((fileperms($file) & 0077) !== 0) {
            @chmod($file, 0600); // droits trop larges (copie, restauration) : ramenés à 0600
        }
        return $existing;
    }

    $handle = lm_altcha_open_private_file($file);
    if ($handle === false) {
        return null;
    }
    try {
        if (!flock($handle, LOCK_EX)) {
            return null;
        }
        $key = trim((string) stream_get_contents($handle));
        if (preg_match('/\A[0-9a-f]{64}\z/', $key) !== 1) {
            $key = bin2hex(random_bytes(32));
            $written = ftruncate($handle, 0) && rewind($handle) && fwrite($handle, $key . "\n") !== false && fflush($handle);
            if (!$written) {
                return null;
            }
        }
        @chmod($file, 0600);
        flock($handle, LOCK_UN);
        return $key;
    } finally {
        fclose($handle);
    }
}

/** Signature HMAC-SHA-256 d'une épreuve : couvre le sel (donc l'échéance) et le défi. */
function lm_altcha_sign(string $key, string $salt, string $challenge): string
{
    return hash_hmac('sha256', $salt . "\n" . $challenge, $key);
}

/**
 * Émet une épreuve.
 *
 * @return array{algorithm: string, challenge: string, maxnumber: int, salt: string, signature: string}
 */
function lm_altcha_create(string $key, int $now): array
{
    $salt = bin2hex(random_bytes(12)) . '?expires=' . ($now + LM_ALTCHA_TTL_S);
    $number = random_int(0, LM_ALTCHA_MAX_NUMBER);
    $challenge = hash('sha256', $salt . $number);
    return [
        'algorithm' => LM_ALTCHA_ALGORITHM,
        'challenge' => $challenge,
        'maxnumber' => LM_ALTCHA_MAX_NUMBER,
        'salt' => $salt,
        'signature' => lm_altcha_sign($key, $salt, $challenge),
    ];
}

/**
 * Décode la charge envoyée par le widget : du JSON en base64. `null` si la
 * forme n'est pas celle d'une solution (objet de six champs au plus, types
 * stricts).
 *
 * @return array{algorithm: string, challenge: string, number: int, salt: string, signature: string}|null
 */
function lm_altcha_parse_payload(string $encoded): ?array
{
    $json = base64_decode($encoded, true);
    if ($json === false || $json === '') {
        return null;
    }
    $decoded = json_decode($json, true, 8);
    if (json_last_error() !== JSON_ERROR_NONE || !is_array($decoded)) {
        return null;
    }
    $algorithm = $decoded['algorithm'] ?? null;
    $challenge = $decoded['challenge'] ?? null;
    $number = $decoded['number'] ?? null;
    $salt = $decoded['salt'] ?? null;
    $signature = $decoded['signature'] ?? null;
    if (!is_string($algorithm) || !is_string($challenge) || !is_int($number) || !is_string($salt) || !is_string($signature)) {
        return null;
    }
    return ['algorithm' => $algorithm, 'challenge' => $challenge, 'number' => $number, 'salt' => $salt, 'signature' => $signature];
}

/**
 * Contrôle une solution sans rien consommer. Renvoie `ok` (avec l'échéance en
 * second élément), `invalide` ou `expiree`.
 *
 * @param array{algorithm: string, challenge: string, number: int, salt: string, signature: string} $solution
 * @return array{0: string, 1: int}
 */
function lm_altcha_check(string $key, array $solution, int $now): array
{
    if ($solution['algorithm'] !== LM_ALTCHA_ALGORITHM) {
        return ['invalide', 0];
    }
    if (preg_match(LM_ALTCHA_SALT_PATTERN, $solution['salt'], $parts) !== 1
        || preg_match('/\A[0-9a-f]{64}\z/', $solution['challenge']) !== 1
        || preg_match('/\A[0-9a-f]{64}\z/', $solution['signature']) !== 1
        || $solution['number'] < 0
        || $solution['number'] > LM_ALTCHA_MAX_NUMBER) {
        return ['invalide', 0];
    }
    if (!hash_equals(lm_altcha_sign($key, $solution['salt'], $solution['challenge']), $solution['signature'])) {
        return ['invalide', 0];
    }
    if (!hash_equals($solution['challenge'], hash('sha256', $solution['salt'] . $solution['number']))) {
        return ['invalide', 0];
    }
    $expires = (int) $parts[1];
    if ($now >= $expires) {
        return ['expiree', $expires];
    }
    return ['ok', $expires];
}

/**
 * Marque une épreuve comme utilisée, sous verrou exclusif, après avoir purgé
 * les entrées échues. Renvoie `ok` (première utilisation), `rejouee` ou
 * `erreur` (fichier illisible ou plein : l'appelant refuse, fail-closed).
 */
function lm_altcha_consume(string $dir, string $id, int $expires, int $now): string
{
    $handle = lm_altcha_open_private_file($dir . '/' . LM_ALTCHA_USED_FILE);
    if ($handle === false) {
        return 'erreur';
    }
    try {
        if (!flock($handle, LOCK_EX)) {
            return 'erreur';
        }
        $entries = [];
        foreach (explode("\n", (string) stream_get_contents($handle)) as $line) {
            if (preg_match('/\A([0-9a-f]{64}) ([0-9]{1,12})\z/', $line, $parts) === 1 && (int) $parts[2] > $now) {
                $entries[$parts[1]] = (int) $parts[2];
            }
        }
        if (isset($entries[$id])) {
            flock($handle, LOCK_UN);
            return 'rejouee';
        }
        if (count($entries) >= LM_ALTCHA_MAX_USED) {
            return 'erreur';
        }
        $entries[$id] = $expires;
        $lines = '';
        foreach ($entries as $entryId => $entryExpires) {
            $lines .= $entryId . ' ' . $entryExpires . "\n";
        }
        $written = ftruncate($handle, 0) && rewind($handle) && fwrite($handle, $lines) !== false && fflush($handle);
        flock($handle, LOCK_UN);
        return $written ? 'ok' : 'erreur';
    } finally {
        fclose($handle);
    }
}
