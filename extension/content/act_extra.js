// act_extra.js — actions avancées dans la page :
// waitFor (asynchrone), dragAndDrop, doubleClick, rightClick,
// uploadFile (fichier déjà lu par l'hôte Rust, reçu en base64),
// getText, getAttribute, find, extract, clickAt, moveTo,
// rect (coordonnées à la demande, pour le clic de secours), listFrames.
// executeActExtra renvoie null pour une action qui n'est pas la sienne.

function actTextOf(el) {
  return collapseWs(el.innerText || el.textContent || "");
}

function resolveRef(msg, action) {
  const r = actElement(msg.ref || "");
  if (r.error) return { result: { ok: false, action, error: r.error } };
  return { el: r.el };
}

// Texte visible de la page entière : document, iframes de même origine
// et Shadow DOM ouverts (innerText seul ignore les deux derniers).
function boDeepText(doc, depth) {
  const d = depth || 0;
  let t = actTextOf(doc.body || doc.documentElement);
  if (d > 4) return t;
  for (const host of doc.querySelectorAll("*")) {
    if (host.shadowRoot) t += " " + collapseWs(host.shadowRoot.textContent || "");
    if (host.tagName === "IFRAME") {
      const fd = __boFrameDoc(host);
      if (fd && fd.body) t += " " + boDeepText(fd, d + 1);
    }
  }
  return t;
}

function boFindByName(name) {
  const needle = collapseWs(name).toLowerCase();
  const sel = 'a[href],button,input,textarea,select,[role],[tabindex]';
  for (const el of document.querySelectorAll(sel)) {
    if (el.getClientRects().length === 0) continue;
    if (nameOf(el).toLowerCase().includes(needle)) return el;
  }
  return null;
}

function waitForElement(msg) {
  const timeout = typeof msg.timeout === "number" ? msg.timeout : 5000;
  const state = msg.state || "visible";
  const start = Date.now();
  const pageText = !msg.selector && !msg.ref && !msg.name && msg.text;
  const findEl = () => {
    if (msg.selector) return document.querySelector(msg.selector);
    if (msg.name) return boFindByName(msg.name);
    if (pageText) return document.body;
    return __boRefs.get(msg.ref || "") || null;
  };
  const satisfied = (el) => {
    if (pageText) {
      const has = boDeepText(document).includes(msg.text);
      return state === "hidden" ? !has : has;
    }
    if (state === "hidden") return !el || !el.isConnected || el.getClientRects().length === 0;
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
        resolve({ ok: false, action: "waitFor", error: "délai dépassé (" + timeout + " ms)", waitedMs: waited });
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
  const blocked = boPrepare(s.el, msg, "dragAndDrop");
  if (blocked) return blocked;
  const html5 = s.el.draggable || msg.mode === "html5";
  if (html5 && msg.mode !== "mouse") {
    const dt = new DataTransfer();
    const o = { bubbles: true, cancelable: true, composed: true, dataTransfer: dt };
    s.el.dispatchEvent(new DragEvent("dragstart", o));
    boReveal(t.el);
    t.el.dispatchEvent(new DragEvent("dragenter", o));
    t.el.dispatchEvent(new DragEvent("dragover", o));
    t.el.dispatchEvent(new DragEvent("drop", o));
    s.el.dispatchEvent(new DragEvent("dragend", o));
    return { ok: true, action: "dragAndDrop", ref: msg.ref, targetRef: msg.targetRef, mode: "html5" };
  }
  // Glisser à la souris (bibliothèques qui écoutent pointer/mouse).
  boMouse(s.el, "pointerdown");
  boMouse(s.el, "mousedown");
  const a = boLocalCenter(s.el);
  const b = boLocalCenter(t.el);
  for (let i = 1; i <= 5; i++) {
    const p = { clientX: a.x + ((b.x - a.x) * i) / 5, clientY: a.y + ((b.y - a.y) * i) / 5 };
    const under = document.elementFromPoint(p.clientX, p.clientY) || t.el;
    under.dispatchEvent(new PointerEvent("pointermove", Object.assign({ bubbles: true, pointerType: "mouse" }, p)));
    under.dispatchEvent(new MouseEvent("mousemove", Object.assign({ bubbles: true }, p)));
  }
  boMouse(t.el, "pointerup");
  boMouse(t.el, "mouseup");
  return { ok: true, action: "dragAndDrop", ref: msg.ref, targetRef: msg.targetRef, mode: "mouse" };
}

function doubleClickEl(msg) {
  const r = resolveRef(msg, "doubleClick");
  if (r.result) return r.result;
  const blocked = boPrepare(r.el, msg, "doubleClick");
  if (blocked) return blocked;
  boMouse(r.el, "mousedown", { detail: 1 });
  boMouse(r.el, "mouseup", { detail: 1 });
  boMouse(r.el, "click", { detail: 1 });
  boMouse(r.el, "mousedown", { detail: 2 });
  boMouse(r.el, "mouseup", { detail: 2 });
  boMouse(r.el, "click", { detail: 2 });
  boMouse(r.el, "dblclick", { detail: 2 });
  return { ok: true, action: "doubleClick", ref: msg.ref };
}

function rightClickEl(msg) {
  const r = resolveRef(msg, "rightClick");
  if (r.result) return r.result;
  const blocked = boPrepare(r.el, msg, "rightClick");
  if (blocked) return blocked;
  const o = { button: 2, buttons: 2 };
  boMouse(r.el, "pointerdown", o);
  boMouse(r.el, "mousedown", o);
  boMouse(r.el, "pointerup", o);
  boMouse(r.el, "mouseup", o);
  boMouse(r.el, "contextmenu", o);
  return { ok: true, action: "rightClick", ref: msg.ref };
}

function uploadFileEl(msg) {
  const r = resolveRef(msg, "uploadFile");
  if (r.result) return r.result;
  const el = r.el;
  if (!(el.tagName.toLowerCase() === "input" && el.type === "file")) {
    return { ok: false, action: "uploadFile", ref: msg.ref, error: "champ fichier requis (input type=file)" };
  }
  const bin = atob(msg.dataBase64 || "");
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  const file = new File([bytes], msg.name || "fichier", { type: msg.mime || "application/octet-stream" });
  const dt = new DataTransfer();
  dt.items.add(file);
  el.files = dt.files;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return { ok: true, action: "uploadFile", ref: msg.ref, name: file.name, size: file.size };
}

function boTextAndValue(el) {
  const out = { text: actTextOf(el).slice(0, 2000) };
  const tag = el.tagName.toLowerCase();
  if (tag === "input" || tag === "textarea" || tag === "select") {
    const v = el.type === "password" ? "•••" : tag === "select" ? fieldValueOf(el) : el.value;
    out.value = String(v || "").slice(0, 2000);
    if (!out.text) out.text = out.value;
  }
  if (el.type === "checkbox" || el.type === "radio") out.checked = el.checked;
  return out;
}

function getTextEl(msg) {
  if (msg.selector) {
    const el = document.querySelector(msg.selector);
    if (!el) return { ok: false, action: "getText", error: "introuvable: " + msg.selector };
    return Object.assign({ ok: true, action: "getText", selector: msg.selector }, boTextAndValue(el));
  }
  if (!msg.ref) {
    const max = typeof msg.max === "number" ? msg.max : 20000;
    const all = boDeepText(document);
    return { ok: true, action: "getText", text: all.slice(0, max), page: true, length: all.length, truncated: all.length > max };
  }
  const r = resolveRef(msg, "getText");
  if (r.result) return r.result;
  return Object.assign({ ok: true, action: "getText", ref: msg.ref }, boTextAndValue(r.el));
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
  // snapshot (les anciennes sont périmées ensuite). Via le pont TCP,
  // find est filtré dans l'hôte Rust ; ceci sert au popup.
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

function boCells(row) {
  return Array.from(row.querySelectorAll('th,td,[role="cell"],[role="gridcell"],[role="columnheader"],[role="rowheader"]'))
    .map((c) => actTextOf(c));
}

function extractData(msg) {
  let el = null;
  if (msg.ref) {
    const r = resolveRef(msg, "extract");
    if (r.result) return r.result;
    el = r.el;
  } else if (msg.selector) {
    el = document.querySelector(msg.selector);
    if (!el) return { ok: false, action: "extract", error: "introuvable: " + msg.selector };
  } else {
    el = document.querySelector('table,[role="table"],[role="grid"]');
  }
  if (!el) return { ok: false, action: "extract", error: "aucun tableau" };
  const max = typeof msg.max === "number" ? msg.max : 500;
  const tag = el.tagName.toLowerCase();
  const role = el.getAttribute("role") || "";
  // Conteneur quelconque : prendre le premier tableau ou la première liste dedans.
  if (!["table", "ul", "ol", "dl"].includes(tag) && !["table", "grid", "list", "listbox", "treegrid"].includes(role)) {
    const inner = el.querySelector('table,[role="table"],[role="grid"],ul,ol,dl,[role="list"],[role="listbox"]');
    if (inner) el = inner;
    else return { ok: false, action: "extract", error: "ni table ni liste" };
  }
  const t = el.tagName.toLowerCase();
  const ro = el.getAttribute("role") || "";
  if (t === "table") {
    const rows = Array.from(el.querySelectorAll("tr")).slice(0, max).map(boCells);
    return { ok: true, action: "extract", kind: "table", rows };
  }
  if (ro === "table" || ro === "grid" || ro === "treegrid") {
    const rows = Array.from(el.querySelectorAll('[role="row"]')).slice(0, max).map(boCells);
    return { ok: true, action: "extract", kind: "table", rows };
  }
  if (t === "dl") {
    const pairs = [];
    let cur = null;
    for (const c of el.children) {
      if (c.tagName === "DT") {
        cur = [actTextOf(c), ""];
        pairs.push(cur);
      } else if (c.tagName === "DD" && cur) cur[1] = actTextOf(c);
    }
    return { ok: true, action: "extract", kind: "pairs", rows: pairs.slice(0, max) };
  }
  if (t === "ul" || t === "ol") {
    const items = Array.from(el.querySelectorAll(":scope > li")).slice(0, max).map((li) => actTextOf(li));
    return { ok: true, action: "extract", kind: "list", items };
  }
  const items = Array.from(el.querySelectorAll('[role="listitem"],[role="option"]')).slice(0, max).map((li) => actTextOf(li));
  return { ok: true, action: "extract", kind: "list", items };
}

// Point (x, y) du viewport principal → élément réel, à travers les
// iframes de même origine et les shadow roots ouverts.
function boDeepPoint(x, y) {
  let doc = document;
  let lx = x;
  let ly = y;
  let el = doc.elementFromPoint(lx, ly);
  for (let depth = 0; el && depth < 10; depth++) {
    if (el.shadowRoot) {
      const d = el.shadowRoot.elementFromPoint(lx, ly);
      if (d && d !== el) {
        el = d;
        continue;
      }
    }
    if (el.tagName === "IFRAME") {
      const fd = __boFrameDoc(el);
      if (!fd) break;
      const r = el.getBoundingClientRect();
      lx -= r.left + el.clientLeft;
      ly -= r.top + el.clientTop;
      doc = fd;
      el = doc.elementFromPoint(lx, ly);
      continue;
    }
    break;
  }
  return { el, x: lx, y: ly };
}

function pointAction(msg, isClick) {
  const x = Number(msg.x || 0);
  const y = Number(msg.y || 0);
  const hit = boDeepPoint(x, y);
  const el = hit.el;
  if (el) {
    const view = boWin(el);
    const o = { bubbles: true, cancelable: true, composed: true, view, clientX: hit.x, clientY: hit.y, button: 0 };
    el.dispatchEvent(new PointerEvent("pointermove", Object.assign({ pointerType: "mouse" }, o)));
    el.dispatchEvent(new MouseEvent("mousemove", o));
    if (isClick) {
      el.dispatchEvent(new PointerEvent("pointerdown", Object.assign({ pointerType: "mouse" }, o)));
      const go = el.dispatchEvent(new MouseEvent("mousedown", o));
      if (go && el.focus) el.focus({ preventScroll: true });
      el.dispatchEvent(new PointerEvent("pointerup", Object.assign({ pointerType: "mouse" }, o)));
      el.dispatchEvent(new MouseEvent("mouseup", o));
      el.dispatchEvent(new MouseEvent("click", o));
    }
  }
  return { ok: true, action: isClick ? "clickAt" : "moveTo", x, y, target: el ? boDescribe(el) : null };
}

// Coordonnées à la demande : centre de l'élément dans le viewport principal.
function rectEl(msg) {
  const r = resolveRef(msg, "rect");
  if (r.result) return r.result;
  if (r.el.getClientRects().length === 0) return { ok: false, action: "rect", ref: msg.ref, error: "élément invisible" };
  if (msg.scroll !== false) boReveal(r.el);
  const v = boViewportRect(r.el);
  const inViewport = v.bottom > 0 && v.top < window.innerHeight && v.right > 0 && v.left < window.innerWidth;
  return {
    ok: true, action: "rect", ref: msg.ref,
    x: Math.round(v.left), y: Math.round(v.top), width: Math.round(v.width), height: Math.round(v.height),
    cx: Math.round(v.left + v.width / 2), cy: Math.round(v.top + v.height / 2), inViewport,
    devicePixelRatio: window.devicePixelRatio,
  };
}

function listFramesEl() {
  const frames = Array.from(document.querySelectorAll("iframe")).map((f, i) => {
    const doc = __boFrameDoc(f);
    return {
      index: i, id: f.id || undefined, name: f.name || f.title || undefined,
      src: f.getAttribute("src") || "", sameOrigin: !!doc,
      title: doc ? doc.title : undefined, visible: f.getClientRects().length > 0,
    };
  });
  return { ok: true, action: "listFrames", count: frames.length, frames };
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
    case "rect":
      return rectEl(msg);
    case "listFrames":
      return listFramesEl(msg);
    default:
      return null;
  }
}
