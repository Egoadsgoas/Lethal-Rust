use lre_original_replication::{
    lobby::{Action, Authority, Hello, Reply, Request},
    lobby_transport::{bind_local, run_host, LocalConnection, ReliableMessages},
};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
fn emit(v: &impl serde::Serialize) -> Result<(), String> {
    let mut w = io::stdout().lock();
    serde_json::to_writer(&mut w, v).map_err(|e| e.to_string())?;
    w.write_all(b"\n")
        .and_then(|_| w.flush())
        .map_err(|e| e.to_string())
}
fn run() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    let invalid="host <assets-directory> <seed> <local-port|0> | client <loopback:port> <seed> [profile] [build] [wire]";
    match a.first().map(String::as_str) {
        Some("host") if a.len() == 4 => {
            let seed = a[2].parse::<i32>().map_err(|_| invalid)?;
            let port = a[3].parse::<u16>().map_err(|_| invalid)?;
            let world = Authority::load(Path::new(&a[1]), seed)?;
            let listener = bind_local(port).map_err(|e| e.to_string())?;
            let addr = listener.local_addr().map_err(|e| e.to_string())?;
            emit(
                &serde_json::json!({"ready":addr,"pid":std::process::id(),"seed":seed,"scope":"loopback_terminal_and_ship_inputs"}),
            )?;
            let stop = Arc::new(AtomicBool::new(false));
            let sig = stop.clone();
            std::thread::spawn(move || {
                for l in io::stdin().lock().lines() {
                    if l.map_or(true, |s| s == "quit") {
                        break;
                    }
                }
                sig.store(true, Ordering::Release);
            });
            run_host(listener, world, stop).map_err(|e| e.to_string())
        }
        Some("client") if (3..=6).contains(&a.len()) => {
            let mut h = Hello::stock(a[2].parse().map_err(|_| invalid)?);
            if let Some(p) = a.get(3) {
                h.profile = p.clone()
            }
            if let Some(b) = a.get(4) {
                h.build = b.clone()
            }
            if let Some(v) = a.get(5) {
                h.wire = v.parse().map_err(|_| invalid)?
            }
            let mut c = LocalConnection::connect(a[1].parse().map_err(|_| invalid)?)
                .map_err(|e| e.to_string())?;
            let j = c
                .request(&Request::Join { hello: h.clone() })
                .map_err(|e| e.to_string())?;
            emit(&j)?;
            if !matches!(j,Reply::Joined{hello,..} if hello==h) {
                return Err("join refused".into());
            }
            let mut seq = 1;
            for line in io::stdin().lock().lines() {
                let l = line.map_err(|e| e.to_string())?;
                if l.len() > 1024 {
                    return Err("bad console action".into());
                }
                let op: Action = serde_json::from_str(&l).map_err(|e| e.to_string())?;
                let leave = op == Action::Leave;
                let r = c
                    .request(&Request::Act { seq, op })
                    .map_err(|e| e.to_string())?;
                emit(&r)?;
                if let Reply::Result { seq: n, .. } = r {
                    if n != seq {
                        return Err("reply sequence".into());
                    }
                    seq += 1;
                } else {
                    return Err("command refused".into());
                }
                if leave {
                    break;
                }
            }
            Ok(())
        }
        _ => Err(invalid.into()),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
