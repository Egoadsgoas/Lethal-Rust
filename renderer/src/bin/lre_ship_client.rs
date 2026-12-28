#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
fn main() {
    // Explicit, device-free receipt only; no effect on a normal launch.
    #[cfg(all(windows,feature="live-client"))]
    if std::env::args_os().nth(1).as_deref()==Some(std::ffi::OsStr::new("--offline-voice-probe")) {
        let args:Vec<_>=std::env::args_os().skip(2).collect();
        if args.len()!=2 {eprintln!("Expected: --offline-voice-probe <port root> <original install>");std::process::exit(2)}
        match lre_original_mesh::voice_scene::local_probe(std::path::Path::new(&args[0]),std::path::Path::new(&args[1])) {
            Ok(j)=>{println!("{}",j);return},Err(e)=>{eprintln!("Voice probe: {e}");std::process::exit(1)}
        }
    }
    if let Err(e) = lre_original_mesh::client_window::run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
