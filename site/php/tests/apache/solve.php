<?php

declare(strict_types=1);

/**
 * Aide de `test-apache.sh` (LOT-34) : joue le rôle du navigateur, sans le moindre
 * code du serveur (calcul réécrit ici, indépendamment de `_lib/altcha.php`).
 *
 *   php solve.php solve   < epreuve.json            → {"payload":"<solution en base64>"}
 *   php solve.php badsig  < epreuve.json            → même chose, signature altérée
 *   php solve.php expired <fichier-de-clé>          → solution d'une épreuve déjà échue,
 *                                                     signée avec la clé du serveur de test
 *   php solve.php forged  < epreuve.json            → solution signée avec une AUTRE clé
 */

function solve(array $challenge): int
{
    for ($n = 0; $n <= (int) $challenge['maxnumber']; $n++) {
        if (hash('sha256', $challenge['salt'] . $n) === $challenge['challenge']) {
            return $n;
        }
    }
    fwrite(STDERR, "aucune solution\n");
    exit(1);
}

function payload(array $challenge, int $number, ?string $signature = null): string
{
    return json_encode(['payload' => base64_encode(json_encode([
        'algorithm' => $challenge['algorithm'],
        'challenge' => $challenge['challenge'],
        'number' => $number,
        'salt' => $challenge['salt'],
        'signature' => $signature ?? $challenge['signature'],
        'took' => 1,
    ]))]);
}

function sign(string $key, string $salt, string $challenge): string
{
    return hash_hmac('sha256', $salt . "\n" . $challenge, $key);
}

$mode = $argv[1] ?? '';
if ($mode === 'expired') {
    $key = trim((string) file_get_contents($argv[2] ?? ''));
    $number = random_int(0, 1000);
    $salt = bin2hex(random_bytes(12)) . '?expires=' . (time() - 10);
    $challenge = ['algorithm' => 'SHA-256', 'challenge' => hash('sha256', $salt . $number), 'maxnumber' => 200000, 'salt' => $salt];
    $challenge['signature'] = sign($key, $salt, $challenge['challenge']);
    echo payload($challenge, $number);
    exit(0);
}

$challenge = json_decode((string) stream_get_contents(STDIN), true);
if (!is_array($challenge)) {
    fwrite(STDERR, "épreuve illisible\n");
    exit(1);
}
$number = solve($challenge);
switch ($mode) {
    case 'solve':
        echo payload($challenge, $number);
        break;
    case 'badsig':
        $sig = $challenge['signature'];
        echo payload($challenge, $number, ($sig[0] === '0' ? '1' : '0') . substr($sig, 1));
        break;
    case 'forged':
        echo payload($challenge, $number, sign(bin2hex(random_bytes(32)), $challenge['salt'], $challenge['challenge']));
        break;
    default:
        fwrite(STDERR, "mode inconnu\n");
        exit(2);
}
