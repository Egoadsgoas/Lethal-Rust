use std::path::PathBuf;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or(default);
    println!(
        "{}",
        serde_json::to_string_pretty(&lre_original_ship_walk::run(&root)?)?
    );
    Ok(())
}
