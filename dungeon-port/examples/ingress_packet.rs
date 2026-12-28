use lre_original_dungeon::placement::ingress_packet::DetachedIngress;
use std::path::Path;
fn main() -> Result<(), String> {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let port = crate_root
        .parent()
        .ok_or("missing original port workspace")?;
    let mut args = std::env::args().skip(1);
    let seed = args
        .next()
        .ok_or("usage: ingress_packet <map seed> [--derived-render-manifests]")?
        .parse::<i32>()
        .map_err(|e| e.to_string())?;
    let flag = args.next();
    if args.next().is_some()
        || !matches!(flag.as_deref(), None | Some("--derived-render-manifests"))
    {
        return Err("unsupported diagnostic output flag".into());
    }
    let mut fixture = DetachedIngress::load(port, seed)?;
    fixture.activate_detached_postgen_replay()?;
    if flag.is_some() {
        for p in fixture.emit_renderer_diagnostic_manifests()? {
            eprintln!("Detached renderer batch: {}", p.display());
        }
    }
    let packet = fixture.packet();
    let text = serde_json::to_string_pretty(&packet).map_err(|e| e.to_string())?;
    let file = crate_root.join("private/factory-ingress-world-packet.json");
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    println!("{} original renderer instances / {} triangles / {} source placement colliders; diagnostic only: {}",packet.batches.iter().map(|x|x.instance_count).sum::<usize>(),packet.batches.iter().map(|x|x.triangle_instances).sum::<u64>(),packet.isolated_placement_colliders.len(),file.display());
    Ok(())
}
