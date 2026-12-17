// verify.rs — conditions vérifiées après une action (`expect`), ou
// attendues par une étape `wait` : url, title, text, no_text, element,
// gone, count, tab_count, value, change. Toutes doivent tenir ; elles
// sont réévaluées jusqu'au délai. Aucune heuristique cachée.

use crate::client::Client;
use crate::matcher::{best, count, fold, Want};
use crate::observe::{parse, signature, Obs};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const KEYS: &[&str] = &[
    "url",
    "title",
    "text",
    "no_text",
    "element",
    "gone",
    "count",
    "tab_count",
    "value",
    "change",
];

pub fn has_conditions(v: &Value) -> bool {
    KEYS.iter().any(|k| v.get(*k).is_some())
}

pub fn observe(c: &mut Client, full: bool) -> Option<Obs> {
    let req = if full {
        json!({"type": "observe", "scope": "full_page"})
    } else {
        json!({"type": "observe"})
    };
    let v = c.call(&req).ok()?;
    if v.get("ok").and_then(|o| o.as_bool()) == Some(true) {
        Some(parse(&v))
    } else {
        None
    }
}

pub fn viewport_signature(c: &mut Client) -> String {
    observe(c, false).map(|o| signature(&o)).unwrap_or_default()
}

fn want(v: &Value) -> Want {
    match v {
        Value::String(n) => Want {
            name: Some(n.clone()),
            ..Default::default()
        },
        _ => Want::from_value(v),
    }
}

/// Une évaluation de toutes les conditions ; Err = la première qui ne tient pas.
fn eval_once(c: &mut Client, cond: &Value, before: &str) -> Result<String, String> {
    let mut ok = Vec::new();
    let mut full: Option<Obs> = None;
    let mut need_full = |c: &mut Client| -> Option<Obs> {
        if full.is_none() {
            full = observe(c, true);
        }
        full.clone()
    };
    if let Some(u) = cond.get("url").and_then(|x| x.as_str()) {
        let v = c.act("getUrl", json!({}))?;
        let cur = v["url"].as_str().unwrap_or("");
        if !cur.contains(u) {
            return Err(format!("URL « {cur} » sans « {u} »"));
        }
        ok.push(format!("url~{u}"));
    }
    if let Some(t) = cond.get("title").and_then(|x| x.as_str()) {
        let v = c.act("getTitle", json!({}))?;
        let cur = v["title"].as_str().unwrap_or("");
        if !fold(cur).contains(&fold(t)) {
            return Err(format!("titre « {cur} » sans « {t} »"));
        }
        ok.push(format!("titre~{t}"));
    }
    if let Some(t) = cond.get("text").and_then(|x| x.as_str()) {
        if c.act("waitFor", json!({"text": t, "timeout": 300}))
            .is_err()
        {
            return Err(format!("texte « {t} » absent de la page"));
        }
        ok.push(format!("texte « {t} »"));
    }
    if let Some(t) = cond.get("no_text").and_then(|x| x.as_str()) {
        if c.act(
            "waitFor",
            json!({"text": t, "state": "hidden", "timeout": 300}),
        )
        .is_err()
        {
            return Err(format!("texte « {t} » toujours là"));
        }
        ok.push(format!("plus de « {t} »"));
    }
    if let Some(e) = cond.get("element") {
        let w = want(e);
        let o = need_full(c).ok_or("observe impossible")?;
        match best(&o.els, &w, false) {
            Some(el) => ok.push(format!("présent : {}", el.label())),
            None => return Err(format!("absent : {}", w.describe())),
        }
    }
    if let Some(e) = cond.get("gone") {
        let w = want(e);
        let o = need_full(c).ok_or("observe impossible")?;
        if let Some(el) = best(&o.els, &w, false) {
            return Err(format!("toujours là : {}", el.label()));
        }
        ok.push(format!("disparu : {}", w.describe()));
    }
    if let Some(e) = cond.get("count") {
        let w = want(e);
        let o = need_full(c).ok_or("observe impossible")?;
        let n = count(&o.els, &w);
        let exact = e.get("n").and_then(|x| x.as_u64());
        let min = e.get("min").and_then(|x| x.as_u64());
        if exact.is_some_and(|x| n as u64 != x) || min.is_some_and(|x| (n as u64) < x) {
            return Err(format!(
                "{n} × {} (attendu {})",
                w.describe(),
                exact.or(min).unwrap_or(0)
            ));
        }
        ok.push(format!("{n} × {}", w.describe()));
    }
    if let Some(n) = cond.get("tab_count").and_then(|x| x.as_u64()) {
        let v = c.act("listTabs", json!({}))?;
        let got = v["count"].as_u64().unwrap_or(0);
        if got != n {
            return Err(format!("{got} onglets (attendu {n})"));
        }
        ok.push(format!("{n} onglets"));
    }
    if let Some(e) = cond.get("value") {
        let w = want(e);
        let o = need_full(c).ok_or("observe impossible")?;
        let el = best(&o.els, &w, true).ok_or(format!("champ absent : {}", w.describe()))?;
        let v = c.act("getText", json!({"ref": el.ref_}))?;
        let got = v["value"]
            .as_str()
            .or(v["text"].as_str())
            .unwrap_or("")
            .to_string();
        if let Some(eq) = e.get("equals").and_then(|x| x.as_str()) {
            if got != eq {
                return Err(format!("valeur « {got} » ≠ « {eq} »"));
            }
        }
        if let Some(ct) = e.get("contains").and_then(|x| x.as_str()) {
            if !fold(&got).contains(&fold(ct)) {
                return Err(format!("valeur « {got} » sans « {ct} »"));
            }
        }
        ok.push(format!("valeur « {got} »"));
    }
    if cond.get("change").and_then(|x| x.as_bool()) == Some(true) {
        if viewport_signature(c) == before {
            return Err("rien n'a changé à l'écran".into());
        }
        ok.push("l'écran a changé".into());
    }
    Ok(ok.join(", "))
}

/// Réévalue jusqu'au délai ; renvoie la description de ce qui tient.
pub fn check(
    c: &mut Client,
    cond: &Value,
    before: &str,
    timeout_ms: u64,
) -> Result<String, String> {
    let end = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match eval_once(c, cond, before) {
            Ok(d) => return Ok(d),
            Err(e) => {
                if Instant::now() >= end {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecte_les_conditions() {
        assert!(has_conditions(&json!({"url": "/merci"})));
        assert!(has_conditions(&json!({"ms": 300, "gone": "Chargement"})));
        assert!(!has_conditions(&json!({"ms": 300})));
    }

    #[test]
    fn cible_en_chaine_ou_objet() {
        assert_eq!(want(&json!("Envoyer")).name.as_deref(), Some("Envoyer"));
        assert_eq!(
            want(&json!({"role": "dialog"})).role.as_deref(),
            Some("dialog")
        );
    }
}
