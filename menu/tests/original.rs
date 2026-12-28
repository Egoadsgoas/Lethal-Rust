use lre_original_menu::{clock_label, quota_labels, weight_label, Layer, UiAssets};
use serde::Deserialize;
use std::path::Path;
#[derive(Deserialize)]
struct Report {
    view: Vec<Hud>,
    options: Vec<Options>,
    scales: Vec<Scale>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hud {
    h: f32,
    t: f32,
    new_line: bool,
    carry: f32,
    a: i32,
    b: i32,
    previous: String,
    clock: String,
    weight: String,
    num: String,
    den: String,
}
#[derive(Deserialize)]
struct Scale {
    width: u32,
    height: u32,
    factor: f32,
}
#[derive(Deserialize)]
struct Options {
    sens: i32,
    g: i32,
    v: i32,
    invert: usize,
    expected: Expected,
}
#[derive(Deserialize)]
struct Expected {
    sens: i32,
    gamma: f32,
    vol: f32,
    invert: bool,
}
#[test]
fn matches_locally_recompiled_original_hud_and_scalar_settings() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let a = UiAssets::load(root).unwrap();
    let report: Report = serde_json::from_slice(
        &std::fs::read(root.join("private/oracle/vectors.json"))
            .expect("run verify.ps1 to prepare the original isolated oracle"),
    )
    .unwrap();
    let h = report.view.len();
    let c = report.options.len();
    for x in report.view {
        assert_eq!(clock_label(x.t, x.h, x.new_line).unwrap(), x.clock);
        assert_eq!(weight_label(x.carry).unwrap(), x.weight);
        assert_eq!(quota_labels(x.a, x.b, &x.previous), (x.num, x.den));
    }
    for x in report.options {
        let mut m = a.menu(Layer::Main);
        m.press("level2:1693", None).unwrap();
        m.set("level2:1739", x.sens).unwrap();
        m.set("level2:1789", x.g).unwrap();
        m.set("level2:1706", x.v).unwrap();
        for _ in 0..x.invert {
            m.set("level2:1778", 0).unwrap();
        }
        assert_eq!(m.draft.look_sensitivity, x.expected.sens);
        assert_eq!(m.draft.gamma_setting.to_bits(), x.expected.gamma.to_bits());
        assert_eq!(m.draft.master_volume.to_bits(), x.expected.vol.to_bits());
        assert_eq!(m.draft.invert_y_axis, x.expected.invert);
    }
    assert_eq!(report.scales.len(), 8);
    let menu = a.menu(Layer::Main);
    for row in report.scales {
        let v = menu.project_original_home([row.width, row.height]).unwrap();
        assert_eq!((v.scale as f32).to_bits(), row.factor.to_bits());
    }
    assert_eq!((h, c), (2048, 128));
    println!("Matched {h} original HUD records + {c} original settings records; 0 differences.");
}
