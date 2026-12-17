// protocol.rs — formes JSON échangées avec l'extension.
// Entrée : le snapshot plat collecté par content.js (parents par index).
// Le snapshot ne contient aucune coordonnée : seulement des drapeaux.

use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Viewport {
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(rename = "scrollY", default)]
    pub scroll_y: i64,
    #[serde(rename = "scrollHeight", default)]
    pub scroll_height: i64,
    #[serde(default)]
    pub progress: f64,
    #[serde(rename = "canScrollUp", default)]
    pub can_scroll_up: bool,
    #[serde(rename = "canScrollDown", default)]
    pub can_scroll_down: bool,
}

#[derive(Deserialize)]
pub struct RawElement {
    pub tag: String,
    #[serde(rename = "type", default)]
    pub input_type: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub href: String,
    /// Valeur courante d'un champ (jamais celle d'un mot de passe).
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub states: serde_json::Map<String, serde_json::Value>,
    #[serde(rename = "inViewport", default)]
    pub in_viewport: bool,
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub parent: i32,
    #[serde(rename = "ref", default)]
    pub ref_: String,
    /// Identifiant stable d'un nœud textuel (t1, t2…) : clé du diff d'observe.
    #[serde(default)]
    pub nid: String,
}

#[derive(Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub scope: String,
    #[serde(rename = "snapshot_id", default)]
    pub snapshot_id: String,
    /// Document (tiré au chargement du content script) et onglet (ajouté
    /// par le service worker) : un diff n'a de sens qu'à identité égale.
    #[serde(default)]
    pub doc_id: String,
    #[serde(default)]
    pub tab_id: Option<i64>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub viewport: Option<Viewport>,
    #[serde(default)]
    pub elements: Vec<RawElement>,
}

#[derive(Deserialize)]
pub struct Request {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub page: Option<Snapshot>,
    #[serde(default)]
    pub path: Option<String>,
}
