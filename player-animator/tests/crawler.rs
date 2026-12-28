use lre_original_player_animator::{
    crawler::{event_writes, speed_writes, CrawlerEvent, CrawlerGraph},
    graph::Param,
    Write,
};
fn load() -> CrawlerGraph {
    CrawlerGraph::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../assets/original-crawler-animator.json"
    ))
    .unwrap()
}

#[test]
fn crawler_original_default_exit_then_speed_no_fabricated_chase() {
    let graph = load();
    let mut p = graph.parameters().unwrap();
    let default = graph.default_state();
    assert_eq!(default.full_path_hash_u32, 3780037071);
    assert_eq!(
        default.clips(&p).unwrap(),
        [("sharedassets1.assets:1645", 1.)]
    );
    assert!(graph
        .select(&p, default.full_path_hash_u32, |_| false)
        .unwrap()
        .is_none());
    let slow = graph
        .select(&p, default.full_path_hash_u32, |e| {
            e.native.exit_time == 0.8333333
        })
        .unwrap()
        .unwrap()
        .destination;
    assert_eq!(slow.full_path_hash_u32, 3250495473);
    assert_eq!(slow.clips(&p).unwrap(), [("sharedassets1.assets:1290", 1.)]);
    assert_eq!(p.param("chasing"), Some(Param::Bool(false)));
    speed_writes(-1., 12., |w| p.apply(w).unwrap());
    assert_eq!(
        graph.controller.effective_state_speed(slow, &p).unwrap(),
        1.5
    );
    assert_eq!(p.param("chasing"), Some(Param::Bool(false)));
    assert!(graph
        .select(&p, slow.full_path_hash_u32, |_| false)
        .unwrap()
        .is_none());
    // Raw control verification only: no stock gameplay row sets this.
    p.apply(Write::Bool("chasing", true)).unwrap();
    let chase = graph
        .select(&p, slow.full_path_hash_u32, |_| false)
        .unwrap()
        .unwrap()
        .destination;
    assert_eq!(chase.full_path_hash_u32, 2765221524);
    assert_eq!(
        chase.clips(&p).unwrap(),
        [("sharedassets1.assets:1289", 1.)]
    );
    assert_eq!(
        graph.controller.effective_state_speed(chase, &p).unwrap(),
        0.6
    );
}

#[test]
fn crawler_ordered_any_state_guard_and_exact_zero_stun() {
    let graph = load();
    let mut p = graph.parameters().unwrap();
    let slow = 3250495473;
    speed_writes(-1., 3., |w| p.apply(w).unwrap());
    assert_eq!(p.param("speedMultiplier"), Some(Param::Float(0.625)));
    speed_writes(0., 128., |w| p.apply(w).unwrap());
    assert_eq!(p.param("speedMultiplier"), Some(Param::Float(0.625)));
    let stun = graph.select(&p, slow, |_| false).unwrap().unwrap();
    assert!(stun.any_state);
    assert_eq!(
        stun.destination.clips(&p).unwrap(),
        [("sharedassets1.assets:1293", 1.)]
    );
    assert_eq!(stun.edge.native.duration, 0.07);
    event_writes(CrawlerEvent::HitPlayer { in_special: true }, |w| {
        p.apply(w).unwrap()
    });
    assert_eq!(p.param("HitPlayer"), Some(Param::Trigger(false)));
    event_writes(
        CrawlerEvent::Damaged {
            already_dead: false,
            in_special: false,
        },
        |w| p.apply(w).unwrap(),
    );
    event_writes(CrawlerEvent::HitPlayer { in_special: false }, |w| {
        p.apply(w).unwrap()
    });
    let attack = graph.select(&p, slow, |_| false).unwrap().unwrap();
    assert_eq!(attack.destination.full_path_hash_u32, 1130333774);
    assert_eq!(
        attack.destination.clips(&p).unwrap(),
        [("sharedassets1.assets:1288", 1.)]
    );
    event_writes(CrawlerEvent::EatPlayerAccepted, |w| p.apply(w).unwrap());
    let eat = graph.select(&p, slow, |_| false).unwrap().unwrap();
    assert_eq!(
        eat.destination.clips(&p).unwrap(),
        [("sharedassets1.assets:1292", 1.)]
    );
    for name in ["EatPlayer", "HitPlayer", "HurtEnemy"] {
        p.apply(Write::Reset(name)).unwrap();
    }
    event_writes(CrawlerEvent::DeadAccepted, |w| p.apply(w).unwrap());
    let die = graph.select(&p, slow, |_| false).unwrap().unwrap();
    assert_eq!(
        die.destination.clips(&p).unwrap(),
        [("sharedassets1.assets:1291", 1.)]
    );
    assert_eq!(p.param("stunned"), Some(Param::Bool(false)));
}
