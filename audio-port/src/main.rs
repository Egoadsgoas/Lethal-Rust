use lre_original_audio::{
    footstep, keyboard, material, terminal_clip, FootInput, FootState, Ground, KeyInput, Manifest,
    TerminalEvent,
};
use serde::Deserialize;
use std::{fs, path::Path};
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum C {
    Step { state: FootState, input: FootInput },
    Ground { state: FootState, input: Ground },
    Key { time: f32, input: KeyInput },
    Terminal { event: TerminalEvent, pitch: f32 },
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let v = std::env::args().skip(1).collect::<Vec<_>>();
    if v.len() != 2 {
        return Err("usage: lre-original-audio <audio-manifest> <cases>".into());
    }
    let m = Manifest::from_file(Path::new(&v[0]))?;
    let cases: Vec<C> = serde_json::from_slice(&fs::read(&v[1])?)?;
    let out: Vec<_> = cases
        .into_iter()
        .map(|x| -> Result<serde_json::Value, String> {
            let out = match x {
                C::Step { mut state, input } => {
                    let shot = footstep(&m, &mut state, &input)?;
                    serde_json::json!({"state":state,"shot":shot})
                }
                C::Ground { mut state, input } => {
                    material(&m, &mut state, &input)?;
                    serde_json::json!({"state":state})
                }
                C::Key { mut time, input } => {
                    let shot = keyboard(&m, &mut time, &input)?;
                    serde_json::json!({"time":time,"shot":shot})
                }
                C::Terminal { event, pitch } => {
                    serde_json::json!({"shot":terminal_clip(&m,event,pitch)})
                }
            };
            Ok(out)
        })
        .collect::<Result<_, _>>()?;
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}
