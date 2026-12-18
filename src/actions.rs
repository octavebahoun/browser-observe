// actions.rs — catalogue des actions act : nom canonique, route
// (onglet via chrome.tabs dans le service worker, ou page via content
// scripts), champs obligatoires et délai de réponse. Toute la validation
// est ici : le JS ne reçoit que des commandes déjà vérifiées.

use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Service worker : chrome.tabs (navigation, onglets, capture).
    Tab,
    /// Content scripts de l'onglet (DOM, refs).
    Page,
}

/// Les 27 actions historiques du popup, puis celles du pont : rect
/// (coordonnées à la demande), focus, blur, clear, listFrames, getUrl,
/// getTitle, waitForUrl.
pub const ACTIONS: &[(&str, Route)] = &[
    ("click", Route::Page),
    ("hover", Route::Page),
    ("scroll", Route::Page),
    ("fill", Route::Page),
    ("press", Route::Page),
    ("select", Route::Page),
    ("check", Route::Page),
    ("goto", Route::Tab),
    ("back", Route::Tab),
    ("forward", Route::Tab),
    ("reload", Route::Tab),
    ("waitFor", Route::Page),
    ("listTabs", Route::Tab),
    ("openTab", Route::Tab),
    ("switchTab", Route::Tab),
    ("closeTab", Route::Tab),
    ("dragAndDrop", Route::Page),
    ("doubleClick", Route::Page),
    ("rightClick", Route::Page),
    ("uploadFile", Route::Page),
    ("getText", Route::Page),
    ("getAttribute", Route::Page),
    ("find", Route::Page),
    ("extract", Route::Page),
    ("screenshot", Route::Tab),
    ("clickAt", Route::Page),
    ("moveTo", Route::Page),
    ("rect", Route::Page),
    // Ajoutées en usage réel (pont TCP) :
    ("focus", Route::Page),
    ("blur", Route::Page),
    ("clear", Route::Page),
    ("listFrames", Route::Page),
    ("getUrl", Route::Tab),
    ("getTitle", Route::Tab),
    ("waitForUrl", Route::Tab),
];

/// Nom canonique : accepte camelCase, snake_case et kebab-case
/// (`double_click`, `list-tabs`, `DoubleClick` → `doubleClick`, `listTabs`).
pub fn canonical(name: &str) -> Option<&'static str> {
    let flat: String = name
        .chars()
        .filter(|c| *c != '_' && *c != '-' && !c.is_whitespace())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let flat = match flat.as_str() {
        "drag" | "draganddrop" => "draganddrop",
        "type" => "fill",
        "navigate" => "goto",
        "upload" => "uploadfile",
        "wait" => "waitfor",
        "tabs" => "listtabs",
        other => other,
    }
    .to_string();
    ACTIONS
        .iter()
        .map(|(n, _)| *n)
        .find(|n| n.to_lowercase() == flat)
}

pub fn route(action: &str) -> Option<Route> {
    ACTIONS.iter().find(|(n, _)| *n == action).map(|(_, r)| *r)
}

fn has_str(req: &Value, key: &str) -> bool {
    req.get(key)
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
}

fn has_num(req: &Value, key: &str) -> bool {
    req.get(key).is_some_and(|v| v.is_number())
}

/// Champs obligatoires ; renvoie le message d'erreur à donner au client.
pub fn validate(action: &str, req: &Value) -> Result<(), String> {
    let need_ref = |a: &str| -> Result<(), String> {
        if has_str(req, "ref") {
            Ok(())
        } else {
            Err(format!(
                "{a} : ref manquante (ex. \"ref\":\"e12\", prise dans observe)"
            ))
        }
    };
    match action {
        "click" | "hover" | "fill" | "select" | "check" | "doubleClick" | "rightClick" | "rect"
        | "focus" | "blur" | "clear" => need_ref(action),
        "getAttribute" => {
            need_ref(action)?;
            if has_str(req, "name") || has_str(req, "attribute") {
                Ok(())
            } else {
                Err("getAttribute : attribut manquant (name)".into())
            }
        }
        "dragAndDrop" => {
            need_ref(action)?;
            if has_str(req, "targetRef") {
                Ok(())
            } else {
                Err("dragAndDrop : targetRef manquante".into())
            }
        }
        "uploadFile" => {
            need_ref(action)?;
            if has_str(req, "path") || has_str(req, "dataBase64") {
                Ok(())
            } else {
                Err("uploadFile : path manquant (chemin local du fichier)".into())
            }
        }
        "press" => {
            if has_str(req, "key") {
                Ok(())
            } else {
                Err("press : touche manquante (key, ex. \"Enter\" ou \"Control+a\")".into())
            }
        }
        "goto" => {
            if has_str(req, "url") {
                Ok(())
            } else {
                Err("goto : url manquante".into())
            }
        }
        "waitForUrl" => {
            if has_str(req, "url") {
                Ok(())
            } else {
                Err("waitForUrl : url manquante (fragment attendu dans l'URL)".into())
            }
        }
        "switchTab" => {
            if has_num(req, "tabId")
                || has_num(req, "index")
                || has_str(req, "url")
                || has_str(req, "title")
            {
                Ok(())
            } else {
                Err("switchTab : tabId, index, url ou title manquant".into())
            }
        }
        "clickAt" | "moveTo" => {
            if has_num(req, "x") && has_num(req, "y") {
                Ok(())
            } else {
                Err(format!(
                    "{action} : x et y manquants (pixels CSS du viewport)"
                ))
            }
        }
        "waitFor" => {
            if has_str(req, "ref")
                || has_str(req, "selector")
                || has_str(req, "text")
                || has_str(req, "name")
            {
                Ok(())
            } else {
                Err("waitFor : ref, selector, text ou name manquant".into())
            }
        }
        _ => Ok(()),
    }
}

/// Délai d'attente de la réponse du navigateur pour une commande.
pub fn timeout(action: &str, req: &Value) -> Duration {
    let asked = req.get("timeout").and_then(|v| v.as_u64()).unwrap_or(0);
    let base = match action {
        "goto" | "back" | "forward" | "reload" | "openTab" => 30_000,
        "waitFor" | "select" | "waitForUrl" => asked.max(5_000),
        _ => 15_000,
    };
    Duration::from_millis(base.max(asked) + 5_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn vingt_sept_actions_plus_rect() {
        assert_eq!(ACTIONS.len(), 35);
        assert_eq!(
            ACTIONS[..27]
                .iter()
                .filter(|(_, r)| *r == Route::Tab)
                .count(),
            9
        );
    }

    #[test]
    fn noms_tolerants() {
        assert_eq!(canonical("double_click"), Some("doubleClick"));
        assert_eq!(canonical("drag_and_drop"), Some("dragAndDrop"));
        assert_eq!(canonical("list-tabs"), Some("listTabs"));
        assert_eq!(canonical("ClickAt"), Some("clickAt"));
        assert_eq!(canonical("type"), Some("fill"));
        assert_eq!(canonical("teleport"), None);
    }

    #[test]
    fn routes() {
        assert_eq!(route("goto"), Some(Route::Tab));
        assert_eq!(route("screenshot"), Some(Route::Tab));
        assert_eq!(route("click"), Some(Route::Page));
        assert_eq!(route("inconnue"), None);
    }

    #[test]
    fn validation() {
        assert!(validate("click", &json!({})).is_err());
        assert!(validate("click", &json!({"ref": "e3"})).is_ok());
        assert!(validate("dragAndDrop", &json!({"ref": "e3"})).is_err());
        assert!(validate("press", &json!({"key": "Enter"})).is_ok());
        assert!(validate("goto", &json!({"url": " "})).is_err());
        assert!(validate("clickAt", &json!({"x": 10, "y": 20})).is_ok());
        assert!(validate("clickAt", &json!({"x": 10})).is_err());
        assert!(validate("switchTab", &json!({"index": 0})).is_ok());
        assert!(validate("listTabs", &json!({})).is_ok());
        assert!(validate("waitFor", &json!({"text": "Merci"})).is_ok());
    }

    #[test]
    fn delais() {
        assert_eq!(timeout("click", &json!({})), Duration::from_millis(20_000));
        assert_eq!(
            timeout("waitFor", &json!({"timeout": 12_000})),
            Duration::from_millis(17_000)
        );
        assert_eq!(timeout("goto", &json!({})), Duration::from_millis(35_000));
    }
}
