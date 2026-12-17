// act_extra.js — actions avancées dans la page :
// waitFor (asynchrone), dragAndDrop, doubleClick, rightClick,
// uploadFile (fichier déjà lu par l'hôte Rust, reçu en base64),
// getText, getAttribute, find, extract, clickAt, moveTo.
// executeActExtra renvoie null pour une action qui n'est pas la sienne.

function actTextOf(el) {
  return collapseWs(el.innerText || el.textContent || "");
}

function resolveRef(msg, action) {
  const r = actElement(msg.ref || "");
  if (r.error) return { result: { ok: false, action, error: r.error } };
  return { el: r.el };
}

function waitForElement(msg) {
  const timeout = typeof msg.timeout === "number" ? msg.timeout : 5000;
  const state = msg.state || "visible";
  const start = Date.now();
  const findEl = () =>
    msg.selector
      ? document.querySelector(msg.selector)
      : __boRefs.get(msg.ref || "") || null;
  const satisfied = (el) => {
    if (state === "hidden") return !el || el.getClientRects().length === 0;
    if (!el) return false;
    if (state === "text") return actTextOf(el).includes(msg.text || "");
    return el.isConnected && el.getClientRects().length > 0;
  };
  return new Promise((resolve) => {
    const check = () => {
      const waited = Date.now() - start;
      if (satisfied(findEl())) {
        resolve({ ok: true, action: "waitFor", waitedMs: waited });
      } else if (waited >= timeout) {
        resolve({
          ok: false,
          action: "waitFor",
          error: "délai dépassé (" + timeout + " ms)",
          waitedMs: waited,
        });
      } else {
        setTimeout(check, 100);
      }
    };
    check();
  });
}

function dragAndDropEl(msg) {
  const s = resolveRef(msg, "dragAndDrop");
  if (s.result) return s.result;
  const t = actElement(msg.targetRef || "");
  if (t.error) return { ok: false, action: "dragAndDrop", error: t.error };
  const dt = new DataTransfer();
  const o = { bubbles: true, cancelable: true, dataTransfer: dt };
  s.el.dispatchEvent(new DragEvent("dragstart", o));
  t.el.dispatchEvent(new DragEvent("dragenter", o));
  t.el.dispatchEvent(new DragEvent("dragover", o));
  t.el.dispatchEvent(new DragEvent("drop", o));
  s.el.dispatchEvent(new DragEvent("dragend", o));
  return { ok: true, action: "dragAndDrop", ref: msg.ref, targetRef: msg.targetRef };
}

function doubleClickEl(msg) {
  const r = resolveRef(msg, "doubleClick");
  if (r.result) return r.result;
  r.el.click();
  r.el.click();
  r.el.dispatchEvent(
    new MouseEvent("dblclick", { bubbles: true, cancelable: true, view: window, detail: 2 })
  );
  return { ok: true, action: "doubleClick", ref: msg.ref };
}

function rightClickEl(msg) {
  const r = resolveRef(msg, "rightClick");
  if (r.result) return r.result;
  const o = { bubbles: true, cancelable: true, view: window, button: 2 };
  r.el.dispatchEvent(new MouseEvent("mousedown", o));
  r.el.dispatchEvent(new MouseEvent("contextmenu", o));
  r.el.dispatchEvent(new MouseEvent("mouseup", o));
  return { ok: true, action: "rightClick", ref: msg.ref };
}

function uploadFileEl(msg) {
  const r = resolveRef(msg, "uploadFile");
  if (r.result) return r.result;
  const el = r.el;
  if (!(el.tagName.toLowerCase() === "input" && el.type === "file")) {
    return { ok: false, action: "uploadFile", ref: msg.ref, error: "champ fichier requis" };
  }
  const bin = atob(msg.dataBase64 || "");
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  const file = new File([bytes], msg.name || "fichier", {
    type: msg.mime || "application/octet-stream",
  });
  const dt = new DataTransfer();
  dt.items.add(file);
  el.files = dt.files;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return { ok: true, action: "uploadFile", ref: msg.ref, name: file.name, size: file.size };
}

function getTextEl(msg) {
  if (msg.selector) {
    const el = document.querySelector(msg.selector);
    if (!el) return { ok: false, action: "getText", error: "introuvable: " + msg.selector };
    return { ok: true, action: "getText", selector: msg.selector, text: actTextOf(el).slice(0, 2000) };
  }
  const r = resolveRef(msg, "getText");
  if (r.result) return r.result;
  return { ok: true, action: "getText", ref: msg.ref, text: actTextOf(r.el).slice(0, 2000) };
}

function getAttributeEl(msg) {
  const r = resolveRef(msg, "getAttribute");
  if (r.result) return r.result;
  const name = msg.name || msg.attribute || "";
  if (!name) return { ok: false, action: "getAttribute", ref: msg.ref, error: "attribut manquant (name)" };
  return { ok: true, action: "getAttribute", ref: msg.ref, name, value: r.el.getAttribute(name) };
}

function findElements(msg) {
  // Re-collecte toute la page : les refs renvoyées sont celles du nouveau
  // snapshot (les anciennes sont périmées ensuite).
  const snap = collectSnapshot("full_page");
  let list = snap.elements;
  if (msg.role) list = list.filter((e) => (e.role || e.tag) === msg.role);
  if (msg.tag) list = list.filter((e) => e.tag === msg.tag);
  if (msg.name) {
    const needle = msg.name.toLowerCase();
    list = list.filter((e) => (e.name || "").toLowerCase().includes(needle));
  }
  if (msg.text) list = list.filter((e) => (e.text || "").includes(msg.text));
  const elements = list.slice(0, 50).map((e) => {
    const m = { role: e.role || e.tag };
    if (e.ref) m.ref = e.ref;
    if (e.name) m.name = e.name;
    if (e.text && !e.interactive) m.text = e.text;
    if (e.href) m.href = e.href;
    if (e.id) m.id = e.id;
    return m;
  });
  return { ok: true, action: "find", count: elements.length, elements };
}

function extractData(msg) {
  let el = null;
  if (msg.ref) {
    const r = resolveRef(msg, "extract");
    if (r.result) return r.result;
    el = r.el;
  } else {
    el = document.querySelector("table");
  }
  if (!el) return { ok: false, action: "extract", error: "aucun tableau" };
  const tag = el.tagName.toLowerCase();
  if (tag === "table") {
    const rows = Array.from(el.querySelectorAll("tr")).map((tr) =>
      Array.from(tr.querySelectorAll("th,td")).map((c) => actTextOf(c))
    );
    return { ok: true, action: "extract", kind: "table", rows };
  }
  if (tag === "ul" || tag === "ol") {
    const items = Array.from(el.querySelectorAll(":scope > li")).map((li) => actTextOf(li));
    return { ok: true, action: "extract", kind: "list", items };
  }
  return { ok: false, action: "extract", error: "ni table ni liste" };
}

function pointAction(msg, isClick) {
  const x = Number(msg.x || 0);
  const y = Number(msg.y || 0);
  const el = document.elementFromPoint(x, y);
  const o = { bubbles: true, cancelable: true, view: window, clientX: x, clientY: y };
  if (el) {
    el.dispatchEvent(new MouseEvent("mousemove", o));
    if (isClick) {
      el.dispatchEvent(new MouseEvent("mousedown", o));
      el.dispatchEvent(new MouseEvent("mouseup", o));
      el.dispatchEvent(new MouseEvent("click", o));
    }
  }
  const target = el
    ? el.tagName.toLowerCase() + (el.id ? "#" + el.id : "")
    : null;
  return { ok: true, action: isClick ? "clickAt" : "moveTo", x, y, target };
}

function executeActExtra(msg) {
  switch (msg.action) {
    case "waitFor":
      return waitForElement(msg);
    case "dragAndDrop":
      return dragAndDropEl(msg);
    case "doubleClick":
      return doubleClickEl(msg);
    case "rightClick":
      return rightClickEl(msg);
    case "uploadFile":
      return uploadFileEl(msg);
    case "getText":
      return getTextEl(msg);
    case "getAttribute":
      return getAttributeEl(msg);
    case "find":
      return findElements(msg);
    case "extract":
      return extractData(msg);
    case "clickAt":
      return pointAction(msg, true);
    case "moveTo":
      return pointAction(msg, false);
    default:
      return null;
  }
}
