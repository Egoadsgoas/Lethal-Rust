use lre_original_menu::{Layer, UiAssets};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args()
        .skip(1)
        .map(|s| s.parse::<u32>())
        .collect::<Result<Vec<_>, _>>()?;
    let [w, h] = args.as_slice() else {
        return Err("usage: project_home <width> <height>".into());
    };
    let a = UiAssets::load(Path::new(env!("CARGO_MANIFEST_DIR")))?;
    let menu = a.menu(Layer::Main);
    let v = menu.project_original_home([*w, *h])?;
    println!("{}", serde_json::to_string_pretty(&v)?);
    Ok(())
}
