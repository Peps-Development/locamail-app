<?php

declare(strict_types=1);

/**
 * Tests des endpoints PHP du site (LOT-33, AC-082 et AC-083) — sans framework.
 *
 *   php site/php/tests/run-tests.php
 *
 * Mode d'emploi : le script démarre de vrais serveurs HTTP (`php -S`, sur
 * 127.0.0.1, ports libres) — l'un sert `verify-turnstile.php` et
 * `install-ping.php`, l'autre est un FAUX `siteverify` (`fake-siteverify.php`) —
 * puis rejoue, par de vraies requêtes HTTP, chaque cas des tests TypeScript
 * d'origine (`site/functions/*.test.ts`) et les cas propres au PHP. Aucun appel
 * réseau hors de 127.0.0.1 ; aucun secret réel (le secret de test est une
 * chaîne factice). Code de sortie non nul si un contrôle échoue.
 */

define('T_ROOT', dirname(__DIR__));

$GLOBALS['t_pass'] = 0;
$GLOBALS['t_fail'] = [];
$GLOBALS['t_servers'] = [];
$GLOBALS['t_tmp'] = [];

// ---------------------------------------------------------------- assertions

function t_ok(bool $condition, string $label): void
{
    if ($condition) {
        $GLOBALS['t_pass']++;
        echo "  ok   $label\n";
        return;
    }
    $GLOBALS['t_fail'][] = $label;
    echo "  FAIL $label\n";
}

function t_eq(mixed $actual, mixed $expected, string $label): void
{
    $same = $actual === $expected;
    t_ok($same, $same ? $label : $label . ' — attendu ' . var_export($expected, true) . ', obtenu ' . var_export($actual, true));
}

function t_section(string $title): void
{
    echo "\n== $title\n";
}

// ----------------------------------------------------------- environnement

function t_tmpdir(string $prefix): string
{
    $dir = sys_get_temp_dir() . '/' . $prefix . '-' . bin2hex(random_bytes(6));
    mkdir($dir, 0700, true);
    $GLOBALS['t_tmp'][] = $dir;
    return $dir;
}

function t_rmtree(string $path): void
{
    if (is_link($path) || is_file($path)) {
        @unlink($path);
        return;
    }
    if (!is_dir($path)) {
        return;
    }
    foreach (scandir($path) ?: [] as $entry) {
        if ($entry !== '.' && $entry !== '..') {
            t_rmtree($path . '/' . $entry);
        }
    }
    @rmdir($path);
}

function t_free_port(): int
{
    $socket = stream_socket_server('tcp://127.0.0.1:0', $errno, $errstr);
    if ($socket === false) {
        throw new RuntimeException("port libre introuvable : $errstr");
    }
    $name = (string) stream_socket_get_name($socket, false);
    fclose($socket);
    return (int) substr($name, strrpos($name, ':') + 1);
}

/**
 * Démarre `php -S` avec l'environnement donné ; renvoie l'URL de base.
 *
 * @param array<string, string> $env
 */
function t_start_server(string $docroot, array $env, ?string $router = null): string
{
    $port = t_free_port();
    $log = t_tmpdir('locamail-srv') . '/server.log';
    $cmd = [PHP_BINARY, '-S', "127.0.0.1:$port", '-t', $docroot];
    if ($router !== null) {
        $cmd[] = $router;
    }
    $baseEnv = ['PATH' => (string) getenv('PATH'), 'HOME' => (string) getenv('HOME'), 'PHP_CLI_SERVER_WORKERS' => '8'];
    $process = proc_open($cmd, [0 => ['file', '/dev/null', 'r'], 1 => ['file', $log, 'a'], 2 => ['file', $log, 'a']], $pipes, null, $env + $baseEnv);
    if (!is_resource($process)) {
        throw new RuntimeException('démarrage du serveur impossible');
    }
    $GLOBALS['t_servers'][] = $process;
    for ($i = 0; $i < 100; $i++) {
        $probe = @fsockopen('127.0.0.1', $port, $errno, $errstr, 0.2);
        if ($probe !== false) {
            fclose($probe);
            return "http://127.0.0.1:$port";
        }
        usleep(50000);
    }
    throw new RuntimeException("le serveur n'écoute pas sur le port $port");
}

function t_stop_servers(): void
{
    foreach ($GLOBALS['t_servers'] as $process) {
        if (is_resource($process)) {
            proc_terminate($process);
            proc_close($process);
        }
    }
    foreach ($GLOBALS['t_tmp'] as $dir) {
        t_rmtree($dir);
    }
}

/**
 * Requête HTTP réelle. Renvoie [statut, en-têtes en minuscules, corps].
 *
 * @param array<int, string> $headers
 * @return array{status: int, headers: array<string, string>, body: string}
 */
function t_http(string $method, string $url, ?string $body = null, array $headers = ['Content-Type: application/json']): array
{
    $responseHeaders = [];
    $curl = curl_init($url);
    curl_setopt_array($curl, [
        CURLOPT_CUSTOMREQUEST => $method,
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_HTTPHEADER => $headers,
        CURLOPT_TIMEOUT => 20,
        CURLOPT_HEADERFUNCTION => static function ($ch, string $line) use (&$responseHeaders): int {
            if (str_contains($line, ':')) {
                [$name, $value] = explode(':', $line, 2);
                $responseHeaders[strtolower(trim($name))] = trim($value);
            }
            return strlen($line);
        },
    ]);
    if ($body !== null) {
        curl_setopt($curl, CURLOPT_POSTFIELDS, $body);
    }
    $raw = curl_exec($curl);
    $status = (int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE);
    unset($curl); // libéré en sortie de portée (curl_close() est sans effet depuis PHP 8.0, obsolète en 8.5)
    return ['status' => $status, 'headers' => $responseHeaders, 'body' => is_string($raw) ? $raw : ''];
}

/** @return array<string, mixed> */
function t_json(array $response): array
{
    $decoded = json_decode($response['body'], true);
    return is_array($decoded) ? $decoded : [];
}

// ------------------------------------------------------------------- cas

/** Écrit `<privé>/config.php` (un `return [...]`) lu à chaque requête. */
function t_write_config(string $private, array $config): void
{
    file_put_contents($private . '/config.php', '<?php return ' . var_export($config, true) . ';');
}

function t_fake_set(string $dir, int $status, string $body, int $sleep = 0): void
{
    file_put_contents($dir . '/scenario.json', json_encode(['status' => $status, 'body' => $body, 'sleep' => $sleep]));
}

/** @return list<array<string, string>> */
function t_fake_calls(string $dir): array
{
    $file = $dir . '/calls.log';
    if (!is_file($file)) {
        return [];
    }
    return array_map(
        static fn(string $line): array => json_decode($line, true) ?: [],
        array_values(array_filter(explode("\n", (string) file_get_contents($file)))),
    );
}

function t_fake_reset(string $dir): void
{
    @unlink($dir . '/calls.log');
    @unlink($dir . '/scenario.json');
}

const T_SECRET = 'secret-de-test-factice';

function t_verify_post(string $base, mixed $body): array
{
    return t_http('POST', $base . '/verify-turnstile.php', is_string($body) ? $body : json_encode($body));
}

function t_verify_tests(): void
{
    $private = t_tmpdir('locamail-private');
    $fakeDir = t_tmpdir('locamail-fake');
    $fake = t_start_server(T_ROOT . '/tests', ['FAKE_SITEVERIFY_DIR' => $fakeDir], T_ROOT . '/tests/fake-siteverify.php');
    $app = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $private]);

    $artifact = $private . '/LocaMail.dmg';
    $artifactBytes = random_bytes(2_500_000); // plus de deux blocs de 1 Mio : exerce la diffusion par morceaux
    file_put_contents($artifact, $artifactBytes);

    $baseConfig = ['turnstile_secret' => T_SECRET, 'siteverify_url' => $fake . '/siteverify'];
    $ok = static fn(array $extra = []): string => json_encode(['success' => true, 'hostname' => '127.0.0.1', 'action' => 'download'] + $extra);
    $reset = static function (array $config = []) use ($private, $fakeDir, $baseConfig): void {
        t_fake_reset($fakeDir);
        t_write_config($private, $config + $baseConfig);
    };

    t_section('verify-turnstile — cas des tests TypeScript d\'origine (REQ-039, REQ-042)');

    $reset();
    $r = t_verify_post($app, new stdClass());
    t_eq($r['status'], 400, 'jeton absent → 400');
    t_eq(t_json($r)['error'] ?? null, 'jeton_absent', 'jeton absent → error jeton_absent');
    t_eq(count(t_fake_calls($fakeDir)), 0, 'jeton absent → siteverify jamais appelé');

    $reset();
    t_write_config($private, ['siteverify_url' => $fake . '/siteverify']);
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 503, 'secret absent → 503');
    t_eq(t_json($r)['error'] ?? null, 'configuration_manquante', 'secret absent → error configuration_manquante');
    t_eq(count(t_fake_calls($fakeDir)), 0, 'secret absent → siteverify jamais appelé');

    $reset();
    t_fake_set($fakeDir, 200, json_encode(['success' => false, 'error-codes' => ['invalid-input-response']]));
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 403, 'siteverify success:false → 403');
    t_eq(t_json($r)['error'] ?? null, 'jeton_invalide', 'siteverify success:false → error jeton_invalide');
    $calls = t_fake_calls($fakeDir);
    t_eq(count($calls), 1, 'siteverify success:false → un seul appel à siteverify');
    t_eq($calls[0]['method'] ?? null, 'POST', 'siteverify est appelé en POST');
    t_ok(!str_contains($r['body'], 'LocaMail') && ($r['headers']['content-disposition'] ?? '') === '', 'siteverify success:false → aucun artefact servi');

    $reset(['siteverify_url' => 'http://127.0.0.1:' . t_free_port() . '/siteverify']);
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 502, 'échec réseau vers siteverify (port fermé) → 502 fail-closed');
    t_eq(t_json($r)['error'] ?? null, 'verification_indisponible', 'échec réseau → error verification_indisponible');

    $reset();
    t_fake_set($fakeDir, 500, '{"success":true}');
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 502, 'siteverify répond 500 (même avec un corps success:true) → 502');
    t_eq(count(t_fake_calls($fakeDir)), 1, 'siteverify en échec → pas de retry aveugle (un seul appel)');

    $reset();
    t_fake_set($fakeDir, 200, 'ceci n\'est pas du json');
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 502, 'siteverify répond du non-JSON → 502');

    $reset();
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'hostname' => 'un-autre-site.example', 'action' => 'download']));
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 403, 'hostname incohérent avec la requête → 403');
    t_eq(t_json($r)['error'] ?? null, 'jeton_invalide', 'hostname incohérent → error jeton_invalide');

    $reset();
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'hostname' => '127.0.0.1', 'action' => 'newsletter']));
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 403, "action incohérente (différente de 'download') → 403");

    $reset();
    t_fake_set($fakeDir, 200, $ok());
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 200, 'jeton valide, hostname et action cohérents, artefact présent → 200');
    t_ok(str_contains($r['headers']['content-disposition'] ?? '', 'LocaMail.dmg'), 'artefact servi : Content-Disposition contient LocaMail.dmg');
    t_ok(str_contains($r['headers']['content-disposition'] ?? '', 'attachment'), 'artefact servi : Content-Disposition attachment');
    t_eq($r['headers']['content-type'] ?? null, 'application/x-apple-diskimage', 'artefact servi : type MIME du .dmg');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', 'artefact servi : Cache-Control no-store');
    t_eq($r['headers']['content-length'] ?? null, (string) strlen($artifactBytes), 'artefact servi : Content-Length = taille du fichier');
    t_ok(hash_equals(hash('sha256', $artifactBytes), hash('sha256', $r['body'])), 'artefact servi : octets identiques au fichier (sha256)');
    t_eq(count(t_fake_calls($fakeDir)), 1, 'jeton valide → un seul appel siteverify');
    t_ok(!str_contains(implode("\n", array_map(static fn($k, $v) => "$k: $v", array_keys($r['headers']), $r['headers'])), $private), "l'emplacement réel du fichier n'apparaît dans aucun en-tête (jamais exposé)");
    t_ok(!array_key_exists('set-cookie', $r['headers']), 'artefact servi : aucun cookie posé');

    $reset();
    unlink($artifact);
    t_fake_set($fakeDir, 200, $ok());
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 503, 'jeton valide mais aucun artefact configuré → 503 fail-closed');
    t_eq(t_json($r)['error'] ?? null, 'artefact_non_configure', 'aucun artefact → error artefact_non_configure');

    $reset(['artifact_path' => $private . '/absent.dmg']);
    t_fake_set($fakeDir, 200, $ok());
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['status'], 503, 'artefact configuré mais introuvable → 503 fail-closed');
    t_eq(t_json($r)['error'] ?? null, 'artefact_indisponible', 'artefact introuvable → error artefact_indisponible');
    file_put_contents($artifact, $artifactBytes);

    $reset();
    t_fake_set($fakeDir, 200, $ok());
    t_verify_post($app, ['token' => 'un-jeton']);
    $sent = json_decode(t_fake_calls($fakeDir)[0]['body'] ?? '', true);
    t_eq($sent, ['secret' => T_SECRET, 'response' => 'un-jeton', 'remoteip' => '127.0.0.1'], 'siteverify ne reçoit que secret, jeton et IP de la connexion (REQ-042)');
    $keys = array_keys(is_array($sent) ? $sent : []);
    sort($keys);
    t_eq($keys, ['remoteip', 'response', 'secret'], 'siteverify : exactement les trois clés attendues');
    t_eq(t_fake_calls($fakeDir)[0]['content_type'] ?? null, 'application/json', 'siteverify reçoit du JSON');

    t_section('verify-turnstile — expected_hostname défini : hostname exigé (L-01)');
    $strict = ['expected_hostname' => 'locamail.fr'];
    $reset($strict);
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'action' => 'download']));
    t_eq(t_verify_post($app, ['token' => 'un-jeton'])['status'], 403, 'hostname absent de la réponse siteverify → 403');
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'hostname' => '127.0.0.1', 'action' => 'download']));
    t_eq(t_verify_post($app, ['token' => 'un-jeton'])['status'], 403, "hostname différent de la valeur configurée (même s'il égale l'hôte de la requête) → 403");
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'hostname' => 'locamail.fr', 'action' => 'download']));
    t_eq(t_verify_post($app, ['token' => 'un-jeton'])['status'], 200, 'hostname présent et égal → artefact servi (200)');

    t_section('verify-turnstile — expected_hostname non défini');
    $reset();
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'action' => 'download']));
    t_eq(t_verify_post($app, ['token' => 'un-jeton'])['status'], 200, 'hostname absent (clés de test) → toléré (200)');

    t_section('verify-turnstile — artifact_filename validé avant Content-Disposition (L-02)');
    $badNames = ['LocaMail.dmg"; filename="pirate.exe', "LocaMail\r\nSet-Cookie: x=1", 'Loca Mail.dmg', '../LocaMail.dmg', '.dmg', '', "LocaMail.dmg\n"];
    foreach ($badNames as $name) {
        $reset(['artifact_filename' => $name]);
        t_fake_set($fakeDir, 200, $ok());
        $r = t_verify_post($app, ['token' => 'un-jeton']);
        t_eq($r['status'], 200, 'nom hors allowlist ' . json_encode($name) . ' → artefact servi');
        t_eq($r['headers']['content-disposition'] ?? null, 'attachment; filename="LocaMail.dmg"', 'nom hors allowlist ' . json_encode($name) . ' → repli sur LocaMail.dmg');
        t_ok(!array_key_exists('set-cookie', $r['headers']), 'nom hors allowlist ' . json_encode($name) . ' → aucun en-tête injecté');
    }
    $reset(['artifact_filename' => 'LocaMail-0.2.0_arm64.dmg', 'artifact_path' => $artifact]);
    t_fake_set($fakeDir, 200, $ok());
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq($r['headers']['content-disposition'] ?? null, 'attachment; filename="LocaMail-0.2.0_arm64.dmg"', 'nom conforme → utilisé tel quel');

    t_section('verify-turnstile — corps, méthode, forme de la réponse siteverify');
    $reset();
    foreach ([['pas du json', 400, 'corps_invalide'], ['', 400, 'corps_invalide'], ['[]', 400, 'jeton_absent'], ['"texte"', 400, 'jeton_absent'],
        ['{"token":""}', 400, 'jeton_absent'], ['{"token":123}', 400, 'jeton_absent'], ['{"token":null}', 400, 'jeton_absent'],
        [json_encode(['token' => str_repeat('x', 4097)]), 400, 'jeton_absent'], [json_encode(['token' => str_repeat('x', 70000)]), 400, 'jeton_absent']] as [$body, $status, $code]) {
        $r = t_verify_post($app, $body);
        t_eq([$r['status'], t_json($r)['error'] ?? null], [$status, $code], 'corps ' . substr(json_encode($body), 0, 30) . " → $status $code");
    }
    t_eq(count(t_fake_calls($fakeDir)), 0, 'corps invalides → siteverify jamais appelé');
    t_fake_set($fakeDir, 200, $ok());
    t_eq(t_verify_post($app, json_encode(['token' => str_repeat('x', 4096)]))['status'], 200, 'jeton de 4096 caractères → accepté');

    foreach (['GET', 'PUT', 'DELETE'] as $method) {
        $r = t_http($method, $app . '/verify-turnstile.php');
        t_eq($r['status'], 405, "méthode $method → 405");
        t_eq($r['headers']['allow'] ?? null, 'POST', "méthode $method → en-tête Allow: POST");
    }

    foreach ([
        ['success texte', ['success' => 'true']],
        ['success absent', ['hostname' => '127.0.0.1']],
        ['hostname nul', ['success' => true, 'hostname' => null]],
        ['action numérique', ['success' => true, 'action' => 5]],
        ['error-codes non liste de chaînes', ['success' => true, 'error-codes' => [1]]],
    ] as [$label, $payload]) {
        $reset();
        t_fake_set($fakeDir, 200, json_encode($payload));
        $r = t_verify_post($app, ['token' => 'un-jeton']);
        t_eq([$r['status'], t_json($r)['error'] ?? null], [403, 'jeton_invalide'], "réponse siteverify de forme invalide ($label) → 403");
    }
    $reset();
    t_fake_set($fakeDir, 200, json_encode(['success' => true, 'hostname' => '127.0.0.1', 'action' => 'download', 'error-codes' => [], 'cdata' => 'x', 'challenge_ts' => '2026-12-07']));
    t_eq(t_verify_post($app, ['token' => 'un-jeton'])['status'], 200, 'champs supplémentaires de siteverify ignorés (comme le schéma d\'origine)');

    t_section('verify-turnstile — réponses d\'erreur et erreurs internes');
    $reset();
    $r = t_verify_post($app, new stdClass());
    t_eq($r['headers']['content-type'] ?? null, 'application/json; charset=utf-8', 'erreur : Content-Type JSON UTF-8');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', 'erreur : Cache-Control no-store');
    t_ok(isset(t_json($r)['message']), 'erreur : message lisible présent');
    t_ok(!array_key_exists('x-powered-by', $r['headers']), 'erreur : pas de version de PHP dans X-Powered-By');

    file_put_contents($private . '/config.php', '<?php this is not php');
    $r = t_verify_post($app, ['token' => 'un-jeton']);
    t_eq([$r['status'], t_json($r)['error'] ?? null], [500, 'erreur_interne'], 'config.php cassé → 500 erreur_interne, fail-closed');
    t_ok(!str_contains($r['body'], 'config.php') && !str_contains($r['body'], 'Parse error') && !str_contains($r['body'], $private), "aucun détail d'erreur PHP n'est renvoyé (display_errors désactivé)");
    t_eq(t_json($r)['message'] ?? null, 'La vérification anti-robot est momentanément indisponible. Rechargez la page et réessayez.', 'erreur interne : message générique');
}

function t_ping_tests(): void
{
    $private = t_tmpdir('locamail-private');
    $app = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $private]);
    $counter = $private . '/install-count.txt';
    $count = static fn(): ?string => is_file($counter) ? trim((string) file_get_contents($counter)) : null;
    $post = static fn(string $body, array $headers = ['Content-Type: application/json']): array => t_http('POST', $app . '/install-ping.php', $body, $headers);

    t_section('install-ping — cas des tests TypeScript d\'origine (REQ-040, REQ-042)');
    $r = $post('{"v":1}');
    t_eq($r['status'], 204, 'corps exact {"v":1} → 204');
    t_eq($r['body'], '', '204 sans corps');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', '204 : Cache-Control no-store');
    t_eq($count(), '1', 'un seul incrément : le compteur vaut 1');
    $post('{"v":1}');
    t_eq($count(), '2', 'second ping accepté → compteur 2');

    $before = $count();
    $secrets = ['203.0.113.7', 'LocaMail/2.0 (aleksander@exemple.fr)', 'session=abc'];
    $r = $post('{"v":1}', ['Content-Type: application/json', 'CF-Connecting-IP: 203.0.113.7', 'X-Forwarded-For: 203.0.113.7', 'User-Agent: ' . $secrets[1], 'Cookie: ' . $secrets[2]]);
    t_eq($r['status'], 204, 'IP, User-Agent et cookie présents → 204');
    t_eq($count(), (string) ((int) $before + 1), 'IP, User-Agent et cookie présents → seul le compteur change (+1)');
    $written = (string) file_get_contents($counter);
    t_ok(preg_match('/\A\d+\n\z/', $written) === 1, 'le fichier ne contient qu\'un entier et un saut de ligne');
    foreach ($secrets as $value) {
        t_ok(!str_contains($written, $value), "valeur de requête jamais écrite : $value");
    }
    t_ok(!array_key_exists('set-cookie', $r['headers']), 'la réponse ne pose aucun cookie');
    t_eq(array_values(array_diff(scandir($private) ?: [], ['.', '..'])), ['install-count.txt'], 'aucun autre fichier créé dans le dossier privé (pas de journal)');

    @unlink($counter);
    $invalid = [
        'champ supplémentaire (PII)' => '{"v":1,"email":"x@exemple.fr"}',
        'contenu de mail' => '{"v":1,"subject":"Facture"}',
        'mauvaise version' => '{"v":2}',
        'objet vide' => '{}',
        'JSON invalide' => 'pas du json',
        'corps vide' => '',
        'v texte' => '{"v":"1"}',
        'v booléen' => '{"v":true}',
        'v nul' => '{"v":null}',
        'autre clé' => '{"w":1}',
        'tableau' => '[1]',
        'nombre nu' => '1',
    ];
    foreach ($invalid as $label => $body) {
        $r = $post($body);
        t_eq([$r['status'], t_json($r)['error'] ?? null], [400, 'corps_invalide'], "$label → 400 corps_invalide");
    }
    t_eq($count(), null, 'corps invalides → rien n\'est compté (le fichier n\'existe même pas)');

    $r = $post(json_encode(['v' => 1, 'pad' => str_repeat('x', 500)]));
    t_eq([$r['status'], t_json($r)['error'] ?? null], [413, 'corps_trop_gros'], 'corps au-delà du plafond → 413');
    t_eq($count(), null, '413 → rien n\'est compté');
    t_eq($post(str_repeat(' ', 64) . '1')['status'], 413, 'corps de 65 octets → 413 (plafond à 64)');
    t_eq($count(), null, '413 (65 octets) → rien n\'est compté');

    t_eq($post('{"v":1.0}')['status'], 204, '{"v":1.0} → 204 (JSON.parse d\'origine lit 1.0 comme 1)');
    t_eq($post(" {\"v\" : 1}\n")['status'], 204, 'espaces autour du JSON → 204');
    t_eq($count(), '2', 'les deux variantes valides ont été comptées');
    @unlink($counter);

    foreach (['GET', 'PUT', 'DELETE', 'PATCH'] as $method) {
        $r = t_http($method, $app . '/install-ping.php', $method === 'GET' ? null : '{"v":1}');
        t_eq($r['status'], 405, "méthode $method → 405");
    }
    t_eq($count(), null, 'autres méthodes → rien n\'est compté');

    t_section('install-ping — compteur absent ou en erreur');
    $missing = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $private . '/n-existe-pas']);
    $r = t_http('POST', $missing . '/install-ping.php', '{"v":1}', ['Content-Type: application/json']);
    t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'compteur_non_configure'], 'dossier privé introuvable → 503 compteur_non_configure');

    mkdir($counter); // un dossier à la place du fichier : l'écriture échoue quel que soit l'utilisateur
    $r = $post('{"v":1}');
    t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'compteur_indisponible'], 'écriture du compteur en erreur → 503 compteur_indisponible');
    t_ok(!str_contains($r['body'], $private), 'erreur de compteur : aucun chemin dans la réponse');
    rmdir($counter);

    t_section('install-ping — verrou exclusif (concurrence)');
    @unlink($counter);
    $total = 60;
    $multi = curl_multi_init();
    $handles = [];
    for ($i = 0; $i < $total; $i++) {
        $curl = curl_init($app . '/install-ping.php');
        curl_setopt_array($curl, [CURLOPT_POST => true, CURLOPT_POSTFIELDS => '{"v":1}', CURLOPT_HTTPHEADER => ['Content-Type: application/json'], CURLOPT_RETURNTRANSFER => true, CURLOPT_TIMEOUT => 30]);
        curl_multi_add_handle($multi, $curl);
        $handles[] = $curl;
    }
    do {
        $status = curl_multi_exec($multi, $running);
        if ($running > 0) {
            curl_multi_select($multi, 0.2);
        }
    } while ($running > 0 && $status === CURLM_OK);
    $statuses = [];
    foreach ($handles as $curl) {
        $statuses[] = (int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE);
        curl_multi_remove_handle($multi, $curl);
        unset($curl);
    }
    unset($multi);
    t_eq(array_count_values($statuses), [204 => $total], "$total pings simultanés → tous acceptés (204)");
    t_eq($count(), (string) $total, "$total pings simultanés → le compteur vaut exactement $total (aucune mise à jour perdue)");

    t_section('install-ping — aucune lecture de l\'IP, du User-Agent, des cookies (analyse du source)');
    $forbidden = ['REMOTE_ADDR', 'HTTP_USER_AGENT', 'HTTP_COOKIE', 'HTTP_X_FORWARDED_FOR', 'HTTP_CF_CONNECTING_IP', '$_COOKIE', '$_GET', '$_POST', '$_REQUEST', '$_FILES', '$_SESSION', 'getallheaders', 'apache_request_headers', 'session_start', 'setcookie', 'REMOTE_HOST', 'SERVER_ADDR'];
    $allServerKeys = [];
    foreach ([T_ROOT . '/install-ping.php', T_ROOT . '/_lib/common.php'] as $file) {
        $code = '';
        foreach (token_get_all((string) file_get_contents($file)) as $token) {
            if (is_array($token) && in_array($token[0], [T_COMMENT, T_DOC_COMMENT], true)) {
                continue;
            }
            $code .= is_array($token) ? $token[1] : $token;
        }
        preg_match_all('/\$_SERVER\s*\[\s*([\'"])([^\'"]+)\1\s*\]/', $code, $matches);
        $allServerKeys = array_merge($allServerKeys, $matches[2]);
        foreach ($forbidden as $word) {
            t_ok(!str_contains($code, $word), basename($file) . " ne contient pas $word");
        }
    }
    t_eq(array_values(array_unique($allServerKeys)), ['REQUEST_METHOD'], 'install-ping.php et _lib/common.php : la seule clé $_SERVER lue est REQUEST_METHOD');
}

function t_config_tests(): void
{
    t_section('configuration privée (common.php)');
    require_once T_ROOT . '/_lib/common.php';

    $dir = t_tmpdir('locamail-cfg');
    putenv('LOCAMAIL_PRIVATE_DIR=' . $dir);
    putenv('TURNSTILE_SECRET_KEY');
    t_eq(lm_load_config(), [], 'dossier privé sans config.php → configuration vide (fail-closed)');

    putenv('TURNSTILE_SECRET_KEY=secret-depuis-env');
    t_eq(lm_load_config()['turnstile_secret'] ?? null, 'secret-depuis-env', 'secret lu depuis la variable TURNSTILE_SECRET_KEY');

    file_put_contents($dir . '/config.php', "<?php return ['turnstile_secret' => 'secret-depuis-fichier'];");
    t_eq(lm_load_config()['turnstile_secret'] ?? null, 'secret-depuis-fichier', 'le fichier de configuration prime sur la variable d\'environnement');

    file_put_contents($dir . '/config.php', "<?php return 'pas un tableau';");
    t_eq(lm_load_config()['turnstile_secret'] ?? null, 'secret-depuis-env', 'config.php qui ne renvoie pas un tableau → ignoré');

    putenv('TURNSTILE_SECRET_KEY');
    putenv('LOCAMAIL_PRIVATE_DIR');
    $default = lm_private_dir();
    t_ok(str_ends_with($default, '/locamail-private'), 'dossier privé par défaut : locamail-private/');
    t_eq($default, dirname(T_ROOT, 2) . '/locamail-private', 'dossier privé par défaut : trois niveaux au-dessus de _lib/ (racine du compte OVH quand le site est dans www/<site>/)');

    t_section('exemple de configuration et fichiers du dépôt');
    $loaded = (static fn() => include T_ROOT . '/config.example.php')();
    t_eq($loaded['turnstile_secret'] ?? null, 'REMPLACER_PAR_LA_CLE_SECRETE_TURNSTILE', "l'exemple ne porte aucune valeur réelle de secret");
    t_ok(!array_key_exists('siteverify_url', $loaded), "l'exemple ne redirige pas siteverify (réservé aux tests)");
}

try {
    t_config_tests();
    t_verify_tests();
    t_ping_tests();
} catch (Throwable $e) {
    $GLOBALS['t_fail'][] = 'exception du runner : ' . $e->getMessage();
    echo '  FAIL exception du runner : ' . $e->getMessage() . "\n";
} finally {
    t_stop_servers();
}

$failed = count($GLOBALS['t_fail']);
echo "\n" . ($failed === 0 ? 'PASS' : 'FAIL') . ' — ' . $GLOBALS['t_pass'] . ' contrôles réussis, ' . $failed . " échec(s)\n";
foreach ($GLOBALS['t_fail'] as $label) {
    echo "  - $label\n";
}
exit($failed === 0 ? 0 : 1);
