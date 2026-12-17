// act.js — exécution des actions noyau dans la page, ciblées par ref.
// click : DOM d'abord, avec la séquence d'une vraie souris (pointer/mouse
// down/up puis click) au centre de l'élément ramené en vue ; refus si un
// autre élément le recouvre (bannière, modale), sauf force:true.
// hover : événements souris synthétiques (le :hover CSS ne suit pas).
// scroll : page par dx/dy, ou élément par ref ramené en vue.
// press : touche + effet par défaut (Entrée soumet, Espace coche, Tab…).
// select : select natif, ou liste ARIA personnalisée (combobox/listbox/menu).

function actElement(ref) {
  const el = __boRefs.get(ref);
  if (!el) return { error: "ref inconnue: " + ref + " (ré-observer la page)" };
  if (!el.isConnected) return { error: "élément détaché: " + ref + " (ré-observer la page)" };
  return { el };
}

function boDescribe(el) {
  if (!el || !el.tagName) return "";
  let s = el.tagName.toLowerCase();
  if (el.id) s += "#" + el.id;
  else if (typeof el.className === "string" && el.className.trim()) {
    s += "." + el.className.trim().split(/\s+/).slice(0, 2).join(".");
  }
  const t = collapseWs(el.innerText || el.value || "").slice(0, 40);
  return t ? s + " « " + t + " »" : s;
}

function boWin(el) {
  return (el.ownerDocument && el.ownerDocument.defaultView) || window;
}

// Ramène l'élément en vue s'il dépasse de sa fenêtre (frame comprise).
function boReveal(el) {
  const r = el.getBoundingClientRect();
  const w = boWin(el);
  if (r.top < 0 || r.left < 0 || r.bottom > w.innerHeight || r.right > w.innerWidth) {
    el.scrollIntoView({ block: "center", inline: "center" });
  }
  // L'iframe porteuse aussi doit être visible dans la page principale.
  try {
    const fe = w !== window ? w.frameElement : null;
    if (fe) {
      const fr = fe.getBoundingClientRect();
      if (fr.top < 0 || fr.bottom > window.innerHeight) fe.scrollIntoView({ block: "center" });
    }
  } catch (e) {
    /* frame inaccessible */
  }
}

// Centre local (coordonnées du document de l'élément).
function boLocalCenter(el) {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
}

// Qui reçoit vraiment un clic au centre ? null si personne d'autre.
function boObstruction(el) {
  const c = boLocalCenter(el);
  const root = el.getRootNode && el.getRootNode().elementFromPoint ? el.getRootNode() : el.ownerDocument;
  let hit = root.elementFromPoint(c.x, c.y);
  if (!hit) return null; // hors de la fenêtre : pas de verdict
  while (hit && hit.shadowRoot && hit !== el) {
    const deeper = hit.shadowRoot.elementFromPoint(c.x, c.y);
    if (!deeper || deeper === hit) break;
    hit = deeper;
  }
  if (hit === el || el.contains(hit) || hit.contains(el)) return null;
  const lab = hit.closest && hit.closest("label");
  if (lab && el.labels && Array.from(el.labels).includes(lab)) return null;
  if (lab && lab.control === el) return null;
  return hit;
}

function boMouse(el, type, extra) {
  const c = boLocalCenter(el);
  const init = Object.assign(
    { bubbles: true, cancelable: true, composed: true, view: boWin(el), clientX: c.x, clientY: c.y, button: 0 },
    extra || {}
  );
  const Ctor = type.startsWith("pointer") ? PointerEvent : MouseEvent;
  if (Ctor === PointerEvent) init.pointerType = "mouse";
  return el.dispatchEvent(new Ctor(type, init));
}

// Séquence d'un vrai clic : survol, appui, focus, relâchement, click.
function boRealClick(el, extra) {
  boMouse(el, "pointerover", extra);
  boMouse(el, "mouseover", extra);
  boMouse(el, "pointermove", extra);
  boMouse(el, "mousemove", extra);
  boMouse(el, "pointerdown", extra);
  const ok = boMouse(el, "mousedown", extra);
  if (ok && el.focus) el.focus({ preventScroll: true });
  boMouse(el, "pointerup", extra);
  boMouse(el, "mouseup", extra);
  el.click();
}

// Préparation commune des gestes souris : visible, en vue, pas recouvert.
function boPrepare(el, msg, action) {
  if (el.getClientRects().length === 0) {
    return { ok: false, action, ref: msg.ref, error: "élément invisible" };
  }
  boReveal(el);
  if (!msg.force) {
    const hit = boObstruction(el);
    if (hit) {
      return {
        ok: false, action, ref: msg.ref,
        error: "élément recouvert par " + boDescribe(hit) + " (fermer la surcouche ou force:true)",
        obscuredBy: boDescribe(hit),
      };
    }
  }
  return null;
}

function boIsEditable(el) {
  const tag = el.tagName.toLowerCase();
  if (el.isContentEditable) return true;
  if (tag === "textarea") return !el.readOnly;
  if (tag !== "input") return false;
  const t = (el.type || "text").toLowerCase();
  return !["checkbox", "radio", "button", "submit", "reset", "image", "file", "range", "color"].includes(t) && !el.readOnly;
}

function boSetValue(el, value) {
  if (el.isContentEditable) {
    el.textContent = value;
    el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true }));
    return;
  }
  // Setter natif : les frameworks (React, Vue) voient le changement.
  const w = boWin(el);
  const proto = el.tagName.toLowerCase() === "textarea" ? w.HTMLTextAreaElement.prototype : w.HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
  setter.call(el, value);
  el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
}

function boCurrentValue(el) {
  return el.isContentEditable ? el.textContent || "" : el.value || "";
}

function boFocusables(doc) {
  const sel = 'a[href],button,input,select,textarea,[tabindex],[contenteditable="true"]';
  return Array.from(doc.querySelectorAll(sel)).filter(
    (e) => !e.disabled && e.tabIndex >= 0 && e.getClientRects().length > 0
  );
}

// Effets par défaut qu'un KeyboardEvent synthétique ne déclenche pas.
function boKeyDefault(target, key, mods) {
  const tag = target.tagName ? target.tagName.toLowerCase() : "";
  const role = (target.getAttribute && target.getAttribute("role")) || "";
  if (key === "Enter") {
    if (tag === "input" && target.form && !["checkbox", "radio"].includes(target.type)) {
      target.form.requestSubmit();
      return "submit";
    }
    if (tag === "button" || (tag === "a" && target.href) || ["button", "link", "menuitem", "option", "tab"].includes(role)) {
      target.click();
      return "click";
    }
  } else if (key === " ") {
    if (tag === "button" || (tag === "input" && ["checkbox", "radio", "button", "submit"].includes(target.type)) ||
        ["button", "checkbox", "radio", "switch", "menuitem", "option", "tab"].includes(role)) {
      target.click();
      return "click";
    }
    if (boIsEditable(target)) {
      boSetValue(target, boCurrentValue(target) + " ");
      return "type";
    }
  } else if (key === "Tab") {
    const list = boFocusables(target.ownerDocument || document);
    const i = list.indexOf(target);
    const next = list[(i + (mods.shift ? -1 : 1) + list.length) % list.length];
    if (next) next.focus();
    return "focus";
  } else if (key === "Backspace" && boIsEditable(target)) {
    boSetValue(target, boCurrentValue(target).slice(0, -1));
    return "delete";
  } else if ((key === "ArrowDown" || key === "ArrowUp") && tag === "select") {
    const n = target.selectedIndex + (key === "ArrowDown" ? 1 : -1);
    if (n >= 0 && n < target.options.length) {
      target.selectedIndex = n;
      target.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return "select";
  } else if (key.length === 1 && !mods.ctrl && !mods.meta && !mods.alt && boIsEditable(target)) {
    boSetValue(target, boCurrentValue(target) + key);
    return "type";
  } else if (mods.ctrl && key.toLowerCase() === "a" && boIsEditable(target) && target.select) {
    target.select();
    return "selectAll";
  }
  return "";
}

var __boOptionSel = '[role="option"],[role="menuitem"],[role="menuitemradio"],[role="menuitemcheckbox"],[role="treeitem"]';

function boOptionScore(opt, msg) {
  const t = collapseWs(opt.getAttribute("aria-label") || opt.innerText || opt.textContent).toLowerCase();
  const want = collapseWs(String(msg.text !== undefined ? msg.text : msg.label || "")).toLowerCase();
  const val = msg.value !== undefined && msg.value !== "" ? String(msg.value) : "";
  if (val && (opt.getAttribute("data-value") === val || opt.id === val || opt.getAttribute("value") === val)) return 100;
  if (!want) return 0;
  if (t === want) return 90;
  if (t.startsWith(want)) return 60;
  if (t.includes(want)) return 50;
  return 0;
}

function boVisibleOptions(scope) {
  return Array.from(scope.querySelectorAll(__boOptionSel)).filter((o) => o.getClientRects().length > 0);
}

// Liste personnalisée : ouvrir si besoin, trouver l'option, la cliquer.
function boSelectCustom(el, msg) {
  const role = el.getAttribute("role") || "";
  const doc = el.ownerDocument;
  const controlledRoots = () => {
    const ids = ((el.getAttribute("aria-controls") || "") + " " + (el.getAttribute("aria-owns") || "")).trim();
    return ids ? ids.split(/\s+/).map((id) => doc.getElementById(id)).filter(Boolean) : [];
  };
  if (role === "option" || role === "menuitem" || role === "menuitemradio") {
    boRealClick(el);
    return { ok: true, action: "select", ref: msg.ref, text: collapseWs(el.innerText), custom: true };
  }
  const opened = role !== "listbox" && el.getAttribute("aria-expanded") !== "true";
  if (opened) boRealClick(el);
  const timeout = typeof msg.timeout === "number" ? msg.timeout : 2000;
  const start = Date.now();
  return new Promise((resolve) => {
    const attempt = () => {
      let scopes = controlledRoots();
      if (role === "listbox" || role === "menu" || role === "tree") scopes = [el].concat(scopes);
      let options = [];
      for (const s of scopes) options = options.concat(boVisibleOptions(s));
      if (options.length === 0) {
        options = boVisibleOptions(el).concat(boVisibleOptions(doc));
      }
      let best = null;
      let bestScore = 0;
      options.forEach((o, i) => {
        let sc = boOptionScore(o, msg);
        if (sc === 0 && typeof msg.index === "number" && i === msg.index) sc = 40;
        if (sc > bestScore) {
          best = o;
          bestScore = sc;
        }
      });
      if (best) {
        boReveal(best);
        boRealClick(best);
        resolve({
          ok: true, action: "select", ref: msg.ref, custom: true,
          text: collapseWs(best.innerText || best.textContent),
          value: best.getAttribute("data-value") || best.getAttribute("value") || "",
        });
      } else if (Date.now() - start >= timeout) {
        const seen = options.slice(0, 15).map((o) => collapseWs(o.innerText || o.textContent));
        resolve({ ok: false, action: "select", ref: msg.ref, error: "option introuvable", options: seen });
      } else {
        setTimeout(attempt, 100);
      }
    };
    attempt();
  });
}

function executeAct(msg) {
  if (msg.action === "scroll") {
    if (msg.ref) {
      const r = actElement(msg.ref);
      if (r.error) return { ok: false, action: "scroll", error: r.error };
      if (msg.dx || msg.dy) {
        r.el.scrollBy(msg.dx || 0, msg.dy || 0); // défiler dans un conteneur
      } else {
        r.el.scrollIntoView({ block: "center" });
      }
    } else if (msg.to === "top" || msg.to === "bottom") {
      window.scrollTo(0, msg.to === "top" ? 0 : document.documentElement.scrollHeight);
    } else {
      window.scrollBy(msg.dx || 0, msg.dy || 0);
    }
    const max = document.documentElement.scrollHeight - window.innerHeight;
    return {
      ok: true, action: "scroll", scrollY: Math.round(window.scrollY),
      atTop: window.scrollY <= 0, atBottom: window.scrollY >= max - 1,
    };
  }

  if (msg.action === "fill") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: "fill", error: r.error };
    const el = r.el;
    const tag = el.tagName.toLowerCase();
    if (tag === "input" && el.type === "file") {
      return { ok: false, action: "fill", ref: msg.ref, error: "champ fichier : uploadFile requis" };
    }
    if (tag === "select") {
      return { ok: false, action: "fill", ref: msg.ref, error: "liste déroulante : select requis" };
    }
    if (!boIsEditable(el)) {
      return { ok: false, action: "fill", ref: msg.ref, error: "élément non éditable" };
    }
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "fill", ref: msg.ref, error: "élément désactivé" };
    }
    boReveal(el);
    el.focus({ preventScroll: true });
    const text = msg.text === undefined ? "" : String(msg.text);
    boSetValue(el, msg.append ? boCurrentValue(el) + text : text);
    if (!el.isContentEditable) el.dispatchEvent(new Event("change", { bubbles: true }));
    return { ok: true, action: "fill", ref: msg.ref, value: el.type === "password" ? "•••" : boCurrentValue(el).slice(0, 200) };
  }

  if (msg.action === "press") {
    let target = document.activeElement || document.body;
    // Descendre dans les iframes / shadow roots focalisés.
    while (target && (target.shadowRoot && target.shadowRoot.activeElement)) target = target.shadowRoot.activeElement;
    try {
      while (target && target.tagName === "IFRAME" && target.contentDocument && target.contentDocument.activeElement) {
        target = target.contentDocument.activeElement;
      }
    } catch (e) {
      /* frame inaccessible */
    }
    if (msg.ref) {
      const r = actElement(msg.ref);
      if (r.error) return { ok: false, action: "press", error: r.error };
      target = r.el;
      if (target.focus) target.focus();
    }
    const raw = String(msg.key || "");
    const parts = raw === "+" ? ["+"] : raw.split("+").filter(Boolean);
    let key = parts.length ? parts[parts.length - 1] : "";
    if (!key) return { ok: false, action: "press", error: "touche manquante (key)" };
    const alias = { Space: " ", Esc: "Escape", Return: "Enter", Del: "Delete", Up: "ArrowUp", Down: "ArrowDown", Left: "ArrowLeft", Right: "ArrowRight" };
    if (alias[key]) key = alias[key];
    const m = new Set(parts.slice(0, -1).map((s) => s.toLowerCase()));
    const mods = {
      ctrl: m.has("control") || m.has("ctrl"),
      alt: m.has("alt"),
      shift: m.has("shift"),
      meta: m.has("meta") || m.has("cmd") || m.has("command"),
    };
    const init = {
      bubbles: true, cancelable: true, composed: true, key,
      code: key.length === 1 ? (/[a-z]/i.test(key) ? "Key" + key.toUpperCase() : "") : key,
      ctrlKey: mods.ctrl, altKey: mods.alt, shiftKey: mods.shift, metaKey: mods.meta,
    };
    const notPrevented = target.dispatchEvent(new KeyboardEvent("keydown", init));
    if (notPrevented && (key.length === 1 || key === "Enter")) {
      target.dispatchEvent(new KeyboardEvent("keypress", init));
    }
    const effect = notPrevented ? boKeyDefault(target, key, mods) : "";
    target.dispatchEvent(new KeyboardEvent("keyup", init));
    const res = { ok: true, action: "press", key: msg.key, target: boDescribe(target), effect: effect || undefined };
    if (effect === "focus") res.focused = boDescribe((target.ownerDocument || document).activeElement);
    return res;
  }

  if (msg.action === "select") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: "select", error: r.error };
    const el = r.el;
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "select", ref: msg.ref, error: "élément désactivé" };
    }
    if (el.tagName.toLowerCase() !== "select") return boSelectCustom(el, msg);
    const opts = Array.from(el.options);
    let idx = -1;
    if (msg.value !== undefined && msg.value !== "") {
      idx = opts.findIndex((o) => String(o.value) === String(msg.value));
    }
    if (idx < 0 && msg.text) {
      idx = opts.findIndex((o) => collapseWs(o.textContent) === collapseWs(msg.text));
      if (idx < 0) {
        const w = collapseWs(msg.text).toLowerCase();
        idx = opts.findIndex((o) => collapseWs(o.textContent).toLowerCase().includes(w));
      }
    }
    if (idx < 0 && typeof msg.index === "number") idx = msg.index;
    if (idx < 0 || idx >= opts.length) {
      return {
        ok: false, action: "select", ref: msg.ref, error: "option introuvable",
        options: opts.slice(0, 30).map((o) => collapseWs(o.textContent)),
      };
    }
    const setter = Object.getOwnPropertyDescriptor(boWin(el).HTMLSelectElement.prototype, "selectedIndex").set;
    setter.call(el, idx);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return { ok: true, action: "select", ref: msg.ref, value: el.value, text: collapseWs(opts[idx].textContent) };
  }

  if (msg.action === "check") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: "check", error: r.error };
    const el = r.el;
    const want = msg.checked !== false; // défaut : cocher
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "check", ref: msg.ref, error: "élément désactivé" };
    }
    const isNative = el.tagName.toLowerCase() === "input" && (el.type === "checkbox" || el.type === "radio");
    const elRole = el.getAttribute("role") || "";
    const isAria = ["checkbox", "radio", "switch", "menuitemcheckbox", "menuitemradio"].includes(elRole);
    if (!isNative && !isAria) {
      return { ok: false, action: "check", ref: msg.ref, error: "ni case à cocher ni rôle checkbox/radio/switch" };
    }
    if ((el.type === "radio" || elRole === "radio") && !want) {
      return { ok: false, action: "check", ref: msg.ref, error: "un radio ne se décoche pas" };
    }
    const read = () => (isNative ? el.checked : el.getAttribute("aria-checked") === "true");
    if (read() !== want) {
      boReveal(el);
      el.click(); // bascule native : click + input + change
    }
    return { ok: true, action: "check", ref: msg.ref, checked: read() };
  }

  if (msg.action === "focus" || msg.action === "blur" || msg.action === "clear") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: msg.action, error: r.error };
    const el = r.el;
    if (msg.action === "blur") {
      el.blur();
      el.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
      return { ok: true, action: "blur", ref: msg.ref };
    }
    boReveal(el);
    if (el.focus) el.focus({ preventScroll: true });
    if (msg.action === "clear") {
      if (!boIsEditable(el)) return { ok: false, action: "clear", ref: msg.ref, error: "élément non éditable" };
      boSetValue(el, "");
      if (!el.isContentEditable) el.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return { ok: true, action: msg.action, ref: msg.ref, focused: el.ownerDocument.activeElement === el };
  }

  // Seules click et hover restent ici : le reste va à act_extra.js
  // (sans ce garde, waitFor/clickAt/extract sans ref échouaient ici).
  if (msg.action !== "click" && msg.action !== "hover") return null;
  const r = actElement(msg.ref || "");
  if (r.error) return { ok: false, action: msg.action, error: r.error };
  const el = r.el;

  if (msg.action === "click") {
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "click", ref: msg.ref, error: "élément désactivé" };
    }
    const blocked = boPrepare(el, msg, "click");
    if (blocked) return blocked;
    boRealClick(el);
    return { ok: true, action: "click", ref: msg.ref };
  }

  if (msg.action === "hover") {
    if (el.getClientRects().length === 0) return { ok: false, action: "hover", ref: msg.ref, error: "élément invisible" };
    boReveal(el);
    for (const t of ["pointerover", "pointerenter", "mouseover", "mouseenter", "pointermove", "mousemove"]) {
      boMouse(el, t, t.endsWith("enter") ? { bubbles: false } : {});
    }
    return { ok: true, action: "hover", ref: msg.ref };
  }

  return null; // pas la sienne : act_extra.js prend le relais
}
