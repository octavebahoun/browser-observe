// router.rs — une requête TCP (JSON) → une réponse JSON.
// ping : local. observe : snapshot plat demandé au navigateur, arbre
// assemblé ici (observe.rs). act : nom canonique, validation, route
// (onglet ou page), fichier lu ici pour uploadFile, capture écrite ici
// pour screenshot. Le service worker ne fait qu'exécuter.

use crate::actions::{self, Route};
use crate::bridge::Relay;
use crate::{base64, diff, files, find, observe, protocol};
use serde_json::{json, Value};
use std::time::Duration;

const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(20);

fn err(kind: &str, msg: impl Into<String>) -> Value {
    json!({"type": kind, "ok": false, "error": msg.into()})
}

pub fn handle(relay: &dyn Relay, req: &Value) -> Value {
    let kind = req.get("type").and_then(|t| t.as_str()).unwrap_or("");
    match kind {
        "ping" => json!({
            "type": "pong", "ok": true,
            "server": "browser-observe", "version": env!("CARGO_PKG_VERSION"),
        }),
        "observe" => observe_req(relay, req),
        "act" => {
            let name = req.get("action").and_then(|a| a.as_str()).unwrap_or("");
            act(relay, name, req)
        }
        "read_file" => match req.get("path").and_then(|p| p.as_str()) {
            Some(p) => files::read_file(p),
            None => err("file_result", "path manquant"),
        },
        "" => err("error", "champ type manquant (ping, observe, act)"),
        // Raccourci : {"type":"click","ref":"e3"} vaut {"type":"act","action":"click",…}.
        other => match actions::canonical(other) {
            Some(_) => act(relay, other, req),
            None => err(
                "error",
                format!("type inconnu: {other} (ping, observe, act)"),
            ),
        },
    }
}

/// Snapshot plat demandé au navigateur ; renvoie (snapshot, onglet).
fn snapshot(
    relay: &dyn Relay,
    scope: &str,
    tab_id: Option<&Value>,
) -> Result<(protocol::Snapshot, Value), String> {
    let mut cmd = json!({"cmd": "snapshot", "scope": scope});
    if let Some(t) = tab_id {
        cmd["tabId"] = t.clone();
    }
    let res = relay.call(cmd, SNAPSHOT_TIMEOUT)?;
    if res.get("ok").and_then(|o| o.as_bool()) != Some(true) {
        return Err(res
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("snapshot impossible")
            .to_string());
    }
    let page = match res.get("page").map(|p| serde_json::from_value(p.clone())) {
        Some(Ok(p)) => p,
        Some(Err(e)) => return Err(format!("snapshot illisible: {e}")),
        None => return Err("snapshot vide".into()),
    };
    Ok((page, res.get("tab").cloned().unwrap_or(Value::Null)))
}

fn observe_req(relay: &dyn Relay, req: &Value) -> Value {
    let scope = match req.get("scope").and_then(|s| s.as_str()) {
        Some("full_page") | Some("full") => "full_page",
        _ => "viewport",
    };
    match snapshot(relay, scope, req.get("tabId")) {
        Ok((page, tab)) => {
            let mut out = observe::build_observe(&page);
            // tab_id : posé par le service worker ; sinon (ancien service
            // worker encore en cache) repris de l'onglet renvoyé.
            if out["tab_id"].is_null() {
                out["tab_id"] = tab.get("id").cloned().unwrap_or(Value::Null);
            }
            if !tab.is_null() {
                out["tab"] = tab;
            }
            // Mise en cache systématique ; diff si since_snapshot_id (diff.rs).
            let since = req.get("since_snapshot_id").and_then(|s| s.as_str());
            diff::respond(diff::global(), out, since)
        }
        Err(e) => err("observe_result", e),
    }
}

fn act(relay: &dyn Relay, name: &str, req: &Value) -> Value {
    let Some(action) = actions::canonical(name) else {
        let known: Vec<&str> = actions::ACTIONS.iter().map(|(n, _)| *n).collect();
        return json!({"type": "act_result", "ok": false, "action": name,
                      "error": format!("action inconnue: {name}"), "known": known});
    };
    if let Err(e) = actions::validate(action, req) {
        return json!({"type": "act_result", "ok": false, "action": action, "error": e});
    }
    if action == "find" {
        // Filtrage en Rust sur un snapshot complet (rôles implicites, accents).
        return match snapshot(relay, "full_page", req.get("tabId")) {
            Ok((page, _)) => {
                let mut v = find::find(&page, req);
                v["type"] = json!("act_result");
                v
            }
            Err(e) => json!({"type": "act_result", "ok": false, "action": "find", "error": e}),
        };
    }
    let route = actions::route(action).unwrap_or(Route::Page);
    let mut cmd = req.clone();
    if let Some(o) = cmd.as_object_mut() {
        o.remove("type");
    }
    cmd["cmd"] = json!("act");
    cmd["action"] = json!(action);
    cmd["route"] = json!(if route == Route::Tab { "tab" } else { "page" });
    // Curseur visible de l'agent (extension/content/marker.js) : coupé pour
    // tout le pont par BROWSER_OBSERVE_MARKER=0, ou par requête "marker":false.
    if cmd.get("marker").is_none() && marker_off(std::env::var("BROWSER_OBSERVE_MARKER").ok()) {
        cmd["marker"] = json!(false);
    }

    if action == "uploadFile" {
        if let Some(path) = req.get("path").and_then(|p| p.as_str()) {
            match files::load(path) {
                Ok(f) => {
                    let (blob_id, parts) = relay.send_blob(&base64::encode(&f.data));
                    cmd["blobId"] = json!(blob_id);
                    cmd["blobParts"] = json!(parts);
                    cmd["name"] = json!(f.name);
                    cmd["mime"] = json!(f.mime);
                }
                Err(e) => {
                    return json!({"type": "act_result", "ok": false, "action": action, "error": e})
                }
            }
        }
    }

    let mut res = match relay.call(cmd, actions::timeout(action, req)) {
        Ok(r) => r,
        Err(e) => return json!({"type": "act_result", "ok": false, "action": action, "error": e}),
    };
    if !res.is_object() {
        return json!({"type": "act_result", "ok": false, "action": action, "error": "réponse vide du navigateur"});
    }
    if action == "screenshot" {
        save_screenshot(&mut res, req.get("path").and_then(|p| p.as_str()));
    }
    res["type"] = json!("act_result");
    if res.get("action").is_none() {
        res["action"] = json!(action);
    }
    res
}

/// BROWSER_OBSERVE_MARKER=0 (ou off/false) : pas de curseur visible.
fn marker_off(v: Option<String>) -> bool {
    matches!(v.as_deref().map(str::trim), Some("0" | "off" | "false"))
}

/// Capture : data URL → fichier PNG si `path` est donné, sinon base64 brut.
fn save_screenshot(res: &mut Value, path: Option<&str>) {
    let Some(url) = res
        .get("dataUrl")
        .and_then(|d| d.as_str())
        .map(str::to_string)
    else {
        return;
    };
    let b64 = url
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(&url)
        .to_string();
    let obj = res.as_object_mut().expect("objet");
    obj.remove("dataUrl");
    match path {
        Some(p) => match base64::decode(&b64) {
            Ok(bytes) => {
                if let Some(dir) = std::path::Path::new(p).parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match std::fs::write(p, &bytes) {
                    Ok(()) => {
                        obj.insert("path".into(), json!(p));
                        obj.insert("bytes".into(), json!(bytes.len()));
                    }
                    Err(e) => {
                        obj.insert("ok".into(), json!(false));
                        obj.insert("error".into(), json!(format!("écriture impossible: {e}")));
                    }
                }
            }
            Err(e) => {
                obj.insert("ok".into(), json!(false));
                obj.insert("error".into(), json!(e));
            }
        },
        None => {
            obj.insert("mime".into(), json!("image/png"));
            obj.insert("data_base64".into(), json!(b64));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn curseur_coupe_par_variable() {
        assert!(marker_off(Some("0".into())));
        assert!(marker_off(Some(" off ".into())));
        assert!(!marker_off(Some("1".into())));
        assert!(!marker_off(None));
    }

    use super::*;
    use std::sync::Mutex;

    /// Faux navigateur : garde les commandes reçues, renvoie une réponse fixe.
    struct Fake {
        seen: Mutex<Vec<Value>>,
        blobs: Mutex<Vec<String>>,
        reply: Value,
    }
    impl Fake {
        fn new(reply: Value) -> Self {
            Fake {
                seen: Mutex::new(vec![]),
                blobs: Mutex::new(vec![]),
                reply,
            }
        }
        fn last(&self) -> Value {
            self.seen.lock().unwrap().last().cloned().unwrap()
        }
    }
    impl Relay for Fake {
        fn call(&self, cmd: Value, _t: Duration) -> Result<Value, String> {
            self.seen.lock().unwrap().push(cmd);
            Ok(self.reply.clone())
        }
        fn send_blob(&self, data: &str) -> (u64, usize) {
            self.blobs.lock().unwrap().push(data.to_string());
            (7, 1)
        }
    }

    #[test]
    fn observe_since_snapshot_id_par_le_routeur() {
        let page = json!({"scope": "viewport", "snapshot_id": "sRouteur1", "doc_id": "dR",
            "tab_id": 42, "url": "http://x/", "title": "T",
            "elements": [{"tag": "h1", "level": 1, "text": "Titre", "parent": -1,
                          "inViewport": true, "nid": "t1"},
                         {"tag": "button", "name": "OK", "interactive": true, "parent": -1,
                          "inViewport": true, "ref": "e1"}]});
        let f = Fake::new(json!({"ok": true, "page": page, "tab": {"id": 42}}));
        let full = handle(&f, &json!({"type": "observe"}));
        assert_eq!(full["mode"], "full");
        assert_eq!(full["tab_id"], 42);
        assert_eq!(full["doc_id"], "dR");
        assert_eq!(full["refCount"], 1, "les tid ne comptent pas comme refs");
        assert_eq!(full["elements"][0]["tid"], "t1");
        assert!(full["elements"][1].get("tid").is_none());
        let d = handle(
            &f,
            &json!({"type": "observe", "since_snapshot_id": "sRouteur1"}),
        );
        assert_eq!(d["mode"], "diff");
        assert_eq!(d["unchanged"], true);
        assert_eq!(d["tab_id"], 42);
    }

    #[test]
    fn ping_local() {
        let f = Fake::new(json!({}));
        assert_eq!(handle(&f, &json!({"type": "ping"}))["type"], "pong");
        assert!(f.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn observe_assemble_en_rust() {
        let page = json!({"scope": "viewport", "snapshot_id": "s1", "url": "http://x/", "title": "T",
            "elements": [{"tag": "button", "interactive": true, "name": "OK", "ref": "e1",
                          "inViewport": true, "parent": -1}]});
        let f = Fake::new(json!({"ok": true, "page": page, "tab": {"id": 3}}));
        let out = handle(&f, &json!({"type": "observe", "scope": "full"}));
        assert_eq!(f.last()["scope"], "full_page");
        assert_eq!(out["type"], "observe_result");
        assert_eq!(out["elements"][0]["role"], "button");
        assert_eq!(out["elements"][0]["ref"], "e1");
        assert_eq!(out["tab"]["id"], 3);
    }

    #[test]
    fn act_canonique_et_route() {
        let f = Fake::new(json!({"ok": true}));
        let out = handle(
            &f,
            &json!({"type": "act", "action": "double_click", "ref": "e4"}),
        );
        assert_eq!(out["ok"], true);
        assert_eq!(out["action"], "doubleClick");
        let c = f.last();
        assert_eq!(c["action"], "doubleClick");
        assert_eq!(c["route"], "page");
        assert!(c.get("type").is_none());
        handle(&f, &json!({"type": "goto", "url": "https://example.com"}));
        assert_eq!(f.last()["route"], "tab");
    }

    #[test]
    fn act_refuse_avant_le_navigateur() {
        let f = Fake::new(json!({"ok": true}));
        let out = handle(&f, &json!({"type": "act", "action": "click"}));
        assert_eq!(out["ok"], false);
        assert!(out["error"].as_str().unwrap().contains("ref manquante"));
        let out = handle(&f, &json!({"type": "act", "action": "voler"}));
        assert!(out["known"].as_array().unwrap().len() >= 27);
        assert!(f.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn upload_lit_le_fichier_ici() {
        let p = std::env::temp_dir().join(format!("bo-up-{}.txt", std::process::id()));
        std::fs::write(&p, "salut").unwrap();
        let f = Fake::new(json!({"ok": true, "name": "x"}));
        handle(
            &f,
            &json!({"type": "act", "action": "uploadFile", "ref": "e2", "path": p.to_str().unwrap()}),
        );
        let c = f.last();
        assert_eq!(c["blobId"], 7);
        assert_eq!(c["mime"], "text/plain");
        assert_eq!(f.blobs.lock().unwrap()[0], base64::encode(b"salut"));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn screenshot_ecrit_le_png() {
        let png = base64::encode(b"\x89PNG fake");
        let f = Fake::new(json!({"ok": true, "dataUrl": format!("data:image/png;base64,{png}")}));
        let p = std::env::temp_dir().join(format!("bo-shot-{}/a.png", std::process::id()));
        let out = handle(
            &f,
            &json!({"type": "act", "action": "screenshot", "path": p.to_str().unwrap()}),
        );
        assert_eq!(out["ok"], true);
        assert!(out.get("dataUrl").is_none());
        assert_eq!(std::fs::read(&p).unwrap(), b"\x89PNG fake");
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        let out = handle(&f, &json!({"type": "screenshot"}));
        assert_eq!(out["data_base64"], png);
    }
}
