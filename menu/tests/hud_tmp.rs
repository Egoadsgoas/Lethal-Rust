use lre_original_menu::{
    hud_tmp::{GlyphLookup, SourceTmp},
    visor_hud::authored_quads,
};
use serde_json::Value;
use std::path::Path;
fn menu_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}
fn source() -> SourceTmp {
    SourceTmp::load(&menu_dir().join("private/hud-tmp")).unwrap()
}
fn manifest() -> Value {
    serde_json::from_slice(
        &std::fs::read(menu_dir().join("../assets/original-visor-hud-fixture/manifest.json"))
            .unwrap(),
    )
    .unwrap()
}
#[test]
fn original_authored_and_runtime_rows_use_original_atlases() {
    let src = source();
    let m = manifest();
    for display in [[1280, 720], [1024, 768], [1600, 720]] {
        let q = authored_quads(&m, display).unwrap();
        let weight = q.iter().find(|q| q.role == "weight").unwrap();
        let head = q.iter().find(|q| q.role == "planetInfoHeaderText").unwrap();
        let summary = q
            .iter()
            .find(|q| q.role == "planetInfoSummaryText")
            .unwrap();
        let exp = src.experimentation();
        assert_eq!(exp.header, head.fields["m_text"].as_str().unwrap());
        assert_ne!(exp.summary, summary.fields["m_text"].as_str().unwrap());
        assert_eq!(
            src.font_for_component(&weight.component),
            Some(("sharedassets0.assets:60", "3270-Regular SDF"))
        );
        assert_eq!(
            src.font_for_component(&head.component),
            Some(("sharedassets3.assets:34504", "3270-HUDIngame"))
        );
        for (quad, body, nlines, font) in [
            (weight, None, 1, "sharedassets0.assets:4"),
            (
                head,
                Some(exp.header.as_str()),
                1,
                "sharedassets3.assets:300",
            ),
            (summary, None, 3, "sharedassets3.assets:300"),
            (
                summary,
                Some(exp.summary.as_str()),
                3,
                "sharedassets3.assets:300",
            ),
            (weight, Some("10500 lb"), 1, "sharedassets0.assets:4"),
        ] {
            let run = src.run_for_quad(quad, display, body).unwrap();
            let text = body.unwrap_or(quad.fields["m_text"].as_str().unwrap());
            assert_eq!(
                run.glyph_count,
                text.chars().filter(|c| !c.is_whitespace()).count(),
                "{text}"
            );
            assert_eq!(run.baselines.len(), nlines, "{text}");
            assert!(run.baselines.windows(2).all(|pair| pair[0] > pair[1]));
            assert!(run.substitutions.is_empty());
            assert_eq!(run.batches.len(), 1);
            let b = &run.batches[0];
            assert_eq!(b.atlas.source, font);
            assert_eq!(b.atlas.size, [1024, 1024]);
            let p = menu_dir()
                .join("private/hud-tmp")
                .join(b.atlas.file.as_ref().unwrap());
            assert!(p.is_file());
            assert_eq!(b.vertices.len(), run.glyph_count * 4);
            assert_eq!(b.indices.len(), run.glyph_count * 6);
            assert!(b.vertices.iter().all(|v| v.clip_xyw[2].is_sign_positive()
                && (v.clip_xyw[2] * v.inverse_w - 1.).abs() < 1e-6
                && v.uv.iter().all(|&x| (0. ..=1.).contains(&x))));
            if quad.role == "weight" {
                assert_eq!(run.color, [243, 100, 0, 255]);
                assert!(!b.sdf.underlay_on);
                assert_eq!(b.sdf.mesh_padding_px, 1.25);
            } else {
                assert_eq!(run.color, [134, 236, 255, 255]);
                assert!(b.sdf.underlay_on);
                assert!((b.sdf.mesh_padding_px - 7.199).abs() < 2e-6);
            }
        }
        let r = src
            .run_for_quad(summary, display, Some(exp.summary.as_str()))
            .unwrap();
        assert!(((r.baselines[0] - r.baselines[1]) - 21.2058).abs() < 2e-5);
        let sample = src.run_for_quad(weight, display, None).unwrap();
        let b = &sample.batches[0];
        let q = wpx(b.vertices[0].clip_xyw, display);
        assert!(q[0] < (display[0] / 2) as f32 && q[1] > (display[1] / 2) as f32);
    }
}
fn wpx(clip: [f32; 3], display: [u32; 2]) -> [f32; 2] {
    [
        (clip[0] / clip[2] + 1.) * display[0] as f32 * 0.5,
        (clip[1] / clip[2] + 1.) * display[1] as f32 * 0.5,
    ]
}
#[test]
fn original_font_fallback_respects_static_dynamic_and_replacement() {
    let src = source();
    let id = "level3:6689";
    assert!(
        matches!(src.lookup(id,'0').unwrap(),GlyphLookup::Baked{ref font,rendered:'0',..} if font=="sharedassets3.assets:34504")
    );
    assert!(
        matches!(src.lookup(id,'&').unwrap(),GlyphLookup::RequiresNativeDynamicAtlas{ref font,character:'&'} if font=="sharedassets3.assets:34504")
    );
    assert!(
        matches!(src.lookup(id,'\u{2000}').unwrap(),GlyphLookup::Baked{ref font,rendered:'\u{2000}',..} if font=="resources.assets:1035")
    );
    assert!(
        matches!(src.lookup(id,'\u{10ffff}').unwrap(),GlyphLookup::Baked{ref font,rendered:'\u{25a1}',..} if font=="sharedassets3.assets:34504")
    );
    assert!(matches!(
        src.lookup(id, '\u{1f60e}').unwrap(),
        GlyphLookup::RequiresSourceSprite { .. }
    ));
    let d = [1280, 720];
    let q = authored_quads(&manifest(), d).unwrap();
    let head = q.iter().find(|q| q.component == id).unwrap();
    assert_eq!(
        src.run_for_quad(head, d, Some("A\u{10ffff}"))
            .unwrap()
            .substitutions,
        [('\u{10ffff}', '\u{25a1}')]
    );
    assert!(src.run_for_quad(head, d, Some("A&")).is_err());
    assert!(src.run_for_quad(head, d, Some("<b>A</b>")).is_err());
}

#[derive(serde::Deserialize)]
struct TmpOracleCase {
    id: String,
    text: String,
    padding: f32,
    ratios: [f32; 3],
    verts: Vec<[f32; 2]>,
    uvs: Vec<[f32; 2]>,
}

#[test]
fn managed_differential() {
    if std::env::var("LRE_VERIFY_TMP_ORACLE").as_deref() != Ok("1") {
        println!(
            "Regenerate pinned .NET oracle first with Verify-HudTmp.ps1 to execute differential"
        );
        return;
    }
    let base = menu_dir().join("private/hud-tmp");
    let oracle: Vec<TmpOracleCase> =
        serde_json::from_slice(&std::fs::read(base.join("qa-tmp.json")).unwrap()).unwrap();
    let labels: Value =
        serde_json::from_slice(&std::fs::read(base.join("metadata.json")).unwrap()).unwrap();
    let src = source();
    let d = [1024, 1024];
    let mut qs = authored_quads(&manifest(), d).unwrap();
    qs.extend(src.site_quads(d).unwrap());
    assert_eq!(oracle.len(), 20);
    let mut max_error = 0f32;
    let mut count = 0usize;
    for c in &oracle {
        let mut q = qs.iter().find(|q| q.component == c.id).unwrap().clone();
        let a = &labels["fields"][&c.id];
        let n = |k: &str, i: usize| a[k][i].as_f64().unwrap() as f32;
        let size = [n("size", 0), n("size", 1)];
        let pivot = [n("pivot", 0), n("pivot", 1)];
        let lo = [-size[0] * pivot[0], -size[1] * pivot[1]];
        let hi = [lo[0] + size[0], lo[1] + size[1]];
        // Unit clip w and 1024² preserve original local vertices without
        // masking differences from the independently tested perspective.
        let pixels = |[x, y]: [f32; 2]| [f64::from(x) + 512., f64::from(y) + 512.];
        q.pixels = [
            pixels(lo),
            pixels([hi[0], lo[1]]),
            pixels(hi),
            pixels([lo[0], hi[1]]),
        ];
        q.camera_depths_m = [1.; 4];
        let r = src.run_for_quad(&q, d, Some(&c.text)).unwrap();
        assert_eq!(r.baselines.len(), 1);
        assert_eq!(r.batches.len(), 1);
        let b = &r.batches[0];
        assert_eq!(b.sdf.ratios, c.ratios);
        assert_eq!(b.sdf.mesh_padding_px, c.padding);
        assert_eq!(b.vertices.len(), c.verts.len());
        for (i, v) in b.vertices.iter().enumerate() {
            assert_eq!(v.uv, c.uvs[i], "{:?} {}", v, c.text);
            assert_eq!(v.clip_xyw[2], 1.);
            for k in 0..2 {
                let err = (v.clip_xyw[k] * 512. - c.verts[i][k]).abs();
                assert!(err <= 0.00006, "{} vertex {i}, error {err}", c.text);
                max_error = max_error.max(err);
            }
            count += 1;
        }
    }
    println!("TMP managed differential: {} cases, {} position/UV vertices, maximum projected-local delta {}",oracle.len(),count,max_error);
}

#[test]
fn original_site_layout_and_runtime_risk_use_exact_receiver_and_atlas() {
    let src = source();
    assert_eq!(src.experimentation().risk_level.as_deref(), Some("D"));
    let layout = src.site_layout().unwrap();
    // In the actual scene the Site group is disabled pending its animator.
    for display in [[1280, 720], [1024, 768], [1600, 720]] {
        let q = src.site_quads(display).unwrap();
        assert_eq!(q.len(), 2);
        let l = &q[0];
        let r = &q[1];
        assert_eq!(l.component, "level3:6690");
        assert_eq!(r.component, "level3:6696");
        assert_eq!(l.fields["m_fontSize"], 35.0);
        assert_eq!(r.fields["m_fontSize"], 45.0);
        assert_eq!(l.role, "planetHazardLabelText");
        assert_eq!(r.role, "planetRiskLevelText");
        assert_eq!(
            r.fields["m_text"], "A",
            "scene file placeholder is not runtime Experimentation risk"
        );
        assert!(!l.initial_visible && !r.initial_visible);
        assert!((r.inherited_alpha - 0.7).abs() < 2e-6);
        let mut eligible = layout.clone();
        let nodes = eligible["hud"]["nodes"].as_array_mut().unwrap();
        for n in nodes {
            let path = n["root_to_leaf"].as_array_mut().unwrap();
            let site = path
                .iter_mut()
                .find(|p| p["transform"]["id"] == "level3:5840")
                .unwrap();
            assert_eq!(site["active"], false);
            site["active"] = true.into();
        }
        let visible = authored_quads(&eligible, display).unwrap();
        assert!(visible.iter().all(|q| q.initial_visible));
        assert_eq!(
            visible[0].pixels, l.pixels,
            "visibility does not alter source geometry"
        );
        let text = src.run_for_quad(&visible[0], display, None).unwrap();
        let runtime = src
            .run_for_quad(
                &visible[1],
                display,
                src.experimentation().risk_level.as_deref(),
            )
            .unwrap();
        let serialized = src.run_for_quad(&visible[1], display, None).unwrap();
        assert_eq!(text.glyph_count, 12);
        assert_eq!(runtime.glyph_count, 1);
        assert_eq!(runtime.color, [134, 236, 255, 255]);
        assert_eq!(runtime.batches[0].atlas.source, "sharedassets3.assets:300");
        assert!(runtime.batches[0].sdf.underlay_on);
        assert_ne!(
            runtime.batches[0].vertices[0].uv,
            serialized.batches[0].vertices[0].uv
        );
        let x = |run: &lre_original_menu::hud_tmp::TmpRun| {
            wpx(run.batches[0].vertices[0].clip_xyw, display)[0]
        };
        assert!(
            x(&runtime) > x(&text),
            "source Site letter lies to the right of its label"
        );
    }
}
