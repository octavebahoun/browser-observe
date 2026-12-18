// names.js — lectures ponctuelles sur un élément DOM : nom accessible,
// texte, texte direct, états ARIA. Aucune collecte, aucune structure.

function collapseWs(s) {
  return (s || "").trim().replace(/\s+/g, " ");
}

// Nom accessible simplifié : aria-label, aria-labelledby, <label> des
// champs, texte visible, puis placeholder/alt/title ; la valeur ne sert
// de nom qu'aux boutons input (submit, button).
function nameOf(el) {
  const attr = (n) => (el.getAttribute ? el.getAttribute(n) : null);
  const aria = attr("aria-label");
  if (aria && aria.trim()) return aria.trim().slice(0, 80);
  const by = attr("aria-labelledby");
  if (by) {
    const doc = el.ownerDocument || document;
    const t = by.split(/\s+/).map((id) => doc.getElementById(id)).filter(Boolean)
      .map((n) => collapseWs(n.innerText || n.textContent)).join(" ");
    if (t.trim()) return collapseWs(t).slice(0, 80);
  }
  const tag = el.tagName ? el.tagName.toLowerCase() : "";
  const isField = tag === "input" || tag === "select" || tag === "textarea";
  if (isField && el.labels && el.labels.length) {
    const t = collapseWs(Array.from(el.labels).map(labelTextOf).join(" "));
    if (t) return t.slice(0, 80);
  }
  if (!isField) {
    const text = collapseWs(el.innerText).slice(0, 80);
    if (text) return text;
  }
  const t = (el.type || "").toLowerCase();
  const btnValue = tag === "input" && ["submit", "button", "reset"].includes(t) ? el.value : "";
  return collapseWs(btnValue || el.placeholder || el.alt || attr("title") || "").slice(0, 80);
}

// Texte d'un <label> sans celui des champs qu'il contient (options d'un select…).
function labelTextOf(label) {
  let t = "";
  for (const n of label.childNodes) {
    if (n.nodeType === 3) t += n.textContent;
    else if (n.nodeType === 1 && !/^(SELECT|INPUT|TEXTAREA|BUTTON)$/.test(n.tagName)) t += " " + (n.innerText || n.textContent);
  }
  return collapseWs(t);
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

// Valeur courante d'un champ (jamais celle d'un mot de passe).
function fieldValueOf(el) {
  const tag = el.tagName.toLowerCase();
  if (tag === "input") {
    const t = (el.type || "").toLowerCase();
    if (t === "password" || t === "hidden") return "";
    if (t === "checkbox" || t === "radio" || t === "file") return "";
    return String(el.value || "").slice(0, 100);
  }
  if (tag === "textarea") return String(el.value || "").slice(0, 100);
  const role = el.getAttribute("role") || "";
  if (role === "combobox" || role === "textbox" || role === "spinbutton" || role === "slider") {
    const v = el.getAttribute("aria-valuetext") || el.getAttribute("aria-valuenow");
    if (v) return v.slice(0, 100);
    if (el.isContentEditable || role === "combobox") return collapseWs(el.innerText).slice(0, 100);
  }
  if (tag === "select") {
    const o = el.options[el.selectedIndex];
    return o ? collapseWs(o.textContent).slice(0, 100) : "";
  }
  return "";
}
