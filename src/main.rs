// browser-observe-host : hôte natif Chromium (Native Messaging, stdio).
// Boucle de trames uniquement ; le protocole est dans protocol.rs,
// le framing dans framing.rs, les rôles dans roles.rs,
// l'assemblage observe dans observe.rs.

mod files;
mod framing;
mod observe;
mod protocol;
mod roles;

use serde_json::json;

fn dispatch(req: &protocol::Request) -> serde_json::Value {
    match req.kind.as_str() {
        "observe" => match &req.page {
            Some(p) => observe::build_observe(p),
            None => json!({"type": "error", "ok": false, "error": "page manquante"}),
        },
        "read_file" => match &req.path {
            Some(p) => files::read_file(p),
            None => json!({"type": "file_result", "ok": false, "error": "path manquant"}),
        },
        other => json!({"type": "error", "ok": false, "error": format!("type inconnu: {other}")}),
    }
}

fn main() {
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    while let Some(buf) = framing::read_frame(&mut stdin) {
        let resp = match serde_json::from_slice::<protocol::Request>(&buf) {
            Ok(req) => dispatch(&req),
            Err(e) => json!({"type": "error", "ok": false, "error": format!("JSON invalide: {e}")}),
        };
        let bytes = serde_json::to_vec(&resp).unwrap();
        framing::write_frame(&mut stdout, &bytes);
    }
}
