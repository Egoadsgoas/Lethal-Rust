use lre_original_terminal::display::{Context, DisplayGraph, DisplayNode, Screen};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
#[derive(Deserialize)]
struct Example {
    id: String,
    ctx: Context,
    screen: Option<Screen>,
    fields: Option<Value>,
}
fn boolean(v: &Value) -> bool {
    v.as_bool().unwrap_or(v.as_i64() == Some(1))
}
fn i32v(v: &Value, d: i32) -> i32 {
    v.as_i64().map(|x| x as i32).unwrap_or(d)
}
fn ptr(v: &Value) -> Option<String> {
    v["ref"].as_str().map(str::to_owned)
}
pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() != 3 {
        return Err(
            "usage: lre-original-terminal --display <serialized-gameplay.json> <cases.json>".into(),
        );
    }
    let graph = DisplayGraph::load(&serde_json::from_slice(&fs::read(&args[1])?)?)?;
    let cases: Vec<Example> = serde_json::from_slice(&fs::read(&args[2])?)?;
    let mut out = Vec::new();
    for x in cases {
        let mut s = x.screen.unwrap_or_default();
        let r = if let Some(f) = x.fields {
            let n = DisplayNode {
                text: f["displayText"].as_str().ok_or("missing test text")?.into(),
                clear: boolean(&f["clearPreviousText"]),
                max: i32v(&f["maxCharactersToType"], 0),
                planet: i32v(&f["displayPlanetInfo"], -1),
                synced: i32v(&f["playSyncedClip"], -1),
                local_clip: ptr(&f["playClip"]),
                image: ptr(&f["displayTexture"]),
                video: ptr(&f["displayVideo"]),
                image_persistent: Some(boolean(&f["persistentImage"])),
                image_slow: boolean(&f["loadImageSlowly"]),
                event: f["terminalEvent"].as_str().unwrap_or("").into(),
                accept_anything: false,
                options: Vec::new(),
            };
            s.load_node(&n, &x.ctx, &x.id)?
        } else {
            s.load(&graph, &x.ctx, &x.id)?
        };
        out.push(json!({"text":s.text,"modifyingText":s.modifying,"textAdded":s.added,"interactable":s.interactable,"current":s.current,"rolled":r.rolled_back,"event":r.effect_event,
      "clip":r.synced_clip,"local_clip":r.local_clip,"image":s.image,"video":s.video,"persistent":s.persistent_image,"slow":r.slow_image}));
    }
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}
