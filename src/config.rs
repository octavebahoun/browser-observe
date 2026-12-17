// config.rs — adresse d'écoute du pont TCP.
// Ordre : --addr/--listen (CLI) > BROWSER_OBSERVE_ADDR > 127.0.0.1:8766.
// 8765 reste libre pour desktop-observe : les deux tournent côte à côte.
// Chrome lance l'hôte sans nos options : en pratique, c'est la variable
// d'environnement (ou le lanceur écrit par install.sh) qui compte.

pub const DEFAULT_ADDR: &str = "127.0.0.1:8766";

pub fn listen_addr(args: &[String], env: Option<String>) -> String {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        for flag in ["--addr", "--listen"] {
            if a == flag {
                if let Some(v) = it.clone().next() {
                    return v.clone();
                }
            } else if let Some(v) = a.strip_prefix(&format!("{flag}=")) {
                return v.to_string();
            }
        }
    }
    match env {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => DEFAULT_ADDR.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn defaut_8766() {
        assert_eq!(
            listen_addr(&s(&["host", "chrome-extension://abc/"]), None),
            DEFAULT_ADDR
        );
        assert_eq!(listen_addr(&[], Some("  ".into())), DEFAULT_ADDR);
    }

    #[test]
    fn cli_avant_env() {
        let env = Some("127.0.0.1:9000".to_string());
        assert_eq!(
            listen_addr(&s(&["host", "--addr", "127.0.0.1:7000"]), env.clone()),
            "127.0.0.1:7000"
        );
        assert_eq!(
            listen_addr(&s(&["host", "--listen=0.0.0.0:7001"]), env.clone()),
            "0.0.0.0:7001"
        );
        assert_eq!(listen_addr(&s(&["host"]), env), "127.0.0.1:9000");
    }
}
