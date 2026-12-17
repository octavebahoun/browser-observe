// collect.js — snapshot DOM : candidats plats avec parent, refs temporaires
// (Map ref → élément conservée en mémoire pour les futures actions),
// drapeaux viewport. Aucun coordonnées : pas de clic aux coordonnées ici.
// L'assemblage en arbre et la sélection sont dans l'hôte Rust.

var __boRefs = new Map();
var __boCounter = 0;

var __boSel =
  'a[href],button,input,textarea,select,[contenteditable="true"],[tabindex],[role],' +
  "h1,h2,h3,h4,h5,h6,p,nav,header,footer,main,section,article,aside,ul,ol,form,table," +
  "li,span,div,td,th,label,figcaption";

var __boContainers = new Set([
  "nav", "header", "footer", "main", "section", "article", "aside",
  "ul", "ol", "form", "table",
]);

var __boInteractiveTags = new Set(["a", "button", "input", "textarea", "select"]);

function collectSnapshot(scope) {
  __boRefs.clear();
  const snapshotId = "s" + Math.random().toString(36).slice(2, 8);
  const vh = window.innerHeight;
  const vw = window.innerWidth;
  const seen = new Map(); // element -> index dans elements
  const elements = [];

  for (const el of document.querySelectorAll(__boSel)) {
    if (elements.length >= 2500) break;
    if (el.getClientRects().length === 0) continue; // invisible : jamais collecté
    const tag = el.tagName.toLowerCase();
    const roleAttr = el.getAttribute("role") || "";
    const interactive =
      __boInteractiveTags.has(tag) ||
      roleAttr !== "" ||
      el.getAttribute("contenteditable") === "true" ||
      el.hasAttribute("tabindex");
    const dText = directTextOf(el);
    if ((tag === "div" || tag === "span") && !interactive && dText === "") {
      continue; // conteneur vide : pas un candidat
    }
    const r = el.getBoundingClientRect();
    const inViewport =
      r.bottom > 0 && r.top < vh && r.right > 0 && r.left < vw;
    const partial =
      inViewport && (r.top < 0 || r.bottom > vh || r.left < 0 || r.right > vw);
    const isHeading = /^h[1-6]$/.test(tag);
    const isPara = tag === "p";

    let parent = -1;
    for (let anc = el.parentElement; anc; anc = anc.parentElement) {
      if (seen.has(anc)) {
        parent = seen.get(anc);
        break;
      }
    }
    seen.set(el, elements.length);

    let ref = "";
    if (interactive || __boContainers.has(tag)) {
      ref = "e" + ++__boCounter;
      __boRefs.set(ref, el);
    }

    elements.push({
      tag,
      type: tag === "input" ? el.type || "" : "",
      id: el.id || "",
      role: roleAttr,
      level: isHeading ? Number(tag[1]) : 0,
      name: interactive ? nameOf(el) : "",
      href: tag === "a" ? el.getAttribute("href") || "" : "",
      text: isHeading ? textOf(el, 200) : isPara ? textOf(el, 400) : dText,
      interactive,
      disabled: !!(el.disabled || el.getAttribute("aria-disabled") === "true"),
      states: statesOf(el),
      inViewport,
      partial,
      parent,
      ref,
    });
  }

  const scrollHeight = document.documentElement.scrollHeight;
  const viewport = {
    width: vw,
    height: vh,
    scrollY: Math.round(window.scrollY),
    scrollHeight,
    progress:
      scrollHeight > vh
        ? Math.round(Math.min(1, Math.max(0, window.scrollY / (scrollHeight - vh))) * 100) / 100
        : 0,
    canScrollUp: window.scrollY > 0,
    canScrollDown: window.scrollY + vh < scrollHeight - 1,
  };

  return {
    scope,
    snapshot_id: snapshotId,
    url: location.href,
    title: document.title,
    viewport,
    elements,
  };
}
