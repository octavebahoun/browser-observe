// popup.js — observe au démarrage (onglet → snapshot → hôte Rust →
// affichage). Actions : DOM par ref vers la page (content scripts),
// navigation et onglets par chrome.tabs, screenshot par capture,
// uploadFile : l'hôte Rust lit le fichier, la page reçoit le contenu.

async function showObserve() {
  const out = document.getElementById("out");
  const scope = document.getElementById("scope").value;
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab || !tab.id) {
    out.textContent = "Aucun onglet actif.";
    return;
  }

  let snap;
  try {
    snap = await chrome.tabs.sendMessage(tab.id, { type: "observe", scope });
  } catch (e) {
    out.textContent =
      "Observation impossible sur cette page (" + e.message + ").\n" +
      "Les pages chrome:// ne sont pas accessibles, recharge la page si besoin.";
    return;
  }
  if (!snap || !snap.page) {
    out.textContent = "Aucun snapshot reçu de la page.";
    return;
  }

  try {
    const res = await chrome.runtime.sendNativeMessage(
      "com.octave.browser_observe",
      { type: "observe", page: snap.page }
    );
    out.textContent = res
      ? JSON.stringify(res, null, 2)
      : "Réponse vide de l'hôte natif.";
  } catch (e) {
    out.textContent =
      "Hôte natif injoignable : " + e.message + "\n" +
      "Lance ./install.sh <ID-extension>, puis recharge l'extension.";
  }
}

function showJson(obj) {
  document.getElementById("out").textContent = JSON.stringify(obj, null, 2);
}

document.getElementById("act-run").addEventListener("click", async () => {
  const action = document.getElementById("act-action").value;
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab || !tab.id) {
    document.getElementById("out").textContent = "Aucun onglet actif.";
    return;
  }
  const text = document.getElementById("act-text").value;
  const ref = document.getElementById("act-ref").value.trim();
  try {
    if (action === "goto") {
      const url = text.trim();
      if (!url) throw new Error("url manquante (champ Texte/touche)");
      await chrome.tabs.update(tab.id, { url });
      showJson({ ok: true, action: "goto", url });
    } else if (action === "back") {
      await chrome.tabs.goBack(tab.id);
      showJson({ ok: true, action: "back" });
    } else if (action === "forward") {
      await chrome.tabs.goForward(tab.id);
      showJson({ ok: true, action: "forward" });
    } else if (action === "reload") {
      await chrome.tabs.reload(tab.id);
      showJson({ ok: true, action: "reload" });
    } else if (action === "listTabs") {
      const tabs = await chrome.tabs.query({});
      showJson({
        ok: true,
        action: "listTabs",
        tabs: tabs.map((t) => ({ id: t.id, title: t.title, url: t.url, active: t.active })),
      });
    } else if (action === "openTab") {
      const t = await chrome.tabs.create({ url: text.trim() || "about:blank" });
      showJson({ ok: true, action: "openTab", tabId: t.id, url: t.url });
    } else if (action === "switchTab") {
      const id = parseInt(text.trim(), 10);
      if (!id) throw new Error("id d'onglet manquant (champ Texte/touche)");
      const t = await chrome.tabs.get(id);
      await chrome.windows.update(t.windowId, { focused: true });
      await chrome.tabs.update(id, { active: true });
      showJson({ ok: true, action: "switchTab", tabId: id });
    } else if (action === "closeTab") {
      const id = parseInt(text.trim(), 10);
      if (!id) throw new Error("id d'onglet manquant (champ Texte/touche)");
      await chrome.tabs.remove(id);
      showJson({ ok: true, action: "closeTab", tabId: id });
    } else if (action === "screenshot") {
      const dataUrl = await chrome.tabs.captureVisibleTab(tab.windowId, { format: "png" });
      const img = document.getElementById("shot");
      img.src = dataUrl;
      img.style.display = "block";
      showJson({ ok: true, action: "screenshot", format: "png", chars: dataUrl.length });
    } else if (action === "uploadFile") {
      const path = text.trim();
      if (!path) throw new Error("chemin manquant (champ Texte/touche)");
      const fr = await chrome.runtime.sendNativeMessage(
        "com.octave.browser_observe",
        { type: "read_file", path }
      );
      if (!fr || !fr.ok) throw new Error((fr && fr.error) || "lecture hôte impossible");
      const res = await chrome.tabs.sendMessage(tab.id, {
        type: "act",
        action: "uploadFile",
        ref,
        name: fr.name,
        mime: fr.mime,
        dataBase64: fr.data_base64,
      });
      showJson(res);
    } else {
      const dy = Number(document.getElementById("act-dy").value || 0);
      const msg = {
        type: "act",
        action,
        ref,
        targetRef: document.getElementById("act-ref2").value.trim(),
        dy,
        x: Number(document.getElementById("act-x").value || 0),
        y: dy,
        text,
        key: text.trim(),
        value: text,
        checked: document.getElementById("act-checked").checked,
        name: text,
        attribute: text,
        timeout: 5000,
      };
      const res = await chrome.tabs.sendMessage(tab.id, msg);
      showJson(res);
    }
  } catch (e) {
    showJson({ ok: false, action, error: e.message });
  }
});

showObserve();
