// content.js — colle : répond aux messages observe et act (popup ou
// service worker). Collecte : content/names.js + content/collect.js.
// Actions : content/act.js (noyau), content/act_extra.js (avancées).
// Curseur visible de l'agent : content/marker.js (avant chaque action ciblée).
// Garde : le service worker peut réinjecter ces fichiers (onglet ouvert
// avant l'extension, page rechargée) ; un seul écouteur par page.

// Exécute une action ; peut renvoyer une promesse (waitFor, select…).
function boRunAct(msg) {
  let r;
  try {
    r = executeAct(msg);
    if (r === null) r = executeActExtra(msg);
  } catch (e) {
    r = { ok: false, action: msg.action, error: "exception: " + e.message };
  }
  if (r === null) {
    r = { ok: false, action: msg.action, error: "action inconnue: " + msg.action };
  }
  return r;
}

if (!window.__boListening) {
  window.__boListening = true;
  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (msg && msg.type === "ping") {
      sendResponse({ pong: true, url: location.href, ready: document.readyState });
    } else if (msg && msg.type === "observe") {
      const scope = msg.scope === "full_page" ? "full_page" : "viewport";
      sendResponse({ type: "snapshot", page: collectSnapshot(scope) });
    } else if (msg && msg.type === "act") {
      // Le curseur visible (content/marker.js) va d'abord jusqu'à la cible.
      const pre = boMarkerBefore(msg);
      if (pre) {
        pre.catch(() => null).then(() => boRunAct(msg)).then(sendResponse, (e) =>
          sendResponse({ ok: false, action: msg.action, error: "exception: " + e.message }));
        return true;
      }
      const r = boRunAct(msg);
      if (r && typeof r.then === "function") {
        r.then(sendResponse); // waitFor, select personnalisé : réponse différée
        return true;
      }
      sendResponse(r);
    }
    return false;
  });
}
