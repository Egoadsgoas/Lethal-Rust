#![cfg(all(feature = "terminal-host", windows, target_arch = "x86_64"))]

use lre_original_mod_bridge::terminal_host::{Kind, TerminalHost};
use std::{env, process::Command};

// Isolate each CoreCLR launch. Don't mutate the Rust test runner's environment.
#[test]
fn isolated_first_party_terminal() {
    for mode in ["off", "dirty", "normal", "fixture"] {
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args(["--ignored", "--exact", "host_probe", "--nocapture"])
            .env_clear()
            .env("LRE_TEST_MODE", mode);
        for key in ["SystemRoot", "WINDIR", "TEMP", "TMP"] {
            child.env(key, env::var_os(key).unwrap());
        }
        if mode != "off" {
            child.env("LRE_TERMINAL_HOST", "1");
        }
        if mode == "dirty" {
            child.env("DOTNET_ROLL_FORWARD", "Disable");
        }
        if mode == "fixture" || mode == "off" {
            child.env("LRE_TERMINAL_FIXTURE", "1");
        }
        let output = child.output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("terminal probe passed"),
            "{mode}: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
#[ignore = "launched by isolated_first_party_terminal in a dedicated process"]
fn host_probe() {
    let mode = env::var("LRE_TEST_MODE").unwrap();
    match mode.as_str() {
        "off" => assert!(TerminalHost::open().err().unwrap().contains("disabled")),
        "dirty" => assert!(TerminalHost::open()
            .err()
            .unwrap()
            .contains("clean-environment")),
        "normal" | "fixture" => {
            let mut host = TerminalHost::open().unwrap();
            let expected = if mode == "fixture" { 3 } else { 0 };
            assert_eq!(host.entries().len(), expected);
            assert_eq!(
                host.dispatch("BRIDGE status").unwrap(),
                Some(format!(
                    "CoreCLR 10.0.16 / terminal ABI 4 / {expected} entries"
                ))
            );
            assert_eq!(
                host.dispatch("bridge echo Привет 🌍").unwrap(),
                Some("Привет 🌍".into())
            );
            assert_eq!(host.dispatch("unknown").unwrap(), None);
            assert_eq!(host.dispatch("  ").unwrap(), None);
            assert!(host.dispatch("bridge echo \0").is_err());
            assert!(host.dispatch(&"x".repeat(1025)).is_err());
            let preview = host
                .dispatch("bridge preview qa_probe:2 qa_relay:1")
                .unwrap()
                .unwrap();
            if mode == "fixture" {
                assert_eq!(host.entries()[0].kind, Kind::Item);
                assert_eq!(host.entries()[0].price, 7);
                assert!(host.entries()[0].description.contains("проверка"));
                assert_eq!(host.entries()[1].id, "qa_relay");
                assert_eq!(host.entries()[2].kind, Kind::Moon);
                assert_eq!(host.entries()[2].command, "testgate");
                assert_eq!(
                    preview,
                    "PREVIEW ONLY - 3 units, 25 credits. No debit or delivery."
                );
            } else {
                assert!(preview.starts_with("PREVIEW REFUSED"));
            }
            for bad in [
                "qa_route:1",
                "unknown:1",
                "qa_probe:1 qa_probe:2",
                "qa_probe:0",
                "qa_probe:-1",
                "qa_probe:99 qa_relay:1",
                "qa_probe:2147483648",
                "qa_probe:1:2",
                "",
            ] {
                assert!(host
                    .dispatch(&format!("bridge preview {bad}"))
                    .unwrap()
                    .unwrap()
                    .starts_with("PREVIEW REFUSED"));
            }
        }
        _ => panic!("unknown test mode"),
    }
    println!("terminal probe passed");
}
