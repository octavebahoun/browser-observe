// client.rs — ligne JSON vers le serveur browser-observe (127.0.0.1:8766),
// une connexion gardée ouverte, reconnexion automatique si le pont a
// redémarré (service worker relancé, Chrome rouvert).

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
        let s =
            TcpStream::connect(&self.addr).map_err(|e| format!("connexion {} : {e}", self.addr))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(90)));
        let r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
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
        for _ in 0..3 {
            if self.conn.is_none() && self.connect().is_err() {
                std::thread::sleep(Duration::from_millis(700));
                continue;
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
            "serveur browser-observe injoignable ({})",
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
