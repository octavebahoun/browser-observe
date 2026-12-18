// server.rs — serveur TCP local, une requête JSON par ligne, une réponse
// JSON par ligne, plusieurs requêtes par connexion (comme desktop-observe).
// Un fil par client ; le routage est dans router.rs.
// Sécurité : la première ligne doit être {"type":"auth","token":"…"} (jeton
// de auth.rs) ; une requête HTTP (fetch() d'un site), un mauvais jeton ou une
// ligne JSON invalide ferment la connexion sans rien exécuter.

use crate::auth;
use crate::bridge::Relay;
use crate::router;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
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

/// Taille maximale de la ligne d'authentification.
const AUTH_LINE_MAX: u64 = 4096;
/// Délai pour s'authentifier.
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);

pub fn serve(listener: TcpListener, relay: Arc<dyn Relay>, token: Arc<String>) {
    for stream in listener.incoming().flatten() {
        let relay = relay.clone();
        let token = token.clone();
        std::thread::spawn(move || client(stream, relay, &token));
    }
}

fn send(w: &mut TcpStream, v: &Value) -> bool {
    let mut bytes = serde_json::to_vec(v).unwrap_or_default();
    bytes.push(b'\n');
    w.write_all(&bytes).and_then(|_| w.flush()).is_ok()
}

/// Vérifie la première ligne : JSON {"type":"auth","token":…} avec le bon jeton.
pub fn check_auth(line: &str, token: &str) -> Result<(), &'static str> {
    if auth::looks_like_http(line) {
        return Err("HTTP refusé");
    }
    let v: Value = serde_json::from_str(line).map_err(|_| "JSON invalide")?;
    if v.get("type").and_then(|t| t.as_str()) != Some("auth") {
        return Err("authentification attendue en première ligne");
    }
    let given = v.get("token").and_then(|t| t.as_str()).unwrap_or("");
    if auth::same(given, token) {
        Ok(())
    } else {
        Err("jeton invalide")
    }
}

fn client(stream: TcpStream, relay: Arc<dyn Relay>, token: &str) {
    let Ok(mut w) = stream.try_clone() else {
        return;
    };
    let _ = stream.set_read_timeout(Some(AUTH_TIMEOUT));
    let mut r = BufReader::new(stream);
    let mut first = String::new();
    if (&mut r).take(AUTH_LINE_MAX).read_line(&mut first).is_err() {
        return;
    }
    if let Err(e) = check_auth(first.trim(), token) {
        send(&mut w, &json!({"type": "auth", "ok": false, "error": e}));
        return;
    }
    let _ = r.get_ref().set_read_timeout(None);
    if !send(&mut w, &json!({"type": "auth", "ok": true})) {
        return;
    }
    for line in r.lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let resp = respond(relay.as_ref(), line);
        let invalid = resp.get("invalid_json").is_some();
        if !send(&mut w, &resp) || invalid {
            break;
        }
    }
}

pub fn respond(relay: &dyn Relay, line: &str) -> Value {
    match serde_json::from_str::<Value>(line) {
        Ok(req) if req.is_object() => router::handle(relay, &req),
        Ok(_) => json!({"type": "error", "ok": false, "error": "objet JSON attendu"}),
        Err(e) => json!({"type": "error", "ok": false, "invalid_json": true,
                         "error": format!("JSON invalide (une requête par ligne), connexion fermée: {e}")}),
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

    const TOK: &str = "secret-de-test";

    fn start() -> std::net::SocketAddr {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || serve(l, Arc::new(Echo), Arc::new(TOK.to_string())));
        addr
    }

    /// Envoie `input`, lit toutes les lignes jusqu'à la fermeture.
    fn exchange(input: &[u8]) -> Vec<Value> {
        let mut s = TcpStream::connect(start()).unwrap();
        s.write_all(input).unwrap();
        let _ = s.shutdown(std::net::Shutdown::Write);
        BufReader::new(s)
            .lines()
            .map_while(Result::ok)
            .map(|l| serde_json::from_str::<Value>(&l).unwrap())
            .collect()
    }

    #[test]
    fn lignes_json_sur_tcp() {
        let auth = format!("{{\"type\":\"auth\",\"token\":\"{TOK}\"}}\n");
        let mut input = auth.into_bytes();
        input.extend_from_slice(
            b"{\"type\":\"ping\"}\n\n{\"type\":\"act\",\"action\":\"listTabs\"}\npas du json\n{\"type\":\"ping\"}\n",
        );
        let out = exchange(&input);
        assert_eq!(out[0]["ok"], true);
        assert_eq!(out[1]["type"], "pong");
        assert_eq!(out[2]["echo"], "listTabs");
        assert_eq!(out[3]["ok"], false);
        // JSON invalide : connexion fermée, le ping suivant n'est pas traité.
        assert_eq!(out.len(), 4);
    }

    #[test]
    fn sans_jeton_rien_ne_passe() {
        let out = exchange(b"{\"type\":\"act\",\"action\":\"listTabs\"}\n{\"type\":\"ping\"}\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["ok"], false);
        let out = exchange(b"{\"type\":\"auth\",\"token\":\"faux\"}\n{\"type\":\"ping\"}\n");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["error"], "jeton invalide");
    }

    #[test]
    fn fetch_http_d_un_site_refuse() {
        // Ce qu'enverrait fetch("http://127.0.0.1:8766", {method:"POST", body})
        // depuis une page web : en-têtes puis corps contenant des lignes JSON.
        let req = format!(
            "POST / HTTP/1.1\r\nHost: 127.0.0.1:8766\r\nContent-Type: text/plain\r\n\r\n\
             {{\"type\":\"auth\",\"token\":\"{TOK}\"}}\n{{\"type\":\"act\",\"action\":\"listTabs\"}}\n"
        );
        let out = exchange(req.as_bytes());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["error"], "HTTP refusé");
    }
}
