use lre_original_integration::Game;
use serde_json::{json, Value};
use std::path::Path;
fn run(path: &Path, commands: &[String]) -> Result<Value, String> {
    let game = Game::load(path)?;
    if commands.len() == 1 && commands[0] == "--catalogue-matrix" {
        return game.catalogue_matrix();
    }
    if !commands.is_empty() {
        let mut s = game.session(0);
        let mut steps = Vec::new();
        for cmd in commands {
            steps.push(s.dispatch(cmd)?);
        }
        return Ok(json!({"sources":game.source_ids(),"steps":steps,"end":s.snapshot()}));
    }
    let samples: [(&str, &[&str]); 7] = [
        (
            "shop-confirm-route",
            &["buy flashlight 2", "confirm", "route adamance", "confirm"],
        ),
        ("deny-shop", &["buy flashlight 2", "deny"]),
        ("insufficient-shop", &["buy flashlight 10"]),
        ("insufficient-route", &["route titan", "confirm"]),
        ("deny-route", &["route adamance", "deny"]),
        ("zero-quantity", &["buy flashlight 0", "confirm"]),
        ("already-on-moon", &["route experimentation", "confirm"]),
    ];
    let mut traces = Vec::new();
    for (name, cmds) in samples {
        let mut session = game.session(0);
        let initial = session.snapshot();
        let mut steps = Vec::new();
        for cmd in cmds {
            steps.push(session.dispatch(cmd)?);
        }
        let probe = if name == "shop-confirm-route" {
            let id = steps
                .last()
                .and_then(|v| v["source"]["verifiedDestination"]["asset"].as_str())
                .ok_or("route trace lacks original StartOfRound.levels link")?;
            Some(session.clock_probe(id, &[1.0; 30])?)
        } else {
            None
        };
        traces.push(json!({"name":name,"initial":initial,"steps":steps,"final":session.snapshot(),"independentClockProbe":probe}))
    }
    Ok(
        json!({"schema":1,"scope":"Local headless command/transaction replay; no Unity session, physical travel, delivery, transport, mod host or RNG claims.","conditions":"Fresh orbit at level index 0, explicit 100% initialized prices, empty queue. Clock probe is separate: 30 one-second steps, not an implemented landing.","sources":game.source_ids(),"replays":traces}),
    )
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let default =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/original-gameplay-serialized.json");
    let path = args.first().map(Path::new).unwrap_or(&default);
    match run(path, args.get(1..).unwrap_or_default()) {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap()),
        Err(e) => {
            eprintln!("Replay unavailable: {e}");
            std::process::exit(1);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn traces() -> Result<Value, String> {
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/original-gameplay-serialized.json");
        run(&p, &[])
    }
    #[test]
    fn normal_order_and_original_scene_route() -> Result<(), String> {
        let r = traces()?;
        let t = &r["replays"][0];
        let s = &t["steps"];
        assert_eq!(r["sources"]["terminalNodes"], "sharedassets3.assets:34564");
        assert_eq!(t["initial"]["quota"], 130);
        assert_eq!(t["initial"]["daysLeft"], 3);
        assert_eq!(t["initial"]["credits"], 60);
        assert_eq!(s[0]["node"], "sharedassets3.assets:34815");
        assert_eq!(s[0]["source"]["item"], "sharedassets1.assets:17510");
        assert_eq!(s[0]["source"]["creditsWorth"], 15);
        assert_eq!(s[0]["event"], json!({"type":"quote","cost":30}));
        assert_eq!(s[0]["before"]["credits"], s[0]["after"]["credits"]);
        assert_eq!(s[0]["after"]["orderedStoreSlots"], json!([]));
        assert_eq!(s[1]["node"], "sharedassets3.assets:34816");
        assert_eq!(s[1]["amount"], 2);
        assert_eq!(s[1]["event"], json!({"type":"itemsQueued","count":2}));
        assert_eq!(s[1]["after"]["credits"], 30);
        assert_eq!(s[1]["after"]["orderedStoreSlots"], json!([1, 1]));
        assert_eq!(s[2]["node"], "sharedassets3.assets:34736");
        assert_eq!(s[2]["event"], json!({"type":"routeOffer","cost":0}));
        assert_eq!(s[3]["node"], "sharedassets3.assets:34737");
        assert_eq!(
            s[3]["source"]["verifiedDestination"]["asset"],
            "sharedassets3.assets:34519"
        );
        assert_eq!(s[3]["source"]["verifiedDestination"]["name"], "20 Adamance");
        assert_eq!(
            s[3]["event"],
            json!({"type":"travelRequest","level":5,"credits":30})
        );
        assert_eq!(t["final"]["currentLevel"], 0);
        assert_eq!(t["final"]["creditRpcPending"], true);
        Ok(())
    }
    #[test]
    fn denial_and_insufficient_funds_load_real_graph_nodes() -> Result<(), String> {
        let r = traces()?;
        let v = &r["replays"];
        for (trace, step, id) in [
            (1, 1, "sharedassets3.assets:34789"),
            (4, 1, "sharedassets3.assets:34733"),
        ] {
            assert_eq!(v[trace]["steps"][step]["event"]["type"], "cancelled");
            assert_eq!(v[trace]["steps"][step]["loadedNode"], id);
        }
        for (trace, step) in [(2, 0), (3, 1)] {
            assert_eq!(v[trace]["steps"][step]["event"]["reason"], "TooExpensive");
            assert_eq!(
                v[trace]["steps"][step]["loadedNode"],
                "sharedassets3.assets:34790"
            );
        }
        assert_eq!(v[3]["steps"][0]["event"]["cost"], 700);
        for i in [1, 2, 3, 4, 5, 6] {
            assert_eq!(v[i]["final"]["credits"], 60);
            assert_eq!(v[i]["final"]["orderedStoreSlots"], json!([]));
        }
        assert_eq!(
            v[5]["steps"][1]["event"],
            json!({"type":"itemsQueued","count":0})
        );
        assert_eq!(v[6]["steps"][1]["event"]["reason"], "CurrentLevel");
        assert_eq!(v[6]["steps"][1]["event"]["specialIndex"], 8);
        Ok(())
    }
    #[test]
    fn clock_budget_and_deterministic_replay() -> Result<(), String> {
        let r = traces()?;
        let p = &r["replays"][0]["independentClockProbe"];
        let diff = |a: &str, b: &str| p[a].as_f64().unwrap() - p[b].as_f64().unwrap();
        assert!((diff("toGlobal", "fromGlobal") - 42.0).abs() < 0.01);
        assert!((diff("fromDeadline", "toDeadline") - 42.0).abs() < 0.01);
        assert_eq!(p["frames"], 30);
        assert_eq!(r, traces()?);
        Ok(())
    }
}
