// collect.js — snapshot DOM : candidats plats avec parent, refs stables
// (Map ref → élément conservée en mémoire pour les futures actions),
// drapeaux viewport. Aucune coordonnée envoyée : pas de clic aux
// coordonnées ici. L'assemblage en arbre et la sélection sont dans l'hôte Rust.
// Traverse aussi les Shadow DOM ouverts et les iframes de même origine ;
// une iframe d'une autre origine est signalée par un texte, sans contenu.

var __boRefs = new Map();
var __boIds = new WeakMap(); // élément → ref : un élément garde sa ref
var __boCounter = 0;
// Nœuds textuels (titres, paragraphes, textes) : identifiant stable t1, t2…
// dans une table à part (jamais dans __boRefs : pas une cible d'action).
// Il sert au diff d'observe (since_snapshot_id) côté Rust.
var __boTids = new WeakMap();
var __boTextCounter = 0;
// Identité du document : tirée une fois au chargement du content script.
// Rechargement, navigation ou retour arrière vers la même URL : nouveau doc_id.
var __boDocId =
  "d" + Date.now().toString(36) + Math.random().toString(36).slice(2, 8);

var __boSel =
  'a[href],button,input,textarea,select,[contenteditable="true"],[tabindex],[role],[onclick],' +
  "h1,h2,h3,h4,h5,h6,p,nav,header,footer,main,section,article,aside,ul,ol,form,table," +
  "li,span,div,td,th,label,figcaption,iframe";

var __boContainers = new Set([
  "nav", "header", "footer", "main", "section", "article", "aside",
  "ul", "ol", "form", "table", "iframe",
]);

var __boInteractiveTags = new Set(["a", "button", "input", "textarea", "select"]);

// Parent logique : élément parent, hôte d'un shadow root, ou iframe
// porteuse quand on remonte du <html> d'un document de frame.
function __boParentOf(el) {
  if (el.parentElement) return el.parentElement;
  const root = el.parentNode;
  if (root && root.host) return root.host;
  try {
    const win = el.ownerDocument && el.ownerDocument.defaultView;
    return (win && win !== window && win.frameElement) || null;
  } catch (e) {
    return null;
  }
}

// Décalage d'un document de frame dans le viewport de la page principale.
function __boFrameOffset(doc) {
  let x = 0;
  let y = 0;
  let win = doc.defaultView;
  try {
    while (win && win !== window && win.frameElement) {
      const fe = win.frameElement;
      const r = fe.getBoundingClientRect();
      x += r.left + fe.clientLeft;
      y += r.top + fe.clientTop;
      win = fe.ownerDocument.defaultView;
    }
  } catch (e) {
    /* frame inaccessible : décalage partiel */
  }
  return { x, y };
}

// Rectangle en pixels CSS du viewport principal (frames comprises).
function boViewportRect(el) {
  const r = el.getBoundingClientRect();
  const off = __boFrameOffset(el.ownerDocument);
  return {
    left: r.left + off.x,
    top: r.top + off.y,
    right: r.right + off.x,
    bottom: r.bottom + off.y,
    width: r.width,
    height: r.height,
  };
}

function __boFrameDoc(iframe) {
  try {
    const d = iframe.contentDocument;
    return d && d.documentElement ? d : null;
  } catch (e) {
    return null;
  }
}

function collectSnapshot(scope) {
  // Refs stables : un élément toujours présent garde la même ref d'un
  // snapshot à l'autre (find puis find, observe puis act). Seuls les
  // éléments retirés du DOM sont oubliés ; une navigation repart de zéro.
  for (const [r, el] of __boRefs) {
    if (!el.isConnected) __boRefs.delete(r);
  }
  const snapshotId = "s" + Math.random().toString(36).slice(2, 8);
  const vh = window.innerHeight;
  const vw = window.innerWidth;
  const seen = new Map(); // element -> index dans elements
  const elements = [];
  const roots = [document];

  const parentIndex = (el) => {
    for (let anc = __boParentOf(el); anc; anc = __boParentOf(anc)) {
      if (seen.has(anc)) return seen.get(anc);
    }
    return -1;
  };

  for (let q = 0; q < roots.length && elements.length < 2500; q++) {
    const root = roots[q];
    for (const host of root.querySelectorAll("*")) {
      if (host.shadowRoot) roots.push(host.shadowRoot);
    }
    for (const el of root.querySelectorAll(__boSel)) {
      if (elements.length >= 2500) break;
      if (el.getClientRects().length === 0) continue; // invisible : jamais collecté
      const tag = el.tagName.toLowerCase();
      let roleAttr = el.getAttribute("role") || "";
      // Zone nommée sans rôle (div aria-label : zone de dépôt, panneau) : groupe.
      if (!roleAttr && tag === "div" && (el.getAttribute("aria-label") || "").trim()) roleAttr = "group";
      const interactive =
        tag !== "iframe" &&
        (__boInteractiveTags.has(tag) ||
          roleAttr !== "" ||
          el.getAttribute("contenteditable") === "true" ||
          el.hasAttribute("tabindex") ||
          el.hasAttribute("onclick") ||
          el.getAttribute("draggable") === "true") &&
        roleAttr !== "group";
      const dText = directTextOf(el);
      if ((tag === "div" || tag === "span") && !interactive && dText === "" && roleAttr !== "group") {
        continue; // conteneur vide : pas un candidat
      }
      const r = boViewportRect(el);
      const inViewport = r.bottom > 0 && r.top < vh && r.right > 0 && r.left < vw;
      const partial =
        inViewport && (r.top < 0 || r.bottom > vh || r.left < 0 || r.right > vw);
      const isHeading = /^h[1-6]$/.test(tag);
      const isPara = tag === "p";

      const parent = parentIndex(el);
      const index = elements.length;
      seen.set(el, index);

      let ref = "";
      if (interactive || __boContainers.has(tag) || roleAttr === "group") {
        ref = __boIds.get(el) || "e" + ++__boCounter;
        __boIds.set(el, ref);
        __boRefs.set(ref, el);
      }
      let nid = "";
      if (!ref) {
        nid = __boTids.get(el) || "t" + ++__boTextCounter;
        __boTids.set(el, nid);
      }

      elements.push({
        tag,
        type: tag === "input" ? el.type || "" : "",
        id: el.id || "",
        role: roleAttr,
        level: isHeading ? Number(tag[1]) : 0,
        name: interactive ? nameOf(el) : (el.getAttribute("aria-label") || "").trim().slice(0, 80),
        href: tag === "a" ? el.getAttribute("href") || "" : "",
        text: isHeading ? textOf(el, 200) : isPara ? textOf(el, 400) : dText,
        value: interactive ? fieldValueOf(el) : "",
        interactive,
        disabled: !!(el.disabled || el.getAttribute("aria-disabled") === "true"),
        states: statesOf(el),
        inViewport,
        partial,
        parent,
        ref,
        nid,
      });

      if (tag === "iframe") {
        const doc = __boFrameDoc(el);
        if (doc) {
          roots.push(doc);
        } else {
          let origin = el.getAttribute("src") || "";
          try {
            origin = new URL(origin, location.href).host || origin;
          } catch (e) {
            /* src illisible */
          }
          elements.push({
            tag: "span", type: "", id: "", role: "", level: 0, name: "", href: "",
            text: "[iframe d'une autre origine (" + origin + ") : contenu inaccessible]",
            value: "", interactive: false, disabled: false, states: {},
            inViewport, partial, parent: index, ref: "",
          });
        }
      }
    }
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
    doc_id: __boDocId,
    url: location.href,
    title: document.title,
    viewport,
    elements,
  };
}
