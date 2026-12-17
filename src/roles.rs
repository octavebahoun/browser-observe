// roles.rs — classification des éléments et rôles implicites.
// Le rôle explicite (attribut role) gagne toujours sur l'implicite.

use crate::protocol::RawElement;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Interactive,
    Heading,
    Paragraph,
    Container,
    Text,
}

const CONTAINER_TAGS: &[&str] = &[
    "nav", "header", "footer", "main", "section", "article", "aside", "ul", "ol", "form", "table",
    "iframe",
];

const CONTAINER_ROLES: &[&str] = &[
    "navigation",
    "banner",
    "contentinfo",
    "complementary",
    "region",
    "main",
    "article",
    "list",
    "group",
    "form",
    "search",
];

pub fn kind(el: &RawElement) -> Kind {
    if el.interactive {
        return Kind::Interactive;
    }
    if el.role == "heading" || matches!(el.tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
        return Kind::Heading;
    }
    if el.role == "paragraph" || el.tag == "p" {
        return Kind::Paragraph;
    }
    if CONTAINER_TAGS.contains(&el.tag.as_str()) || CONTAINER_ROLES.contains(&el.role.as_str()) {
        return Kind::Container;
    }
    Kind::Text
}

pub fn implicit_role(el: &RawElement) -> String {
    if !el.role.is_empty() {
        return el.role.clone();
    }
    match el.tag.as_str() {
        "a" => "link".into(),
        "button" => "button".into(),
        "textarea" => "textbox".into(),
        "select" => "combobox".into(),
        "p" => "paragraph".into(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading".into(),
        "nav" => "navigation".into(),
        "header" => "banner".into(),
        "footer" => "contentinfo".into(),
        "main" => "main".into(),
        "section" => "section".into(),
        "article" => "article".into(),
        "aside" => "complementary".into(),
        "ul" | "ol" => "list".into(),
        "form" => "form".into(),
        "table" => "table".into(),
        "iframe" => "iframe".into(),
        "input" => match el.input_type.as_str() {
            "button" | "submit" | "reset" | "image" => "button".into(),
            "checkbox" => "checkbox".into(),
            "radio" => "radio".into(),
            "search" => "searchbox".into(),
            "range" => "slider".into(),
            "number" => "spinbutton".into(),
            "file" => "file".into(),
            _ => "textbox".into(),
        },
        _ => "text".into(),
    }
}
