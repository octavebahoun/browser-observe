// names.js — lectures ponctuelles sur un élément DOM : nom accessible,
// texte, texte direct, états ARIA. Aucune collecte, aucune structure.

function collapseWs(s) {
  return (s || "").trim().replace(/\s+/g, " ");
}

function nameOf(el) {
  const aria = el.getAttribute ? el.getAttribute("aria-label") : null;
  if (aria && aria.trim()) return aria.trim().slice(0, 80);
  const text = collapseWs(el.innerText).slice(0, 80);
  if (text) return text;
  return collapseWs(el.value || el.placeholder || el.alt || el.title).slice(0, 80);
}

function textOf(el, max) {
  return collapseWs(el.innerText).slice(0, max);
}

// Texte des nœuds texte directs uniquement (pas celui des enfants).
function directTextOf(el) {
  let t = "";
  for (const node of el.childNodes) {
    if (node.nodeType === 3) t += node.textContent;
  }
  return collapseWs(t).slice(0, 200);
}

function statesOf(el) {
  const s = {};
  const aria = (n) => (el.getAttribute ? el.getAttribute(n) : null);
  if (el.checked === true || aria("aria-checked") === "true") s.checked = true;
  if (el.selected === true || aria("aria-selected") === "true") s.selected = true;
  if (aria("aria-expanded") === "true") s.expanded = true;
  if (aria("aria-pressed") === "true") s.pressed = true;
  const current = aria("aria-current");
  if (current && current !== "false") s.current = true;
  return s;
}
