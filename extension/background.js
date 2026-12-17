// background.js — service worker MV3 : pont entre l'hôte Rust et Chrome.
// Il ouvre un port connectNative (Chrome lance alors l'hôte, qui ouvre le
// serveur TCP local 127.0.0.1:8766) et exécute les commandes reçues :
// snapshot (observe) et act (route "tab" → background/tabs.js, route
// "page" → background/page.js). Toute la logique reste dans l'hôte Rust.
// Un port natif ouvert garde le service worker éveillé ; l'hôte envoie
// en plus un keepalive toutes les 20 s, et une alarme reconnecte le port
// si Chrome a tout de même arrêté le worker.

importScripts("background/tabs.js", "background/page.js");

var BO_HOST = "com.octave.browser_observe";
var boPort = null;
var boRetryMs = 1000;
var boRetryTimer = null;
var boBlobs = new Map(); // blob_id → morceaux base64 (fichiers joints)

function boConnect() {
  if (boPort) return;
  let port;
  try {
    port = chrome.runtime.connectNative(BO_HOST);
  } catch (e) {
    console.warn("browser-observe : connectNative impossible", e);
    boSchedule();
    return;
  }
  boPort = port;
  port.onMessage.addListener(boOnHost);
  port.onDisconnect.addListener(() => {
    const err = chrome.runtime.lastError ? chrome.runtime.lastError.message : "";
    console.warn("browser-observe : hôte déconnecté", err);
    if (boPort === port) boPort = null;
    boBlobs.clear();
    boSchedule();
  });
  port.postMessage({ type: "bridge_hello", version: chrome.runtime.getManifest().version });
}

function boSchedule() {
  if (boRetryTimer) return;
  boRetryTimer = setTimeout(() => {
    boRetryTimer = null;
    boConnect();
  }, boRetryMs);
  boRetryMs = Math.min(boRetryMs * 2, 30000);
}

function boReply(id, result) {
  if (boPort) boPort.postMessage({ type: "cmd_result", id, result });
}

function boTakeBlob(id, parts) {
  const chunks = boBlobs.get(id) || [];
  boBlobs.delete(id);
  if (chunks.length !== parts || chunks.some((c) => c === undefined)) {
    throw new Error("fichier incomplet (" + chunks.filter(Boolean).length + "/" + parts + " morceaux)");
  }
  return chunks.join("");
}

async function boRun(cmd) {
  if (cmd.cmd === "snapshot") return boSnapshot(cmd);
  if (cmd.cmd !== "act") return { ok: false, error: "commande inconnue: " + cmd.cmd };
  if (cmd.route === "tab") return boTabAction(cmd);
  const msg = Object.assign({}, cmd, { type: "act" });
  delete msg.cmd;
  delete msg.route;
  delete msg.tabId;
  if (cmd.blobId !== undefined) {
    msg.dataBase64 = boTakeBlob(cmd.blobId, cmd.blobParts || 1);
    delete msg.blobId;
    delete msg.blobParts;
    delete msg.path;
  }
  return boPageAction(cmd, msg);
}

function boOnHost(msg) {
  if (!msg || !msg.type) return;
  if (msg.type === "keepalive") return; // réveil : rien d'autre à faire
  if (msg.type === "bridge_status") {
    if (msg.ok) boRetryMs = 1000;
    console.log("browser-observe : pont", msg.ok ? "ouvert sur " + msg.addr : "en attente : " + msg.error);
    return;
  }
  if (msg.type === "blob") {
    if (!boBlobs.has(msg.blob_id)) boBlobs.set(msg.blob_id, []);
    boBlobs.get(msg.blob_id)[msg.seq] = msg.data;
    return;
  }
  if (msg.type === "cmd") {
    boRun(msg.cmd || {}).then(
      (r) => boReply(msg.id, r),
      (e) => boReply(msg.id, { ok: false, action: msg.cmd && msg.cmd.action, error: e.message || String(e) })
    );
  }
}

chrome.runtime.onStartup.addListener(boConnect);
chrome.runtime.onInstalled.addListener(boConnect);
chrome.alarms.create("bo-reconnect", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener((a) => {
  if (a.name === "bo-reconnect" && !boPort) boConnect();
});
boConnect();
