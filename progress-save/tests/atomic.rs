use lre_original_progress_save::{store::Store, Progress};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
struct Guard(String);
impl Guard {
    fn new() -> Self {
        Self(format!(
            "qa-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    fn path(&self, ext: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("native-slots")
            .join(format!("lre-progress-v1-{}.{}", self.0, ext))
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        for ext in ["json", "lock"] {
            let _ = fs::remove_file(self.path(ext));
        }
    }
}
#[test]
fn rejects_paths_and_wrong_known_document_schema() {
    for s in [
        "../LCGeneralSaveData",
        "C:\\actual",
        "..",
        "other.json",
        "\\evil",
        "",
        "a/B",
        "x:stream",
        "русская",
        "1 2",
    ] {
        assert!(Store::slot(s).is_err());
    }
}
#[test]
fn replaces_existing_atomic_and_never_uses_invalid_or_partial_new_state() {
    let g = Guard::new();
    let st = Store::slot(&g.0).unwrap();
    assert_eq!(st.load().unwrap(), Progress::default());
    for i in [68, 184] {
        st.update(|old| {
            let mut p = old.clone();
            p.keys.insert("GroupCredits".into(), json!(i));
            Ok(p)
        })
        .unwrap();
        assert_eq!(
            st.load().unwrap().get::<i32>("GroupCredits").unwrap(),
            Some(i)
        );
    }
    let previous = fs::read(g.path("json")).unwrap();
    let failed = st.update(|_| Err("injected snapshot failure".into()));
    assert!(failed.is_err());
    assert_eq!(previous, fs::read(g.path("json")).unwrap());
    let failed = st.update(|_| {
        Ok(Progress {
            schema: 912,
            keys: Default::default(),
        })
    });
    assert!(failed.is_err());
    assert_eq!(previous, fs::read(g.path("json")).unwrap());
    let failed = st.update(|old| {
        let mut p = old.clone();
        p.keys
            .insert("SizeFail".into(), json!("X".repeat(4 * 1024 * 1024)));
        Ok(p)
    });
    assert!(failed.is_err());
    assert_eq!(previous, fs::read(g.path("json")).unwrap());
}
#[test]
fn parallel_local_hosts_do_not_lose_native_slot_updates() {
    let g = Guard::new();
    let st = Arc::new(Store::slot(&g.0).unwrap());
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let st = st.clone();
            std::thread::spawn(move || {
                for _ in 0..10 {
                    st.update(|p| {
                        let mut d = p.clone();
                        let n = d.get::<i32>("GroupCredits")?.unwrap_or(0);
                        d.keys.insert("GroupCredits".into(), json!(n + 1));
                        Ok(d)
                    })
                    .unwrap();
                }
            })
        })
        .collect();
    for w in workers {
        w.join().unwrap()
    }
    assert_eq!(
        st.load().unwrap().get::<i32>("GroupCredits").unwrap(),
        Some(40)
    );
}
#[test]
fn corrupt_existing_native_slot_is_not_overwritten() {
    let g = Guard::new();
    let st = Store::slot(&g.0).unwrap();
    st.update(|p| {
        let mut next = p.clone();
        next.keys.insert("GroupCredits".into(), json!(5));
        Ok(next)
    })
    .unwrap();
    fs::write(g.path("json"), br#"{"schema":999,"keys":{}}"#).unwrap();
    let old = fs::read(g.path("json")).unwrap();
    assert!(st.load().is_err());
    assert!(st.update(|_| Ok(Progress::default())).is_err());
    assert_eq!(old, fs::read(g.path("json")).unwrap());
}
