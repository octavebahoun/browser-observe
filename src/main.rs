// browser-observe-host : hôte natif Chromium (Native Messaging, stdio).
// Deux modes, choisis par la première trame reçue :
// - popup (sendNativeMessage) : une requête observe/read_file → une réponse ;
// - pont (le service worker envoie bridge_hello par connectNative) :
//   l'hôte ouvre le serveur TCP local (127.0.0.1:8766) et relaie chaque
//   requête au service worker, qui pilote chrome.tabs et les pages.
// framing.rs (trames), protocol.rs (JSON), roles.rs, observe.rs (arbre),
// diff.rs (observe différentiel), files.rs, find.rs, base64.rs, config.rs, actions.rs (catalogue), bridge.rs
// (Native Messaging ↔ commandes), router.rs (requêtes), server.rs (TCP).

mod actions;
mod auth;
mod base64;
mod bridge;
mod config;
mod diff;
mod files;
mod find;
mod framing;
mod observe;
mod protocol;
mod roles;
mod router;
mod server;

use serde_json::{json, Value};
use std::io;
use std::sync::Arc;

fn dispatch(req: &protocol::Request) -> Value {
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

fn answer(buf: &[u8]) -> Value {
    match serde_json::from_slice::<protocol::Request>(buf) {
        Ok(req) => dispatch(&req),
        Err(e) => json!({"type": "error", "ok": false, "error": format!("JSON invalide: {e}")}),
    }
}

fn run_bridge(addr: String) -> ! {
    let bridge = Arc::new(bridge::Bridge::new(io::stdout()));
    let b = bridge.clone();
    let token_file = auth::token_path(
        std::env::var("BROWSER_OBSERVE_TOKEN_FILE").ok(),
        std::env::var("HOME").ok(),
    );
    std::thread::spawn(move || {
        // Jeton neuf à chaque démarrage ; sans lui, le pont ne s'ouvre pas.
        let token = match auth::new_token()
            .and_then(|t| auth::write_token(&token_file, &t).map(|_| t))
        {
            Ok(t) => Arc::new(t),
            Err(e) => {
                let e = format!("jeton impossible ({}): {e}", token_file.display());
                eprintln!("[browser-observe] {e}");
                b.send(&json!({"type": "bridge_status", "ok": false, "addr": addr, "error": e}));
                return;
            }
        };
        let listener = server::bind_retry(&addr, |e| {
            eprintln!("[browser-observe] {e}");
            b.send(&json!({"type": "bridge_status", "ok": false, "addr": addr, "error": e}));
        });
        eprintln!("[browser-observe] pont TCP sur {addr}");
        b.send(&json!({"type": "bridge_status", "ok": true, "addr": addr}));
        server::serve(listener, b, token);
    });
    let k = bridge.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(bridge::KEEPALIVE);
        k.send(&json!({"type": "keepalive"}));
    });
    bridge::read_loop(bridge, io::stdin());
    // stdin fermé : le service worker a coupé le port, on libère le port TCP.
    std::process::exit(0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let addr = config::listen_addr(&args, std::env::var("BROWSER_OBSERVE_ADDR").ok());
    let mut stdin = io::stdin();
    let Some(first) = framing::read_frame(&mut stdin) else {
        return;
    };
    let hello = serde_json::from_slice::<Value>(&first)
        .ok()
        .and_then(|v| {
            v.get("type")
                .and_then(|t| t.as_str())
                .map(|t| t == "bridge_hello")
        })
        .unwrap_or(false);
    if hello {
        run_bridge(addr);
    }
    let mut stdout = io::stdout();
    let mut buf = first;
    loop {
        let bytes = serde_json::to_vec(&answer(&buf)).unwrap_or_default();
        framing::write_frame(&mut stdout, &bytes);
        match framing::read_frame(&mut stdin) {
            Some(b) => buf = b,
            None => break,
        }
    }
}
