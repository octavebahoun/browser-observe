// files.rs — lecture de fichiers locaux pour uploadFile.
// L'extension ne peut pas lire le disque ; l'hôte Rust s'en charge :
// le popup (ou le pont TCP) donne un chemin, l'hôte renvoie le contenu.

use crate::base64;
use serde_json::json;
use std::path::Path;

pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

pub struct LocalFile {
    pub name: String,
    pub mime: &'static str,
    pub data: Vec<u8>,
}

/// Lit un fichier local (10 Mo au plus).
pub fn load(path: &str) -> Result<LocalFile, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("lecture impossible: {e}"))?;
    if !meta.is_file() {
        return Err("lecture impossible: pas un fichier".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err("fichier trop gros (plus de 10 Mo)".into());
    }
    let data = std::fs::read(path).map_err(|e| format!("lecture impossible: {e}"))?;
    let name = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fichier".to_string());
    Ok(LocalFile {
        name,
        mime: mime_for(path),
        data,
    })
}

/// Réponse du mode popup : contenu complet en base64.
pub fn read_file(path: &str) -> serde_json::Value {
    match load(path) {
        Ok(f) => json!({
            "type": "file_result",
            "ok": true,
            "name": f.name,
            "mime": f.mime,
            "size": f.data.len(),
            "data_base64": base64::encode(&f.data),
        }),
        Err(e) => json!({"type": "file_result", "ok": false, "error": e}),
    }
}

pub fn mime_for(path: &str) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_par_extension() {
        assert_eq!(mime_for("/a/b/rapport.PDF"), "application/pdf");
        assert_eq!(mime_for("notes.txt"), "text/plain");
        assert_eq!(mime_for("sans-extension"), "application/octet-stream");
    }

    #[test]
    fn lecture_et_erreurs() {
        let dir = std::env::temp_dir().join(format!("bo-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("note.txt");
        std::fs::write(&p, "contenu du fichier").unwrap();
        let v = read_file(p.to_str().unwrap());
        assert_eq!(v["ok"], true);
        assert_eq!(v["name"], "note.txt");
        assert_eq!(v["data_base64"], base64::encode(b"contenu du fichier"));
        assert_eq!(read_file("/nexiste/pas")["ok"], false);
        assert_eq!(read_file(dir.to_str().unwrap())["ok"], false);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
