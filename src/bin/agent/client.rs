// client.rs — ligne JSON vers le serveur browser-observe (127.0.0.1:8766),
// une connexion gardée ouverte, reconnexion automatique si le pont a
// redémarré (service worker relancé, Chrome rouvert).
// Chaque connexion commence par {"type":"auth","token":…} : le jeton est
// relu à chaque connexion (il change à chaque redémarrage du pont).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

pub struct Client {
    addr: String,
    conn: Option<(BufReader<TcpStream>, TcpStream)>,
    pub trace: bool,
    /// Journal facultatif des échanges (une ligne → et une ligne ←).
    pub journal: Option<std::fs::File>,
}

impl Client {
    pub fn new(addr: &str) -> Self {
        Client {
            addr: addr.to_string(),
            conn: None,
            trace: false,
            journal: None,
        }
    }

    fn connect(&mut self) -> Result<(), String> {
        let token = read_token()?;
        let mut s =
            TcpStream::connect(&self.addr).map_err(|e| format!("connexion {} : {e}", self.addr))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(90)));
        let mut r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let auth = json!({"type": "auth", "token": token}).to_string();
        writeln!(s, "{auth}")
            .and_then(|_| s.flush())
            .map_err(|e| e.to_string())?;
        let mut buf = String::new();
        r.read_line(&mut buf).map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(buf.trim()).unwrap_or(Value::Null);
        if v.get("ok").and_then(|o| o.as_bool()) != Some(true) {
            return Err(format!(
                "authentification refusée par le pont : {}",
                buf.trim()
            ));
        }
        self.conn = Some((r, s));
        Ok(())
    }

    fn log(&mut self, dir: &str, text: &str) {
        let short: String = text.trim().chars().take(400).collect();
        if self.trace {
            eprintln!("  {dir} {short}");
        }
        if let Some(f) = self.journal.as_mut() {
            let _ = writeln!(f, "{dir} {short}");
        }
    }

    pub fn call(&mut self, req: &Value) -> Result<Value, String> {
        let line = serde_json::to_string(req).map_err(|e| e.to_string())?;
        self.log("->", &line);
        let mut last = String::new();
        for _ in 0..3 {
            if self.conn.is_none() {
                if let Err(e) = self.connect() {
                    last = e;
                    std::thread::sleep(Duration::from_millis(700));
                    continue;
                }
            }
            let Some((r, w)) = self.conn.as_mut() else {
                continue;
            };
            if writeln!(w, "{line}").and_then(|_| w.flush()).is_err() {
                self.conn = None;
                continue;
            }
            let mut buf = String::new();
            match r.read_line(&mut buf) {
                Ok(n) if n > 0 => {
                    self.log("<-", &buf);
                    return serde_json::from_str(buf.trim())
                        .map_err(|e| format!("réponse illisible : {e}"));
                }
                _ => self.conn = None,
            }
        }
        Err(format!(
            "serveur browser-observe injoignable ({}) : {last}",
            self.addr
        ))
    }

    /// {"type":"act","action":…} ; Ok seulement si le serveur dit ok.
    pub fn act(&mut self, action: &str, mut fields: Value) -> Result<Value, String> {
        if !fields.is_object() {
            fields = json!({});
        }
        fields["type"] = json!("act");
        fields["action"] = json!(action);
        let v = self.call(&fields)?;
        if v.get("ok").and_then(|o| o.as_bool()).unwrap_or(false) {
            Ok(v)
        } else {
            Err(v
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("échec sans message")
                .to_string())
        }
    }
}

/// Chemin du jeton : BROWSER_OBSERVE_TOKEN_FILE, sinon
/// ~/.local/share/browser-observe/token (écrit par l'hôte au démarrage du pont).
pub fn token_path() -> std::path::PathBuf {
    match std::env::var("BROWSER_OBSERVE_TOKEN_FILE") {
        Ok(v) if !v.trim().is_empty() => v.trim().into(),
        _ => std::path::Path::new(&std::env::var("HOME").unwrap_or_else(|_| ".".into()))
            .join(".local/share/browser-observe/token"),
    }
}

fn read_token() -> Result<String, String> {
    let p = token_path();
    std::fs::read_to_string(&p)
        .map(|t| t.trim().to_string())
        .map_err(|e| format!("jeton du pont illisible ({}) : {e}", p.display()))
}
