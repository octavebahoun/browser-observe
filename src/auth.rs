// auth.rs — jeton secret du pont TCP.
// Sans jeton, n'importe quel site ouvert dans Chrome pourrait envoyer un
// fetch() vers 127.0.0.1:8766 et faire exécuter les lignes JSON de son corps
// (uploadFile de ~/.ssh/…, capture écrite n'importe où). L'hôte tire donc un
// jeton aléatoire à chaque démarrage du pont et l'écrit dans un fichier lisible
// seulement par l'utilisateur (0600) ; la première ligne de chaque connexion
// doit être {"type":"auth","token":"…"}.
// Chemin : BROWSER_OBSERVE_TOKEN_FILE, sinon ~/.local/share/browser-observe/token.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub fn token_path(env: Option<String>, home: Option<String>) -> PathBuf {
    match env {
        Some(v) if !v.trim().is_empty() => PathBuf::from(v.trim()),
        _ => {
            let home = home.unwrap_or_else(|| ".".to_string());
            Path::new(&home).join(".local/share/browser-observe/token")
        }
    }
}

/// 32 octets de /dev/urandom en hexadécimal (64 caractères).
pub fn new_token() -> io::Result<String> {
    let mut buf = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Écrit le jeton (dossier 0700, fichier 0600, remplacement atomique).
pub fn write_token(path: &Path, token: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let tmp = path.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(token.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

/// Comparaison en temps constant (longueurs égales requises).
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Une première ligne qui ressemble à une requête HTTP (navigateur).
pub fn looks_like_http(line: &str) -> bool {
    const METHODS: [&str; 9] = [
        "GET ", "POST ", "PUT ", "HEAD ", "OPTIONS ", "DELETE ", "PATCH ", "CONNECT ", "TRACE ",
    ];
    METHODS.iter().any(|m| line.starts_with(m)) || line.contains(" HTTP/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_aleatoire_hex() {
        let a = new_token().unwrap();
        let b = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn comparaison() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "ab"));
        assert!(!same("", ""));
    }

    #[test]
    fn http_reconnu() {
        assert!(looks_like_http("POST / HTTP/1.1"));
        assert!(looks_like_http("GET /x HTTP/1.1"));
        assert!(!looks_like_http("{\"type\":\"auth\",\"token\":\"x\"}"));
    }

    #[test]
    fn chemin_et_droits() {
        let dir = std::env::temp_dir().join(format!("bo-auth-{}", std::process::id()));
        let p = dir.join("sub/token");
        assert_eq!(token_path(Some(p.to_string_lossy().into()), None), p);
        assert_eq!(
            token_path(None, Some("/home/x".into())),
            PathBuf::from("/home/x/.local/share/browser-observe/token")
        );
        write_token(&p, "t1").unwrap();
        write_token(&p, "t2").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "t2");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(m, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
