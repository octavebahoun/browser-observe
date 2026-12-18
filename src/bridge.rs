// bridge.rs — pont Native Messaging avec le service worker.
// Le service worker garde un port connectNative ouvert ; Chrome a lancé
// cet hôte pour lui. L'hôte lui envoie des commandes numérotées
// {"type":"cmd","id":N,"cmd":{…}} et attend {"type":"cmd_result","id":N,
// "result":{…}}. Un fil lit stdin et rend chaque réponse à son demandeur.
// stdout est le protocole : un seul écrivain à la fois (Mutex).

use crate::framing;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Chrome refuse les messages hôte → extension de plus de 1 Mo :
/// les gros contenus (fichiers joints) partent en morceaux.
pub const BLOB_CHUNK: usize = 512 * 1024;
/// Un message reçu remet à zéro le minuteur d'inactivité du service worker.
pub const KEEPALIVE: Duration = Duration::from_secs(20);

/// Ce dont le routeur a besoin : une commande aller-retour et l'envoi
/// d'un gros contenu. Le vrai pont et le faux des tests l'implémentent.
pub trait Relay: Send + Sync {
    fn call(&self, cmd: Value, timeout: Duration) -> Result<Value, String>;
    /// Envoie un contenu base64 en morceaux ; renvoie (blob_id, parts).
    fn send_blob(&self, data_b64: &str) -> (u64, usize);
}

pub struct Bridge<W: Write + Send> {
    out: Mutex<W>,
    pending: Mutex<HashMap<u64, Sender<Value>>>,
    next_id: AtomicU64,
    next_blob: AtomicU64,
}

impl<W: Write + Send> Bridge<W> {
    pub fn new(out: W) -> Self {
        Bridge {
            out: Mutex::new(out),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            next_blob: AtomicU64::new(1),
        }
    }

    pub fn send(&self, v: &Value) {
        let bytes = serde_json::to_vec(v).unwrap_or_default();
        if let Ok(mut w) = self.out.lock() {
            framing::write_frame(&mut *w, &bytes);
        }
    }

    /// Une trame reçue du service worker : réponse à une commande, ou
    /// message libre (journalisé sur stderr).
    pub fn on_frame(&self, v: Value) {
        match v.get("type").and_then(|t| t.as_str()) {
            Some("cmd_result") => {
                let id = v.get("id").and_then(|i| i.as_u64()).unwrap_or(0);
                let tx = self.pending.lock().ok().and_then(|mut p| p.remove(&id));
                match tx {
                    Some(tx) => {
                        let _ = tx.send(v.get("result").cloned().unwrap_or(Value::Null));
                    }
                    None => eprintln!("[browser-observe] réponse orpheline id={id}"),
                }
            }
            Some("log") => eprintln!(
                "[browser-observe] sw: {}",
                v.get("text").unwrap_or(&Value::Null)
            ),
            _ => {}
        }
    }

    #[cfg(test)]
    pub fn pending_count(&self) -> usize {
        self.pending.lock().map(|p| p.len()).unwrap_or(0)
    }
}

impl<W: Write + Send> Relay for Bridge<W> {
    fn call(&self, cmd: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        if let Ok(mut p) = self.pending.lock() {
            p.insert(id, tx);
        }
        self.send(&json!({"type": "cmd", "id": id, "cmd": cmd}));
        match rx.recv_timeout(timeout) {
            Ok(v) => Ok(v),
            Err(_) => {
                if let Ok(mut p) = self.pending.lock() {
                    p.remove(&id);
                }
                Err(format!(
                    "pas de réponse du navigateur en {} ms",
                    timeout.as_millis()
                ))
            }
        }
    }

    fn send_blob(&self, data_b64: &str) -> (u64, usize) {
        let blob_id = self.next_blob.fetch_add(1, Ordering::Relaxed);
        let bytes = data_b64.as_bytes();
        let parts = bytes.len().div_ceil(BLOB_CHUNK).max(1);
        for seq in 0..parts {
            let end = ((seq + 1) * BLOB_CHUNK).min(bytes.len());
            // base64 = ASCII : couper à n'importe quel octet reste valide.
            let piece = std::str::from_utf8(&bytes[seq * BLOB_CHUNK..end]).unwrap_or("");
            self.send(&json!({"type": "blob", "blob_id": blob_id, "seq": seq, "data": piece}));
        }
        (blob_id, parts)
    }
}

/// Lit les trames du service worker jusqu'à la fermeture de stdin
/// (Chrome a coupé le port : l'hôte doit s'arrêter).
pub fn read_loop<W: Write + Send>(bridge: Arc<Bridge<W>>, mut input: impl std::io::Read) {
    while let Some(buf) = framing::read_frame(&mut input) {
        match serde_json::from_slice::<Value>(&buf) {
            Ok(v) => bridge.on_frame(v),
            Err(e) => eprintln!("[browser-observe] trame illisible: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex as StdMutex};

    #[derive(Clone, Default)]
    struct Sink(Arc<StdMutex<Vec<u8>>>);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn frames(sink: &Sink) -> Vec<Value> {
        let data = sink.0.lock().unwrap().clone();
        let mut cur = std::io::Cursor::new(data);
        let mut out = Vec::new();
        while let Some(f) = framing::read_frame(&mut cur) {
            out.push(serde_json::from_slice(&f).unwrap());
        }
        out
    }

    #[test]
    fn aller_retour_numerote() {
        let sink = Sink::default();
        let b = Arc::new(Bridge::new(sink.clone()));
        let b2 = b.clone();
        let t = std::thread::spawn(move || b2.call(json!({"cmd": "ping"}), Duration::from_secs(2)));
        // Attendre que la commande parte, puis répondre comme le service worker.
        let mut sent = Vec::new();
        for _ in 0..100 {
            sent = frames(&sink);
            if !sent.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(sent[0]["type"], "cmd");
        let id = sent[0]["id"].as_u64().unwrap();
        b.on_frame(json!({"type": "cmd_result", "id": id, "result": {"ok": true}}));
        assert_eq!(t.join().unwrap().unwrap()["ok"], true);
        assert_eq!(b.pending_count(), 0);
    }

    #[test]
    fn delai_depasse_nettoie() {
        let b = Bridge::new(Sink::default());
        let r = b.call(json!({"cmd": "x"}), Duration::from_millis(30));
        assert!(r.unwrap_err().contains("pas de réponse"));
        assert_eq!(b.pending_count(), 0);
    }

    #[test]
    fn blob_en_morceaux() {
        let sink = Sink::default();
        let b = Bridge::new(sink.clone());
        let data = "A".repeat(BLOB_CHUNK * 2 + 10);
        let (id, parts) = b.send_blob(&data);
        assert_eq!(parts, 3);
        let f = frames(&sink);
        assert_eq!(f.len(), 3);
        let joined: String = f
            .iter()
            .map(|x| x["data"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(joined, data);
        assert!(f.iter().all(|x| x["blob_id"] == id));
    }
}
