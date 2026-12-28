use lre_original_menu::{clock_label, quota_labels, weight_label, Effect, Layer, UiAssets};

use std::path::Path;
fn load() -> std::sync::Arc<UiAssets> {
    UiAssets::load(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
}
#[test]
fn original_settings_menu_drawer_save_discard_reset_and_confirm() {
    let a = load();
    let mut m = a.menu(Layer::Main);
    assert!(m.active("level2:43").unwrap());
    assert!(!m.active("level2:215").unwrap());
    assert_eq!(m.applied.master_volume, 0.5);
    assert!(m.set("level2:1706", 20).is_err());
    m.press("level2:1693", None).unwrap();
    assert!(!m.active("level2:43").unwrap());
    assert!(m.active("level2:215").unwrap());
    assert!(m.set("level2:1706", 101).is_err());
    m.set("level2:1706", 75).unwrap();
    assert_eq!(m.draft.master_volume, 0.75);
    assert_eq!(m.applied.master_volume, 0.5);
    assert_eq!(m.back_caption(), "DISCARD");
    let s = m.press("level2:1753", None).unwrap();
    assert!(s.contains(&Effect::PersistSettings));
    assert_eq!(m.applied.master_volume, 0.75);
    m.set("level2:1789", -20).unwrap();
    assert_eq!(m.draft.gamma_setting, -0.85);
    m.press("level2:1794", None).unwrap();
    assert!(m.active("level2:424").unwrap());
    m.confirm_changes_dialog(true).unwrap();
    assert!(!m.active("level2:424").unwrap());
    assert!(m.active("level2:437").unwrap());
    m.press("level2:1764", None).unwrap();
    assert!(!m.active("level2:437").unwrap());
    assert_eq!(m.draft.gamma_setting, 0.0);
    m.set("level2:1706", 10).unwrap();
    m.press("level2:1682", None).unwrap();
    assert!(m.active("level2:43").unwrap());
    assert_eq!(m.applied.master_volume, 0.75);
    assert_eq!(m.draft.master_volume, 0.75);
    m.press("level2:1693", None).unwrap();
    m.press("level2:1824", None).unwrap();
    assert_eq!(m.applied.master_volume, 1.0);
    assert_eq!(m.back_caption(), "BACK");
}
#[test]
fn host_dialog_only_requests_client_boundary_and_open_close_credits() {
    let a = load();
    let mut m = a.menu(Layer::Main);
    assert_eq!(
        m.press("level2:1611", None).unwrap(),
        [Effect::OpenSourceHostDialog]
    );
    assert!(m.active("level2:259").unwrap());
    assert_eq!(
        m.press("level2:1640", None).unwrap(),
        [Effect::HostNameRequired]
    );
    assert!(m.active("level2:259").unwrap());
    let long = "AB".repeat(30);
    let r = m.press("level2:1640", Some(&long)).unwrap();
    assert_eq!(
        r,
        [Effect::LocalHostRequest {
            name: "AB".repeat(20)
        }]
    );
    assert!(!m.active("level2:259").unwrap());
    m.press("level2:1492", None).unwrap();
    assert!(m.active("level2:249").unwrap());
    assert!(!m.active("level2:43").unwrap());
    m.press("level2:1672", None).unwrap();
    assert!(!m.active("level2:249").unwrap());
    assert!(m.active("level2:43").unwrap());
    let exit = a.contract()["ui"]["main"]["buttons"]["exit"]
        .as_str()
        .unwrap();
    assert_eq!(m.press(exit, None).unwrap(), [Effect::QuitRequested]);
}
#[test]
fn original_pause_and_hud_binding_path() {
    let a = load();
    let mut q = a.menu(Layer::Pause);
    assert!(!q.active("level3:1067").unwrap());
    assert_eq!(q.open_pause().unwrap(), [Effect::CursorReleased]);
    q.press("level3:7526", None).unwrap();
    assert!(q.active("level3:2155").unwrap());
    let control = a.contract()["settings"]["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["scene"] == "level3" && r["setting"] == "LookSens")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    q.set(control, 15).unwrap();
    assert!(q.dirty);
    assert_eq!(q.draft.look_sensitivity, 15);
    assert_eq!(
        q.close_pause().unwrap(),
        [Effect::ReapplyCommittedSettings, Effect::CursorLocked]
    );
    assert!(!q.active("level3:1067").unwrap());
    assert_eq!(q.draft.look_sensitivity, 10);
    assert_eq!(q.open_pause().unwrap(), [Effect::CursorReleased]);
    assert_eq!(
        q.press("level3:7027", None).unwrap(),
        [Effect::CursorLocked]
    );
    assert_eq!(a.contract()["hud"]["manager"], "level3:6963");
    assert!(a.authored_rect(Layer::Pause, "level3:665").is_some());
    assert!(a.text(Layer::Pause, "level3:6759").is_some());
    assert!(a.text(Layer::Pause, "level3:6758").is_some());
    assert_eq!(
        a.contract()["settings"]["controls"]
            .as_array()
            .unwrap()
            .len(),
        26
    );
    assert_eq!(clock_label(0., 18., true).unwrap(), "6:00\nAM");
    assert_eq!(clock_label(1., 18., true).unwrap(), "12:00 \n AM");
    assert_eq!(quota_labels(30, -1, "130"), ("30".into(), "130".into()));
    assert_eq!(weight_label(1.0).unwrap(), "0 lb");
}
