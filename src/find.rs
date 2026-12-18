// find.rs — recherche d'éléments dans un snapshot complet, côté Rust :
// rôle (implicite compris, avec alias), tag, nom/texte (sans casse ni
// accents), id, href. Les refs renvoyées sont celles de ce snapshot.

use crate::protocol::Snapshot;
use crate::roles::implicit_role;
use serde_json::{json, Value};

/// Minuscules, accents retirés, espaces réduits.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        let base = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'œ' => {
                out.push('o');
                'e'
            }
            '\u{a0}' => ' ',
            c => c,
        };
        out.push(base);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Familles de rôles équivalents (vrais synonymes seulement : « text »,
/// rôle des simples textes, n'en fait jamais partie).
pub fn role_matches(wanted: &str, actual: &str) -> bool {
    let w = wanted.to_lowercase();
    if w == actual {
        return true;
    }
    let groups: &[&[&str]] = &[
        &["textbox", "searchbox", "entry"],
        &["combobox", "select", "listbox", "dropdown"],
        &["checkbox", "switch"],
        &["menuitem", "menuitemradio", "menuitemcheckbox"],
        &["option", "treeitem"],
        &["heading", "title"],
    ];
    groups
        .iter()
        .any(|g| g.contains(&w.as_str()) && g.contains(&actual))
}

fn str_field<'a>(q: &'a Value, k: &str) -> Option<&'a str> {
    q.get(k).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
}

pub fn find(page: &Snapshot, q: &Value) -> Value {
    let limit = q.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
    let role = str_field(q, "role");
    let tag = str_field(q, "tag");
    let name = str_field(q, "name").map(fold);
    let text = str_field(q, "text").map(fold);
    let id = str_field(q, "id");
    let href = str_field(q, "href");
    let no_criteria = role.is_none()
        && tag.is_none()
        && name.is_none()
        && text.is_none()
        && id.is_none()
        && href.is_none();
    let mut out = Vec::new();
    let mut total = 0;
    for el in &page.elements {
        let r = implicit_role(el);
        if role.is_some_and(|w| !role_matches(w, &r)) {
            continue;
        }
        if tag.is_some_and(|t| !t.eq_ignore_ascii_case(&el.tag)) {
            continue;
        }
        if id.is_some_and(|i| i != el.id) {
            continue;
        }
        if href.is_some_and(|h| !el.href.contains(h)) {
            continue;
        }
        if let Some(n) = &name {
            if !fold(&el.name).contains(n.as_str()) {
                continue;
            }
        }
        if let Some(t) = &text {
            let hay = if el.text.is_empty() {
                fold(&el.name)
            } else {
                fold(&el.text)
            };
            if !hay.contains(t.as_str()) {
                continue;
            }
        }
        if no_criteria && el.ref_.is_empty() {
            continue; // sans critère : seulement ce qui se manipule
        }
        total += 1;
        if out.len() >= limit {
            continue;
        }
        let mut m = json!({"role": r, "tag": el.tag});
        let o = m.as_object_mut().expect("objet");
        for (k, v) in [
            ("ref", &el.ref_),
            ("name", &el.name),
            ("id", &el.id),
            ("href", &el.href),
            ("value", &el.value),
        ] {
            if !v.is_empty() {
                o.insert(k.into(), json!(v));
            }
        }
        if !el.text.is_empty() && !el.interactive {
            o.insert("text".into(), json!(el.text));
        }
        if el.disabled {
            o.insert("disabled".into(), json!(true));
        }
        if !el.states.is_empty() {
            o.insert("states".into(), Value::Object(el.states.clone()));
        }
        o.insert("inViewport".into(), json!(el.in_viewport));
        out.push(m);
    }
    json!({"ok": true, "action": "find", "count": total, "returned": out.len(),
           "snapshot_id": page.snapshot_id, "elements": out})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Snapshot {
        serde_json::from_value(json!({"scope": "full_page", "snapshot_id": "s9", "elements": [
            {"tag": "a", "href": "/wiki/Rust", "name": "Rust (langage)", "interactive": true, "ref": "e1", "parent": -1},
            {"tag": "input", "type": "search", "name": "Rechercher sur Wikipédia", "interactive": true, "ref": "e2", "parent": -1},
            {"tag": "h2", "text": "Histoire", "parent": -1},
            {"tag": "div", "role": "combobox", "name": "Pays", "interactive": true, "ref": "e3", "parent": -1},
            {"tag": "button", "name": "Envoyer", "interactive": true, "disabled": true, "ref": "e4", "parent": -1}
        ]})).unwrap()
    }

    #[test]
    fn pli_accents_casse() {
        assert_eq!(fold("  Élève   ÇA va "), "eleve ca va");
        assert_eq!(fold("Cœur"), "coeur");
    }

    #[test]
    fn par_role_implicite() {
        let v = find(&page(), &json!({"role": "link"}));
        assert_eq!(v["count"], 1);
        assert_eq!(v["elements"][0]["ref"], "e1");
        let v = find(&page(), &json!({"role": "textbox"}));
        assert_eq!(v["elements"][0]["ref"], "e2"); // searchbox ≈ textbox
        assert_eq!(v["count"], 1); // les simples textes ne sont pas des champs
    }

    #[test]
    fn par_nom_sans_accents() {
        let v = find(&page(), &json!({"name": "wikipedia"}));
        assert_eq!(v["elements"][0]["ref"], "e2");
        let v = find(&page(), &json!({"text": "histoire"}));
        assert_eq!(v["elements"][0]["role"], "heading");
        let v = find(&page(), &json!({"role": "dropdown"}));
        assert_eq!(v["elements"][0]["ref"], "e3");
    }

    #[test]
    fn sans_critere_et_limite() {
        let v = find(&page(), &json!({}));
        assert_eq!(v["count"], 4);
        let v = find(&page(), &json!({"limit": 2}));
        assert_eq!(v["returned"], 2);
        assert_eq!(v["count"], 4);
        assert_eq!(
            find(&page(), &json!({"name": "Envoyer"}))["elements"][0]["disabled"],
            true
        );
    }
}
