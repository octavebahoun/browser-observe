// observe.rs — assemble l'arbre imbriqué depuis le snapshot plat :
// élagage (invisibles déjà exclus par le JS, vides, hors zone),
// enfants promus quand un parent est écarté, plafond et comptages.
// Aucune coordonnée n'est produite ici.

use crate::protocol::{RawElement, Snapshot};
use crate::roles::{implicit_role, kind, Kind};
use serde::Serialize;
use serde_json::json;

const MAX_ELEMENTS: usize = 500;

fn is_zero(v: &u8) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Serialize)]
struct OutNode {
    #[serde(rename = "ref", skip_serializing_if = "String::is_empty")]
    ref_: String,
    /// Nœud textuel (titre, paragraphe, texte) : identifiant stable t…
    #[serde(skip_serializing_if = "String::is_empty")]
    tid: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    id: String,
    role: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    href: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    value: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    text: String,
    #[serde(skip_serializing_if = "is_zero")]
    level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    states: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(rename = "partiallyVisible", skip_serializing_if = "is_false")]
    partially_visible: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<OutNode>,
}

struct Ctx {
    count: usize,
    refs: usize,
    truncated: bool,
}

fn own_content(el: &RawElement, k: Kind) -> bool {
    match k {
        Kind::Interactive => true,
        Kind::Heading | Kind::Paragraph | Kind::Text => !el.text.is_empty(),
        Kind::Container => false,
    }
}

fn build(
    idx: usize,
    els: &[RawElement],
    children: &[Vec<usize>],
    sub_view: &[bool],
    full_scope: bool,
    covered: bool,
    ctx: &mut Ctx,
) -> Vec<OutNode> {
    if !full_scope && !sub_view[idx] {
        return Vec::new(); // hors zone écran : tout le sous-arbre tombe
    }
    let el = &els[idx];
    let k = kind(el);
    let own = own_content(el, k);
    // Un nœud qui « parle » déjà (interactif, titre, paragraphe ou texte
    // non vide) masque les textes de ses descendants : pas de doublons
    // (mots animés, compteurs). Les interactifs nichés survivent.
    let self_covers = k == Kind::Interactive
        || (matches!(k, Kind::Heading | Kind::Paragraph | Kind::Text) && own);
    let child_covered = covered || self_covers;
    let mut child_outs: Vec<OutNode> = Vec::new();
    for &c in &children[idx] {
        child_outs.extend(build(
            c,
            els,
            children,
            sub_view,
            full_scope,
            child_covered,
            ctx,
        ));
    }
    let emit_self =
        (own || (k == Kind::Container && !child_outs.is_empty())) && !(covered && k == Kind::Text);
    if !emit_self {
        return child_outs; // parent transparent : les enfants sont promus
    }
    if ctx.count >= MAX_ELEMENTS {
        ctx.truncated = true;
        return child_outs;
    }
    ctx.count += 1;
    let with_ref = matches!(k, Kind::Interactive | Kind::Container);
    let ref_ = if with_ref {
        el.ref_.clone()
    } else {
        String::new()
    };
    if !ref_.is_empty() {
        ctx.refs += 1;
    }
    let tid = if with_ref {
        String::new()
    } else {
        el.nid.clone()
    };
    let node = OutNode {
        ref_,
        tid,
        id: if with_ref {
            el.id.clone()
        } else {
            String::new()
        },
        role: implicit_role(el),
        name: if matches!(k, Kind::Interactive | Kind::Container) {
            el.name.clone()
        } else {
            String::new()
        },
        href: if k == Kind::Interactive {
            el.href.clone()
        } else {
            String::new()
        },
        value: if k == Kind::Interactive {
            el.value.clone()
        } else {
            String::new()
        },
        text: match k {
            Kind::Heading | Kind::Paragraph | Kind::Text => el.text.clone(),
            _ => String::new(),
        },
        level: if k == Kind::Heading { el.level } else { 0 },
        disabled: if k == Kind::Interactive {
            Some(el.disabled)
        } else {
            None
        },
        states: if k == Kind::Interactive && !el.states.is_empty() {
            Some(el.states.clone())
        } else {
            None
        },
        partially_visible: el.partial,
        children: child_outs,
    };
    vec![node]
}

pub fn build_observe(page: &Snapshot) -> serde_json::Value {
    let full_scope = page.scope == "full_page";
    let scope_name = if full_scope { "full_page" } else { "viewport" };
    let els = &page.elements;
    let n = els.len();

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots: Vec<usize> = Vec::new();
    for (i, el) in els.iter().enumerate() {
        let p = el.parent;
        if p >= 0 && (p as usize) < i {
            children[p as usize].push(i);
        } else {
            roots.push(i);
        }
    }

    // sub_view[i] : soi-même ou un descendant est dans la zone écran.
    // Les parents précèdent les enfants (ordre du document) : on remonte.
    let mut sub_view = vec![false; n];
    for i in (0..n).rev() {
        sub_view[i] =
            els[i].in_viewport || els[i].partial || children[i].iter().any(|&c| sub_view[c]);
    }

    let mut ctx = Ctx {
        count: 0,
        refs: 0,
        truncated: false,
    };
    let mut elements: Vec<OutNode> = Vec::new();
    for &r in &roots {
        elements.extend(build(
            r, els, &children, &sub_view, full_scope, false, &mut ctx,
        ));
    }

    json!({
        "type": "observe_result",
        "ok": true,
        "scope": scope_name,
        "snapshot_id": page.snapshot_id,
        "tab_id": page.tab_id,
        "doc_id": page.doc_id,
        "url": page.url,
        "title": page.title,
        "viewport": page.viewport.clone().unwrap_or_default(),
        "refCount": ctx.refs,
        "elements": elements,
        "truncated": ctx.truncated,
    })
}
