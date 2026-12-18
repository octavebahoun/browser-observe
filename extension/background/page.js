// background/page.js — relais vers les content scripts de l'onglet :
// vérification (ping) et réinjection, snapshot pour observe, actions
// DOM. Après un geste qui peut naviguer (clic, Entrée), attend que la
// nouvelle page soit prête et le signale (navigated, url).

var BO_CONTENT_FILES = [
  "content/names.js", "content/collect.js", "content/act.js", "content/act_extra.js", "content/marker.js", "content.js",
];

async function boPing(tabId) {
  try {
    const r = await chrome.tabs.sendMessage(tabId, { type: "ping" }, { frameId: 0 });
    return !!(r && r.pong);
  } catch (e) {
    return false;
  }
}

// Content scripts présents ? Sinon les injecter (onglet ouvert avant
// l'extension, extension rechargée, page encore en chargement).
async function boEnsureContent(tabId) {
  if (await boPing(tabId)) return true;
  const t = await chrome.tabs.get(tabId);
  if (t.status !== "complete") await boWaitComplete(tabId, 15000);
  if (await boPing(tabId)) return true;
  await chrome.scripting.executeScript({ target: { tabId, frameIds: [0] }, files: BO_CONTENT_FILES });
  if (await boPing(tabId)) return true;
  throw new Error("content scripts injoignables sur cette page");
}

function boIsMissingReceiver(e) {
  return /Receiving end does not exist|Could not establish connection/i.test(e.message || "");
}

async function boSendToPage(tabId, msg) {
  try {
    return await chrome.tabs.sendMessage(tabId, msg, { frameId: 0 });
  } catch (e) {
    if (!boIsMissingReceiver(e)) throw e;
    await boEnsureContent(tabId);
    return chrome.tabs.sendMessage(tabId, msg, { frameId: 0 });
  }
}

function boCheckUrl(tab) {
  const u = tab.url || "";
  if (/^(chrome|edge|about|devtools|chrome-extension|view-source):/i.test(u) && u !== "about:blank") {
    throw new Error("page interne (" + u.split("?")[0] + ") : DOM inaccessible aux extensions");
  }
  if (/^https:\/\/chromewebstore\.google\.com/.test(u)) throw new Error("Chrome Web Store : DOM protégé");
}

async function boSnapshot(cmd) {
  let tab = await boTargetTab(cmd);
  boCheckUrl(tab);
  if (tab.status !== "complete") tab = await boWaitComplete(tab.id, 15000);
  await boEnsureContent(tab.id);
  const r = await boSendToPage(tab.id, { type: "observe", scope: cmd.scope });
  if (!r || !r.page) return { ok: false, error: "aucun snapshot reçu de la page" };
  r.page.tab_id = tab.id; // identité d'onglet pour le diff d'observe (hôte Rust)
  return { ok: true, page: r.page, tab: boTabInfo(tab) };
}

var BO_MAY_NAVIGATE = new Set(["click", "press", "doubleClick", "clickAt", "select", "check"]);

async function boPageAction(cmd, msg) {
  const tab = await boTargetTab(cmd);
  boCheckUrl(tab);
  const before = tab.url;
  let res;
  try {
    res = await boSendToPage(tab.id, msg);
  } catch (e) {
    // La page est partie pendant l'action (lien suivi, formulaire soumis).
    if (BO_MAY_NAVIGATE.has(cmd.action) && /port closed|back\/forward cache|frame (was )?removed|context invalidated/i.test(e.message)) {
      res = { ok: true, action: cmd.action, note: "la page a changé pendant l'action" };
    } else {
      throw e;
    }
  }
  if (res && res.ok && BO_MAY_NAVIGATE.has(cmd.action)) {
    await boSleep(250);
    let t = await chrome.tabs.get(tab.id);
    if (t.status === "loading" || t.url !== before) {
      t = await boWaitComplete(tab.id, cmd.timeout || 20000);
      await boEnsureContent(tab.id).catch(() => false);
      res.navigated = true;
      res.url = t.url;
      res.title = t.title;
    }
  }
  return res || { ok: false, action: cmd.action, error: "réponse vide de la page" };
}
