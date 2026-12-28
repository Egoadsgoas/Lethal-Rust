use lre_original_menu::{
    hud_sprite::{local_mesh, mesh_for_quad, LocalVertex, Shape, SourceSprites, SpriteImage},
    visor_hud::authored_quads,
};
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

fn menu_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
fn manifest() -> Value {
    let path = menu_dir().join("../assets/original-visor-hud-fixture/manifest.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}
fn source() -> SourceSprites {
    SourceSprites::load(&menu_dir().join("private/hud-sprites")).unwrap()
}
#[derive(Deserialize)]
struct Oracle {
    label: String,
    input: SpriteImage,
    vertices: Vec<LocalVertex>,
    indices: Vec<u16>,
}
#[test]
fn managed_differential() {
    if std::env::var("LRE_VERIFY_HUD_ORACLE").as_deref() != Ok("1") {
        println!(
            "Regenerate pinned .NET oracle first with Verify-HudSprite.ps1 to execute differential"
        );
        return;
    }
    let bytes = std::fs::read(menu_dir().join("private/hud-oracle/qa-fill.json")).unwrap();
    let cases: Vec<Oracle> = serde_json::from_slice(&bytes).unwrap();
    assert!(cases.len() > 2500);
    let mut max_xy: f32 = 0.;
    let mut max_uv: f32 = 0.;
    let mut triangles = 0;
    for (i, c) in cases.iter().enumerate() {
        let v = local_mesh(c.input).unwrap();
        assert_eq!(v.indices, c.indices, "{i} {}", c.label);
        assert_eq!(v.vertices.len(), c.vertices.len(), "{} {}", i, c.label);
        for (j, (a, b)) in v.vertices.iter().zip(&c.vertices).enumerate() {
            for k in 0..2 {
                let d = (a.xy[k] - b.xy[k]).abs();
                let t = (a.uv[k] - b.uv[k]).abs();
                max_xy = max_xy.max(d);
                max_uv = max_uv.max(t);
                assert!(
                    d <= 1e-4 && t <= 4e-7,
                    "case {i} {} vertex {j} dimension {k}: {a:?} {b:?}",
                    c.label
                );
            }
        }
        triangles += v.indices.len() / 3;
    }
    println!(
        "Managed differential: {} cases, {} triangles, max delta pos {}, uv {}",
        cases.len(),
        triangles,
        max_xy,
        max_uv
    );
}
#[test]
fn originals_geometry_and_projection() {
    let m = manifest();
    let src = source();
    for display in [[1280, 720], [1024, 768], [1600, 720]] {
        let quads = authored_quads(&m, display).unwrap();
        for q in &quads {
            if q.sprite.is_none() {
                continue;
            }
            let image = src.image(q).unwrap();
            let texture = menu_dir()
                .join("private/hud-sprites")
                .join(src.texture(q).unwrap());
            assert!(texture.is_file());
            let built = mesh_for_quad(q, display, image, None).unwrap();
            assert!(!built.vertices.is_empty());
            assert!(built
                .vertices
                .iter()
                .all(|v| (v.inverse_w * v.clip_xyw[2] - 1.).abs() < 1e-6));
            let bounds = q.pixels.iter().fold([[1e12f64, -1e12f64]; 2], |r, p| {
                [
                    [r[0][0].min(p[0]), r[0][1].max(p[0])],
                    [r[1][0].min(p[1]), r[1][1].max(p[1])],
                ]
            });
            for v in built.vertices {
                for k in 0..2 {
                    let p = (f64::from(v.clip_xyw[k] / v.clip_xyw[2]) + 1.)
                        * f64::from(display[k])
                        * 0.5;
                    assert!(
                        p > bounds[k][0] - 1e-3 && p < bounds[k][1] + 1e-3,
                        "{}",
                        q.role
                    );
                }
            }
        }
        let sprint = quads.iter().find(|q| q.role == "sprint").unwrap();
        let style = src.image(sprint).unwrap();
        assert_eq!(style.shape, Shape::Radial360);
        assert_eq!(style.origin, 2);
        assert!(!style.clockwise);
        let empty = mesh_for_quad(sprint, display, style, Some(0.0009)).unwrap();
        assert!(empty.vertices.is_empty());
        let quarter = mesh_for_quad(sprint, display, style, Some(0.25)).unwrap();
        assert_eq!(quarter.vertices.len(), 4);
        let full = mesh_for_quad(sprint, display, style, Some(1.)).unwrap();
        assert_eq!(full.vertices.len(), 4);
        let nearly = mesh_for_quad(sprint, display, style, Some(0.99999)).unwrap();
        assert_eq!(nearly.vertices.len(), 16);
        assert!(full
            .vertices
            .iter()
            .any(|v| (v.clip_xyw[2] - full.vertices[0].clip_xyw[2]).abs() > 0.03));
        let b = quads.iter().find(|q| q.role == "batteryMeter").unwrap();
        let icon = quads.iter().find(|q| q.role == "batteryIcon").unwrap();
        for q in [b, icon] {
            let style = src.image(q).unwrap();
            assert_eq!(style.shape, Shape::Radial180);
            assert_eq!(style.origin, 0);
            assert!(style.clockwise);
        }
        let slot = quads.iter().find(|q| q.role == "inventory0").unwrap();
        let spec = src.image(slot).unwrap();
        assert_eq!(spec.shape, Shape::Sliced);
        assert_eq!(spec.border, [161., 211., 157., 159.]);
        assert_eq!(spec.multiplied_pixels_per_unit, 9.83);
        assert_eq!(
            mesh_for_quad(slot, display, spec, None)
                .unwrap()
                .vertices
                .len(),
            24
        );
    }
}
#[test]
fn w_aware_interpolation_keeps_original_plane() {
    let m = manifest();
    let display = [1280, 720];
    let qs = authored_quads(&m, display).unwrap();
    let q = qs.iter().find(|q| q.role == "sprint").unwrap();
    let img = source().image(q).unwrap();
    let full = mesh_for_quad(q, display, img, Some(1.)).unwrap();
    let half = mesh_for_quad(q, display, img, Some(0.49975)).unwrap();
    assert_eq!(half.vertices.len(), 8);
    let a = full.vertices[0];
    let b = full.vertices[2];
    let s = 0.5;
    let a_clip_mid = (a.clip_xyw[0] + b.clip_xyw[0]) / (a.clip_xyw[2] + b.clip_xyw[2]);
    let wrong = (a.clip_xyw[0] * a.inverse_w + b.clip_xyw[0] * b.inverse_w) * s;
    assert!((wrong - a_clip_mid).abs() > 1e-4);
    let screen_fraction = b.clip_xyw[2] / (a.clip_xyw[2] + b.clip_xyw[2]);
    let interpolated_u = ((1. - screen_fraction) * a.uv[0] * a.inverse_w
        + screen_fraction * b.uv[0] * b.inverse_w)
        / ((1. - screen_fraction) * a.inverse_w + screen_fraction * b.inverse_w);
    assert!((interpolated_u - (a.uv[0] + b.uv[0]) * s).abs() < 4e-7);
}
