use lre_original_menu::native::{Action, Front, Outcome, Profile, VIEW_RANGES, world_camera_far};
use std::path::Path;

#[test]
fn real_rows_restore_from_legacy_and_roundtrip() {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut m=Front::load(root,[1280,720],Profile::initial([1280,720])).unwrap();
    m.options().unwrap();
    let click=|m:&mut Front,a,rel:f64| {
        let r=m.view.rows.iter().find(|r|r.id==a).unwrap().r;
        let x=(f64::from(r[0])+rel*f64::from(r[2]-r[0]))*1280./10000.;
        let y=f64::from(r[1]+r[3])*720./20000.;
        m.click(x,y,1).unwrap()
    };
    assert_eq!(click(&mut m,Action::ViewRange,0.96),Outcome::None);
    assert_eq!(m.draft.view_range,80); assert_eq!(m.draft.preset,8);
    click(&mut m,Action::ViewRange,0.05);assert_eq!(m.draft.view_range,0);
    click(&mut m,Action::ShipShadows,0.75);assert!(!m.draft.ship_shadows);
    assert!(m.view.dirty);
    let mut old=serde_json::to_value(Profile::initial([1280,720])).unwrap();
    let j=old.as_object_mut().unwrap();j.remove("view_range");j.remove("ship_shadows");
    let p=std::env::temp_dir().join(format!("lre-camera-settings-{}.json",std::process::id()));
    std::fs::write(&p,serde_json::to_vec(j).unwrap()).unwrap();
    let legacy=Profile::load(&p,Profile::initial([640,480])).unwrap();
    assert_eq!((legacy.view_range,legacy.ship_shadows,legacy.preset),(0,true,4));
    m.draft.save(&p).unwrap();
    assert_eq!(Profile::load(&p,legacy.clone()).unwrap(),m.draft);
    let mut bad=m.draft.clone();bad.view_range=19;assert!(bad.save(&p).is_err());
    assert_eq!(Profile::load(&p,legacy).unwrap(),m.draft);
    std::fs::remove_file(p).unwrap();
}
#[test]
fn authored_camera_and_distance_overrides_are_distinct() {
    assert_eq!(world_camera_far(0.05,397.,0),397.);
    for &d in &VIEW_RANGES[1..] { assert_eq!(world_camera_far(0.05,397.,d),f32::from(d)); }
    assert_eq!(world_camera_far(151.,450.,150),450.);
    assert_eq!(world_camera_far(0.05,397.,16),397.);
}