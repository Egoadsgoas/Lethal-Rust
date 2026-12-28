use lre_original_player_animator::{
    graph::{Catalogue, Edge, Parameters},
    item_begin, item_grab_validated, ItemAnimation, LadderEvent, LayerInput, LocomotionInput,
    State, Write,
};
fn load() -> Catalogue {
    Catalogue::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../assets/original-player-animators.json"
    ))
    .unwrap()
}
fn find<'a>(edges: &'a [Edge], target: &str) -> &'a Edge {
    edges
        .iter()
        .find(|e| e.destination_state_path.as_deref() == Some(target))
        .unwrap()
}
fn condition(p: &Parameters, e: &Edge, expected: bool) {
    assert_eq!(e.conditions_pass(p).unwrap(), expected);
}
#[test]
fn original_idle_walk_sprint_sideways_and_blend() {
    let c = load();
    let controller = &c.local_controller;
    let base = controller.layer("Base Layer").unwrap();
    let idle = &base.states[base.default_state_index];
    assert_eq!(idle.full_path, "Base Layer.Idle1");
    assert_eq!(base.states.len(), 15);
    let walk = base.state("Base Layer.Walk").unwrap();
    let sprint = base.state("Base Layer.Sprint").unwrap();
    let sideways = base.state("Base Layer.WalkSideways").unwrap();
    let mut p = controller.parameters().unwrap();
    assert_eq!(idle.clips(&p).unwrap(), [("sharedassets3.assets:1323", 1.)]);
    let input = LocomotionInput {
        dt: 1. / 60.,
        move_input: [0., 1.],
        sprint: 1.,
        sprint_meter: 1.,
        ..Default::default()
    };
    let mut d = State::default();
    let e = find(&idle.outgoing_in_source_order, &walk.full_path);
    let s = find(&idle.outgoing_in_source_order, &sprint.full_path);
    condition(&p, e, false);
    condition(&p, s, false);
    d.locomotion(input, |w| p.apply(w).unwrap());
    condition(&p, e, true);
    condition(&p, s, false);
    assert!(!e.native.has_exit_time && e.native.fixed_duration);
    assert_eq!(e.native.duration, 0.1);
    assert_eq!(walk.clips(&p).unwrap(), [("sharedassets3.assets:1365", 1.)]);
    d.locomotion(input, |w| p.apply(w).unwrap());
    condition(&p, e, false);
    condition(&p, s, true);
    assert_eq!(
        sprint.clips(&p).unwrap(),
        [("sharedassets3.assets:1364", 1.)]
    );
    let t = walk.blend_trees[0].nodes[0].native.blend_1d.data.children[0];
    assert_eq!(t, 0.0015772879);
    p.apply(Write::Float("tiredAmount", (t + 1.) / 2.)).unwrap();
    let mixed = walk.clips(&p).unwrap();
    assert_eq!(mixed.len(), 2);
    assert_eq!(mixed[0].0, "sharedassets3.assets:1365");
    assert_eq!(mixed[1].0, "sharedassets3.assets:1368");
    assert!((mixed[0].1 - 0.5).abs() < 0.000001 && (mixed[1].1 - 0.5).abs() < 0.000001);
    let sideways_condition = find(&walk.outgoing_in_source_order, &sideways.full_path);
    d.locomotion(
        LocomotionInput {
            move_input: [-1., 0.],
            sprint: 0.,
            slope_modifier: -0.8,
            ..input
        },
        |w| p.apply(w).unwrap(),
    );
    condition(&p, sideways_condition, true);
    assert_eq!(
        sideways.clips(&p).unwrap(),
        [("sharedassets3.assets:1367", 1.)]
    );
    assert_eq!(
        controller.effective_state_speed(sideways, &p).unwrap(),
        -0.7
    );
}

#[test]
fn actual_ladder_and_emote_edges_and_remote_hash_mapping() {
    let c = load();
    let controller = &c.local_controller;
    let state = controller.layer("SpecialAnimations").unwrap();
    let enter = state.state("SpecialAnimations.EnterLadder").unwrap();
    let climb = state.state("SpecialAnimations.ClimbLadder").unwrap();
    let mut p = controller.parameters().unwrap();
    let mut d = State {
        emote_age: 1.,
        ..Default::default()
    };
    let e = find(&state.any_state_in_source_order, &enter.full_path);
    condition(&p, e, false);
    d.ladder(LadderEvent::Started, |w| p.apply(w).unwrap());
    condition(&p, e, true);
    assert_eq!(e.native.duration, 0.25);
    assert_eq!(
        enter.clips(&p).unwrap(),
        [("sharedassets3.assets:1318", 1.)]
    );
    let step = find(&enter.outgoing_in_source_order, &climb.full_path);
    condition(&p, step, false);
    d.ladder(LadderEvent::SnapCompleted, |w| p.apply(w).unwrap());
    condition(&p, step, true);
    assert_eq!(
        climb.clips(&p).unwrap(),
        [("sharedassets3.assets:1305", 1.)]
    );
    let (_, remote) = c
        .remote_controller
        .state_by_hash(enter.full_path_hash_u32)
        .unwrap();
    assert_ne!(enter.state_index, remote.state_index);
    assert_eq!(enter.full_path, remote.full_path);
    assert_eq!(
        remote
            .clips(&c.remote_controller.parameters().unwrap())
            .unwrap(),
        [("sharedassets3.assets:1318", 1.)]
    );
    assert!(p.apply(Write::Bool("EnterLadder", true)).is_err());
    let mut p = controller.parameters().unwrap();
    let emotes = controller.layer("EmotesNoArms").unwrap();
    assert!(
        d.perform_stock_emote(true, true, 1, LocomotionInput::default(), |w| p
            .apply(w)
            .unwrap())
    );
    let dance1 = emotes.state("EmotesNoArms.Dance1").unwrap();
    let dance2 = emotes.state("EmotesNoArms.Dance2").unwrap();
    condition(
        &p,
        find(&emotes.any_state_in_source_order, &dance1.full_path),
        true,
    );
    condition(
        &p,
        find(&emotes.any_state_in_source_order, &dance2.full_path),
        false,
    );
    assert_eq!(
        dance1.clips(&p).unwrap(),
        [("sharedassets3.assets:1352", 1.)]
    );
    d.layers(
        LayerInput {
            dt: 0.1,
            ..Default::default()
        },
        |w| p.apply(w).unwrap(),
    );
    assert_eq!(p.weight("EmotesNoArms"), Some(1.));
}
#[test]
fn grab_then_native_hold_is_driven_by_source_edge_not_clip_name() {
    let c = load();
    let controller = &c.local_controller;
    let hand = controller.layer("HoldingItemsRightHand").unwrap();
    let grab = hand
        .state("HoldingItemsRightHand.GrabOneHandedItem")
        .unwrap();
    let choose = hand
        .state("HoldingItemsRightHand.chooseHoldAnimation")
        .unwrap();
    let hold = hand
        .state("HoldingItemsRightHand.HoldOneHandedItem")
        .unwrap();
    let named = hand.state("HoldingItemsRightHand.HoldFlashlight").unwrap();
    let mut p = controller.parameters().unwrap();
    let e = find(
        &hand.states[hand.default_state_index].outgoing_in_source_order,
        &grab.full_path,
    );
    condition(&p, e, false);
    item_begin(ItemAnimation::default(), |w| p.apply(w).unwrap());
    condition(&p, e, true);
    assert_eq!(e.native.duration, 0.02);
    assert_eq!(grab.clips(&p).unwrap(), [("sharedassets3.assets:1324", 1.)]);
    let wait = find(&grab.outgoing_in_source_order, &choose.full_path);
    condition(&p, wait, false);
    item_grab_validated(|w| p.apply(w).unwrap());
    condition(&p, wait, true);
    assert!(wait.native.has_exit_time);
    assert_eq!(wait.native.exit_time, 0.48275858);
    condition(
        &p,
        find(&choose.outgoing_in_source_order, &hold.full_path),
        true,
    );
    assert!(!choose
        .outgoing_in_source_order
        .iter()
        .any(|e| e.destination_state_path.as_deref() == Some(&named.full_path)));
    assert_eq!(hold.clips(&p).unwrap(), [("sharedassets3.assets:1332", 1.)]);
    assert_eq!(
        named.clips(&p).unwrap(),
        [("sharedassets3.assets:1328", 1.)]
    );
}
