// runner.rs — la boucle de décision, pour chaque étape d'un objectif :
// observer → trouver la cible → choisir le moyen d'agir → agir →
// réobserver → vérifier → réessayer autrement si besoin.
// Imprévus (bannière cookies, modale) : gestionnaires `handlers`.
// Aucun modèle d'IA : des règles écrites et vérifiables.

use crate::client::Client;
use crate::matcher::{best, fold, Want};
use crate::observe::{from_find, El, Obs};
use crate::verify;
use serde_json::{json, Value};
use std::thread::sleep;
use std::time::{Duration, Instant};

pub struct Attempt {
    pub strategy: String,
    pub ok: bool,
    pub note: String,
}

pub struct StepReport {
    pub n: usize,
    pub what: String,
    pub ok: bool,
    pub optional: bool,
    pub ms: u128,
    pub attempts: Vec<Attempt>,
    pub detail: String,
}

pub struct Runner {
    pub c: Client,
    pub timeout_ms: u64,
    pub retries: u32,
    /// [{"when": {element|text}, "do": étape, "label": …}] : testés quand une
    /// cible reste introuvable ou qu'un clic est refusé (élément recouvert).
    pub handlers: Vec<Value>,
    pub in_handler: bool,
    pub handled: Vec<String>,
}

fn gs<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(|x| x.as_str())
}
fn gu(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64())
}
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Cible : "target": {…} ou "target": "nom", sinon les champs de l'étape.
pub fn want_of(st: &Value, key: &str) -> Want {
    match st.get(key) {
        Some(t) if t.is_object() => Want::from_value(t),
        Some(Value::String(n)) => Want {
            name: Some(n.clone()),
            ..Default::default()
        },
        _ => Want::from_value(st),
    }
}

/// Étapes qui visent un élément.
const TARGETED: &[&str] = &[
    "click",
    "double_click",
    "right_click",
    "hover",
    "fill",
    "select",
    "check",
    "upload",
    "drag",
];

/// Ordre des moyens d'agir par défaut (`strategies` dans l'étape le remplace) :
/// DOM par ref d'abord (indépendant de la position, ramène en vue), puis
/// coordonnées (rect → clickAt), puis clavier (focus + Entrée/Espace).
pub fn default_strategies(kind: &str) -> Vec<&'static str> {
    match kind {
        "click" => vec!["dom", "coords", "keyboard"],
        "hover" => vec!["dom", "coords"],
        "fill" => vec!["dom", "keys"],
        "select" => vec!["dom", "open_then_click"],
        "check" => vec!["dom", "click"],
        "drag" => vec!["dom", "mouse"],
        _ => vec!["dom"],
    }
}

/// Étapes à ne pas rejouer sans `retries` explicite (texte ou touches en double).
pub fn no_replay(kind: &str) -> bool {
    kind == "press"
}

fn is_obscured(e: &str) -> bool {
    e.contains("recouvert")
}
fn is_stale(e: &str) -> bool {
    e.contains("ref inconnue") || e.contains("détaché")
}

impl Runner {
    fn observe(&mut self, full: bool) -> Option<Obs> {
        verify::observe(&mut self.c, full)
    }

    fn timeout(&self, st: &Value) -> u64 {
        gu(st, "timeout_ms").unwrap_or(self.timeout_ms)
    }

    /// Une passe : écran visible, puis page complète, puis find côté serveur.
    fn locate_once(&mut self, w: &Want, need_ref: bool) -> (Option<El>, Option<Obs>) {
        if let Some(o) = self.observe(false) {
            if let Some(e) = best(&o.els, w, need_ref) {
                return (Some(e.clone()), Some(o));
            }
        }
        let full = self.observe(true);
        if let Some(o) = &full {
            if let Some(e) = best(&o.els, w, need_ref) {
                return (Some(e.clone()), full.clone());
            }
        }
        if !w.is_empty() && w.within.is_none() {
            if let Ok(v) = self.c.call(&w.find_query()) {
                if let Some(e) = best(&from_find(&v), w, need_ref) {
                    return (Some(e.clone()), full);
                }
            }
        }
        (None, full)
    }

    /// Cherche la cible jusqu'au délai ; gestionnaires d'imprévus entre deux passes.
    fn resolve(
        &mut self,
        w: &Want,
        need_ref: bool,
        timeout: u64,
        notes: &mut Vec<String>,
    ) -> Option<El> {
        let end = Instant::now() + ms(timeout);
        let mut waited_disabled = false;
        loop {
            let (found, full) = self.locate_once(w, need_ref);
            if let Some(e) = found {
                if e.disabled && Instant::now() < end {
                    waited_disabled = true;
                    sleep(ms(250));
                    continue;
                }
                if waited_disabled {
                    notes.push(format!("attendu que {} soit actif", e.label()));
                }
                return Some(e);
            }
            if let Some(o) = full {
                if let Some(h) = self.run_handlers(Some(&o)) {
                    notes.push(format!("imprévu traité : {h}"));
                    continue;
                }
            }
            if Instant::now() >= end {
                return None;
            }
            sleep(ms(250));
        }
    }

    fn when_holds(&mut self, when: &Value, o: &Obs) -> bool {
        if let Some(e) = when.get("element") {
            let w = match e {
                Value::String(n) => Want {
                    name: Some(n.clone()),
                    ..Default::default()
                },
                _ => Want::from_value(e),
            };
            if best(&o.els, &w, false).is_none() {
                return false;
            }
        }
        if let Some(t) = gs(when, "text") {
            let ft = fold(t);
            if !o
                .els
                .iter()
                .any(|e| fold(&e.text).contains(&ft) || fold(&e.name).contains(&ft))
            {
                return false;
            }
        }
        if let Some(u) = gs(when, "url") {
            if !o.url.contains(u) {
                return false;
            }
        }
        when.is_object() && !when.as_object().is_some_and(|m| m.is_empty())
    }

    /// Lance le premier gestionnaire dont la condition tient ; renvoie son nom.
    pub fn run_handlers(&mut self, obs: Option<&Obs>) -> Option<String> {
        if self.in_handler || self.handlers.is_empty() {
            return None;
        }
        let o = match obs {
            Some(o) => o.clone(),
            None => self.observe(true)?,
        };
        for h in self.handlers.clone() {
            let when = h.get("when").cloned().unwrap_or(Value::Null);
            if !self.when_holds(&when, &o) {
                continue;
            }
            let Some(step) = h.get("do") else { continue };
            let name = gs(&h, "label").unwrap_or("gestionnaire").to_string();
            self.in_handler = true;
            let mut st = step.clone();
            if st.get("timeout_ms").is_none() {
                st["timeout_ms"] = json!(2000);
            }
            let rep = self.run_step(0, &st);
            self.in_handler = false;
            if rep.ok {
                self.handled.push(name.clone());
                return Some(name);
            }
        }
        None
    }

    fn act(&mut self, action: &str, fields: Value) -> Result<Value, String> {
        self.c.act(action, fields)
    }

    /// Exécute un moyen d'agir sur l'élément résolu.
    fn strike(
        &mut self,
        kind: &str,
        strat: &str,
        el: &El,
        st: &Value,
        extra: &Option<El>,
    ) -> Result<Value, String> {
        let r = el.ref_.clone();
        let force = st.get("force").and_then(|f| f.as_bool()).unwrap_or(false);
        match (kind, strat) {
            ("click", "dom") => self.act("click", json!({"ref": r, "force": force})),
            ("double_click", _) => self.act("doubleClick", json!({"ref": r, "force": force})),
            ("right_click", _) => self.act("rightClick", json!({"ref": r, "force": force})),
            ("hover", "dom") => self.act("hover", json!({"ref": r})),
            ("click", "coords") | ("hover", "coords") => {
                let rc = self.act("rect", json!({"ref": r}))?;
                let (x, y) = (rc["cx"].clone(), rc["cy"].clone());
                let a = if kind == "click" { "clickAt" } else { "moveTo" };
                self.act(a, json!({"x": x, "y": y}))
            }
            ("click", "keyboard") => {
                self.act("focus", json!({"ref": r}))?;
                let key = if matches!(el.role.as_str(), "checkbox" | "radio" | "switch") {
                    "Space"
                } else {
                    "Enter"
                };
                self.act("press", json!({"key": key, "ref": r}))
            }
            ("fill", "dom") => self.act(
                "fill",
                json!({"ref": r, "text": gs(st, "text").unwrap_or("")}),
            ),
            ("fill", "keys") => {
                self.act("clear", json!({"ref": r}))?;
                let mut last = Value::Null;
                for ch in gs(st, "text").unwrap_or("").chars() {
                    last = self.act("press", json!({"key": ch.to_string()}))?;
                }
                Ok(last)
            }
            ("select", "dom") => {
                let mut f = json!({"ref": r});
                for k in ["option", "text", "value", "index"] {
                    if let Some(v) = st.get(k) {
                        f[if k == "option" { "text" } else { k }] = v.clone();
                    }
                }
                self.act("select", f)
            }
            ("select", "open_then_click") => {
                let opt = gs(st, "option")
                    .or(gs(st, "text"))
                    .unwrap_or("")
                    .to_string();
                self.act("click", json!({"ref": r, "force": force}))?;
                let w = Want {
                    name: Some(opt.clone()),
                    role: Some("option".into()),
                    ..Default::default()
                };
                let mut notes = Vec::new();
                let o = self
                    .resolve(&w, true, 2000, &mut notes)
                    .or_else(|| {
                        let w2 = Want {
                            name: Some(opt.clone()),
                            role: Some("menuitem".into()),
                            ..Default::default()
                        };
                        self.resolve(&w2, true, 1000, &mut notes)
                    })
                    .ok_or(format!("option « {opt} » introuvable après ouverture"))?;
                let mut v = self.act("click", json!({"ref": o.ref_}))?;
                v["text"] = json!(o.name);
                Ok(v)
            }
            ("check", "dom") => {
                let want = st.get("checked").and_then(|b| b.as_bool()).unwrap_or(true);
                self.act("check", json!({"ref": r, "checked": want}))
            }
            ("check", "click") => {
                let want = st.get("checked").and_then(|b| b.as_bool()).unwrap_or(true);
                if el.state("checked") != want {
                    self.act("click", json!({"ref": r, "force": force}))?;
                }
                Ok(json!({"ok": true, "checked": want}))
            }
            ("upload", _) => self.act(
                "uploadFile",
                json!({"ref": r, "path": gs(st, "path").unwrap_or("")}),
            ),
            ("drag", s) => {
                let to = extra.as_ref().ok_or("cible de dépôt absente")?;
                let mode = if s == "mouse" { "mouse" } else { "html5" };
                self.act(
                    "dragAndDrop",
                    json!({"ref": r, "targetRef": to.ref_, "mode": mode}),
                )
            }
            _ => Err(format!("moyen « {strat} » inconnu pour {kind}")),
        }
    }

    /// Vérification par défaut quand l'étape n'a pas d'`expect`.
    fn default_verify(
        &mut self,
        kind: &str,
        el: &El,
        st: &Value,
        res: &Value,
        before: &str,
    ) -> Result<String, String> {
        match kind {
            "fill" => {
                let want = gs(st, "text").unwrap_or("");
                let v = self.act("getText", json!({"ref": el.ref_}))?;
                let got = v["value"].as_str().or(v["text"].as_str()).unwrap_or("");
                if got == want || (!want.is_empty() && got.ends_with(want)) {
                    Ok(format!("champ = « {got} »"))
                } else {
                    Err(format!("champ = « {got} », attendu « {want} »"))
                }
            }
            "select" => {
                let want = gs(st, "option")
                    .or(gs(st, "text"))
                    .or(gs(st, "value"))
                    .unwrap_or("");
                let got = format!(
                    "{} {}",
                    res["text"].as_str().unwrap_or(""),
                    res["value"].as_str().unwrap_or("")
                );
                if want.is_empty() || fold(&got).contains(&fold(want)) {
                    Ok(format!(
                        "choisi « {} »",
                        res["text"].as_str().unwrap_or(want)
                    ))
                } else {
                    Err(format!("choisi « {got} », attendu « {want} »"))
                }
            }
            "check" => {
                let want = st.get("checked").and_then(|b| b.as_bool()).unwrap_or(true);
                match res.get("checked").and_then(|b| b.as_bool()) {
                    Some(c) if c == want => Ok(format!(
                        "{} {}",
                        el.label(),
                        if want { "cochée" } else { "décochée" }
                    )),
                    other => Err(format!("état lu {other:?}, attendu {want}")),
                }
            }
            "upload" => Ok(format!(
                "fichier joint : {}",
                res["name"].as_str().unwrap_or("?")
            )),
            "drag" => verify::check(&mut self.c, &json!({"change": true}), before, 3000),
            _ => {
                // Clic, survol : le DOM a accepté l'action. Pas de « l'écran a
                // changé » obligatoire (un clic peut ne rien montrer) : pour
                // l'exiger, écrire `expect`.
                if res.get("navigated").and_then(|b| b.as_bool()) == Some(true) {
                    Ok(format!(
                        "page suivante : {}",
                        res["url"].as_str().unwrap_or("")
                    ))
                } else {
                    Ok("action acceptée par la page".into())
                }
            }
        }
    }

    fn targeted(
        &mut self,
        kind: &str,
        st: &Value,
        attempts: &mut Vec<Attempt>,
    ) -> Result<String, String> {
        let timeout = self.timeout(st);
        let retries = gu(st, "retries").map(|r| r as u32).unwrap_or(self.retries);
        let verify_ms = gu(st, "verify_ms").unwrap_or(4000);
        let mut wants = vec![want_of(st, if kind == "drag" { "from" } else { "target" })];
        if let Some(alts) = st.get("alternates").and_then(|a| a.as_array()) {
            wants.extend(alts.iter().map(Want::from_value));
        }
        let strategies: Vec<String> = match st.get("strategies").and_then(|s| s.as_array()) {
            Some(a) => a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
            None => default_strategies(kind)
                .into_iter()
                .map(String::from)
                .collect(),
        };
        let mut last = String::from("aucune tentative");
        for round in 0..=retries {
            let mut notes = Vec::new();
            let mut el = None;
            for (i, w) in wants.iter().enumerate() {
                let t = if i == 0 { timeout } else { 1500 };
                if let Some(e) = self.resolve(w, true, t, &mut notes) {
                    if i > 0 {
                        notes.push(format!("cible de repli n°{i}"));
                    }
                    el = Some(e);
                    break;
                }
            }
            for n in notes.drain(..) {
                attempts.push(Attempt {
                    strategy: "observe".into(),
                    ok: true,
                    note: n,
                });
            }
            let Some(mut el) = el else {
                last = format!("introuvable : {}", wants[0].describe());
                attempts.push(Attempt {
                    strategy: "observe".into(),
                    ok: false,
                    note: last.clone(),
                });
                continue;
            };
            let extra = if kind == "drag" {
                let mut n2 = Vec::new();
                let to = self.resolve(&want_of(st, "to"), true, timeout, &mut n2);
                if to.is_none() {
                    last = format!(
                        "zone de dépôt introuvable : {}",
                        want_of(st, "to").describe()
                    );
                    attempts.push(Attempt {
                        strategy: "observe".into(),
                        ok: false,
                        note: last.clone(),
                    });
                    continue;
                }
                to
            } else {
                None
            };
            let before = verify::viewport_signature(&mut self.c);
            let mut si = 0;
            let mut retried_after_handler = false;
            while si < strategies.len() {
                let strat = strategies[si].clone();
                match self.strike(kind, &strat, &el, st, &extra) {
                    Err(e) if is_obscured(&e) => {
                        attempts.push(Attempt {
                            strategy: strat.clone(),
                            ok: false,
                            note: e.clone(),
                        });
                        if !retried_after_handler {
                            if let Some(h) = self.run_handlers(None) {
                                attempts.push(Attempt {
                                    strategy: "imprévu".into(),
                                    ok: true,
                                    note: h,
                                });
                                retried_after_handler = true;
                                let mut n2 = Vec::new();
                                if let Some(e2) = self.resolve(&wants[0], true, 2000, &mut n2) {
                                    el = e2;
                                }
                                continue; // même moyen, surcouche fermée
                            }
                        }
                        // Recouvert et rien pour fermer : les coordonnées
                        // toucheraient la surcouche, le clavier passerait dessous.
                        last = e;
                        break;
                    }
                    Err(e) if is_stale(&e) => {
                        attempts.push(Attempt {
                            strategy: strat.clone(),
                            ok: false,
                            note: e.clone(),
                        });
                        last = e;
                        break; // nouveau tour : ré-observer
                    }
                    Err(e) => {
                        attempts.push(Attempt {
                            strategy: strat.clone(),
                            ok: false,
                            note: e.clone(),
                        });
                        last = e;
                    }
                    Ok(res) => {
                        let verdict = match st.get("expect") {
                            Some(cond) => verify::check(&mut self.c, cond, &before, verify_ms),
                            None => self.default_verify(kind, &el, st, &res, &before),
                        };
                        match verdict {
                            Ok(d) => {
                                attempts.push(Attempt {
                                    strategy: strat.clone(),
                                    ok: true,
                                    note: el.label(),
                                });
                                return Ok(d);
                            }
                            Err(why) => {
                                attempts.push(Attempt {
                                    strategy: strat.clone(),
                                    ok: false,
                                    note: format!("vérif : {why}"),
                                });
                                last = why;
                            }
                        }
                    }
                }
                si += 1;
            }
            if round < retries {
                sleep(ms(300));
            }
        }
        Err(last)
    }

    /// Étapes sans cible, rejouées seulement sur erreur (sauf `press`).
    fn simple(
        &mut self,
        kind: &str,
        st: &Value,
        attempts: &mut Vec<Attempt>,
    ) -> Result<String, String> {
        let replays = if no_replay(kind) {
            gu(st, "retries").unwrap_or(0) as u32
        } else {
            gu(st, "retries").map(|r| r as u32).unwrap_or(self.retries)
        };
        let verify_ms = gu(st, "verify_ms").unwrap_or(4000);
        let mut last = String::new();
        for _ in 0..=replays {
            let before = verify::viewport_signature(&mut self.c);
            match self.simple_once(kind, st, attempts) {
                Ok((res, detail)) => {
                    let _ = res;
                    match st.get("expect") {
                        Some(cond) => match verify::check(&mut self.c, cond, &before, verify_ms) {
                            Ok(d) => return Ok(format!("{detail} ; {d}")),
                            Err(e) => {
                                attempts.push(Attempt {
                                    strategy: "vérif".into(),
                                    ok: false,
                                    note: e.clone(),
                                });
                                last = e;
                            }
                        },
                        None => return Ok(detail),
                    }
                }
                Err(e) => {
                    attempts.push(Attempt {
                        strategy: kind.into(),
                        ok: false,
                        note: e.clone(),
                    });
                    last = e;
                }
            }
            sleep(ms(300));
        }
        Err(last)
    }

    fn simple_once(
        &mut self,
        kind: &str,
        st: &Value,
        attempts: &mut Vec<Attempt>,
    ) -> Result<(Value, String), String> {
        let timeout = self.timeout(st);
        match kind {
            "goto" => {
                let v = self.act("goto", json!({"url": gs(st, "url").unwrap_or("")}))?;
                Ok((
                    v.clone(),
                    format!(
                        "« {} » ({})",
                        v["title"].as_str().unwrap_or(""),
                        v["url"].as_str().unwrap_or("")
                    ),
                ))
            }
            "back" | "forward" | "reload" => {
                let v = self.act(kind, json!({}))?;
                Ok((
                    v.clone(),
                    format!(
                        "{} ({})",
                        v["title"].as_str().unwrap_or(""),
                        v["url"].as_str().unwrap_or("")
                    ),
                ))
            }
            "press" => {
                let mut f = json!({"key": gs(st, "key").unwrap_or("")});
                if st.get("target").is_some() {
                    let mut notes = Vec::new();
                    let el = self
                        .resolve(&want_of(st, "target"), true, timeout, &mut notes)
                        .ok_or("cible introuvable")?;
                    f["ref"] = json!(el.ref_);
                }
                let mut v = Value::Null;
                for _ in 0..gu(st, "repeat").unwrap_or(1).max(1) {
                    v = self.act("press", f.clone())?;
                }
                let d = match v["effect"].as_str() {
                    Some(e) => format!("touche {} ({e})", gs(st, "key").unwrap_or("")),
                    None => format!("touche {}", gs(st, "key").unwrap_or("")),
                };
                Ok((v, d))
            }
            "scroll" => {
                let mut f = json!({});
                if let Some(t) = gs(st, "to") {
                    f["to"] = json!(t);
                }
                if let Some(dy) = st.get("dy") {
                    f["dy"] = dy.clone();
                }
                if st.get("target").is_some() {
                    let mut notes = Vec::new();
                    let el = self
                        .resolve(&want_of(st, "target"), true, timeout, &mut notes)
                        .ok_or("cible introuvable")?;
                    f["ref"] = json!(el.ref_);
                }
                let v = self.act("scroll", f)?;
                Ok((v.clone(), format!("scrollY = {}", v["scrollY"])))
            }
            "wait" => {
                if let Some(m) = gu(st, "ms") {
                    sleep(ms(m));
                }
                if verify::has_conditions(st) {
                    let d = verify::check(&mut self.c, st, "", timeout)?;
                    return Ok((Value::Null, d));
                }
                Ok((Value::Null, format!("{} ms", gu(st, "ms").unwrap_or(0))))
            }
            "tab" => {
                let op = gs(st, "op").unwrap_or("list");
                let mut f = json!({});
                for k in ["url", "index", "title", "tabId"] {
                    if let Some(v) = st.get(k) {
                        f[k] = v.clone();
                    }
                }
                let action = match op {
                    "open" => "openTab",
                    "switch" => "switchTab",
                    "close" => "closeTab",
                    _ => "listTabs",
                };
                let v = self.act(action, f)?;
                let d = match op {
                    "list" => {
                        let titles: Vec<String> = v["tabs"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .map(|t| t["title"].as_str().unwrap_or("").to_string())
                                    .collect()
                            })
                            .unwrap_or_default();
                        format!("{} onglets : {}", titles.len(), titles.join(" | "))
                    }
                    "close" => format!("fermé, reste {}", v["remaining"]),
                    _ => format!(
                        "onglet « {} »",
                        v["tab"]["title"]
                            .as_str()
                            .or(v["title"].as_str())
                            .unwrap_or("")
                    ),
                };
                Ok((v, d))
            }
            "extract" | "assert_extract" => {
                let mut f = json!({});
                if let Some(s) = gs(st, "selector") {
                    f["selector"] = json!(s);
                } else if st.get("target").is_some() {
                    let mut notes = Vec::new();
                    let el = self
                        .resolve(&want_of(st, "target"), true, timeout, &mut notes)
                        .ok_or("cible introuvable")?;
                    f["ref"] = json!(el.ref_);
                }
                if let Some(m) = st.get("max") {
                    f["max"] = m.clone();
                }
                let v = self.act("extract", f)?;
                let rows: Vec<String> = match v["kind"].as_str() {
                    Some("list") => v["items"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|x| x.as_str().unwrap_or("").to_string())
                                .collect()
                        })
                        .unwrap_or_default(),
                    _ => v["rows"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|r| {
                                    r.as_array()
                                        .map(|c| {
                                            c.iter()
                                                .map(|x| x.as_str().unwrap_or(""))
                                                .collect::<Vec<_>>()
                                                .join(" | ")
                                        })
                                        .unwrap_or_default()
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                if kind == "assert_extract" {
                    if let Some(min) = gu(st, "min_rows") {
                        if (rows.len() as u64) < min {
                            return Err(format!("{} lignes, attendu au moins {min}", rows.len()));
                        }
                    }
                    if let Some(c) = gs(st, "contains") {
                        if !rows.iter().any(|r| fold(r).contains(&fold(c))) {
                            return Err(format!("aucune ligne ne contient « {c} »"));
                        }
                    }
                    if let Some(row) = st.get("row").and_then(|r| r.as_array()) {
                        let want: Vec<&str> = row.iter().filter_map(|x| x.as_str()).collect();
                        let joined = want.join(" | ");
                        if !rows.iter().any(|r| r == &joined) {
                            return Err(format!("ligne [{joined}] absente"));
                        }
                    }
                }
                let preview: Vec<String> = rows.iter().take(3).cloned().collect();
                Ok((
                    v,
                    format!("{} lignes : {}", rows.len(), preview.join(" ; ")),
                ))
            }
            "assert_text" => {
                let want = gs(st, "contains").unwrap_or("");
                if st.get("target").is_some() {
                    let mut notes = Vec::new();
                    let el = self
                        .resolve(&want_of(st, "target"), false, timeout, &mut notes)
                        .ok_or("cible introuvable")?;
                    let got = if el.ref_.is_empty() {
                        format!("{} {}", el.name, el.text)
                    } else {
                        let v = self.act("getText", json!({"ref": el.ref_}))?;
                        format!(
                            "{} {}",
                            v["text"].as_str().unwrap_or(""),
                            v["value"].as_str().unwrap_or("")
                        )
                    };
                    if fold(&got).contains(&fold(want)) {
                        return Ok((Value::Null, format!("{} contient « {want} »", el.label())));
                    }
                    return Err(format!(
                        "{} : « {} » sans « {want} »",
                        el.label(),
                        got.trim()
                    ));
                }
                if self
                    .act("waitFor", json!({"text": want, "timeout": timeout}))
                    .is_ok()
                {
                    return Ok((Value::Null, format!("la page contient « {want} »")));
                }
                let page = self.act("getText", json!({}))?;
                let title = self.act("getTitle", json!({}))?;
                let hay = format!(
                    "{} {}",
                    title["title"].as_str().unwrap_or(""),
                    page["text"].as_str().unwrap_or("")
                );
                if fold(&hay).contains(&fold(want)) {
                    Ok((
                        Value::Null,
                        format!("la page contient « {want} » (sans casse ni accents)"),
                    ))
                } else {
                    Err(format!("« {want} » absent de la page"))
                }
            }
            "assert_url" => {
                let v = self.act("getUrl", json!({}))?;
                let url = v["url"].as_str().unwrap_or("").to_string();
                if let Some(eq) = gs(st, "equals") {
                    if url != eq {
                        return Err(format!("URL « {url} » ≠ « {eq} »"));
                    }
                }
                if let Some(c) = gs(st, "contains") {
                    if !url.contains(c) {
                        return Err(format!("URL « {url} » sans « {c} »"));
                    }
                }
                Ok((v, format!("URL {url}")))
            }
            "screenshot" => {
                let p = gs(st, "path").unwrap_or("capture.png");
                let v = self.act("screenshot", json!({"path": p}))?;
                Ok((v, format!("capture {p}")))
            }
            other => {
                attempts.push(Attempt {
                    strategy: "étape".into(),
                    ok: false,
                    note: format!("inconnue : {other}"),
                });
                Err(format!("étape inconnue : {other}"))
            }
        }
    }

    pub fn describe(st: &Value) -> String {
        if let Some(l) = gs(st, "label") {
            return l.to_string();
        }
        let kind = gs(st, "do").unwrap_or("?");
        let w = want_of(st, if kind == "drag" { "from" } else { "target" });
        let mut s = kind.to_string();
        if TARGETED.contains(&kind) {
            s.push(' ');
            s.push_str(&w.describe());
        }
        for k in ["url", "text", "option", "key", "contains", "path", "op"] {
            if let Some(v) = gs(st, k) {
                s.push_str(&format!(" {k}=« {v} »"));
            }
        }
        s
    }

    pub fn run_step(&mut self, n: usize, st: &Value) -> StepReport {
        let t0 = Instant::now();
        let kind = gs(st, "do").unwrap_or("").to_string();
        let mut attempts = Vec::new();
        let res = if TARGETED.contains(&kind.as_str()) {
            self.targeted(&kind, st, &mut attempts)
        } else {
            self.simple(&kind, st, &mut attempts)
        };
        let (ok, detail) = match res {
            Ok(d) => (true, d),
            Err(e) => (false, e),
        };
        StepReport {
            n,
            what: Runner::describe(st),
            ok,
            optional: st
                .get("optional")
                .and_then(|o| o.as_bool())
                .unwrap_or(false),
            ms: t0.elapsed().as_millis(),
            attempts,
            detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordre_des_moyens() {
        assert_eq!(
            default_strategies("click"),
            vec!["dom", "coords", "keyboard"]
        );
        assert_eq!(default_strategies("fill"), vec!["dom", "keys"]);
        assert_eq!(default_strategies("double_click"), vec!["dom"]);
        assert!(no_replay("press"));
        assert!(!no_replay("fill"));
    }

    #[test]
    fn cibles_et_descriptions() {
        let st = json!({"do": "click", "target": {"name": "Envoyer", "role": "button"}});
        assert_eq!(want_of(&st, "target").name.as_deref(), Some("Envoyer"));
        let st2 = json!({"do": "fill", "target": "Email", "text": "a@b.fr"});
        assert_eq!(want_of(&st2, "target").name.as_deref(), Some("Email"));
        assert_eq!(Runner::describe(&st2), "fill « Email » text=« a@b.fr »");
        assert_eq!(
            Runner::describe(&json!({"do": "goto", "url": "x", "label": "Ouvrir"})),
            "Ouvrir"
        );
    }

    #[test]
    fn erreurs_reconnues() {
        assert!(is_obscured("élément recouvert par div#cookie-banner"));
        assert!(is_stale("ref inconnue: e3 (ré-observer la page)"));
        assert!(!is_stale("élément désactivé"));
    }
}
