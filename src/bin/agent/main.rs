// agent : boucle de décision déterministe au-dessus de browser-observe.
//
//   cargo run --bin agent -- goals/atelier-inscription.json [autres.json…]
//       [--addr 127.0.0.1:8766] [--report rapport.json] [--shots DIR]
//       [--trace] [--journal echanges.log]
//
// Un objectif = un fichier JSON d'étapes web. Pour chaque étape l'agent
// observe la page, choisit la cible et le moyen d'agir, agit, réobserve,
// vérifie, et réessaie autrement en cas d'échec. Aucun modèle d'IA,
// aucune API payante : seulement des règles.

mod client;
mod matcher;
mod observe;
mod runner;
mod verify;

use serde_json::{json, Value};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// ${VAR} dans toutes les chaînes : GOAL_DIR, TS (horodatage du
/// lancement), puis variables d'environnement.
fn expand(v: &mut Value, vars: &[(String, String)]) {
    match v {
        Value::String(s) => {
            let mut out = s.clone();
            for (k, val) in vars {
                out = out.replace(&format!("${{{k}}}"), val);
            }
            while let Some(a) = out.find("${") {
                let Some(b) = out[a..].find('}') else { break };
                let name = out[a + 2..a + b].to_string();
                let val = std::env::var(&name).unwrap_or_default();
                out.replace_range(a..a + b + 1, &val);
            }
            *s = out;
        }
        Value::Array(a) => a.iter_mut().for_each(|x| expand(x, vars)),
        Value::Object(o) => o.values_mut().for_each(|x| expand(x, vars)),
        _ => {}
    }
}

/// Nom de fichier ASCII : « Wikipédia : chercher » devient « wikipedia-chercher ».
fn slug(s: &str) -> String {
    let raw: String = matcher::fold(s)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    raw.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut files = Vec::new();
    let mut addr =
        std::env::var("BROWSER_OBSERVE_ADDR").unwrap_or_else(|_| "127.0.0.1:8766".into());
    let mut report_path: Option<String> = None;
    let mut shots: Option<String> = None;
    let mut journal: Option<String> = None;
    let mut trace = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--addr" => addr = args.next().unwrap_or(addr),
            "--report" => report_path = args.next(),
            "--shots" => shots = args.next(),
            "--journal" => journal = args.next(),
            "--trace" => trace = true,
            "-h" | "--help" => {
                println!("usage : agent OBJECTIF.json… [--addr H:P] [--report F.json] [--shots DIR] [--trace] [--journal F.log]");
                return;
            }
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        eprintln!("usage : agent OBJECTIF.json… (voir --help)");
        std::process::exit(2);
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .to_string();
    let mut all = Vec::new();
    let mut failed_goals = 0;
    let t_all = Instant::now();
    for f in &files {
        let raw = match std::fs::read_to_string(f) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{f} : {e}");
                failed_goals += 1;
                continue;
            }
        };
        let mut goal: Value = match serde_json::from_str(&raw) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("{f} : JSON invalide : {e}");
                failed_goals += 1;
                continue;
            }
        };
        let dir = std::path::Path::new(f)
            .canonicalize()
            .ok()
            .and_then(|p| p.parent().map(|d| d.display().to_string()))
            .unwrap_or_else(|| ".".into());
        expand(
            &mut goal,
            &[("GOAL_DIR".into(), dir), ("TS".into(), ts.clone())],
        );
        let name = goal
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or(f)
            .to_string();
        let mut client = client::Client::new(&addr);
        client.trace = trace;
        if let Some(j) = &journal {
            client.journal = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(j)
                .ok();
        }
        let mut r = runner::Runner {
            c: client,
            timeout_ms: goal
                .get("timeout_ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(6000),
            retries: goal.get("retries").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
            handlers: goal
                .get("handlers")
                .and_then(|h| h.as_array())
                .cloned()
                .unwrap_or_default(),
            in_handler: false,
            handled: Vec::new(),
        };
        println!("== Objectif : {name}");
        let t0 = Instant::now();
        let steps = goal
            .get("steps")
            .and_then(|s| s.as_array())
            .cloned()
            .unwrap_or_default();
        let total = steps.len();
        let mut reports = Vec::new();
        let mut goal_ok = true;
        for (i, st) in steps.iter().enumerate() {
            let rep = r.run_step(i + 1, st);
            let mark = if rep.ok {
                "OK "
            } else if rep.optional {
                "-- "
            } else {
                "ÉCHEC"
            };
            println!(
                "  [{}/{}] {mark} {} ({} ms)",
                rep.n, total, rep.what, rep.ms
            );
            for a in &rep.attempts {
                println!(
                    "        {} {} : {}",
                    if a.ok { "✓" } else { "✗" },
                    a.strategy,
                    a.note
                );
            }
            println!("        → {}", rep.detail);
            let stop = !rep.ok && !rep.optional;
            reports.push(json!({
                "step": rep.n, "what": rep.what, "ok": rep.ok, "optional": rep.optional, "ms": rep.ms as u64,
                "detail": rep.detail,
                "attempts": rep.attempts.iter().map(|a| json!({"strategy": a.strategy, "ok": a.ok, "note": a.note})).collect::<Vec<_>>(),
            }));
            if stop {
                goal_ok = false;
                break;
            }
        }
        let mut shot = Value::Null;
        if let Some(d) = &shots {
            let _ = std::fs::create_dir_all(d);
            let abs = std::path::Path::new(d)
                .canonicalize()
                .map(|p| p.display().to_string())
                .unwrap_or(d.clone());
            let p = format!(
                "{abs}/agent-{}-{}.png",
                slug(&name),
                if goal_ok { "ok" } else { "echec" }
            );
            if r.c.act("screenshot", json!({"path": p})).is_ok() {
                println!("  capture : {p}");
                shot = json!(p);
            }
        }
        let secs = t0.elapsed().as_secs_f32();
        println!(
            "== {name} : {} en {secs:.1} s\n",
            if goal_ok { "RÉUSSI" } else { "ÉCHOUÉ" }
        );
        if !goal_ok {
            failed_goals += 1;
        }
        all.push(
            json!({"goal": name, "file": f, "ok": goal_ok, "seconds": secs, "screenshot": shot,
                        "handled": r.handled, "steps": reports}),
        );
    }
    let ok_goals = all.iter().filter(|g| g["ok"] == true).count();
    println!(
        "Bilan : {ok_goals}/{} objectifs réussis en {:.1} s",
        files.len(),
        t_all.elapsed().as_secs_f32()
    );
    if let Some(p) = report_path {
        let rep = json!({"ok": failed_goals == 0, "goals_ok": ok_goals, "goals": files.len(),
                         "seconds": t_all.elapsed().as_secs_f32(), "server": addr, "results": all});
        match std::fs::write(&p, serde_json::to_string_pretty(&rep).unwrap_or_default()) {
            Ok(()) => println!("Rapport : {p}"),
            Err(e) => eprintln!("rapport {p} : {e}"),
        }
    }
    std::process::exit(if failed_goals == 0 { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn noms_de_fichier_ascii() {
        assert_eq!(
            slug("Wikipédia : chercher Rust et lire l'article"),
            "wikipedia-chercher-rust-et-lire-l-article"
        );
    }
}
