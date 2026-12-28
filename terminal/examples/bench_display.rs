//! CPU-only smoke benchmark, not a Unity or laptop FPS claim.
use lre_original_terminal::display::{Context, DisplayGraph, Screen, Seen, Stock};
use lre_original_terminal::{Case, Catalogue};
use std::fs;
use std::hint::black_box;
use std::time::Instant;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("pass local original-gameplay-serialized.json")?;
    let t = Instant::now();
    let raw = fs::read(path)?;
    let v = serde_json::from_slice(&raw)?;
    let c = Catalogue::load(&v)?;
    let g = DisplayGraph::load(&v)?;
    let hydration_ms = t.elapsed().as_secs_f64() * 1000.0;
    let ctx = Context {
        catalogue_weather: Some(g.serialized_catalogue_weather.clone()),
        demo_display: Some(false),
        warranty: Some(false),
        items: Some(Stock {
            articles: g.items.clone(),
            sales: vec![100; g.items.len()],
        }),
        vehicles: Some(Stock {
            articles: g.vehicles.clone(),
            sales: vec![100; g.vehicles.len()],
        }),
        decor: Some(Vec::new()),
        story_logs: Some(Seen {
            ids: vec![0],
            names: g.story_names.clone(),
            new_ids: Vec::new(),
        }),
        scan_enemies: Some(Seen {
            ids: Vec::new(),
            names: g.enemy_names.clone(),
            new_ids: Vec::new(),
        }),
        storage: Some(Vec::new()),
        amount: Some(2),
        credits: Some(77),
        on_route: Some(0),
        cost: Some(30),
        day: Some("Monday".into()),
        in_ship_phase: Some(true),
        ..Default::default()
    };
    let commands = [
        "store",
        "moons",
        "help",
        "buy flashlight 2",
        "buy shovel",
        "storage",
        "bestiary",
        "sigurd",
    ]
    .map(|s| Case {
        input: s.into(),
        ..Default::default()
    });
    let consumed = |s: &mut Screen| {
        let mut bytes = 0;
        for cmd in &commands {
            let parsed = c.parse(black_box(cmd));
            if let Some(id) = parsed.node {
                let r = s
                    .load(&g, black_box(&ctx), &id)
                    .expect("playable test node");
                bytes += r.text.len();
            }
        }
        bytes
    };
    let mut s = Screen::default();
    let mut bytes = 0usize;
    let mut samples = Vec::new();
    for _ in 0..96 {
        black_box(consumed(&mut s));
    }
    for _ in 0..48 {
        let t = Instant::now();
        for _ in 0..128 {
            bytes += black_box(consumed(&mut s));
        }
        samples.push(t.elapsed().as_secs_f64() * 1_000_000.0 / (128 * commands.len()) as f64);
    }
    samples.sort_unstable_by(f64::total_cmp);
    println!(
        "{}",
        serde_json::json!({"hydration_ms":hydration_ms,"source_bytes":raw.len(),"commands_measured":48*128*commands.len(),
  "median_us_per_command":samples[24],"p95_us_per_command":samples[45],"bytes_in_formatted_screens":bytes,
  "workload":"Rust parse + logical text/media-intent selection: 48 timed batches; no Unity, GPU, actual resources rendered, native application or low-end laptop"})
    );
    Ok(())
}
