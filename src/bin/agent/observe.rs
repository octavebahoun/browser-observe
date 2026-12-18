// observe.rs — lecture des réponses du serveur côté agent : l'arbre
// observe aplati (avec les ancêtres de chaque nœud), les résultats de
// find, et une signature de page pour détecter « quelque chose a changé ».

use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct El {
    pub ref_: String,
    pub role: String,
    pub name: String,
    pub text: String,
    pub href: String,
    pub id: String,
    pub value: String,
    pub states: Value,
    pub disabled: bool,
    /// Visible à l'écran (scope viewport, ou inViewport de find).
    pub visible: bool,
    /// (rôle, nom) des ancêtres, du plus proche au plus lointain.
    pub ancestors: Vec<(String, String)>,
    /// Position dans l'ordre du document.
    pub order: usize,
}

impl El {
    pub fn label(&self) -> String {
        let n = if self.name.is_empty() {
            &self.text
        } else {
            &self.name
        };
        let short: String = n.chars().take(50).collect();
        let r = if self.ref_.is_empty() {
            String::new()
        } else {
            format!(" [{}]", self.ref_)
        };
        format!("{} « {} »{r}", self.role, short)
    }
    pub fn state(&self, k: &str) -> bool {
        self.states
            .get(k)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Obs {
    pub url: String,
    pub title: String,
    pub els: Vec<El>,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn walk(nodes: &Value, anc: &mut Vec<(String, String)>, visible: bool, out: &mut Vec<El>) {
    let Some(arr) = nodes.as_array() else { return };
    for n in arr {
        let el = El {
            ref_: s(n, "ref"),
            role: s(n, "role"),
            name: s(n, "name"),
            text: s(n, "text"),
            href: s(n, "href"),
            id: s(n, "id"),
            value: s(n, "value"),
            states: n.get("states").cloned().unwrap_or(Value::Null),
            disabled: n.get("disabled").and_then(|d| d.as_bool()).unwrap_or(false),
            visible,
            ancestors: anc.iter().rev().cloned().collect(),
            order: out.len(),
        };
        let me = (el.role.clone(), el.name.clone());
        out.push(el);
        if let Some(ch) = n.get("children") {
            anc.push(me);
            walk(ch, anc, visible, out);
            anc.pop();
        }
    }
}

pub fn parse(v: &Value) -> Obs {
    let scope = s(v, "scope");
    let mut els = Vec::new();
    walk(
        &v["elements"],
        &mut Vec::new(),
        scope == "viewport",
        &mut els,
    );
    Obs {
        url: s(v, "url"),
        title: s(v, "title"),
        els,
    }
}

pub fn from_find(v: &Value) -> Vec<El> {
    let Some(arr) = v["elements"].as_array() else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .map(|(i, n)| El {
            ref_: s(n, "ref"),
            role: s(n, "role"),
            name: s(n, "name"),
            text: s(n, "text"),
            href: s(n, "href"),
            id: s(n, "id"),
            value: s(n, "value"),
            states: n.get("states").cloned().unwrap_or(Value::Null),
            disabled: n.get("disabled").and_then(|d| d.as_bool()).unwrap_or(false),
            visible: n
                .get("inViewport")
                .and_then(|d| d.as_bool())
                .unwrap_or(false),
            ancestors: Vec::new(),
            order: i,
        })
        .collect()
}

/// Empreinte de ce qui est visible : URL, titre, et pour chaque nœud
/// rôle, nom, texte, valeur, états. Deux empreintes égales : rien n'a bougé.
pub fn signature(o: &Obs) -> String {
    let mut sig = format!("{}|{}", o.url, o.title);
    for e in &o.els {
        sig.push_str(&format!(
            "|{}:{}:{}:{}:{}",
            e.role, e.name, e.text, e.value, e.states
        ));
    }
    sig
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({"type": "observe_result", "scope": "viewport", "url": "http://x/", "title": "T", "elements": [
            {"ref": "e1", "role": "dialog", "name": "Cookies", "children": [
                {"ref": "e2", "role": "button", "name": "Tout accepter"}]},
            {"role": "heading", "text": "Inscription", "level": 2},
            {"ref": "e3", "role": "checkbox", "name": "CGU", "states": {"checked": true}, "disabled": false}
        ]})
    }

    #[test]
    fn aplatit_avec_ancetres() {
        let o = parse(&sample());
        assert_eq!(o.els.len(), 4);
        assert_eq!(o.els[1].name, "Tout accepter");
        assert_eq!(
            o.els[1].ancestors,
            vec![("dialog".to_string(), "Cookies".to_string())]
        );
        assert!(o.els[1].visible);
        assert!(o.els[3].state("checked"));
        assert_eq!(o.els[2].label(), "heading « Inscription »");
    }

    #[test]
    fn signature_suit_les_etats() {
        let a = parse(&sample());
        let mut v = sample();
        v["elements"][2]["states"] = json!({});
        assert_ne!(signature(&a), signature(&parse(&v)));
        assert_eq!(signature(&a), signature(&parse(&sample())));
    }

    #[test]
    fn lit_find() {
        let v = json!({"elements": [{"ref": "e9", "role": "link", "name": "Rust", "inViewport": true}]});
        let f = from_find(&v);
        assert_eq!(f[0].ref_, "e9");
        assert!(f[0].visible);
    }
}
