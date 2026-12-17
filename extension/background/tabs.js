// background/tabs.js — actions d'onglet (chrome.tabs) pour le pont :
// navigation avec attente du chargement, onglets, capture, URL/titre.
// Après chaque navigation, les content scripts sont vérifiés (et
// réinjectés si besoin) : la commande suivante ne court plus après la page.

function boTabInfo(t) {
  return { id: t.id, index: t.index, windowId: t.windowId, url: t.url || t.pendingUrl || "", title: t.title || "", active: t.active, status: t.status };
}

async function boTargetTab(cmd) {
  if (typeof cmd.tabId === "number") return chrome.tabs.get(cmd.tabId);
  let [t] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!t) [t] = await chrome.tabs.query({ active: true });
  if (!t) throw new Error("aucun onglet actif");
  return t;
}

function boSleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

// Attend status "complete" (sondage, robuste aux événements manqués).
async function boWaitComplete(tabId, timeout) {
  const end = Date.now() + (timeout || 15000);
  while (Date.now() < end) {
    const t = await chrome.tabs.get(tabId);
    if (t.status === "complete") return t;
    await boSleep(100);
  }
  return chrome.tabs.get(tabId);
}

// Déclenche une navigation et attend sa fin. Une navigation dans le même
// document (ancre, pushState) ne passe jamais par "loading" : elle est
// considérée finie après 700 ms sans chargement.
function boNavigate(tabId, trigger, timeout) {
  return new Promise((resolve, reject) => {
    let sawLoading = false;
    let done = false;
    let quiet = null;
    const finish = (r) => {
      if (done) return;
      done = true;
      chrome.tabs.onUpdated.removeListener(onUpd);
      clearTimeout(guard);
      clearTimeout(quiet);
      resolve(r);
    };
    const onUpd = (id, info) => {
      if (id !== tabId) return;
      if (info.status === "loading") sawLoading = true;
      if (info.status === "complete" && sawLoading) finish({ loaded: true });
    };
    chrome.tabs.onUpdated.addListener(onUpd);
    const guard = setTimeout(() => finish({ loaded: false, timedOut: true }), timeout || 30000);
    Promise.resolve()
      .then(trigger)
      .then(
        () => {
          quiet = setTimeout(() => {
            if (!sawLoading) finish({ loaded: true, sameDocument: true });
          }, 700);
        },
        (e) => {
          done = true;
          chrome.tabs.onUpdated.removeListener(onUpd);
          clearTimeout(guard);
          reject(e);
        }
      );
  });
}

async function boAfterNav(tabId, action, nav) {
  const t = await chrome.tabs.get(tabId);
  let content = false;
  try {
    content = await boEnsureContent(tabId);
  } catch (e) {
    content = false; // chrome://, pdf, page d'erreur : pas de DOM accessible
  }
  const r = { ok: !nav.timedOut, action, url: t.url, title: t.title, tab: boTabInfo(t), content };
  if (nav.sameDocument) r.sameDocument = true;
  if (nav.timedOut) r.error = "chargement trop long (délai dépassé)";
  return r;
}

function boNormalizeUrl(u) {
  const s = String(u || "").trim();
  if (/^[a-z][a-z0-9+.-]*:/i.test(s)) return s;
  if (s.startsWith("localhost") || /^\d+\.\d+\.\d+\.\d+/.test(s)) return "http://" + s;
  return "https://" + s;
}

async function boFindTab(cmd) {
  if (typeof cmd.tabId === "number") return chrome.tabs.get(cmd.tabId);
  const cur = await boTargetTab({});
  const all = await chrome.tabs.query(typeof cmd.index === "number" ? { windowId: cur.windowId } : {});
  let t = null;
  if (typeof cmd.index === "number") t = all.find((x) => x.index === cmd.index);
  else if (cmd.url) t = all.find((x) => (x.url || "").includes(cmd.url));
  else if (cmd.title) {
    const w = String(cmd.title).toLowerCase();
    t = all.find((x) => (x.title || "").toLowerCase().includes(w));
  }
  if (!t) throw new Error("onglet introuvable");
  return t;
}

async function boTabAction(cmd) {
  const a = cmd.action;
  const timeout = cmd.timeout || 30000;
  if (a === "listTabs") {
    const cur = await boTargetTab({}).catch(() => null);
    const tabs = await chrome.tabs.query({});
    return {
      ok: true, action: a, count: tabs.length,
      tabs: tabs.map((t) => Object.assign(boTabInfo(t), { current: !!cur && cur.id === t.id })),
    };
  }
  if (a === "openTab") {
    const url = cmd.url ? boNormalizeUrl(cmd.url) : "about:blank";
    const t = await chrome.tabs.create({ url, active: cmd.active !== false });
    if (url === "about:blank") return { ok: true, action: a, tabId: t.id, tab: boTabInfo(t) };
    await boSleep(150);
    await boWaitComplete(t.id, timeout);
    const r = await boAfterNav(t.id, a, { loaded: true });
    r.tabId = t.id;
    return r;
  }
  if (a === "switchTab") {
    const t = await boFindTab(cmd);
    await chrome.windows.update(t.windowId, { focused: true });
    await chrome.tabs.update(t.id, { active: true });
    const after = await chrome.tabs.get(t.id);
    return { ok: true, action: a, tabId: t.id, tab: boTabInfo(after) };
  }
  if (a === "closeTab") {
    const t = typeof cmd.tabId === "number" || typeof cmd.index === "number" || cmd.url || cmd.title ? await boFindTab(cmd) : await boTargetTab({});
    await chrome.tabs.remove(t.id);
    await boSleep(100);
    const left = await chrome.tabs.query({});
    const cur = await boTargetTab({}).catch(() => null);
    return { ok: true, action: a, tabId: t.id, remaining: left.length, current: cur ? boTabInfo(cur) : null };
  }

  const tab = await boTargetTab(cmd);
  if (a === "goto") {
    const url = boNormalizeUrl(cmd.url);
    const nav = await boNavigate(tab.id, () => chrome.tabs.update(tab.id, { url }), timeout);
    return boAfterNav(tab.id, a, nav);
  }
  if (a === "back" || a === "forward") {
    // history.go dans la page : chrome.tabs.goBack saute les entrées
    // créées sans geste utilisateur (pushState, clics synthétiques) et
    // répond « pas de page » à tort. goBack reste le repli (pages internes).
    const delta = a === "back" ? -1 : 1;
    const before = tab.url;
    let nav;
    try {
      nav = await boNavigate(tab.id, async () => {
        try {
          await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: (d) => history.go(d), args: [delta] });
        } catch (e) {
          await (delta < 0 ? chrome.tabs.goBack(tab.id) : chrome.tabs.goForward(tab.id));
        }
      }, timeout);
    } catch (e) {
      return { ok: false, action: a, error: a === "back" ? "pas de page précédente" : "pas de page suivante", detail: e.message };
    }
    const r = await boAfterNav(tab.id, a, nav);
    if (nav.sameDocument && r.url === before) {
      return { ok: false, action: a, error: a === "back" ? "pas de page précédente" : "pas de page suivante", url: r.url };
    }
    return r;
  }
  if (a === "reload") {
    const nav = await boNavigate(tab.id, () => chrome.tabs.reload(tab.id, { bypassCache: !!cmd.bypassCache }), timeout);
    return boAfterNav(tab.id, a, nav);
  }
  if (a === "getUrl" || a === "getTitle") {
    return { ok: true, action: a, url: tab.url, title: tab.title, tab: boTabInfo(tab) };
  }
  if (a === "waitForUrl") {
    const want = String(cmd.url || "");
    const end = Date.now() + (cmd.timeout || 10000);
    for (;;) {
      const t = await chrome.tabs.get(tab.id);
      if ((t.url || "").includes(want) && t.status === "complete") {
        await boEnsureContent(t.id).catch(() => false);
        return { ok: true, action: a, url: t.url, title: t.title };
      }
      if (Date.now() > end) return { ok: false, action: a, error: "délai dépassé, URL actuelle : " + t.url, url: t.url };
      await boSleep(100);
    }
  }
  if (a === "screenshot") {
    if (!tab.active) {
      await chrome.tabs.update(tab.id, { active: true });
      await boSleep(200);
    }
    const dataUrl = await chrome.tabs.captureVisibleTab(tab.windowId, { format: "png" });
    return { ok: true, action: a, dataUrl, tab: boTabInfo(tab) };
  }
  return { ok: false, action: a, error: "action d'onglet inconnue: " + a };
}
