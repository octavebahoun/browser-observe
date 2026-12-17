// act.js — exécution des actions noyau dans la page, ciblées par ref.
// click : DOM d'abord (element.click). hover : événements souris
// synthétiques (le :hover CSS ne suit pas, il faut une vraie souris).
// scroll : page par dx/dy, ou élément par ref ramené en vue.

function actElement(ref) {
  const el = __boRefs.get(ref);
  if (!el) return { error: "ref inconnu: " + ref };
  if (!el.isConnected) return { error: "élément détaché: " + ref };
  return { el };
}

function executeAct(msg) {
  if (msg.action === "scroll") {
    if (msg.ref) {
      const r = actElement(msg.ref);
      if (r.error) return { ok: false, action: "scroll", error: r.error };
      r.el.scrollIntoView({ block: "center" });
    } else {
      window.scrollBy(msg.dx || 0, msg.dy || 0);
    }
    return { ok: true, action: "scroll", scrollY: Math.round(window.scrollY) };
  }

  if (msg.action === "fill") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: "fill", error: r.error };
    const el = r.el;
    const tag = el.tagName.toLowerCase();
    const isEditable =
      tag === "input" ||
      tag === "textarea" ||
      el.getAttribute("contenteditable") === "true";
    if (!isEditable) {
      return { ok: false, action: "fill", ref: msg.ref, error: "élément non éditable" };
    }
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "fill", ref: msg.ref, error: "élément désactivé" };
    }
    if (tag === "input" && el.type === "file") {
      return { ok: false, action: "fill", ref: msg.ref, error: "champ fichier : uploadFile requis" };
    }
    const text = msg.text || "";
    el.focus();
    if (el.getAttribute("contenteditable") === "true") {
      el.textContent = msg.append ? (el.textContent || "") + text : text;
      el.dispatchEvent(new InputEvent("input", { bubbles: true }));
    } else {
      // Setter natif : les frameworks (React, Vue) voient le changement.
      const proto =
        tag === "textarea" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, "value").set;
      setter.call(el, msg.append ? el.value + text : text);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return { ok: true, action: "fill", ref: msg.ref };
  }

  if (msg.action === "press") {
    let target = document.activeElement || document.body;
    if (msg.ref) {
      const r = actElement(msg.ref);
      if (r.error) return { ok: false, action: "press", error: r.error };
      target = r.el;
      if (target.focus) target.focus();
    }
    const parts = String(msg.key || "").split("+").filter(Boolean);
    const key = parts.length ? parts[parts.length - 1] : "";
    if (!key) return { ok: false, action: "press", error: "touche manquante (key)" };
    const mods = new Set(parts.slice(0, -1).map((s) => s.toLowerCase()));
    const init = {
      bubbles: true,
      cancelable: true,
      key,
      ctrlKey: mods.has("control") || mods.has("ctrl"),
      altKey: mods.has("alt"),
      shiftKey: mods.has("shift"),
      metaKey: mods.has("meta") || mods.has("cmd") || mods.has("command"),
    };
    for (const t of ["keydown", "keypress", "keyup"]) {
      target.dispatchEvent(new KeyboardEvent(t, init));
    }
    return { ok: true, action: "press", key: msg.key };
  }

  if (msg.action === "select") {
    const r = actElement(msg.ref || "");
    if (r.error) return { ok: false, action: "select", error: r.error };
    const el = r.el;
    if (el.tagName.toLowerCase() !== "select") {
      return { ok: false, action: "select", ref: msg.ref, error: "élément non select natif" };
    }
    if (el.disabled) {
      return { ok: false, action: "select", ref: msg.ref, error: "élément désactivé" };
    }
    const opts = Array.from(el.options);
    let idx = -1;
    if (msg.value !== undefined && msg.value !== "") {
      idx = opts.findIndex((o) => String(o.value) === String(msg.value));
    }
    if (idx < 0 && msg.text) {
      idx = opts.findIndex((o) => collapseWs(o.textContent) === collapseWs(msg.text));
    }
    if (idx < 0 && typeof msg.index === "number") idx = msg.index;
    if (idx < 0 || idx >= opts.length) {
      return { ok: false, action: "select", ref: msg.ref, error: "option introuvable" };
    }
    const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "selectedIndex").set;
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
    const isAria = elRole === "checkbox" || elRole === "radio";
    if (!isNative && !isAria) {
      return { ok: false, action: "check", ref: msg.ref, error: "ni case à cocher ni rôle checkbox/radio" };
    }
    if (isNative && el.type === "radio" && !want) {
      return { ok: false, action: "check", ref: msg.ref, error: "un radio ne se décoche pas" };
    }
    const current = isNative ? el.checked : el.getAttribute("aria-checked") === "true";
    if (current !== want) el.click(); // bascule native : click + input + change
    const after = isNative ? el.checked : el.getAttribute("aria-checked") === "true";
    return { ok: true, action: "check", ref: msg.ref, checked: after };
  }

  const r = actElement(msg.ref || "");
  if (r.error) return { ok: false, action: msg.action, error: r.error };
  const el = r.el;

  if (msg.action === "click") {
    if (el.disabled || el.getAttribute("aria-disabled") === "true") {
      return { ok: false, action: "click", ref: msg.ref, error: "élément désactivé" };
    }
    el.click();
    return { ok: true, action: "click", ref: msg.ref };
  }

  if (msg.action === "hover") {
    const o = { bubbles: true, cancelable: true, view: window };
    el.dispatchEvent(new MouseEvent("mouseover", o));
    el.dispatchEvent(new MouseEvent("mouseenter", { ...o, bubbles: false }));
    el.dispatchEvent(new MouseEvent("mousemove", o));
    return { ok: true, action: "hover", ref: msg.ref };
  }

  return null; // pas la sienne : act_extra.js prend le relais
}
