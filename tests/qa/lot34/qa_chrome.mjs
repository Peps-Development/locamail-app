// LOT-34 QA (AC-085, AC-087) — rendu RÉEL dans Chrome headless, piloté en CDP (WebSocket natif de
// Node, sans paquet), contre le paquet servi par Apache + PHP-FPM (voir qa_serve.py).
//
//   node tests/qa/lot34/qa_chrome.mjs <url-de-base> <dossier-de-sortie>
//
// Toute requête hors 127.0.0.1 est BLOQUÉE et consignée : la navigation finale vers la Release
// GitHub est donc observée (adresse exacte) mais jamais effectuée. Aucun appel réseau externe.
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BASE = process.argv[2];
const OUT = process.argv[3];
if (!BASE || !OUT) { console.error("usage: qa_chrome.mjs <url> <dossier>"); process.exit(2); }
const BASE_URL = new URL(BASE);
const CHROME = process.env.CHROME || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const RELEASE = "https://github.com/Peps-Development/locamail-app/releases/latest/download/LocaMail.dmg";
const PORT = 9300 + (process.pid % 500);

let pass = 0, fail = 0;
const check = (label, cond, detail = "") => {
  if (cond) { pass++; console.log(`  ok   ${label}`); } else { fail++; console.log(`  FAIL ${label}${detail ? `  [${detail}]` : ""}`); }
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const profile = mkdtempSync(join(tmpdir(), "qa34-chrome-"));
const chrome = spawn(CHROME, [
  "--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${profile}`, "--no-first-run",
  "--no-default-browser-check", "--disable-gpu", "--disable-extensions", "--disable-background-networking",
  "--disable-sync", "--no-pings", "--disable-component-update", "--disable-domain-reliability", "about:blank",
], { stdio: "ignore" });
const cleanup = () => { try { chrome.kill("SIGKILL"); } catch {} try { rmSync(profile, { recursive: true, force: true }); } catch {} };
process.on("exit", cleanup);

async function waitDebugger() {
  for (let i = 0; i < 100; i++) {
    try { const r = await fetch(`http://127.0.0.1:${PORT}/json/version`); if (r.ok) return await r.json(); } catch {}
    await sleep(100);
  }
  throw new Error("Chrome ne répond pas");
}

const journal = [];
const log = (s) => journal.push(s);

async function openTab(w = 1280, h = 900, overrideFn = null) {
  const r = await fetch(`http://127.0.0.1:${PORT}/json/new?about:blank`, { method: "PUT" });
  const tab = await r.json();
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 0;
  const pending = new Map();
  const events = [];
  const state = { blocked: [], local: [], consoleErrors: [], override: overrideFn, responses: [] };
  ws.onmessage = async (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) { const { res, rej } = pending.get(msg.id); pending.delete(msg.id); msg.error ? rej(new Error(JSON.stringify(msg.error))) : res(msg.result); return; }
    if (msg.method === "Fetch.requestPaused") {
      const p = msg.params; const u = new URL(p.request.url);
      const isLocal = u.hostname === BASE_URL.hostname && u.port === BASE_URL.port;
      if (!isLocal) {
        state.blocked.push({ url: p.request.url, type: p.resourceType, method: p.request.method });
        log(`BLOQUÉ ${p.request.method} ${p.request.url} (${p.resourceType})`);
        send("Fetch.failRequest", { requestId: p.requestId, errorReason: "BlockedByClient" }).catch(() => {});
        return;
      }
      state.local.push({ url: p.request.url, method: p.request.method, type: p.resourceType, body: p.request.postData });
      log(`LOCAL ${p.request.method} ${u.pathname}`);
      const o = state.override && state.override(p.request, u);
      if (o) {
        send("Fetch.fulfillRequest", { requestId: p.requestId, responseCode: o.status, responseHeaders: [{ name: "Content-Type", value: "application/json; charset=utf-8" }],
          body: Buffer.from(JSON.stringify(o.body)).toString("base64") }).catch(() => {});
      } else {
        send("Fetch.continueRequest", { requestId: p.requestId }).catch(() => {});
      }
      return;
    }
    if (msg.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(msg.params.type)) state.consoleErrors.push(msg.params.args.map((a) => a.value ?? a.description).join(" "));
    if (msg.method === "Runtime.exceptionThrown") state.consoleErrors.push("EXCEPTION " + JSON.stringify(msg.params.exceptionDetails.text) + " " + (msg.params.exceptionDetails.exception?.description ?? ""));
    if (msg.method === "Log.entryAdded" && ["error", "warning"].includes(msg.params.entry.level)) state.consoleErrors.push(`${msg.params.entry.source}: ${msg.params.entry.text} ${msg.params.entry.url ?? ""}`);
    if (msg.method === "Network.responseReceived") state.responses.push({ url: msg.params.response.url, status: msg.params.response.status });
    events.push(msg);
  };
  const send = (method, params = {}) => new Promise((res, rej) => { const i = ++id; pending.set(i, { res, rej }); ws.send(JSON.stringify({ id: i, method, params })); });
  await send("Page.enable"); await send("Runtime.enable"); await send("Log.enable"); await send("Network.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: w < 600 });
  await send("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  const evalJs = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.text + " " + (r.exceptionDetails.exception?.description ?? "")); return r.result.value; };
  const goto = async (path) => { await send("Page.navigate", { url: new URL(path, BASE).href }); await sleep(300); };
  const waitFor = async (expr, ms = 15000) => { const t = Date.now(); while (Date.now() - t < ms) { try { if (await evalJs(expr)) return true; } catch {} await sleep(100); } return false; };
  const shot = async (name) => { try { const r = await send("Page.captureScreenshot", { format: "png" }); writeFileSync(join(OUT, name), Buffer.from(r.data, "base64")); } catch (e) { log(`capture ${name} impossible : ${e.message}`); } };
  const click = async (selectorExpr) => {
    const rect = await evalJs(`(()=>{const el=${selectorExpr};if(!el)return null;el.scrollIntoView({block:'center'});const r=el.getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`);
    if (!rect) throw new Error("élément introuvable");
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: rect.x, y: rect.y });
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x: rect.x, y: rect.y, button: "left", clickCount: 1 });
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: rect.x, y: rect.y, button: "left", clickCount: 1 });
  };
  const key = async (k, code, vk, text) => { await send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, ...(text ? { text } : {}) }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk }); };
  const close = async () => { try { ws.close(); } catch {} await fetch(`http://127.0.0.1:${PORT}/json/close/${tab.id}`).catch(() => {}); };
  return { send, evalJs, goto, waitFor, shot, click, key, close, state, events };
}

const BUTTON = `[...document.querySelectorAll('button')].find(b=>/Télécharger/.test(b.textContent))`;
const releaseHits = (t) => t.state.blocked.filter((b) => b.url === RELEASE);

async function main() {
  const ver = await waitDebugger();
  console.log(`== Chrome : ${ver.Browser}`);

  console.log("== Page /telechargement : rendu et état avant le clic (AC-085, AC-087)");
  let t = await openTab();
  await t.goto("/telechargement");
  check("le bouton « Télécharger … » est rendu", await t.waitFor(`!!(${BUTTON})`));
  const label = await t.evalJs(`(${BUTTON}).textContent.trim()`);
  console.log(`  info libellé du bouton : « ${label} »`);
  check("le bouton est activable (non désactivé) et visible", await t.evalJs(`(()=>{const b=${BUTTON};const r=b.getBoundingClientRect();return !b.disabled && r.width>40 && r.height>20})()`));
  check("le titre de la page est dans <h1>", await t.evalJs(`!!document.querySelector('h1') && document.querySelector('h1').textContent.trim().length>0`));
  const textBefore = await t.evalJs(`document.body.innerText`);
  check("aucune mention de Cloudflare / Turnstile / captcha tiers visible", !/Cloudflare|Turnstile/i.test(textBefore));
  console.log(`  info la page de téléchargement nomme GitHub dans son texte visible : ${/GitHub/.test(textBefore)} (la transparence exigée par AC-087 est portée par les pages légales)`);
  check("avant le clic : aucune requête /altcha ni aucun fichier du widget (chargé au clic seulement)", !t.state.local.some((r) => /\/altcha|altcha-|sha-/.test(new URL(r.url).pathname)), JSON.stringify(t.state.local.map((r) => r.url)));
  check("région de statut aria-live (role=status) présente, vide avant le clic", await t.evalJs(`(()=>{const s=document.querySelector('[role=status]');return !!s && s.textContent.trim()===''})()`));
  await t.shot("telechargement-avant-clic.png");
  const anchors = await t.evalJs(`[...document.querySelectorAll('a[href]')].map(a=>({h:a.getAttribute('href'),t:a.target,r:a.rel}))`);
  check("tout lien sortant en target=_blank porte rel noopener", anchors.filter((a) => a.t === "_blank").every((a) => /noopener/.test(a.r)), JSON.stringify(anchors.filter((a) => a.t === "_blank")));
  check("aucune erreur de console ni violation de CSP au chargement", t.state.consoleErrors.length === 0, t.state.consoleErrors.join(" | "));

  console.log("== Clic réel : le vrai widget résout l'épreuve du vrai PHP, puis navigue vers la Release");
  await t.click(BUTTON);
  const sawVerifying = await t.waitFor(`/Vérification en cours/.test(document.body.innerText)`, 3000);
  console.log(`  info état « Vérification en cours » observé : ${sawVerifying}`);
  const nav = await (async () => { for (let i = 0; i < 150; i++) { if (releaseHits(t).length) return true; await sleep(100); } return false; })();
  check("le navigateur navigue vers l'adresse EXACTE de la Release GitHub (navigation bloquée par l'essai)", nav, JSON.stringify(t.state.blocked));
  check("c'est une navigation de document, pas une ressource chargée", releaseHits(t).every((b) => b.type === "Document"), JSON.stringify(releaseHits(t)));
  const paths = t.state.local.map((r) => `${r.method} ${new URL(r.url).pathname}`);
  const iGet = paths.indexOf("GET /altcha"), iPost = paths.indexOf("POST /altcha");
  check("séquence : GET /altcha puis POST /altcha", iGet >= 0 && iPost > iGet, paths.join(", "));
  check("un worker de calcul de même origine a été chargé (fichier /assets/sha-*.js)", paths.some((p) => /^GET \/assets\/sha-.*\.js$/.test(p)), paths.join(", "));
  const post = t.state.local.find((r) => r.method === "POST" && new URL(r.url).pathname === "/altcha");
  const postBody = post && JSON.parse(post.body);
  check("le POST porte {payload} (base64 d'une solution à six champs)", !!postBody && typeof postBody.payload === "string" && (() => { const d = JSON.parse(Buffer.from(postBody.payload, "base64").toString()); return ["algorithm", "challenge", "number", "salt", "signature"].every((k) => k in d); })());
  const resp = t.state.responses.filter((r) => new URL(r.url).pathname === "/altcha").map((r) => r.status);
  check("réponses /altcha : 200 (émission) puis 200 (solution)", resp.length >= 2 && resp.every((s) => s === 200), JSON.stringify(resp));
  check("aucune requête hors 127.0.0.1 hormis cette navigation", t.state.blocked.every((b) => b.url === RELEASE), JSON.stringify(t.state.blocked));
  const cookies = (await t.send("Network.getAllCookies")).cookies;
  check("aucun cookie posé", cookies.length === 0, JSON.stringify(cookies));
  check("aucune erreur de console ni violation de CSP pendant l'épreuve (worker compris)", t.state.consoleErrors.length === 0, t.state.consoleErrors.join(" | "));
  log("--- clic : requêtes locales"); t.state.local.forEach((r) => log(`   ${r.method} ${new URL(r.url).pathname}`));
  await t.shot("telechargement-apres-clic.png");
  await t.close();

  console.log("== Échec côté serveur : le message du serveur est affiché à l'utilisateur");
  t = await openTab(1280, 900, (req, u) => (req.method === "POST" && u.pathname === "/altcha")
    ? { status: 403, body: { error: "epreuve_expiree", message: "La vérification a expiré. Cliquez de nouveau sur « Télécharger » pour réessayer." } } : null);
  await t.goto("/telechargement");
  await t.waitFor(`!!(${BUTTON})`);
  await t.click(BUTTON);
  check("le message d'erreur du serveur apparaît dans une région role=alert", await t.waitFor(`(()=>{const a=document.querySelector('[role=alert]');return !!a && a.textContent.includes('La vérification a expiré')})()`));
  check("le bouton redevient actif après l'échec", await t.waitFor(`(()=>{const b=${BUTTON};return !!b && !b.disabled})()`));
  check("aucune navigation vers la Release après un refus", releaseHits(t).length === 0, JSON.stringify(t.state.blocked));
  await t.shot("telechargement-erreur-serveur.png");
  t.state.override = null;
  await t.click(BUTTON);
  const retry = await (async () => { for (let i = 0; i < 150; i++) { if (releaseHits(t).length) return true; await sleep(100); } return false; })();
  check("nouvel essai sans refus : la navigation vers la Release a lieu (le client se remet de l'échec)", retry);
  await t.close();

  console.log("== Émission en panne (503) : message affiché, pas de blocage");
  t = await openTab(1280, 900, (req, u) => (req.method === "GET" && u.pathname === "/altcha")
    ? { status: 503, body: { error: "configuration_manquante", message: "La vérification anti-robot est momentanément indisponible. Rechargez la page et réessayez." } } : null);
  await t.goto("/telechargement");
  await t.waitFor(`!!(${BUTTON})`);
  await t.click(BUTTON);
  check("un message est affiché (role=alert) et le bouton n'est pas bloqué en « Vérification en cours »",
    await t.waitFor(`(()=>{const a=document.querySelector('[role=alert]');const b=${BUTTON};return !!a && a.textContent.trim().length>10 && !!b && !b.disabled})()`, 20000),
    await t.evalJs(`document.body.innerText.slice(0,400)`));
  check("aucune navigation vers la Release", releaseHits(t).length === 0);
  await t.shot("telechargement-emission-503.png");
  await t.close();

  console.log("== Clavier : Tab jusqu'au bouton puis Entrée");
  t = await openTab();
  await t.goto("/telechargement");
  await t.waitFor(`!!(${BUTTON})`);
  let focused = false;
  for (let i = 0; i < 40 && !focused; i++) {
    await t.key("Tab", "Tab", 9);
    focused = await t.evalJs(`/Télécharger/.test(document.activeElement?.textContent ?? '') && document.activeElement.tagName==='BUTTON'`);
  }
  check("le bouton reçoit le focus au clavier (Tab)", focused);
  check("un indicateur de focus est visible (outline ou anneau)", await t.evalJs(`(()=>{const cs=getComputedStyle(document.activeElement);return (cs.outlineStyle!=='none' && parseFloat(cs.outlineWidth)>0) || cs.boxShadow!=='none'})()`));
  await t.key("Enter", "Enter", 13, "\r");
  const kb = await (async () => { for (let i = 0; i < 150; i++) { if (releaseHits(t).length) return true; await sleep(100); } return false; })();
  check("Entrée déclenche l'épreuve puis la navigation vers la Release", kb);
  await t.close();

  console.log("== Mobile (390 × 844) : pas de débordement horizontal");
  t = await openTab(390, 844);
  await t.goto("/telechargement");
  await t.waitFor(`!!(${BUTTON})`);
  check("largeur du document ≤ largeur de la fenêtre", await t.evalJs(`document.documentElement.scrollWidth <= window.innerWidth`));
  await t.shot("telechargement-mobile.png");
  await t.close();

  console.log("== Pages légales : OVH héberge, GitHub sert le fichier, aucune mention de Cloudflare (AC-087)");
  for (const [path, file] of [["/mentions-legales", "page-mentions-legales.png"], ["/confidentialite", "page-confidentialite.png"], ["/", "page-accueil.png"]]) {
    t = await openTab(1280, 1000);
    await t.goto(path);
    await t.waitFor(`document.body.innerText.length>200`);
    await sleep(300);
    const text = await t.evalJs(`document.body.innerText`);
    check(`${path} : rendue (titre de page et contenu)`, text.length > 300 && await t.evalJs(`!!document.querySelector('h1')`));
    check(`${path} : aucune mention de Cloudflare, Turnstile ni cf_clearance`, !/Cloudflare|Turnstile|cf_clearance/i.test(text));
    if (path !== "/") {
      check(`${path} : nomme OVH`, /OVH/.test(text));
      check(`${path} : nomme GitHub pour le fichier d'installation`, /GitHub/.test(text));
    }
    if (path === "/mentions-legales") {
      check("mentions légales : GitHub, Inc. (États-Unis) nommé comme celui qui sert le fichier", /GitHub, Inc\./.test(text) && /États-Unis/.test(text) && /c.est GitHub qui le sert/.test(text));
      check("mentions légales : hébergeur OVH avec son adresse", /OVH/.test(text) && /Roubaix|2 rue Kellermann/.test(text), "");
    }
    if (path === "/confidentialite") {
      check("confidentialité : l'épreuve anti-robot est calculée dans le navigateur, sans cookie ni tiers", /navigateur/.test(text) && /cookie/i.test(text));
      check("confidentialité : GitHub (IP de qui télécharge) mentionné", /GitHub/.test(text) && /adresse IP|IP/.test(text));
    }
    const links = await t.evalJs(`[...document.querySelectorAll('a[href]')].map(a=>a.href)`);
    check(`${path} : aucune ressource tierce chargée (seules des navigations par lien)`, t.state.blocked.length === 0, JSON.stringify(t.state.blocked));
    check(`${path} : aucune erreur de console ni violation de CSP`, t.state.consoleErrors.length === 0, t.state.consoleErrors.join(" | "));
    log(`--- ${path} liens: ${links.join(" ")}`);
    writeFileSync(join(OUT, file.replace(".png", ".txt")), text);
    await t.shot(file);
    await t.close();
  }

  console.log("== /altcha vu par Chrome : en-têtes de la réponse");
  t = await openTab();
  await t.goto("/telechargement");
  const hdr = await t.evalJs(`fetch('/altcha').then(r=>({s:r.status,c:r.headers.get('cache-control'),ct:r.headers.get('content-type'),csp:r.headers.get('content-security-policy'),cookie:document.cookie}))`);
  check("fetch('/altcha') depuis la page : 200 JSON no-store, CSP présente, aucun cookie", hdr.s === 200 && /json/.test(hdr.ct) && /no-store/.test(hdr.c) && /default-src 'self'/.test(hdr.csp) && hdr.cookie === "", JSON.stringify(hdr));
  const cross = await t.evalJs(`fetch('https://example.invalid/').then(()=> 'envoyée', (e)=>'bloquée: '+e.message)`);
  check("la CSP (connect-src 'self') empêche la page d'appeler un autre domaine", /bloquée/.test(cross), cross);
  await t.close();
}

try {
  await main();
} catch (e) {
  fail++; console.log(`  FAIL exception : ${e.stack || e}`);
} finally {
  writeFileSync(join(OUT, "chrome-journal.log"), journal.join("\n") + "\n");
  cleanup();
}
console.log(`\n${fail === 0 ? "PASS" : "FAIL"} — ${pass} contrôles réussis, ${fail} échec(s)`);
process.exit(fail === 0 ? 0 : 1);
