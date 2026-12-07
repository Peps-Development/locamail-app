/**
 * Séparation stricte des données site / mails (REQ-042, AC-V2-063, AC-V2-071,
 * AC-V2-072) : garde-fou statique de la recette bêta (LOT-V2-19, qa).
 *
 * Chaque assertion vient de la règle de la SPEC-V2 (« les seules destinations
 * réseau app→réseau sont l'API Gmail et le téléchargement du modèle, plus le
 * comptage anonyme opt-in » ; « le site ne reçoit jamais de contenu de mail »),
 * pas de ce que le code fait aujourd'hui. Ajouter une destination, un client
 * HTTP ou un champ de saisie fait échouer ce test : il faut alors rouvrir
 * l'audit de séparation (`outputs/quality-gates/recette-v2-beta.md`) avant de
 * l'élargir ici.
 *
 * Limite assumée : analyse de texte du code source, pas de capture réseau. Le
 * trafic propre au binaire Ollama embarqué n'est pas couvert (voir la recette).
 */
// @vitest-environment node
import { readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

const root = path.resolve(__dirname, "../..");

function walk(dir: string, keep: (file: string) => boolean): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "target") continue;
      out.push(...walk(full, keep));
    } else if (keep(full)) {
      out.push(full);
    }
  }
  return out;
}

/** Code Rust de production : tout ce qui précède le premier `#[cfg(test)]`, commentaires retirés. */
function rustProduction(file: string): string {
  const text = readFileSync(file, "utf8");
  const cut = text.indexOf("#[cfg(test)]");
  const prod = cut === -1 ? text : text.slice(0, cut);
  return prod
    .split("\n")
    .filter((line) => !/^\s*(\/\/|\*|\/\*)/.test(line))
    .join("\n");
}

const rustFiles = walk(path.join(root, "src-tauri/src"), (f) => f.endsWith(".rs")).filter(
  (f) => !f.includes(`${path.sep}testkit${path.sep}`),
);
const rel = (f: string) => path.relative(root, f);

/** Hôtes que le code de production de l'app peut nommer (sources : SPEC-V2 §6.2, REQ-042). */
const ALLOWED_HOSTS = new Set([
  "gmail.googleapis.com", // API Gmail
  "accounts.google.com", // consentement OAuth (ouvert dans le navigateur)
  "oauth2.googleapis.com", // échange et révocation du jeton
  "openidconnect.googleapis.com", // adresse du compte connecté
  "www.googleapis.com", // identifiants de scope (pas un appel)
  "mail.google.com", // scope interdit, listé pour être refusé
  "huggingface.co", // téléchargement du modèle (repli)
  "hf.co",
  "locamail.fr", // comptage anonyme opt-in + lien de la politique
]);

describe("REQ-042 : destinations réseau de l'app (AC-V2-072)", () => {
  it("le code Rust de production ne nomme que des hôtes de la liste autorisée", () => {
    const found = new Map<string, string[]>();
    for (const file of rustFiles) {
      for (const m of rustProduction(file).matchAll(/https?:\/\/([a-z0-9.-]+)/gi)) {
        const host = m[1].toLowerCase();
        if (host === "127.0.0.1" || host === "localhost") continue;
        found.set(host, [...(found.get(host) ?? []), rel(file)]);
      }
    }
    const unexpected = [...found.keys()].filter((h) => !ALLOWED_HOSTS.has(h));
    expect(unexpected, `hôte(s) hors liste : ${unexpected.map((h) => `${h} (${found.get(h)})`)}`).toEqual([]);
  });

  it("seuls cinq modules de production construisent un client HTTP", () => {
    const withClient = rustFiles
      .filter((f) => /reqwest::Client::builder|reqwest::Client::new/.test(rustProduction(f)))
      .map((f) => rel(f).split(path.sep).join("/"))
      .sort();
    expect(withClient).toEqual([
      "src-tauri/src/download.rs", // modèle : repli Hugging Face, hôtes restreints
      "src-tauri/src/engine/client.rs", // Ollama, loopback, sans proxy
      "src-tauri/src/gmail_client.rs", // API Gmail
      "src-tauri/src/install_ping.rs", // comptage anonyme opt-in
      "src-tauri/src/oauth/mod.rs", // connexion Google
    ]);
  });

  it("le comptage d'installation n'envoie que {\"v\":1}, sans autre champ", () => {
    const src = rustProduction(path.join(root, "src-tauri/src/install_ping.rs"));
    const body = src.match(/struct InstallPingPayload \{([^}]*)\}/);
    expect(body, "InstallPingPayload introuvable").not.toBeNull();
    const fields = body![1].split("\n").filter((l) => /^\s*(pub\s+)?[a-z_]+\s*:/.test(l));
    expect(fields).toHaveLength(1);
    expect(fields[0]).toMatch(/\bv\s*:\s*u8/);
    expect(src).toMatch(/const PAYLOAD: InstallPingPayload = InstallPingPayload \{ v: 1 \}/);
    // Un seul appel sortant dans ce module, et il envoie la constante.
    expect(src.match(/\.json\(/g)).toHaveLength(1);
    expect(src).toContain(".json(&PAYLOAD)");
  });

  it("le moteur local ne passe jamais par un proxy et ne vise que la boucle locale", () => {
    const src = rustProduction(path.join(root, "src-tauri/src/engine/client.rs"));
    expect(src).toContain(".no_proxy()");
    const env = rustProduction(path.join(root, "src-tauri/src/engine/process.rs"));
    expect(env).toMatch(/OLLAMA_HOST.*127\.0\.0\.1/);
  });

  it("le repli de téléchargement refuse tout hôte hors Hugging Face", () => {
    const src = rustProduction(path.join(root, "src-tauri/src/download.rs"));
    expect(src).toMatch(/\["huggingface\.co", "hf\.co"\]/);
    expect(src).toContain("Policy::custom");
  });
});

describe("REQ-042 : la fenêtre de l'app n'a aucune sortie réseau propre", () => {
  const conf = JSON.parse(readFileSync(path.join(root, "src-tauri/tauri.conf.json"), "utf8"));

  it("la CSP de production n'autorise aucun hôte distant en connect-src", () => {
    const csp: string = conf.app.security.csp;
    const connect = csp.split(";").find((d) => d.trim().startsWith("connect-src")) ?? "";
    expect(connect).not.toBe("");
    expect(connect).not.toMatch(/https?:\/\/(?!ipc\.localhost)/);
    expect(connect).not.toContain("*");
  });

  it("la capability de la fenêtre n'ouvre aucun plugin réseau, shell ni fichier", () => {
    const dir = path.join(root, "src-tauri/capabilities");
    for (const f of readdirSync(dir).filter((n) => n.endsWith(".json"))) {
      const cap = JSON.parse(readFileSync(path.join(dir, f), "utf8"));
      for (const perm of cap.permissions as string[]) {
        expect(perm, `${f} : ${perm}`).not.toMatch(/^(http|shell|fs|opener|websocket|upload|dialog)[:-]/);
      }
    }
  });

  it("le code du front (hors tests) n'appelle aucun réseau", () => {
    const files = walk(path.join(root, "src"), (f) => /\.(tsx?|html)$/.test(f) && !/\.test\.tsx?$/.test(f)).filter(
      (f) => !f.includes(`${path.sep}test${path.sep}`),
    );
    const offenders = files.filter((f) =>
      /\bfetch\s*\(|XMLHttpRequest|sendBeacon|new WebSocket|new EventSource|https?:\/\//.test(
        readFileSync(f, "utf8")
          .split("\n")
          .filter((l) => !/^\s*(\/\/|\*|\/\*)/.test(l))
          .join("\n"),
      ),
    );
    expect(offenders.map(rel)).toEqual([]);
  });
});

describe("REQ-042 : le site ne peut recevoir aucun contenu de mail (AC-V2-063, AC-V2-071)", () => {
  const siteSrc = walk(path.join(root, "site/src"), (f) => /\.tsx?$/.test(f) && !/\.test\.tsx?$/.test(f)).filter(
    (f) => !f.includes(`${path.sep}test${path.sep}`),
  );

  it("aucun composant du site ne contient de champ de saisie ni de formulaire", () => {
    const offenders = siteSrc.filter((f) => /<(input|textarea|select|form)\b/i.test(readFileSync(f, "utf8")));
    expect(offenders.map(rel)).toEqual([]);
  });

  it("le site n'importe rien du code de l'app (aucun magasin partagé)", () => {
    const offenders = siteSrc.filter((f) => /from\s+["'](\.\.\/)+(src|src-tauri)\//.test(readFileSync(f, "utf8")));
    expect(offenders.map(rel)).toEqual([]);
  });

  it("le site n'émet de requête que vers sa propre épreuve /altcha", () => {
    const callers = siteSrc
      .filter((f) => /\bfetch\s*\(/.test(readFileSync(f, "utf8")))
      .map((f) => rel(f).split(path.sep).join("/"));
    expect(callers).toEqual(["site/src/download/useGatedDownload.ts"]);
    const config = readFileSync(path.join(root, "site/src/download/altchaConfig.ts"), "utf8");
    expect(config).toMatch(/ALTCHA_ENDPOINT\s*=\s*"\/altcha"/);
  });

  it("les scripts PHP ne lisent ni IP, ni en-tête, ni cookie, et n'appellent aucun réseau", () => {
    const phpFiles = [
      ...walk(path.join(root, "site/php"), (f) => f.endsWith(".php")).filter(
        (f) => !f.includes(`${path.sep}tests${path.sep}`),
      ),
    ];
    expect(phpFiles.length).toBeGreaterThanOrEqual(4);
    for (const file of phpFiles) {
      // Code seul : la doc de tête cite justement ce que le script ne lit pas.
      const code = readFileSync(file, "utf8")
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .replace(/^\s*(\/\/|#).*$/gm, "");
      expect(code, rel(file)).not.toMatch(
        /REMOTE_ADDR|HTTP_[A-Z_]+|X_FORWARDED|_COOKIE|getallheaders|apache_request_headers|curl_init|fsockopen|stream_socket_client/,
      );
      expect(code, rel(file)).not.toMatch(/(file_get_contents|fopen|copy|file)\(\s*['"]https?:/);
      // Seule variable serveur lue : la méthode HTTP.
      const server = [...code.matchAll(/\$_SERVER\[\s*'([A-Z_]+)'\s*\]/g)].map((m) => m[1]);
      expect(new Set(server), rel(file)).toEqual(server.length ? new Set(["REQUEST_METHOD"]) : new Set());
    }
  });

  it("le ping n'accepte que le corps {\"v\":1} ; l'épreuve n'envoie que l'adresse de la Release", () => {
    const ping = readFileSync(path.join(root, "site/php/install-ping.php"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    expect(ping).toMatch(/count\(\$fields\) !== 1 \|\| !array_key_exists\('v', \$fields\)/);
    expect(ping).toMatch(/\$fields\['v'\] === 1/);
    const altcha = readFileSync(path.join(root, "site/php/altcha.php"), "utf8");
    const hosts = [...altcha.matchAll(/https?:\/\/([a-z0-9.-]+)/gi)].map((m) => m[1]);
    expect(new Set(hosts)).toEqual(new Set(["github.com"]));
  });
});
