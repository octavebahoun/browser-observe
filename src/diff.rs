// diff.rs — observe différentiel : observe(since_snapshot_id).
// Chaque observe complet est mis en cache (32 derniers, LRU) sous forme
// aplatie et indexée par identifiant stable : ref (e…) pour les
// interactifs et conteneurs, tid (t…) pour les nœuds textuels, sinon une
// clé structurelle (parent/rôle+rang). Un observe avec since_snapshot_id
// renvoie seulement les nœuds ajoutés, modifiés et retirés depuis ce
// snapshot, ou un snapshot complet (mode "full" + fallback_reason) si la
// base est inconnue, l'onglet, le document ou la portée ont changé, ou si
// le diff ne coûterait pas moins que le complet.

use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub const CACHE_SIZE: usize = 32;

/// Nœud aplati : parent (clé) et champs propres (sans enfants ni identifiant).
#[derive(Clone, Debug, PartialEq)]
pub struct Flat {
    pub id_field: &'static str,
    pub parent: Option<String>,
    pub fields: Map<String, Value>,
}

/// Snapshot mis en cache : identité (onglet, document, portée) et nœuds.
#[derive(Clone, Debug)]
pub struct Entry {
    pub snapshot_id: String,
    pub tab_id: Value,
    pub doc_id: String,
    pub scope: String,
    pub url: Value,
    pub title: Value,
    pub viewport: Value,
    pub nodes: HashMap<String, Flat>,
}

pub struct Cache {
    entries: VecDeque<Entry>,
    cap: usize,
}

impl Cache {
    pub fn new(cap: usize) -> Self {
        Cache {
            entries: VecDeque::new(),
            cap: cap.max(1),
        }
    }
    pub fn insert(&mut self, e: Entry) {
        self.entries.retain(|x| x.snapshot_id != e.snapshot_id);
        if self.entries.len() >= self.cap {
            self.entries.pop_front();
        }
        self.entries.push_back(e);
    }
    /// Lecture + remise en tête (LRU).
    pub fn take(&mut self, id: &str) -> Option<Entry> {
        let pos = self.entries.iter().position(|x| x.snapshot_id == id)?;
        let e = self.entries.remove(pos)?;
        self.entries.push_back(e.clone());
        Some(e)
    }
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

pub fn global() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache::new(CACHE_SIZE)))
}

fn key_of(node: &Value, parent: Option<&str>, rank: usize) -> (String, &'static str) {
    for f in ["ref", "tid"] {
        if let Some(k) = node
            .get(f)
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            return (k.to_string(), if f == "ref" { "ref" } else { "tid" });
        }
    }
    let role = node.get("role").and_then(|v| v.as_str()).unwrap_or("");
    (format!("{}/{role}{rank}", parent.unwrap_or("")), "key")
}

/// Aplatit l'arbre observe (ordre du document). Renvoie aussi, pour
/// chaque clé, son rang parmi les enfants de son parent.
pub fn flatten(elements: &Value) -> HashMap<String, Flat> {
    let mut out = HashMap::new();
    walk(elements, None, &mut out);
    out
}

fn walk(list: &Value, parent: Option<&str>, out: &mut HashMap<String, Flat>) {
    let Some(arr) = list.as_array() else { return };
    let mut ranks: HashMap<String, usize> = HashMap::new();
    for node in arr {
        let role = node
            .get("role")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let r = ranks.entry(role).or_insert(0);
        let (key, id_field) = key_of(node, parent, *r);
        *r += 1;
        let mut fields = node.as_object().cloned().unwrap_or_default();
        fields.remove("children");
        fields.remove("ref");
        fields.remove("tid");
        out.insert(
            key.clone(),
            Flat {
                id_field,
                parent: parent.map(String::from),
                fields,
            },
        );
        if let Some(ch) = node.get("children") {
            walk(ch, Some(&key), out);
        }
    }
}

/// Entrée de cache construite depuis un observe_result complet.
pub fn entry_of(out: &Value) -> Entry {
    let s = |k: &str| {
        out.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    Entry {
        snapshot_id: s("snapshot_id"),
        tab_id: out.get("tab_id").cloned().unwrap_or(Value::Null),
        doc_id: s("doc_id"),
        scope: s("scope"),
        url: out.get("url").cloned().unwrap_or(Value::Null),
        title: out.get("title").cloned().unwrap_or(Value::Null),
        viewport: out.get("viewport").cloned().unwrap_or(Value::Null),
        nodes: flatten(out.get("elements").unwrap_or(&Value::Null)),
    }
}

/// Raison de repli vers un snapshot complet (avant calcul du diff).
pub fn incompatible(base: &Entry, cur: &Entry) -> Option<&'static str> {
    if base.tab_id != cur.tab_id {
        Some("tab_changed")
    } else if base.doc_id != cur.doc_id || base.doc_id.is_empty() {
        Some("document_changed")
    } else if base.scope != cur.scope {
        Some("scope_changed")
    } else {
        None
    }
}

fn ident(id_field: &str, key: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(id_field.to_string(), json!(key));
    m
}

/// Sous-arbre ajouté : on ne garde que les descendants eux aussi ajoutés
/// (un nœud existant déplacé dans un nouveau conteneur est dans modified).
fn prune_added(node: &Value, parent: Option<&str>, rank: usize, added: &HashSet<String>) -> Value {
    let (key, _) = key_of(node, parent, rank);
    let mut obj = node.as_object().cloned().unwrap_or_default();
    if let Some(ch) = node.get("children").and_then(|c| c.as_array()) {
        let mut ranks: HashMap<String, usize> = HashMap::new();
        let mut kept = Vec::new();
        for c in ch {
            let role = c
                .get("role")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let r = ranks.entry(role).or_insert(0);
            let (ck, _) = key_of(c, Some(&key), *r);
            if added.contains(&ck) {
                kept.push(prune_added(c, Some(&key), *r, added));
            }
            *r += 1;
        }
        if kept.is_empty() {
            obj.remove("children");
        } else {
            obj.insert("children".into(), Value::Array(kept));
        }
    }
    if obj.get("tid").is_none() && obj.get("ref").is_none() {
        obj.insert("key".into(), json!(key));
    }
    Value::Object(obj)
}

fn collect_added(
    list: &Value,
    parent: Option<&str>,
    added: &HashSet<String>,
    out: &mut Vec<Value>,
) {
    let Some(arr) = list.as_array() else { return };
    let mut ranks: HashMap<String, usize> = HashMap::new();
    for (index, node) in arr.iter().enumerate() {
        let role = node
            .get("role")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let r = ranks.entry(role).or_insert(0);
        let rank = *r;
        *r += 1;
        let (key, _) = key_of(node, parent, rank);
        let is_added = added.contains(&key);
        let parent_added = parent.map(|p| added.contains(p)).unwrap_or(false);
        if is_added && !parent_added {
            let mut v = prune_added(node, parent, rank, added);
            v["parent"] = parent.map(|p| json!(p)).unwrap_or(Value::Null);
            v["index"] = json!(index);
            out.push(v);
        }
        if let Some(ch) = node.get("children") {
            collect_added(ch, Some(&key), added, out);
        }
    }
}

/// Diff entre la base et l'observe complet courant (mêmes onglet,
/// document et portée). Renvoie la réponse mode "diff".
pub fn compute(base: &Entry, cur: &Entry, cur_out: &Value) -> Value {
    let t0 = Instant::now();
    let mut added: HashSet<String> = HashSet::new();
    let mut modified: Vec<Value> = Vec::new();
    let mut keys: Vec<&String> = cur.nodes.keys().collect();
    keys.sort();
    for k in keys {
        let n = &cur.nodes[k];
        match base.nodes.get(k) {
            None => {
                added.insert(k.clone());
            }
            Some(b) => {
                let mut m = ident(n.id_field, k);
                for (f, v) in &n.fields {
                    if b.fields.get(f) != Some(v) {
                        m.insert(f.clone(), v.clone());
                    }
                }
                for f in b.fields.keys() {
                    if !n.fields.contains_key(f) {
                        m.insert(f.clone(), Value::Null);
                    }
                }
                if b.parent != n.parent {
                    m.insert(
                        "parent".into(),
                        n.parent.as_ref().map(|p| json!(p)).unwrap_or(Value::Null),
                    );
                }
                if m.len() > 1 {
                    modified.push(Value::Object(m));
                }
            }
        }
    }
    let mut removed: Vec<&String> = base
        .nodes
        .keys()
        .filter(|k| !cur.nodes.contains_key(*k))
        .collect();
    removed.sort();
    let mut added_out = Vec::new();
    collect_added(
        cur_out.get("elements").unwrap_or(&Value::Null),
        None,
        &added,
        &mut added_out,
    );
    let diff_us = t0.elapsed().as_micros() as u64;

    let url_c = base.url != cur.url;
    let title_c = base.title != cur.title;
    let vp_c = base.viewport != cur.viewport;
    let unchanged = added.is_empty()
        && modified.is_empty()
        && removed.is_empty()
        && !url_c
        && !title_c
        && !vp_c;
    let mut out = json!({
        "type": "observe_result",
        "ok": true,
        "mode": "diff",
        "scope": cur.scope,
        "snapshot_id": cur.snapshot_id,
        "base_snapshot_id": base.snapshot_id,
        "tab_id": cur.tab_id,
        "doc_id": cur.doc_id,
        "unchanged": unchanged,
    });
    if url_c {
        out["url"] = cur.url.clone();
    }
    if title_c {
        out["title"] = cur.title.clone();
    }
    if vp_c {
        out["viewport"] = cur.viewport.clone();
    }
    if !added_out.is_empty() {
        out["added"] = Value::Array(added_out);
    }
    if !modified.is_empty() {
        out["modified"] = Value::Array(modified.clone());
    }
    if !removed.is_empty() {
        out["removed"] = json!(removed);
    }
    if cur_out.get("truncated") == Some(&json!(true)) {
        out["truncated"] = json!(true);
    }
    out["diff_stats"] = json!({
        "diff_us": diff_us,
        "added_count": added.len(),
        "modified_count": modified.len(),
        "removed_count": removed.len(),
    });
    out
}

/// Point d'entrée : met l'observe complet en cache et, si since est
/// donné, renvoie le diff ou le complet avec la raison du repli.
pub fn respond(cache: &Mutex<Cache>, mut full: Value, since: Option<&str>) -> Value {
    full["mode"] = json!("full");
    let cur = entry_of(&full);
    let base = {
        let mut c = cache.lock().unwrap_or_else(|p| p.into_inner());
        let base = since.and_then(|s| c.take(s));
        if !cur.snapshot_id.is_empty() {
            c.insert(cur.clone());
        }
        base
    };
    let Some(since) = since else { return full };
    let fallback = |mut full: Value, reason: &str| {
        full["base_snapshot_id"] = json!(since);
        full["fallback_reason"] = json!(reason);
        full
    };
    let Some(base) = base else {
        return fallback(full, "unknown_snapshot");
    };
    if let Some(reason) = incompatible(&base, &cur) {
        return fallback(full, reason);
    }
    let mut d = compute(&base, &cur, &full);
    let full_bytes = serde_json::to_string(&full).map(|s| s.len()).unwrap_or(0);
    let diff_bytes = serde_json::to_string(&d)
        .map(|s| s.len())
        .unwrap_or(usize::MAX);
    if diff_bytes >= full_bytes {
        let mut f = fallback(full, "diff_too_large");
        f["diff_stats"] = d["diff_stats"].clone();
        return f;
    }
    d["diff_stats"]["full_bytes"] = json!(full_bytes);
    d["diff_stats"]["diff_bytes"] = json!(diff_bytes);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(sid: &str, tab: i64, doc: &str, scope: &str, els: Value) -> Value {
        json!({"type": "observe_result", "ok": true, "scope": scope, "snapshot_id": sid,
               "tab_id": tab, "doc_id": doc, "url": "http://x/", "title": "Atelier",
               "viewport": {"width": 1280, "height": 900, "scrollY": 0},
               "refCount": 3, "elements": els, "truncated": false})
    }

    fn base_els() -> Value {
        json!([
            {"ref": "e1", "role": "main", "children": [
                {"tid": "t1", "role": "heading", "level": 1, "text": "Atelier"},
                {"ref": "e2", "role": "textbox", "name": "Nom", "disabled": false},
                {"ref": "e3", "role": "checkbox", "name": "CGU", "disabled": false, "states": {"checked": false}},
                {"tid": "t2", "role": "status", "text": "Prêt"},
                {"ref": "e4", "role": "button", "name": "Ouvrir les préférences", "disabled": false},
                {"tid": "t3", "role": "paragraph", "text": "Un long paragraphe qui ne bouge pas du tout entre deux observations."},
                {"tid": "t4", "role": "paragraph", "text": "Encore un autre paragraphe stable pour que le complet pèse plus lourd que le diff."},
                {"tid": "t5", "role": "paragraph", "text": "Et un troisième paragraphe, toujours le même, sans aucun changement visible."}
            ]}
        ])
    }

    fn run(c: &Mutex<Cache>, out: Value, since: Option<&str>) -> Value {
        respond(c, out, since)
    }

    fn cache_with_base() -> Mutex<Cache> {
        let c = Mutex::new(Cache::new(CACHE_SIZE));
        let r = run(&c, page("s1", 7, "d1", "viewport", base_els()), None);
        assert_eq!(r["mode"], "full");
        assert!(r.get("fallback_reason").is_none());
        c
    }

    #[test]
    fn page_inchangee() {
        let c = cache_with_base();
        let r = run(&c, page("s2", 7, "d1", "viewport", base_els()), Some("s1"));
        assert_eq!(r["mode"], "diff");
        assert_eq!(r["unchanged"], true);
        assert_eq!(r["base_snapshot_id"], "s1");
        assert!(
            r.get("added").is_none() && r.get("modified").is_none() && r.get("removed").is_none()
        );
        assert!(r.get("url").is_none() && r.get("viewport").is_none());
        assert!(r["diff_stats"]["diff_bytes"].as_u64() < r["diff_stats"]["full_bytes"].as_u64());
    }

    #[test]
    fn modale_ouverte_seuls_ses_noeuds() {
        let c = cache_with_base();
        let mut els = base_els();
        els.as_array_mut().unwrap().push(json!(
            {"ref": "e9", "role": "dialog", "name": "Préférences", "children": [
                {"tid": "t9", "role": "heading", "level": 3, "text": "Préférences"},
                {"ref": "e10", "role": "checkbox", "name": "Thème sombre", "disabled": false, "states": {"checked": false}},
                {"ref": "e11", "role": "button", "name": "Fermer", "disabled": false}]}));
        let r = run(&c, page("s2", 7, "d1", "viewport", els), Some("s1"));
        assert_eq!(r["mode"], "diff");
        assert_eq!(r["unchanged"], false);
        let added = r["added"].as_array().unwrap();
        assert_eq!(added.len(), 1, "un seul sous-arbre : la modale");
        assert_eq!(added[0]["ref"], "e9");
        assert_eq!(added[0]["parent"], Value::Null);
        assert_eq!(added[0]["index"], 1);
        assert_eq!(added[0]["children"].as_array().unwrap().len(), 3);
        assert_eq!(r["diff_stats"]["added_count"], 4);
        assert!(r.get("modified").is_none() && r.get("removed").is_none());
    }

    #[test]
    fn saisie_case_et_statut_modifies() {
        let c = cache_with_base();
        let mut els = base_els();
        let m = &mut els[0]["children"];
        m[1]["value"] = json!("Octave");
        m[2]["states"] = json!({"checked": true});
        m[3]["text"] = json!("Formulaire envoyé");
        let r = run(&c, page("s2", 7, "d1", "viewport", els), Some("s1"));
        assert_eq!(r["mode"], "diff");
        let md = r["modified"].as_array().unwrap();
        assert_eq!(md.len(), 3);
        assert!(md.contains(&json!({"ref": "e2", "value": "Octave"})));
        assert!(md.contains(&json!({"ref": "e3", "states": {"checked": true}})));
        assert!(md.contains(&json!({"tid": "t2", "text": "Formulaire envoyé"})));
    }

    #[test]
    fn noeud_retire_et_champ_disparu() {
        let c = cache_with_base();
        let mut els = base_els();
        let ch = els[0]["children"].as_array_mut().unwrap();
        ch.remove(4); // bouton e4
        ch[2].as_object_mut().unwrap().remove("states");
        let r = run(&c, page("s2", 7, "d1", "viewport", els), Some("s1"));
        assert_eq!(r["removed"], json!(["e4"]));
        assert_eq!(r["modified"], json!([{"ref": "e3", "states": null}]));
    }

    #[test]
    fn deplacement_change_le_parent() {
        let c = cache_with_base();
        let mut els = base_els();
        let t1 = els[0]["children"].as_array_mut().unwrap().remove(0);
        els.as_array_mut()
            .unwrap()
            .push(json!({"ref": "e20", "role": "region", "children": [t1]}));
        let r = run(&c, page("s2", 7, "d1", "viewport", els), Some("s1"));
        assert_eq!(r["added"][0]["ref"], "e20");
        assert!(
            r["added"][0].get("children").is_none(),
            "t1 n'est pas nouveau"
        );
        assert_eq!(r["modified"], json!([{"tid": "t1", "parent": "e20"}]));
    }

    #[test]
    fn repli_onglet_change() {
        let c = cache_with_base();
        let r = run(&c, page("s2", 8, "d1", "viewport", base_els()), Some("s1"));
        assert_eq!(r["mode"], "full");
        assert_eq!(r["fallback_reason"], "tab_changed");
        assert!(r["elements"].is_array());
    }

    #[test]
    fn repli_document_recharge() {
        let c = cache_with_base();
        let r = run(&c, page("s2", 7, "d2", "viewport", base_els()), Some("s1"));
        assert_eq!(r["mode"], "full");
        assert_eq!(r["fallback_reason"], "document_changed");
    }

    #[test]
    fn repli_portee_changee() {
        let c = cache_with_base();
        let r = run(&c, page("s2", 7, "d1", "full_page", base_els()), Some("s1"));
        assert_eq!(r["fallback_reason"], "scope_changed");
    }

    #[test]
    fn repli_snapshot_inconnu() {
        let c = cache_with_base();
        let r = run(
            &c,
            page("s2", 7, "d1", "viewport", base_els()),
            Some("szzz"),
        );
        assert_eq!(r["fallback_reason"], "unknown_snapshot");
        assert_eq!(r["base_snapshot_id"], "szzz");
    }

    #[test]
    fn repli_diff_trop_gros() {
        let c = Mutex::new(Cache::new(4));
        run(
            &c,
            page(
                "s1",
                7,
                "d1",
                "viewport",
                json!([{"tid": "t1", "role": "text", "text": "a"}]),
            ),
            None,
        );
        let els = json!([{"tid": "t2", "role": "text", "text": "b"}]);
        let r = run(&c, page("s2", 7, "d1", "viewport", els), Some("s1"));
        assert_eq!(r["mode"], "full");
        assert_eq!(r["fallback_reason"], "diff_too_large");
        assert!(r["diff_stats"]["diff_us"].is_u64());
    }

    #[test]
    fn chaine_de_diffs_et_lru() {
        let c = Mutex::new(Cache::new(2));
        run(&c, page("s1", 7, "d1", "viewport", base_els()), None);
        run(&c, page("s2", 7, "d1", "viewport", base_els()), Some("s1"));
        // s2 est en cache : on enchaîne
        let r = run(&c, page("s3", 7, "d1", "viewport", base_els()), Some("s2"));
        assert_eq!(r["mode"], "diff");
        // capacité 2 : s1 a été évincé
        let r = run(&c, page("s4", 7, "d1", "viewport", base_els()), Some("s1"));
        assert_eq!(r["fallback_reason"], "unknown_snapshot");
        assert_eq!(c.lock().unwrap().len(), 2);
    }

    #[test]
    fn cle_structurelle_sans_identifiant() {
        let els = json!([{"ref": "e1", "role": "main", "children": [
            {"role": "text", "text": "[iframe]"}, {"role": "text", "text": "x"}]}]);
        let f = flatten(&els);
        assert!(f.contains_key("e1/text0") && f.contains_key("e1/text1"));
        assert_eq!(f["e1/text0"].id_field, "key");
        assert_eq!(f["e1/text0"].parent.as_deref(), Some("e1"));
    }
}
