// content.js — colle : répond aux messages observe et act du popup.
// Collecte : content/names.js + content/collect.js.
// Actions : content/act.js (noyau), content/act_extra.js (avancées).

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg && msg.type === "observe") {
    const scope = msg.scope === "full_page" ? "full_page" : "viewport";
    sendResponse({ type: "snapshot", page: collectSnapshot(scope) });
  } else if (msg && msg.type === "act") {
    let r = executeAct(msg);
    if (r === null) r = executeActExtra(msg);
    if (r === null) {
      r = { ok: false, action: msg.action, error: "action inconnue: " + msg.action };
    }
    if (r && typeof r.then === "function") {
      r.then(sendResponse); // waitFor : réponse différée
      return true;
    }
    sendResponse(r);
  }
  return false;
});
