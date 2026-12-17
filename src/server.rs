// server.rs — serveur TCP local, une requête JSON par ligne, une réponse
// JSON par ligne, plusieurs requêtes par connexion (comme desktop-observe).
// Un fil par client ; le routage est dans router.rs.

use crate::bridge::Relay;
use crate::router;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

/// Lie l'adresse ; si elle est prise (autre instance), réessaie toutes les
/// 3 s au lieu de quitter : le service worker ne relance pas l'hôte en boucle.
pub fn bind_retry(addr: &str, on_fail: impl Fn(&str)) -> TcpListener {
    let mut warned = false;
    loop {
        match TcpListener::bind(addr) {
            Ok(l) => return l,
            Err(e) => {
                if !warned {
                    on_fail(&format!("écoute impossible sur {addr}: {e}"));
                    warned = true;
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        }
    }
}

pub fn serve(listener: TcpListener, relay: Arc<dyn Relay>) {
    for stream in listener.incoming().flatten() {
        let relay = relay.clone();
        std::thread::spawn(move || client(stream, relay));
    }
}

fn client(stream: TcpStream, relay: Arc<dyn Relay>) {
    let Ok(mut w) = stream.try_clone() else {
        return;
    };
    let r = BufReader::new(stream);
    for line in r.lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let resp = respond(relay.as_ref(), line);
        let mut bytes = serde_json::to_vec(&resp).unwrap_or_default();
        bytes.push(b'\n');
        if w.write_all(&bytes).and_then(|_| w.flush()).is_err() {
            break;
        }
    }
}

pub fn respond(relay: &dyn Relay, line: &str) -> Value {
    match serde_json::from_str::<Value>(line) {
        Ok(req) if req.is_object() => router::handle(relay, &req),
        Ok(_) => json!({"type": "error", "ok": false, "error": "objet JSON attendu"}),
        Err(e) => json!({"type": "error", "ok": false,
                         "error": format!("JSON invalide (une requête par ligne): {e}")}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    impl Relay for Echo {
        fn call(&self, cmd: Value, _t: Duration) -> Result<Value, String> {
            Ok(json!({"ok": true, "echo": cmd["action"]}))
        }
        fn send_blob(&self, _d: &str) -> (u64, usize) {
            (1, 1)
        }
    }

    #[test]
    fn lignes_json_sur_tcp() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || serve(l, Arc::new(Echo)));
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(
            b"{\"type\":\"ping\"}\n\n{\"type\":\"act\",\"action\":\"listTabs\"}\npas du json\n",
        )
        .unwrap();
        let mut r = BufReader::new(s);
        let mut out = Vec::new();
        for _ in 0..3 {
            let mut buf = String::new();
            r.read_line(&mut buf).unwrap();
            out.push(serde_json::from_str::<Value>(&buf).unwrap());
        }
        assert_eq!(out[0]["type"], "pong");
        assert_eq!(out[1]["echo"], "listTabs");
        assert_eq!(out[2]["ok"], false);
    }
}
