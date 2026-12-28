use lre_original_terminal::{Case, Catalogue};
use std::path::PathBuf;
fn load() -> Catalogue {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../assets/original-gameplay-serialized.json");
    Catalogue::load(
        &serde_json::from_slice(
            &std::fs::read(path).expect("extract owner-local original graph first"),
        )
        .unwrap(),
    )
    .unwrap()
}
#[test]
fn original_flashlight_confirm_and_deny_are_distinct() {
    let db = load();
    let r = db.parse(&Case {
        input: "buY FLaSHliGHT 2".into(),
        ..Default::default()
    });
    assert_eq!(r.amount, 2);
    assert_eq!(r.node.as_deref(), Some("sharedassets3.assets:34815"));
    let current = r.node;
    let parse = |word: &str| {
        db.parse(&Case {
            input: word.into(),
            current: current.clone(),
            amount: 2,
            ..Default::default()
        })
    };
    let committed = parse("confirm");
    assert_eq!(
        (committed.node.as_deref(), committed.amount),
        (Some("sharedassets3.assets:34816"), 2)
    );
    assert_ne!(parse("deny").node, committed.node);
    assert_eq!(parse("?").node, None);
}
#[test]
fn real_order_and_inactive_keyword_preserved() {
    let db = load();
    assert_eq!(db.active_len, 155);
    assert_eq!(db.nodes.len(), 246);
    assert!(!db.ordered[..db.active_len]
        .iter()
        .any(|k| k.id == "sharedassets3.assets:34712"));
    assert!(db.keys.contains_key("sharedassets3.assets:34712"));
}
#[test]
fn russian_player_names_exact_before_prefix() {
    let db = load();
    let case = Case {
        input: "switch АЛЕКСАНДР".into(),
        names: vec!["Алексей".into(), "Александр".into()],
        ..Default::default()
    };
    assert_eq!(db.parse(&case).effects, ["switch:1"]);
    assert_eq!(
        db.parse(&Case {
            input: "switch АЛЕwrong".into(),
            ..case
        })
        .effects,
        ["switch:0"]
    );
}
#[test]
fn deliberately_uncovered_supplementary_character_is_not_guessed() {
    let db = load();
    let r = db.parse(&Case {
        input: "ping 🚀".into(),
        ..Default::default()
    });
    assert_eq!(r.error.as_deref(), Some("unsupported-culture"));
    assert!(r.effects.is_empty());
}
