<?php

declare(strict_types=1);

/**
 * Faux serveur `siteverify` de Cloudflare Turnstile — routeur de `php -S`,
 * réservé aux tests (`run-tests.php`). Aucun appel réseau réel.
 *
 * Le dossier d'état est donné par la variable d'environnement
 * `FAKE_SITEVERIFY_DIR` :
 *   - `scenario.json`  {"status": 200, "body": "<corps brut>", "sleep": 0} écrit par le test ;
 *   - `calls.log`      une ligne JSON par requête reçue (méthode, content-type, corps brut).
 */

$dir = getenv('FAKE_SITEVERIFY_DIR');
if (!is_string($dir) || $dir === '' || !is_dir($dir)) {
    http_response_code(500);
    echo 'FAKE_SITEVERIFY_DIR manquant';
    return;
}

$raw = (string) file_get_contents('php://input');
file_put_contents(
    $dir . '/calls.log',
    json_encode([
        'method' => $_SERVER['REQUEST_METHOD'] ?? '',
        'path' => parse_url($_SERVER['REQUEST_URI'] ?? '/', PHP_URL_PATH),
        'content_type' => $_SERVER['CONTENT_TYPE'] ?? '',
        'body' => $raw,
    ]) . "\n",
    FILE_APPEND | LOCK_EX,
);

$scenario = ['status' => 200, 'body' => '{"success":true}', 'sleep' => 0];
$file = $dir . '/scenario.json';
if (is_file($file)) {
    $loaded = json_decode((string) file_get_contents($file), true);
    if (is_array($loaded)) {
        $scenario = array_merge($scenario, $loaded);
    }
}

if ((int) $scenario['sleep'] > 0) {
    sleep((int) $scenario['sleep']);
}
http_response_code((int) $scenario['status']);
header('Content-Type: application/json');
echo (string) $scenario['body'];
