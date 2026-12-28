use lre_original_menu::native::{Action, Front, Outcome, Page, Profile};
use std::path::Path;
#[test]
fn persistent_replacement_and_failed_edits_do_not_destroy_good_config() {
    let d = std::env::temp_dir().join(format!(
        "lre-native-menu-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let f = d.join("settings.json");
    let mut p = Profile::initial([960, 540]);
    p.save(&f).unwrap();
    p.volume = 47;
    p.invert_y = true;
    p.save(&f).unwrap();
    let restored = Profile::load(&f, Profile::initial([320, 240])).unwrap();
    assert_eq!(restored, p);
    p.volume = 201;
    assert!(p.save(&f).is_err());
    assert_eq!(
        Profile::load(&f, Profile::initial([320, 240])).unwrap(),
        restored
    );
    std::fs::write(&f, b"{invalid").unwrap();
    assert!(Profile::load(&f, restored).is_err());
    std::fs::remove_file(f).unwrap();
    std::fs::remove_dir(d).unwrap();
}
#[test]
fn settings_hitboxes_and_discard_across_actual_aspects() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut m = Front::load(root, [1280, 720], Profile::initial([1280, 720])).unwrap();
    for sz in [
        [960, 540],
        [1280, 720],
        [1920, 1080],
        [1024, 768],
        [1600, 500],
    ] {
        m.resize(sz).unwrap();
        let r = m.view.rows[1].r;
        assert!(m.hover(
            (r[0] + r[2]) as f64 * sz[0] as f64 / 20000.,
            (r[1] + r[3]) as f64 * sz[1] as f64 / 20000.
        ));
        assert_eq!(m.activate(1).unwrap(), Outcome::None);
        assert_eq!(m.view.page, Page::Settings);
        m.view.focus = m
            .view
            .rows
            .iter()
            .position(|r| r.id == Action::Window)
            .unwrap();
        m.activate(1).unwrap();
        assert!(m.draft.borderless);
        m.view.focus = m
            .view
            .rows
            .iter()
            .position(|r| r.id == Action::Size)
            .unwrap();
        let old = m.draft.window;
        m.activate(1).unwrap();
        assert_eq!(old, m.draft.window);
        m.view.focus = m
            .view
            .rows
            .iter()
            .position(|r| r.id == Action::Back)
            .unwrap();
        m.activate(1).unwrap();
        assert_eq!(m.view.page, Page::Home);
        assert!(!m.profile.borderless);
    }
}
#[test]
fn three_sections_mouse_slider_keyboard_and_discard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for [w, h] in [[960, 540], [1280, 720], [1920, 1080]] {
        let mut m = Front::load(root, [w, h], Profile::initial([w, h])).unwrap();
        m.options().unwrap();
        for (tab, control) in [
            (Action::AudioTab, Action::Volume),
            (Action::ControlsTab, Action::Mouse),
            (Action::GraphicsTab, Action::Fov),
        ] {
            let r = m.view.rows.iter().find(|r| r.id == tab).unwrap().r;
            let fx = |x: u16| x as f64 * w as f64 / 10000.;
            let fy = |y: u16| y as f64 * h as f64 / 10000.;
            m.click(fx((r[0] + r[2]) / 2), fy((r[1] + r[3]) / 2), 1)
                .unwrap();
            let r = m.view.rows.iter().find(|r| r.id == control).unwrap().r;
            let y = fy((r[1] + r[3]) / 2);
            m.click(fx(r[0] + (r[2] - r[0]) / 2), y, 1).unwrap();
            assert!(m.drag_to(fx(r[2])).unwrap());
            m.end_drag();
            assert!(!m.drag_to(0.).unwrap());
            match control {
                Action::Volume => assert_eq!(m.draft.volume, 100),
                Action::Mouse => assert_eq!(m.draft.sensitivity, 250),
                Action::Fov => assert_eq!(m.draft.fov_offset, 30),
                _ => unreachable!(),
            };
            m.activate(-1).unwrap();
            assert!(m.view.dirty);
            for row in &m.view.rows {
                assert!(
                    row.r[0] < row.r[2]
                        && row.r[1] < row.r[3]
                        && row.r[2] <= 10000
                        && row.r[3] <= 10000
                );
            }
        }
        m.home(false).unwrap();
        m.options().unwrap();
        assert_eq!(m.draft, m.profile);
        assert!(!m.view.dirty);
    }
}
#[test]
fn real_look_volume_fov() {
    let mut p = Profile::initial([1280, 720]);
    assert_eq!(p.look(10., 10.), [1., -1.]);
    p.sensitivity = 150;
    p.invert_y = true;
    p.fov_offset = 10;
    p.volume = 75;
    assert_eq!(p.look(10., 10.), [1.5, 1.5]);
    assert_eq!(p.fov(67.), 77.);
    assert_eq!(p.volume_linear(), 0.75);
}
fn select(front: &mut Front, action: Action, dir: i32) -> Outcome {
    front.view.focus = front.view.rows.iter().position(|r| r.id == action).unwrap();
    front.activate(dir).unwrap()
}
fn menu() -> Front {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut front = Front::load(root, [1280, 720], Profile::initial([1280, 720])).unwrap();
    front.options().unwrap();
    front
}
#[test]
fn first_day_announcer_is_independent_and_persistent() {
    let mut m=menu();assert!(m.profile.intro_announcer);
    select(&mut m,Action::IntroAnnouncer,1);assert!(!m.draft.intro_announcer);assert_eq!(m.draft.volume,m.profile.volume);
    let path=std::env::temp_dir().join(format!("lre-announcer-pref-{}.json",std::process::id()));
    m.draft.save(&path).unwrap();assert!(!Profile::load(&path,m.profile.clone()).unwrap().intro_announcer);
    let mut old:serde_json::Value=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();old.as_object_mut().unwrap().remove("intro_announcer");
    std::fs::write(&path,serde_json::to_vec(&old).unwrap()).unwrap();assert!(Profile::load(&path,m.profile.clone()).unwrap().intro_announcer);std::fs::remove_file(path).unwrap();
}
#[test]
fn presets_distinct_and_custom_roundtrip() {
    let mut m = menu();
    select(&mut m, Action::Scale, -1);
    select(&mut m, Action::Exposure, 1);
    select(&mut m, Action::Gamma, -1);
    select(&mut m, Action::Contrast, 1);
    assert_eq!(m.draft.preset, 8);
    let mut seen = std::collections::BTreeSet::new();
    for id in 0..8 {
        select(&mut m, Action::Preset, 1);
        let p = &m.draft;
        assert_eq!(p.preset, id);
        assert_eq!(p.clear, id != 6);
        assert!(seen.insert((p.clear, p.scale, p.aa, p.contrast)));
        assert_eq!((p.volume, p.sensitivity, p.window), (100, 100, [1280, 720]));
        if id == 6 {
            let old = p.clone();
            for a in [
                Action::Scale,
                Action::AA,
                Action::Contrast,
                Action::Gamma,
                Action::Exposure,
            ] {
                select(&mut m, a, 1);
            }
            assert_eq!(old, m.draft);
        }
    }
    let path = std::env::temp_dir().join(format!("lre-preset-{}.json", std::process::id()));
    m.draft.save(&path).unwrap();
    m.draft = Profile::load(&path, m.profile.clone()).unwrap();
    std::fs::remove_file(path).unwrap();
    select(&mut m, Action::Preset, 1);
    let p = &m.draft;
    assert_eq!(
        (p.scale, p.exposure, p.gamma, p.contrast, p.preset),
        (95, 1, 95, 105, 8)
    );
}
#[test]
fn preview_is_modal_and_does_not_commit_a_timeout() {
    let mut m = menu();
    let base = m.profile.clone();
    select(&mut m, Action::Window, 1);
    select(&mut m, Action::Volume, -1);
    assert!(m.needs_confirmation());
    let start = std::time::Instant::now();
    m.begin_preview(start).unwrap();
    assert_eq!(m.activate(1).unwrap(), Outcome::Restore);
    assert_eq!(m.view.rows.len(), 2);
    assert!(!m.preview_expired(start + std::time::Duration::from_millis(14999)));
    assert_eq!(m.view.confirm_seconds, Some(1));
    assert!(m.preview_expired(start + std::time::Duration::from_secs(15)));
    m.end_preview(false).unwrap();
    assert_eq!(m.profile, base);
    assert_eq!(m.draft, base);
    assert!(!m.view.dirty);
    assert!(m.end_preview(true).is_err());
}
#[test]
fn settings_rectangles_do_not_overlap_and_fps_limit_is_independent() {
    let mut m = menu();
    for (i, a) in m.view.rows.iter().enumerate() {
        for b in &m.view.rows[..i] {
            assert!(
                a.r[0] >= b.r[2] || a.r[2] <= b.r[0] || a.r[1] >= b.r[3] || a.r[3] <= b.r[1],
                "{a:?} intersects {b:?}"
            );
        }
    }
    for _ in 0..7 {
        select(&mut m, Action::Fps, 1);
    }
    assert!(m.draft.frame_interval().is_zero());
    select(&mut m, Action::Fps, 1);
    select(&mut m, Action::Vsync, 1);
    assert_eq!(m.draft.frame_interval().as_millis(), 33);
    assert!(!m.draft.vsync);
    assert_eq!(m.draft.preset, 4);
}
#[test]
fn v1_upgrade_and_bounds_check() {
    let path = std::env::temp_dir().join(format!("lre-legacy-{}.json", std::process::id()));
    let legacy=br#"{"version":1,"window":[1600,900],"borderless":true,"clear":true,"aa":false,"fov_offset":5,"volume":42,"sensitivity":80,"invert_y":true}"#;
    std::fs::write(&path, legacy).unwrap();
    let p = Profile::load(&path, Profile::initial([960, 540])).unwrap();
    assert_eq!(
        (p.version, p.window, p.volume, p.scale, p.fps_limit, p.vsync),
        (2, [1600, 900], 42, 100, 60, true)
    );
    assert_eq!(std::fs::read(&path).unwrap(), legacy);
    for (key, value) in [
        ("scale", 200),
        ("preset", 9),
        ("fps_limit", 1),
        ("exposure", 21),
        ("gamma", 0),
        ("contrast", 144),
    ] {
        let mut v = serde_json::to_value(&p).unwrap();
        v[key] = value.into();
        std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(Profile::load(&path, p.clone()).is_err(), "{key}");
    }
    std::fs::remove_file(path).unwrap();
}
#[test]
fn binding_swap_cancel_reset_and_validation() {
    let mut m = menu();
    let original = m.profile.keys;
    select(&mut m, Action::Bindings, 1);
    select(&mut m, Action::Bind(0), 1);
    m.capture_key(Some(original[1])).unwrap();
    assert_eq!(&m.draft.keys[..2], &[1, 0]);
    select(&mut m, Action::Bind(0), 1);
    m.capture_key(None).unwrap();
    assert_eq!(m.draft.keys[0], 1);
    select(&mut m, Action::ResetKeys, 1);
    select(&mut m, Action::DoneKeys, 1);
    assert_eq!(m.draft.keys, original);
    assert!(!m.view.dirty);
    let path = std::env::temp_dir().join(format!("lre-bindings-{}.json", std::process::id()));
    m.draft.keys[0] = 1;
    assert!(m.draft.save(&path).is_err());
    m.draft.keys[0] = 255;
    assert!(m.draft.save(&path).is_err());
}
#[test]
fn decrement_arrows_match_the_rendered_selectors() {
    let mut m = menu();
    for (x, y) in [(264., 270.), (772., 363.), (1072., 363.), (653., 460.)] {
        m.click(x, y, 1).unwrap();
    }
    assert_eq!(
        (
            m.draft.preset,
            m.draft.scale,
            m.draft.fps_limit,
            m.draft.exposure
        ),
        (8, 80, 45, -1)
    );
}

#[test]
fn visor_slider_has_no_overlapping_row_and_pointer_range() {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for sz in [[960,540],[1280,720],[1920,1080],[1024,768],[1600,500]] {
        let mut m=Front::load(root,sz,Profile::initial(sz)).unwrap();
        m.options().unwrap();
        let own=m.view.rows.iter().find(|r|r.id==Action::VisorOpacity).unwrap().r;
        for row in m.view.rows.iter().filter(|r|r.id!=Action::VisorOpacity) {
            let a=row.r;
            assert!(!(own[0]<a[2] && a[0]<own[2] && own[1]<a[3] && a[1]<own[3]),"overlap {:?}",row.id);
        }
        for percent in [0u8,1,25,50,75,99,100] {
            let t=0.145+0.70*f64::from(percent)/100.;
            let x=(f64::from(own[0])+f64::from(own[2]-own[0])*t)*f64::from(sz[0])/10000.;
            let y=f64::from(own[1]+own[3])*f64::from(sz[1])/20000.;
            m.click(x,y,1).unwrap();m.end_drag();
            assert_eq!(m.draft.visor_opacity,percent);
            assert_eq!(m.profile.visor_opacity,100); // un-applied preview
        }
        m.applied().unwrap();
        m.activate(-1).unwrap();
        assert_eq!(m.draft.visor_opacity,95);
        m.home(false).unwrap();m.options().unwrap();
        assert_eq!(m.draft.visor_opacity,100); // discard
    }
}
