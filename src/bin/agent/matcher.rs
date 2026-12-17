// matcher.rs — choix de l'élément visé : nom flou (identique 100, casse
// 90, accents/ponctuation 80, préfixe 60, contient 50, tous les mots 30),
// rôle avec alias, href, id, ancêtre (`within`), `nth`. Bonus : a une
// ref, actif, visible. Tout est du code déterministe.

use crate::observe::El;
use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
pub struct Want {
    pub name: Option<String>,
    pub contains: Option<String>,
    pub text: Option<String>,
    pub role: Option<String>,
    pub href: Option<String>,
    pub id: Option<String>,
    /// Ancêtre : rôle (« dialog ») ou nom (« Inscription »).
    pub within: Option<String>,
    pub nth: Option<usize>,
    pub exact: bool,
}

impl Want {
    pub fn from_value(v: &Value) -> Want {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
        Want {
            name: s("name"),
            contains: s("contains"),
            text: s("text"),
            role: s("role"),
            href: s("href"),
            id: s("id"),
            within: s("within"),
            nth: v.get("nth").and_then(|x| x.as_u64()).map(|x| x as usize),
            exact: v.get("exact").and_then(|x| x.as_bool()).unwrap_or(false),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.contains.is_none()
            && self.text.is_none()
            && self.role.is_none()
            && self.href.is_none()
            && self.id.is_none()
    }

    pub fn describe(&self) -> String {
        let mut p = Vec::new();
        if let Some(r) = &self.role {
            p.push(r.clone());
        }
        if let Some(n) = &self.name {
            p.push(format!("« {n} »"));
        }
        if let Some(c) = &self.contains {
            p.push(format!("~« {c} »"));
        }
        if let Some(t) = &self.text {
            p.push(format!("texte « {t} »"));
        }
        if let Some(h) = &self.href {
            p.push(format!("href~{h}"));
        }
        if let Some(i) = &self.id {
            p.push(format!("#{i}"));
        }
        if let Some(w) = &self.within {
            p.push(format!("dans {w}"));
        }
        if let Some(n) = self.nth {
            p.push(format!("n°{n}"));
        }
        if p.is_empty() {
            "(cible vide)".into()
        } else {
            p.join(" ")
        }
    }

    /// Requête `find` côté serveur (recherche large, sans accents).
    pub fn find_query(&self) -> Value {
        let mut q = json!({"type": "find", "limit": 50});
        if let Some(r) = &self.role {
            q["role"] = json!(r);
        }
        if let Some(n) = self.name.as_ref().or(self.contains.as_ref()) {
            q["name"] = json!(n);
        } else if let Some(t) = &self.text {
            q["text"] = json!(t);
        }
        if let Some(i) = &self.id {
            q["id"] = json!(i);
        }
        if let Some(h) = &self.href {
            q["href"] = json!(h);
        }
        q
    }
}

/// Minuscules, accents et ponctuation retirés, espaces réduits.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        let b = match c {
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
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        out.push(b);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn name_score(want: &str, have: &str, exact: bool) -> u32 {
    if have.is_empty() {
        return 0;
    }
    if want == have {
        return 100;
    }
    if exact {
        return 0;
    }
    if want.to_lowercase() == have.to_lowercase() {
        return 90;
    }
    let (w, h) = (fold(want), fold(have));
    if w.is_empty() {
        return 0;
    }
    if w == h {
        return 80;
    }
    if h.starts_with(&w) {
        return 60;
    }
    if h.contains(&w) {
        return 50;
    }
    if w.split(' ').all(|word| h.split(' ').any(|hw| hw == word)) {
        return 30;
    }
    0
}

/// Rôles équivalents pour écrire un objectif sans connaître le site.
pub fn role_ok(want: &str, have: &str) -> bool {
    let w = want.to_lowercase();
    if w == have {
        return true;
    }
    let groups: &[&[&str]] = &[
        &["button", "submit"],
        &["textbox", "searchbox", "input", "field", "entry"],
        &["combobox", "select", "listbox", "dropdown"],
        &["checkbox", "switch", "check box"],
        &["radio", "radio button"],
        &["link", "a"],
        &["menuitem", "menuitemradio", "menuitemcheckbox", "menu item"],
        &["option", "treeitem", "item"],
        &["heading", "title"],
        &["file", "upload"],
        &["group", "zone", "region"],
        &["list", "ul", "ol"],
    ];
    groups
        .iter()
        .any(|g| g.contains(&w.as_str()) && g.contains(&have))
}

/// Score d'un élément (0 = ne correspond pas).
pub fn score(e: &El, w: &Want) -> u32 {
    if let Some(r) = &w.role {
        if !role_ok(r, &e.role) {
            return 0;
        }
    }
    if let Some(i) = &w.id {
        if &e.id != i {
            return 0;
        }
    }
    if let Some(h) = &w.href {
        if !e.href.contains(h.as_str()) {
            return 0;
        }
    }
    if let Some(within) = &w.within {
        let fw = fold(within);
        if !e
            .ancestors
            .iter()
            .any(|(r, n)| role_ok(within, r) || (!n.is_empty() && fold(n).contains(&fw)))
        {
            return 0;
        }
    }
    let mut sc = 10;
    if let Some(n) = &w.name {
        let by_name = name_score(n, &e.name, w.exact);
        let by_text = name_score(n, &e.text, w.exact);
        let s = by_name.max(by_text.saturating_sub(5));
        if s == 0 {
            return 0;
        }
        sc = s;
    }
    if let Some(c) = &w.contains {
        let hay = fold(&format!("{} {} {}", e.name, e.text, e.value));
        if !hay.contains(&fold(c)) {
            return 0;
        }
        sc = sc.max(50);
    }
    if let Some(t) = &w.text {
        if !fold(&e.text).contains(&fold(t)) && !fold(&e.name).contains(&fold(t)) {
            return 0;
        }
        sc = sc.max(50);
    }
    if !e.ref_.is_empty() {
        sc += 5;
    }
    if !e.disabled {
        sc += 3;
    }
    if e.visible {
        sc += 2;
    }
    sc
}

/// Meilleure cible ; `need_ref` : seulement ce qui se manipule.
pub fn best<'a>(els: &'a [El], w: &Want, need_ref: bool) -> Option<&'a El> {
    let mut hits: Vec<(u32, &El)> = els
        .iter()
        .filter(|e| !need_ref || !e.ref_.is_empty())
        .map(|e| (score(e, w), e))
        .filter(|(s, _)| *s > 0)
        .collect();
    if let Some(n) = w.nth {
        hits.sort_by_key(|(_, e)| e.order);
        return hits.get(n).map(|(_, e)| *e);
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.order.cmp(&b.1.order)));
    hits.first().map(|(_, e)| *e)
}

pub fn count(els: &[El], w: &Want) -> usize {
    els.iter().filter(|e| score(e, w) > 0).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(role: &str, name: &str, r: &str) -> El {
        El {
            role: role.into(),
            name: name.into(),
            ref_: r.into(),
            visible: true,
            ..Default::default()
        }
    }

    #[test]
    fn echelle_des_noms() {
        assert_eq!(name_score("Envoyer", "Envoyer", false), 100);
        assert_eq!(name_score("envoyer", "Envoyer", false), 90);
        assert_eq!(name_score("Senegal", "Sénégal", false), 80);
        assert_eq!(name_score("Envoyer", "Envoyer l'inscription", false), 60);
        assert_eq!(
            name_score("inscription", "Envoyer l'inscription", false),
            50
        );
        assert_eq!(
            name_score("inscription envoyer", "Envoyer l'inscription", false),
            30
        );
        assert_eq!(name_score("envoyer", "Envoyer", true), 0);
        assert_eq!(name_score("x", "", false), 0);
    }

    #[test]
    fn alias_de_roles() {
        assert!(role_ok("textbox", "searchbox"));
        assert!(role_ok("dropdown", "combobox"));
        assert!(!role_ok("button", "link"));
        assert!(!role_ok("textbox", "text"));
    }

    #[test]
    fn meilleur_puis_nth() {
        let els = vec![
            el("button", "Envoyer le message", "e1"),
            el("button", "Envoyer", "e2"),
            el("link", "Envoyer", "e3"),
            el("text", "Envoyer", ""),
        ];
        let w = Want {
            name: Some("Envoyer".into()),
            role: Some("button".into()),
            ..Default::default()
        };
        assert_eq!(best(&els, &w, true).unwrap().ref_, "e2");
        let w2 = Want {
            nth: Some(0),
            ..w.clone()
        };
        assert_eq!(best(&els, &w2, true).unwrap().ref_, "e1");
        let w3 = Want {
            name: Some("Envoyer".into()),
            ..Default::default()
        };
        assert_eq!(count(&els, &w3), 4);
        assert_eq!(best(&els, &w3, true).unwrap().ref_, "e2");
    }

    #[test]
    fn dans_un_ancetre() {
        let mut a = el("button", "Fermer", "e1");
        a.ancestors = vec![("dialog".into(), "Préférences".into())];
        let b = el("button", "Fermer", "e2");
        let els = vec![b, a];
        let w = Want {
            name: Some("Fermer".into()),
            within: Some("dialog".into()),
            ..Default::default()
        };
        assert_eq!(best(&els, &w, true).unwrap().ref_, "e1");
        let w = Want {
            name: Some("Fermer".into()),
            within: Some("preferences".into()),
            ..Default::default()
        };
        assert_eq!(best(&els, &w, true).unwrap().ref_, "e1");
    }

    #[test]
    fn texte_et_contient() {
        let mut t = el("paragraph", "", "");
        t.text = "Merci Alice Martin, inscription enregistrée".into();
        let w = Want {
            text: Some("inscription enregistree".into()),
            ..Default::default()
        };
        assert!(score(&t, &w) > 0);
        let w = Want {
            contains: Some("ALICE".into()),
            ..Default::default()
        };
        assert!(score(&t, &w) > 0);
    }
}
