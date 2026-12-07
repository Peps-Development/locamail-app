<?php

declare(strict_types=1);

/**
 * Tests des endpoints PHP du site (LOT-33 AC-083 ; LOT-34 AC-085 et AC-086) — sans framework.
 *
 *   php site/php/tests/run-tests.php
 *
 * Mode d'emploi : le script démarre de vrais serveurs HTTP (`php -S`, sur
 * 127.0.0.1, ports libres) — `altcha.php` (épreuve de calcul avant
 * téléchargement) et `install-ping.php` (compteur) —, puis rejoue par de vraies
 * requêtes HTTP chaque cas de l'épreuve (émission, solution valide, fausse,
 * expirée, rejouée, signature altérée, clé générée en 0600) et du compteur.
 * Aucune requête hors de 127.0.0.1 ; aucun secret réel (la clé HMAC de test est
 * tirée au hasard dans un dossier temporaire supprimé en sortie). Code de
 * sortie non nul si un contrôle échoue.
 *
 * `site/php/tests/mutate.py` rejoue cette suite contre des copies mutées du
 * PHP : chaque mutation doit la faire échouer.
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
            // `php -S` avec PHP_CLI_SERVER_WORKERS crée des processus enfants : les arrêter d'abord,
            // sinon ils survivent au serveur et s'accumulent d'une exécution à l'autre.
            $pid = (int) (proc_get_status($process)['pid'] ?? 0);
            if ($pid > 0) {
                exec('pkill -TERM -P ' . $pid . ' 2>/dev/null');
            }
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

const T_DOWNLOAD_URL = 'https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg';

/** Le travail du navigateur : retrouve N tel que sha256(sel . N) == défi (borné par maxnumber). */
function t_solve(array $challenge): ?int
{
    for ($n = 0; $n <= (int) $challenge['maxnumber']; $n++) {
        if (hash('sha256', $challenge['salt'] . $n) === $challenge['challenge']) {
            return $n;
        }
    }
    return null;
}

/** Signature attendue, réécrite ici indépendamment du serveur (conformité du protocole). */
function t_sign(string $key, string $salt, string $challenge): string
{
    return hash_hmac('sha256', $salt . "\n" . $challenge, $key);
}

/** Épreuve fabriquée avec la vraie clé du serveur, pour une échéance et un nombre choisis. */
function t_craft(string $key, int $expires, int $number = 1234): array
{
    $salt = bin2hex(random_bytes(12)) . '?expires=' . $expires;
    $challenge = hash('sha256', $salt . $number);
    return ['algorithm' => 'SHA-256', 'challenge' => $challenge, 'maxnumber' => 200000, 'salt' => $salt, 'signature' => t_sign($key, $salt, $challenge)];
}

/** Charge envoyée par le widget : le JSON de la solution, en base64. */
function t_payload(array $challenge, int $number, array $override = []): string
{
    $solution = [
        'algorithm' => $challenge['algorithm'],
        'challenge' => $challenge['challenge'],
        'number' => $number,
        'salt' => $challenge['salt'],
        'signature' => $challenge['signature'],
        'took' => 42,
    ];
    return base64_encode(json_encode($override + $solution));
}

function t_altcha_get(string $base): array
{
    $r = t_http('GET', $base . '/altcha.php', null, []);
    $GLOBALS['t_seen'][] = $r;
    return $r;
}

function t_altcha_post(string $base, mixed $body): array
{
    $r = t_http('POST', $base . '/altcha.php', is_string($body) ? $body : json_encode($body));
    $GLOBALS['t_seen'][] = $r;
    return $r;
}

/** Source PHP d'un fichier, commentaires retirés. */
function t_code_without_comments(string $file): string
{
    $code = '';
    foreach (token_get_all((string) file_get_contents($file)) as $token) {
        if (is_array($token) && in_array($token[0], [T_COMMENT, T_DOC_COMMENT], true)) {
            continue;
        }
        $code .= is_array($token) ? $token[1] : $token;
    }
    return $code;
}

function t_mode(string $path): string
{
    clearstatcache(true, $path);
    return substr(sprintf('%o', fileperms($path)), -4);
}

function t_altcha_tests(): void
{
    $private = t_tmpdir('locamail-private');
    $app = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $private]);
    $keyFile = $private . '/altcha.key';
    $usedFile = $private . '/altcha-used.txt';
    $GLOBALS['t_seen'] = [];

    t_section('altcha — émission d\'une épreuve (GET, AC-085)');
    t_ok(!is_file($keyFile), 'avant la première requête : aucune clé');
    $r = t_altcha_get($app);
    $c = t_json($r);
    t_eq($r['status'], 200, 'GET → 200');
    t_eq($r['headers']['content-type'] ?? null, 'application/json; charset=utf-8', 'GET : Content-Type JSON UTF-8');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', 'GET : Cache-Control no-store (une épreuve ne se met pas en cache)');
    $keys = array_keys($c);
    sort($keys);
    t_eq($keys, ['algorithm', 'challenge', 'maxnumber', 'salt', 'signature'], 'GET : exactement les cinq champs du protocole (le nombre à retrouver n\'y est pas)');
    t_eq($c['algorithm'] ?? null, 'SHA-256', 'GET : algorithme SHA-256');
    t_eq($c['maxnumber'] ?? null, 200000, 'GET : nombre maximal 200000');
    t_ok(preg_match('/\A[0-9a-f]{64}\z/', (string) ($c['challenge'] ?? '')) === 1, 'GET : défi = 64 caractères hexadécimaux');
    t_ok(preg_match('/\A[0-9a-f]{24}\?expires=\d{10}\z/', (string) ($c['salt'] ?? '')) === 1, 'GET : sel = 24 hexadécimaux aléatoires + ?expires=<horodatage>');
    t_ok(preg_match('/\A[0-9a-f]{64}\z/', (string) ($c['signature'] ?? '')) === 1, 'GET : signature = HMAC-SHA-256 hexadécimal');
    preg_match('/expires=(\d+)/', (string) ($c['salt'] ?? ''), $m);
    $ttl = (int) ($m[1] ?? 0) - time();
    t_ok($ttl >= 290 && $ttl <= 305, "GET : échéance courte dans le sel, environ 300 s (obtenu $ttl s)");
    t_ok(t_solve($c) !== null, 'GET : l\'épreuve est soluble (un nombre entre 0 et maxnumber)');

    t_ok(is_file($keyFile), 'la clé est générée par le serveur à la première utilisation');
    t_eq(t_mode($keyFile), '0600', 'la clé est en 0600');
    $key = trim((string) file_get_contents($keyFile));
    t_ok(preg_match('/\A[0-9a-f]{64}\z/', $key) === 1, 'la clé fait 32 octets aléatoires (64 hexadécimaux)');
    t_eq(preg_match('/(.)\1{7}/', $key), 0, 'la clé ne contient pas de suite de 8 caractères identiques (32 octets tirés, pas complétés)');
    t_eq($c['signature'] ?? null, t_sign($key, (string) ($c['salt'] ?? ''), (string) ($c['challenge'] ?? '')), 'la signature est le HMAC-SHA-256 de « sel + saut de ligne + défi » avec cette clé');

    $c2 = t_json(t_altcha_get($app));
    t_ok(($c2['challenge'] ?? '') !== ($c['challenge'] ?? ''), 'deux GET → deux défis différents');
    t_ok(($c2['salt'] ?? '') !== ($c['salt'] ?? ''), 'deux GET → deux sels différents');
    t_eq(trim((string) file_get_contents($keyFile)), $key, 'la clé ne change pas d\'une requête à l\'autre');
    t_eq(array_values(array_diff(scandir($private) ?: [], ['.', '..'])), ['altcha.key'], 'un GET ne crée que la clé (aucun état par épreuve)');

    t_section('altcha — solution valide (POST, AC-085)');
    $good = t_json(t_altcha_get($app));
    $number = t_solve($good);
    $r = t_altcha_post($app, ['payload' => t_payload($good, (int) $number)]);
    t_eq($r['status'], 200, 'solution exacte → 200');
    t_eq(t_json($r), ['url' => T_DOWNLOAD_URL], 'la réponse ne contient que l\'URL de la Release GitHub du .dmg');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', 'succès : Cache-Control no-store');
    t_ok(!array_key_exists('set-cookie', $r['headers']), 'succès : aucun cookie posé');
    t_ok(is_file($usedFile) && t_mode($usedFile) === '0600', 'le registre des épreuves utilisées est en 0600');
    t_eq(array_map('trim', file($usedFile) ?: []), [$good['challenge'] . ' ' . substr((string) strrchr($good['salt'], '='), 1)], 'le registre ne garde que l\'identifiant (défi haché) et l\'échéance');

    t_section('altcha — refus : solution fausse, signature altérée (AC-085)');
    $fresh = static fn(): array => t_json(t_altcha_get($app));
    $expectRefused = static function (array $r, string $code, string $label): void {
        t_eq([$r['status'], t_json($r)['error'] ?? null], [403, $code], $label);
        t_ok(is_string(t_json($r)['message'] ?? null) && t_json($r)['message'] !== '', $label . ' : message en français pour le client');
        t_ok(!isset(t_json($r)['url']), $label . ' : aucune URL renvoyée');
    };
    $c = $fresh();
    $n = (int) t_solve($c);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n + 1)]), 'solution_invalide', 'nombre faux');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n === 0 ? 1 : 0)]), 'solution_invalide', 'nombre 0 ou 1 faux');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['number' => -1])]), 'solution_invalide', 'nombre négatif');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['number' => 200001])]), 'solution_invalide', 'nombre au-delà de maxnumber');
    $flip = static fn(string $hex): string => ($hex[0] === '0' ? '1' : '0') . substr($hex, 1);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['signature' => $flip($c['signature'])])]), 'solution_invalide', 'signature altérée (un caractère)');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['signature' => str_repeat('0', 64)])]), 'solution_invalide', 'signature nulle');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['signature' => strtoupper($c['signature'])])]), 'solution_invalide', 'signature en majuscules');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['challenge' => $flip($c['challenge'])])]), 'solution_invalide', 'défi altéré');
    // Un attaquant qui rallonge l'échéance recalcule le défi pour que la solution reste « juste » : la signature ne couvre plus ce sel.
    $longSalt = (string) preg_replace('/expires=\d+/', 'expires=' . (time() + 86400), $c['salt']);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['salt' => $longSalt, 'challenge' => hash('sha256', $longSalt . $n)])]), 'solution_invalide', 'échéance rallongée avec un défi recalculé');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['salt' => $longSalt])]), 'solution_invalide', 'échéance rallongée, défi inchangé');
    $forged = t_craft(bin2hex(random_bytes(32)), time() + 120);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($forged, 1234)]), 'solution_invalide', 'épreuve fabriquée avec une autre clé que celle du serveur');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['algorithm' => 'SHA-512'])]), 'solution_invalide', 'algorithme autre que SHA-256');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['algorithm' => 'sha-256'])]), 'solution_invalide', 'algorithme en minuscules');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['salt' => 'court?expires=' . (time() + 60)])]), 'solution_invalide', 'sel de forme inattendue');
    $r = t_altcha_post($app, ['payload' => t_payload($c, $n)]);
    t_eq([$r['status'], t_json($r)['url'] ?? null], [200, T_DOWNLOAD_URL], 'les tentatives refusées ne consomment pas l\'épreuve : la bonne solution passe ensuite');

    t_section('altcha — refus : épreuve expirée (AC-085)');
    $expired = t_craft($key, time() - 1);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($expired, 1234)]), 'epreuve_expiree', 'échéance dépassée d\'une seconde');
    $expiredLong = t_craft($key, time() - 3600);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($expiredLong, 1234)]), 'epreuve_expiree', 'échéance dépassée d\'une heure');
    $atBoundary = t_craft($key, time());
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($atBoundary, 1234)]), 'epreuve_expiree', 'échéance atteinte à la seconde près (refus dès l\'échéance, jamais après)');
    $live = t_craft($key, time() + 120);
    t_eq(t_altcha_post($app, ['payload' => t_payload($live, 1234)])['status'], 200, 'témoin : même fabrication avec une échéance dans 120 s → 200');
    $expiredWrong = t_craft($key, time() - 1);
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($expiredWrong, 99)]), 'solution_invalide', 'expirée ET fausse → refus de solution (l\'échéance n\'est pas dévoilée sans solution valide)');
    t_ok(!str_contains((string) file_get_contents($usedFile), $expired['challenge']), 'une épreuve expirée n\'entre pas dans le registre');

    t_section('altcha — refus : épreuve rejouée (AC-085)');
    $c = $fresh();
    $n = (int) t_solve($c);
    $payload = t_payload($c, $n);
    t_eq(t_altcha_post($app, ['payload' => $payload])['status'], 200, 'première utilisation → 200');
    $expectRefused(t_altcha_post($app, ['payload' => $payload]), 'epreuve_deja_utilisee', 'même solution rejouée');
    $expectRefused(t_altcha_post($app, ['payload' => t_payload($c, $n, ['took' => 999])]), 'epreuve_deja_utilisee', 'même épreuve rejouée avec un autre « took »');
    $expectRefused(t_altcha_post($app, ['payload' => $payload]), 'epreuve_deja_utilisee', 'et toujours refusée à la troisième fois');

    $c = $fresh();
    $payload = t_payload($c, (int) t_solve($c));
    $multi = curl_multi_init();
    $handles = [];
    for ($i = 0; $i < 12; $i++) {
        $curl = curl_init($app . '/altcha.php');
        curl_setopt_array($curl, [CURLOPT_POST => true, CURLOPT_POSTFIELDS => json_encode(['payload' => $payload]), CURLOPT_HTTPHEADER => ['Content-Type: application/json'], CURLOPT_RETURNTRANSFER => true, CURLOPT_TIMEOUT => 30]);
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
    $counts = array_count_values($statuses);
    ksort($counts);
    t_eq($counts, [200 => 1, 403 => 11], '12 envois simultanés de la même solution : un seul 200 (le verrou du registre empêche le double usage)');

    t_section('altcha — registre : verrou, purge des entrées échues, plafond (AC-085)');
    file_put_contents($usedFile, '');
    $c = $fresh();
    $held = fopen($usedFile, 'c+');
    flock($held, LOCK_EX); // le test tient le verrou du registre : une vérification doit attendre
    $curl = curl_init($app . '/altcha.php');
    curl_setopt_array($curl, [CURLOPT_POST => true, CURLOPT_POSTFIELDS => json_encode(['payload' => t_payload($c, (int) t_solve($c))]), CURLOPT_HTTPHEADER => ['Content-Type: application/json'], CURLOPT_RETURNTRANSFER => true, CURLOPT_TIMEOUT => 30]);
    $multi = curl_multi_init();
    curl_multi_add_handle($multi, $curl);
    $deadline = microtime(true) + 0.8;
    do {
        curl_multi_exec($multi, $running);
        curl_multi_select($multi, 0.05);
    } while ($running > 0 && microtime(true) < $deadline);
    t_ok($running > 0, 'verrou du registre tenu ailleurs : la vérification attend (elle ne lit ni n\'écrit sans verrou)');
    flock($held, LOCK_UN);
    fclose($held);
    do {
        $status = curl_multi_exec($multi, $running);
        if ($running > 0) {
            curl_multi_select($multi, 0.1);
        }
    } while ($running > 0 && $status === CURLM_OK);
    t_eq((int) curl_getinfo($curl, CURLINFO_RESPONSE_CODE), 200, 'verrou relâché : la vérification aboutit (200)');
    curl_multi_remove_handle($multi, $curl);
    unset($curl, $multi);
    file_put_contents($usedFile, '');

    $future = time() + 200;
    $stale = [str_repeat('a', 64) . ' ' . (time() - 10), str_repeat('b', 64) . ' ' . (time() - 4000)];
    $kept = str_repeat('c', 64) . ' ' . $future;
    file_put_contents($usedFile, implode("\n", [...$stale, $kept]) . "\n");
    $c = $fresh();
    t_eq(t_altcha_post($app, ['payload' => t_payload($c, (int) t_solve($c))])['status'], 200, 'registre pré-rempli → solution acceptée');
    $lines = array_map('trim', file($usedFile) ?: []);
    t_ok(!in_array($stale[0], $lines, true) && !in_array($stale[1], $lines, true), 'les entrées échues sont purgées');
    t_ok(in_array($kept, $lines, true), 'l\'entrée encore valable est conservée');
    t_eq(count($lines), 2, 'le registre contient l\'entrée conservée et la nouvelle');

    $big = '';
    for ($i = 0; $i < 20000; $i++) {
        $big .= sprintf('%064x', $i) . ' ' . $future . "\n";
    }
    file_put_contents($usedFile, $big);
    $c = $fresh();
    $r = t_altcha_post($app, ['payload' => t_payload($c, (int) t_solve($c))]);
    t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'configuration_manquante'], 'registre plein (20000 entrées valables) → 503 fail-closed');
    t_ok(!isset(t_json($r)['url']), 'registre plein : aucune URL renvoyée');
    file_put_contents($usedFile, '');

    t_section('altcha — corps, méthode, forme de la solution (AC-085)');
    $c = $fresh();
    $n = (int) t_solve($c);
    $good = t_payload($c, $n);
    $badBodies = [
        'pas du json' => ['pas du json', 400, 'corps_invalide'],
        'corps vide' => ['', 400, 'corps_invalide'],
        'objet vide' => ['{}', 400, 'solution_absente'],
        'tableau' => ['[]', 400, 'solution_absente'],
        'charge nulle' => ['{"payload":null}', 400, 'solution_absente'],
        'charge vide' => ['{"payload":""}', 400, 'solution_absente'],
        'charge numérique' => ['{"payload":123}', 400, 'solution_absente'],
        'charge non base64' => ['{"payload":"***pas du base64***"}', 400, 'solution_absente'],
        'base64 d\'un texte' => [json_encode(['payload' => base64_encode('texte')]), 400, 'solution_absente'],
        'base64 d\'un tableau JSON' => [json_encode(['payload' => base64_encode('[1,2]')]), 400, 'solution_absente'],
        'charge de 4097 caractères' => [json_encode(['payload' => str_repeat('A', 4097)]), 400, 'solution_absente'],
        'nombre en texte' => [json_encode(['payload' => t_payload($c, $n, ['number' => (string) $n])]), 400, 'solution_absente'],
        'nombre décimal' => [json_encode(['payload' => t_payload($c, $n, ['number' => $n + 0.5])]), 400, 'solution_absente'],
        'signature absente' => [json_encode(['payload' => base64_encode(json_encode(['algorithm' => 'SHA-256', 'challenge' => $c['challenge'], 'number' => $n, 'salt' => $c['salt']]))]), 400, 'solution_absente'],
        'défi nul' => [json_encode(['payload' => t_payload($c, $n, ['challenge' => null])]), 400, 'solution_absente'],
        'solution exacte mais charge de plus de 4096 caractères' => [json_encode(['payload' => t_payload($c, $n, ['padding' => str_repeat('x', 3200)])]), 400, 'solution_absente'],
    ];
    foreach ($badBodies as $label => [$body, $status, $code]) {
        $r = t_altcha_post($app, $body);
        t_eq([$r['status'], t_json($r)['error'] ?? null], [$status, $code], "$label → $status $code");
    }
    $r = t_altcha_post($app, json_encode(['payload' => str_repeat('A', 9000)]));
    t_eq([$r['status'], t_json($r)['error'] ?? null], [413, 'corps_trop_gros'], 'corps de plus de 8192 octets → 413');
    t_eq(t_altcha_post($app, ['payload' => $good])['status'], 200, 'témoin : la bonne solution passe encore après tous ces refus');

    foreach (['PUT', 'DELETE', 'PATCH', 'OPTIONS'] as $method) {
        $r = t_http($method, $app . '/altcha.php', $method === 'OPTIONS' ? null : '{}');
        t_eq($r['status'], 405, "méthode $method → 405");
        t_eq($r['headers']['allow'] ?? null, 'GET, POST', "méthode $method → en-tête Allow: GET, POST");
    }

    t_section('altcha — erreurs : forme, clé jamais exposée, dossier privé inutilisable');
    $r = t_altcha_post($app, '{}');
    t_eq($r['headers']['content-type'] ?? null, 'application/json; charset=utf-8', 'erreur : Content-Type JSON UTF-8');
    t_eq($r['headers']['cache-control'] ?? null, 'no-store', 'erreur : Cache-Control no-store');
    t_ok(!array_key_exists('x-powered-by', $r['headers']), 'erreur : pas de version de PHP dans X-Powered-By');
    $leaks = 0;
    foreach ($GLOBALS['t_seen'] as $seen) {
        if (str_contains($seen['body'], $key) || str_contains(implode("\n", $seen['headers']), $key) || str_contains($seen['body'], $private)) {
            $leaks++;
        }
    }
    t_eq($leaks, 0, 'sur ' . count($GLOBALS['t_seen']) . ' réponses : ni la clé HMAC ni le chemin du dossier privé n\'apparaissent');

    file_put_contents($keyFile, 'contenu qui n\'est pas une clé');
    $r = t_altcha_get($app);
    $newKey = trim((string) file_get_contents($keyFile));
    t_eq(preg_match('/(.)\1{7}/', $newKey), 0, 'la clé régénérée ne contient pas de suite de 8 caractères identiques');
    t_ok($r['status'] === 200 && preg_match('/\A[0-9a-f]{64}\z/', $newKey) === 1 && $newKey !== $key, 'clé illisible ou tronquée → une nouvelle clé est tirée (jamais de clé faible conservée)');
    t_eq(t_mode($keyFile), '0600', 'la clé régénérée est en 0600');
    chmod($keyFile, 0644);
    t_altcha_get($app);
    t_eq(t_mode($keyFile), '0600', 'une clé valide aux droits trop larges (0644) est ramenée à 0600');
    t_eq(trim((string) file_get_contents($keyFile)), $newKey, 'ramener les droits ne change pas la clé');
    unlink($keyFile);
    t_ok(t_altcha_get($app)['status'] === 200 && is_file($keyFile), 'clé absente → générée à nouveau');
    t_eq(t_mode($keyFile), '0600', 'la clé générée à nouveau est en 0600');

    $blocker = t_tmpdir('locamail-blocker') . '/fichier';
    file_put_contents($blocker, 'x');
    $broken = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $blocker . '/prive']);
    foreach (['GET' => null, 'POST' => json_encode(['payload' => $good])] as $method => $body) {
        $r = t_http($method, $broken . '/altcha.php', $body);
        t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'configuration_manquante'], "dossier privé impossible à créer : $method → 503 fail-closed");
        t_ok(!str_contains($r['body'], $blocker) && !isset(t_json($r)['url']), "dossier privé impossible : $method sans chemin ni URL dans la réponse");
    }

    $keyBlocked = t_tmpdir('locamail-keyblock');
    mkdir($keyBlocked . '/altcha.key'); // un dossier occupe le nom de la clé : elle ne peut ni être lue ni être écrite
    $noKey = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $keyBlocked]);
    $r = t_http('GET', $noKey . '/altcha.php', null, []);
    t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'configuration_manquante'], 'clé impossible à écrire → 503 fail-closed (aucune épreuve émise sans clé)');
    t_ok(!isset(t_json($r)['challenge']) && !str_contains($r['body'], $keyBlocked), 'clé impossible : ni épreuve ni chemin dans la réponse');

    t_section('altcha — protocole contre une réimplémentation indépendante (JavaScript)');
    $node = trim((string) shell_exec('command -v node 2>/dev/null'));
    if ($node === '') {
        t_ok(true, 'node absent : contrôle croisé JavaScript non joué');
    } else {
        $c = t_json(t_altcha_get($app));
        $script = 'const c=JSON.parse(process.argv[1]);const {createHash,createHmac}=require("node:crypto");'
            . 'let n=-1;for(let i=0;i<=c.maxnumber;i++){if(createHash("sha256").update(c.salt+i).digest("hex")===c.challenge){n=i;break;}}'
            . 'const key=process.argv[2];'
            . 'process.stdout.write(JSON.stringify({n,sig:createHmac("sha256",key).update(c.salt+"\n"+c.challenge).digest("hex")}));';
        $out = json_decode((string) shell_exec(escapeshellarg($node) . ' -e ' . escapeshellarg($script) . ' ' . escapeshellarg((string) json_encode($c)) . ' ' . escapeshellarg(trim((string) file_get_contents($keyFile)))), true);
        t_ok(is_array($out) && $out['n'] >= 0, 'JavaScript (crypto de Node) retrouve un nombre solution');
        t_eq($out['sig'] ?? null, $c['signature'], 'JavaScript recalcule la même signature HMAC-SHA-256');
        t_eq(t_altcha_post($app, ['payload' => t_payload($c, (int) ($out['n'] ?? -1))])['status'], 200, 'la solution trouvée par JavaScript est acceptée');
    }

    t_section('altcha — aucune requête sortante, aucune donnée du visiteur (analyse du source)');
    $forbiddenCalls = ['curl_', 'fsockopen', 'stream_socket_client', "file_get_contents('http", 'file_get_contents("http', "fopen('http", 'REMOTE_ADDR', 'HTTP_USER_AGENT', 'HTTP_COOKIE', 'HTTP_X_FORWARDED_FOR', '$_COOKIE', '$_GET', '$_POST', '$_REQUEST', 'getallheaders', 'apache_request_headers', 'setcookie', 'session_start', 'mail(', 'shell_exec', 'exec(', 'system(', 'passthru'];
    $serverKeys = [];
    foreach ([T_ROOT . '/altcha.php', T_ROOT . '/_lib/altcha.php'] as $file) {
        $code = t_code_without_comments($file);
        preg_match_all('/\$_SERVER\s*\[\s*([\'"])([^\'"]+)\1\s*\]/', $code, $matches);
        $serverKeys = array_merge($serverKeys, $matches[2]);
        foreach ($forbiddenCalls as $word) {
            t_ok(!str_contains($code, $word), basename($file) . " ne contient pas $word");
        }
    }
    t_eq(array_values(array_unique($serverKeys)), [], 'altcha.php et _lib/altcha.php ne lisent aucune clé $_SERVER (la méthode passe par common.php)');
    t_eq(preg_match_all('~https?://~', t_code_without_comments(T_ROOT . '/_lib/altcha.php')), 0, '_lib/altcha.php ne contient aucune adresse');
    preg_match_all('~https?://[^\s\'"]+~', t_code_without_comments(T_ROOT . '/altcha.php'), $urls);
    t_eq($urls[0], [T_DOWNLOAD_URL], 'la seule adresse de altcha.php est l\'URL de la Release GitHub (renvoyée au navigateur, jamais appelée)');
}

function t_ping_tests(): void
{
    $private = t_tmpdir('locamail-private');
    $app = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $private]);
    $counter = $private . '/install-count.txt';
    $count = static fn(): ?string => is_file($counter) ? trim((string) file_get_contents($counter)) : null;
    $post = static fn(string $body, array $headers = ['Content-Type: application/json']): array => t_http('POST', $app . '/install-ping.php', $body, $headers);

    t_section('install-ping — contrat d\'origine (REQ-040, REQ-042)');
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

    t_section('install-ping — dossier privé absent (créé par le PHP, LOT-34) ou impossible, compteur en erreur');
    $missingDir = $private . '/n-existe-pas-encore';
    $missing = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $missingDir]);
    $r = t_http('POST', $missing . '/install-ping.php', '{"v":1}', ['Content-Type: application/json']);
    t_eq($r['status'], 204, 'dossier privé absent → créé par le PHP, le ping est compté (204)');
    t_eq(t_mode($missingDir), '0700', 'le dossier privé créé par le ping est en 0700');
    t_eq(trim((string) file_get_contents($missingDir . '/install-count.txt')), '1', 'le premier ping y est compté : le compteur vaut 1');
    $blocker = $private . '/un-fichier';
    file_put_contents($blocker, 'x');
    $impossible = t_start_server(T_ROOT, ['LOCAMAIL_PRIVATE_DIR' => $blocker . '/prive']);
    $r = t_http('POST', $impossible . '/install-ping.php', '{"v":1}', ['Content-Type: application/json']);
    t_eq([$r['status'], t_json($r)['error'] ?? null], [503, 'compteur_non_configure'], 'dossier privé impossible à créer → 503 compteur_non_configure');
    t_ok(!str_contains($r['body'], $blocker), 'dossier privé impossible : aucun chemin dans la réponse');
    unlink($blocker);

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

function t_private_dir_tests(): void
{
    t_section('dossier privé : voisin du dossier du site, créé par le PHP (AC-086)');
    require_once T_ROOT . '/_lib/common.php';

    $dir = t_tmpdir('locamail-cfg');
    putenv('LOCAMAIL_PRIVATE_DIR=' . $dir . '/choisi/');
    t_eq(lm_private_dir(), $dir . '/choisi', 'LOCAMAIL_PRIVATE_DIR est prioritaire (barre finale retirée)');
    putenv('LOCAMAIL_PRIVATE_DIR');
    t_eq(lm_private_dir(), dirname(T_ROOT) . '/locamail-private', 'sans variable : locamail-private est le voisin du dossier du site (_lib/ → dossier du site → son voisin)');
    t_ok(!str_contains(lm_private_dir(), '/_lib'), 'le dossier privé n\'est pas dans le dossier du site');

    putenv('LOCAMAIL_PRIVATE_DIR=' . $dir . '/a/b/prive');
    $created = lm_ensure_private_dir();
    t_eq($created, $dir . '/a/b/prive', 'lm_ensure_private_dir crée le dossier (et ses parents) manquant');
    t_eq(t_mode($dir . '/a/b/prive'), '0700', 'le dossier privé créé est en 0700');
    t_eq(lm_ensure_private_dir(), $dir . '/a/b/prive', 'un dossier déjà présent est réutilisé');
    file_put_contents($dir . '/fichier', 'x');
    putenv('LOCAMAIL_PRIVATE_DIR=' . $dir . '/fichier/sous');
    t_eq(lm_ensure_private_dir(), null, 'impossible à créer (un fichier barre le chemin) → null');
    putenv('LOCAMAIL_PRIVATE_DIR');

    t_section('dossier privé : disposition réelle d\'un compte OVH, sans variable d\'environnement (AC-086)');
    $home = t_tmpdir('locamail-home');
    $site = $home . '/locamail-www';
    mkdir($site . '/_lib', 0755, true);
    foreach (['altcha.php', 'install-ping.php', '_lib/common.php', '_lib/altcha.php'] as $file) {
        copy(T_ROOT . '/' . $file, $site . '/' . $file);
    }
    $app = t_start_server($site, []);
    t_ok(!is_dir($home . '/locamail-private'), 'avant la première requête : aucun dossier privé');
    $r = t_http('GET', $app . '/altcha.php', null, []);
    t_eq($r['status'], 200, 'GET /altcha.php depuis ~/locamail-www/ → 200');
    t_ok(is_dir($home . '/locamail-private'), '~/locamail-private/ est créé par le PHP, à côté de ~/locamail-www/');
    t_eq(t_mode($home . '/locamail-private'), '0700', '~/locamail-private/ est en 0700');
    t_ok(is_file($home . '/locamail-private/altcha.key') && t_mode($home . '/locamail-private/altcha.key') === '0600', 'la clé y est, en 0600');
    t_eq(array_values(array_diff(scandir($home) ?: [], ['.', '..'])), ['locamail-private', 'locamail-www'], 'le compte ne contient que le site et le dossier privé voisin (rien au-dessus)');
    t_eq(array_values(array_diff(scandir($site) ?: [], ['.', '..'])), ['_lib', 'altcha.php', 'install-ping.php'], 'rien n\'est écrit dans le dossier du site (donc rien de servi)');
    $r = t_http('POST', $app . '/install-ping.php', '{"v":1}');
    t_eq($r['status'], 204, 'le compteur utilise le même dossier : POST {"v":1} → 204');
    t_eq(trim((string) file_get_contents($home . '/locamail-private/install-count.txt')), '1', 'le compteur est dans ~/locamail-private/ et vaut 1');
    t_eq(array_values(array_diff(scandir($home . '/locamail-private') ?: [], ['.', '..'])), ['altcha.key', 'install-count.txt'], 'le dossier privé ne contient que la clé et le compteur');

    t_section('URL de téléchargement : constante unique, Release GitHub du dépôt public');
    $code = t_code_without_comments(T_ROOT . '/altcha.php');
    t_eq(preg_match("/const LM_DOWNLOAD_URL = '([^']+)';/", $code, $m), 1, 'altcha.php définit la constante LM_DOWNLOAD_URL');
    t_eq($m[1] ?? null, T_DOWNLOAD_URL, 'la constante vise la dernière Release du dépôt public Peps-Development/locamail-app');
    t_ok(str_starts_with($m[1] ?? '', 'https://github.com/Peps-Development/locamail-app/releases/'), 'l\'adresse est en HTTPS, sur github.com, dans le dépôt public');
}

try {
    t_private_dir_tests();
    t_altcha_tests();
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
