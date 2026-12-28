use lre_original_mod_bridge::profile;
use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [root] = args.as_slice() else {
        eprintln!("usage: check-profile <unpacked-package-directory>");
        return ExitCode::from(2);
    };
    match profile::audit(Path::new(root)) {
        Ok(report) => {
            println!("{report:#}");
            if report["minimumsMet"] == true {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("profile input error: {e}");
            ExitCode::from(2)
        }
    }
}
