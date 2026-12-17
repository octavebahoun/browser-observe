// files.rs — lecture de fichiers locaux pour uploadFile.
// L'extension ne peut pas lire le disque ; l'hôte Rust s'en charge :
// le popup lui donne un chemin, il renvoie le contenu en base64.

use serde_json::json;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

pub fn read_file(path: &str) -> serde_json::Value {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            return json!({"type": "file_result", "ok": false,
                          "error": format!("lecture impossible: {e}")});
        }
    };
    if meta.len() > MAX_FILE_BYTES {
        return json!({"type": "file_result", "ok": false,
                      "error": "fichier trop gros (plus de 10 Mo)"});
    }
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            return json!({"type": "file_result", "ok": false,
                          "error": format!("lecture impossible: {e}")});
        }
    };
    let name = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fichier".to_string());
    json!({
        "type": "file_result",
        "ok": true,
        "name": name,
        "mime": mime_for(path),
        "size": data.len(),
        "data_base64": base64_encode(&data),
    })
}

fn mime_for(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" => "text/plain",
        "json" => "application/json",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(B64[(b[0] >> 2) as usize] as char);
        out.push(B64[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64[(b[2] & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
