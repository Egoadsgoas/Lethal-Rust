use lre_original_player_animator::{
    graph::{Catalogue, Param},
    item_begin, item_equip_slot,
    playback::{LayerSample, Playback, Pose},
    ItemAnimation, LadderEvent, LayerInput, LocomotionInput, State, Write,
};
fn load() -> Catalogue {
    Catalogue::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../assets/original-player-animators.json"
    ))
    .unwrap()
}
fn layer<'a>(frames: &'a [LayerSample], key: &str) -> &'a Pose {
    &frames
        .iter()
        .find(|f| f.source_layer_name == key)
        .unwrap()
        .pose
}
fn tail(p: &Pose) -> (&str, u32, &str) {
    let s = match p {
        Pose::State(s) => s,
        Pose::Fade { to, .. } => to,
    };
    (
        s.full_path.as_str(),
        s.full_path_hash,
        s.clips.first().map_or("", |c| c.source_id.as_str()),
    )
}
fn frames(p: &mut Playback<'_>, n: usize) -> Vec<LayerSample> {
    let mut out = p.sample().unwrap();
    for _ in 0..n {
        out = p.step(1. / 60.).unwrap();
    }
    out
}
#[test]
fn original_walk_sprint_early_interrupt_and_freeze_source_pose() {
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    let mut managed = State::default();
    let sprint = LocomotionInput {
        dt: 1. / 60.,
        move_input: [0., 1.],
        sprint: 1.,
        sprint_meter: 1.,
        ..Default::default()
    };
    assert_eq!(
        tail(layer(&p.sample().unwrap(), "Base Layer")),
        ("Base Layer.Idle1", 2857389935, "sharedassets3.assets:1323")
    );
    managed.locomotion(sprint, |w| p.apply(w).unwrap());
    let first = frames(&mut p, 1);
    let walk = layer(&first, "Base Layer");
    assert_eq!(
        tail(walk),
        ("Base Layer.Walk", 81563449, "sharedassets3.assets:1365")
    );
    let Pose::Fade {
        progress,
        source_frozen,
        ..
    } = walk
    else {
        panic!("missing stock walk blend")
    };
    assert!(!source_frozen && (*progress - 1. / 6.).abs() < 1e-6);
    managed.locomotion(sprint, |w| p.apply(w).unwrap());
    let second = frames(&mut p, 1);
    let run = layer(&second, "Base Layer");
    assert_eq!(
        tail(run),
        ("Base Layer.Sprint", 3944742594, "sharedassets3.assets:1364")
    );
    let Pose::Fade {
        from,
        progress,
        source_frozen,
        ..
    } = run
    else {
        panic!("missing destination-state interruption")
    };
    assert!(*source_frozen && (*progress - 1. / 6.).abs() < 1e-6);
    assert_eq!(&**from, walk);
    assert!(matches!(
        layer(&frames(&mut p, 6), "Base Layer"),
        Pose::State(_)
    ));
    managed.locomotion(
        LocomotionInput {
            move_input: [0., 0.],
            ..sprint
        },
        |w| p.apply(w).unwrap(),
    );
    assert_eq!(
        tail(layer(&frames(&mut p, 7), "Base Layer")).0,
        "Base Layer.Idle1"
    );
}
#[test]
fn source_ladder_trigger_dance_priority_and_clip_clock() {
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    let mut d = State {
        emote_age: 1.,
        ..Default::default()
    };
    assert!(
        d.perform_stock_emote(true, true, 1, LocomotionInput::default(), |w| p
            .apply(w)
            .unwrap())
    );
    d.layers(
        LayerInput {
            dt: 0.1,
            ..Default::default()
        },
        |w| p.apply(w).unwrap(),
    );
    let f = frames(&mut p, 8);
    assert_eq!(
        tail(layer(&f, "EmotesNoArms")),
        (
            "EmotesNoArms.Dance1",
            3832310346,
            "sharedassets3.assets:1352"
        )
    );
    assert_eq!(
        f.iter()
            .find(|l| l.source_layer_name == "EmotesNoArms")
            .unwrap()
            .weight,
        1.
    );
    d.ladder(LadderEvent::Started, |w| p.apply(w).unwrap());
    // Deliberately simultaneous valid AnyState candidates; original EnterLadder is ordered first.
    p.apply(Write::Trigger("SA_PullLever")).unwrap();
    let f = frames(&mut p, 1);
    assert_eq!(
        tail(layer(&f, "SpecialAnimations")),
        (
            "SpecialAnimations.EnterLadder",
            1998380945,
            "sharedassets3.assets:1318"
        )
    );
    assert_eq!(p.params().param("EnterLadder"), Some(Param::Trigger(false)));
    assert_eq!(p.params().param("SA_PullLever"), Some(Param::Trigger(true)));
    // Not otherwise requested by real lever input; clear it just for separate pure ladder timing.
    p.apply(Write::Reset("SA_PullLever")).unwrap();
    frames(&mut p, 29);
    d.ladder(LadderEvent::SnapCompleted, |w| p.apply(w).unwrap());
    let f = frames(&mut p, 1);
    let Pose::Fade { to, progress, .. } = layer(&f, "SpecialAnimations") else {
        panic!("missing original climb transition");
    };
    assert_eq!(to.clips[0].source_id, "sharedassets3.assets:1305");
    assert!(
        (to.normalized_time - 2. / 60.).abs() < 1e-7,
        "native ClimbLadder layer speed is 2x"
    );
    assert!((*progress - (1. / 60.) / 0.06820178).abs() < 1e-6);
    frames(&mut p, 5);
    d.ladder(LadderEvent::ExitStarted, |w| p.apply(w).unwrap());
    assert_eq!(
        tail(layer(&frames(&mut p, 10), "SpecialAnimations")).0,
        "SpecialAnimations.New State"
    );
}
#[test]
fn actual_grab_handoff_has_authored_normalized_exit_then_fixed_duration_hold() {
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    item_begin(ItemAnimation::default(), |w| p.apply(w).unwrap());
    let f = frames(&mut p, 1);
    assert_eq!(
        tail(layer(&f, "HoldingItemsRightHand")).2,
        "sharedassets3.assets:1324"
    );
    // Authenticated source GrabObjectClientRpc→SwitchToItemSlot. Earlier placement
    // remains distinct from the original one's later coroutine validated write.
    item_equip_slot(None, Some(ItemAnimation::default()), |w| {
        p.apply(w).unwrap()
    });
    let f = frames(&mut p, 12);
    assert_eq!(
        tail(layer(&f, "HoldingItemsRightHand")).0,
        "HoldingItemsRightHand.GrabOneHandedItem"
    );
    let f = frames(&mut p, 1);
    assert_eq!(
        tail(layer(&f, "HoldingItemsRightHand")).0,
        "HoldingItemsRightHand.chooseHoldAnimation"
    );
    let f = frames(&mut p, 12);
    assert_eq!(
        tail(layer(&f, "HoldingItemsRightHand")).0,
        "HoldingItemsRightHand.HoldOneHandedItem"
    );
    assert_eq!(
        tail(layer(&f, "HoldingItemsRightHand")).2,
        "sharedassets3.assets:1332"
    );
    assert!(matches!(layer(&f, "HoldingItemsRightHand"), Pose::State(_)));
}
#[test]
fn validated_grab_then_physical_discard_and_reacquire_keeps_original_throw_curve() {
    let c=load();let mut p=Playback::new(&c).unwrap();let item=ItemAnimation::default();
    for _ in 0..2 {
      item_begin(item,|w|p.apply(w).unwrap());item_equip_slot(None,Some(item),|w|p.apply(w).unwrap());
      assert_eq!(tail(layer(&frames(&mut p,1),"HoldingItemsRightHand")).2,"sharedassets3.assets:1324");
      assert_eq!(tail(layer(&frames(&mut p,40),"HoldingItemsRightHand")).2,"sharedassets3.assets:1332");
      for w in [Write::Bool("Grab",false),Write::Bool("cancelHolding",true),Write::Trigger("Throw")]{p.apply(w).unwrap();}
      let next=frames(&mut p,1);
      assert_eq!(tail(layer(&next,"HoldingItemsRightHand")).2,"sharedassets3.assets:1347");
      assert_eq!(tail(layer(&frames(&mut p,60),"HoldingItemsRightHand")).0,"HoldingItemsRightHand.New State 0");
    }
}
#[test]
fn loop_reverse_stops_and_unsupported_transition_rolls_back() {
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    p.apply(Write::Bool("Walking", true)).unwrap();
    p.apply(Write::Float("animationSpeed", -1.)).unwrap();
    let f = frames(&mut p, 7);
    let Pose::State(s) = layer(&f, "Base Layer") else {
        panic!("unexpected phase not settled")
    };
    assert!(s.normalized_time < 0.);
    assert!((s.clips[0].time_seconds - (1. - 7. / 60.)).abs() < 1e-6);
    p.apply(Write::Float("animationSpeed", 0.)).unwrap();
    let before = p.sample().unwrap();
    assert_eq!(frames(&mut p, 8), before);
    p.apply(Write::Bool("Limp", true)).unwrap();
    let original = p.sample().unwrap();
    assert!(p
        .step(1. / 60.)
        .unwrap_err()
        .contains("validated playback scope: Base Layer.LimpWalk"));
    assert_eq!(p.sample().unwrap(), original);
    assert_eq!(p.params().param("Limp"), Some(Param::Bool(true)));
    assert!(p.step(1.).is_err());
}

#[test]
fn original_jump_landing_offset_and_capsule_events_not_clip_timer() {
    use lre_original_player_animator::movement_edges::{jump_animation, JumpAnimationEvent};
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    jump_animation(JumpAnimationEvent::AcceptedCoroutineStart, |w| {
        p.apply(w).unwrap()
    });
    assert_eq!(
        tail(layer(&frames(&mut p, 10), "Base Layer")).2,
        "sharedassets3.assets:1348"
    );
    // Clip end alone never clears Jumping. The coroutine waits for actual floor.
    let f = frames(&mut p, 52);
    let Pose::State(s) = layer(&f, "Base Layer") else {
        panic!("jump did not settle")
    };
    assert!(s.normalized_time > 1.0 && (s.clips[0].time_seconds - 0.8666667).abs() < 1e-6);
    jump_animation(JumpAnimationEvent::CoroutineObservedLanding, |w| {
        p.apply(w).unwrap()
    });
    let f = frames(&mut p, 1);
    let Pose::Fade { to, progress, .. } = layer(&f, "Base Layer") else {
        panic!("landing no transition")
    };
    assert_eq!(to.clips[0].source_id, "sharedassets3.assets:1349");
    assert!((*progress - (1. / 60.) / 0.02000001).abs() < 1e-6);
    let f = frames(&mut p, 8);
    let Pose::Fade { to, .. } = layer(&f, "Base Layer") else {
        panic!("landing no authored return")
    };
    assert_eq!(to.full_path, "Base Layer.Idle1");
    assert!(to.normalized_time >= 0.048302866);
    let f = frames(&mut p, 12);
    assert_eq!(tail(layer(&f, "Base Layer")).0, "Base Layer.Idle1");
}

#[test]
fn original_crouch_trigger_switches_both_poses_and_respects_ceiling() {
    use lre_original_player_animator::movement_edges::CrouchInput;
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    let mut d = State::default();
    let control = CrouchInput {
        performed: true,
        locally_authorized: true,
        grounded: true,
        ..Default::default()
    };
    assert!(d.crouch_performed(control, |w| p.apply(w).unwrap()));
    let f = frames(&mut p, 1);
    assert_eq!(tail(layer(&f, "Base Layer")).2, "sharedassets3.assets:1315");
    assert_eq!(
        p.params().param("startCrouching"),
        Some(Param::Trigger(false))
    );
    let f = frames(&mut p, 18);
    assert_eq!(tail(layer(&f, "Base Layer")).2, "sharedassets3.assets:1316");
    assert!(!d.crouch_performed(
        CrouchInput {
            ceiling_blocks: true,
            ..control
        },
        |w| p.apply(w).unwrap()
    ));
    let input = LocomotionInput {
        dt: 1. / 60.,
        move_input: [0., 1.],
        ..Default::default()
    };
    d.locomotion(input, |w| p.apply(w).unwrap());
    assert_eq!(
        tail(layer(&frames(&mut p, 12), "Base Layer")).2,
        "sharedassets3.assets:1317"
    );
    assert!(d.crouch_performed(control, |w| p.apply(w).unwrap()));
    assert_eq!(
        tail(layer(&frames(&mut p, 14), "Base Layer")).2,
        "sharedassets3.assets:1365"
    );
}

#[test]
fn original_airborne_flag_gates_and_landing_prioritize_actual_floor() {
    use lre_original_player_animator::movement_edges::PostMove;
    let c = load();
    let mut p = Playback::new(&c).unwrap();
    let mut d = State::default();
    let rising = PostMove {
        grounded: false,
        fall_value: -36.,
        ..Default::default()
    };
    assert!(
        d.after_character_move(rising, |w| p.apply(w).unwrap())
            .entered_air_without_jump
    );
    assert_eq!(
        tail(layer(&frames(&mut p, 1), "Base Layer")).0,
        "Base Layer.Idle1"
    );
    let airborne = PostMove {
        falling_without_jump: true,
        ..rising
    };
    d.after_character_move(
        PostMove {
            fall_value: -20.,
            ..airborne
        },
        |w| p.apply(w).unwrap(),
    );
    assert_eq!(
        tail(layer(&frames(&mut p, 1), "Base Layer")).0,
        "Base Layer.Idle1"
    );
    d.after_character_move(
        PostMove {
            fall_value: -20.000002,
            ..airborne
        },
        |w| p.apply(w).unwrap(),
    );
    assert_eq!(
        tail(layer(&frames(&mut p, 16), "Base Layer")).2,
        "sharedassets3.assets:1319"
    );
    let accepted = d.after_character_move(
        PostMove {
            grounded: true,
            fall_value: -12.,
            ..airborne
        },
        |w| p.apply(w).unwrap(),
    );
    assert!(accepted.ordinary_landing && !accepted.falling_without_jump);
    assert_eq!(
        tail(layer(&frames(&mut p, 1), "Base Layer")).2,
        "sharedassets3.assets:1349"
    );
    assert_eq!(
        p.params().param("ShortFallLanding"),
        Some(Param::Trigger(false))
    );
    assert_eq!(p.params().param("FallNoJump"), Some(Param::Bool(false)));
}
