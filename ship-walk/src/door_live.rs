//! Single source clock drives both logical clip events and Rapier. Renderer must read the
//! applied collision frame; never sample a second animator/timer for these three parts.
use super::{check, CollisionFilter, Path, ShipCollision, TriggerPolicy, Vec3, F};
use lre_original_interactions::{
    assets::{AnimationClip, DoorAssets},
    door::{Door, ShipDoorState},
    trigger::{Actor, Interaction, Trigger},
};
use lre_original_physics::door::{DoorCollisionFrame, HangarDoorAnimation};

const OPEN: &str = "ShipDoorOpen";
const CLOSE: &str = "ShipDoorClose";

// Scene level3: actual unique collider, GameObject, and enabled InteractTrigger.
// AnimatedObjectTrigger non-bool path sends UpdateAnimTriggerServerRpc. Its ClientRpc
// invokes onTriggerBool(false), but Unity's persistent Bool listener (mode=6) passes
// this fixed value instead. :6921→true for :6878; :7370/:7376→false for :6893/:6894.
const BUTTONS: [(&str, &str, &str, bool, bool); 3] = [
    ("level3:4207", "level3:33", "level3:6878", true, true),
    ("level3:4286", "level3:813", "level3:6893", false, false),
    ("level3:4289", "level3:822", "level3:6894", false, true),
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct DoorButtonRay {
    pub eye: Vec3,
    pub forward: Vec3,
    pub grab_distance: f32,
    pub interact_mask: u32,
    // These are the already evaluated PlayerControllerB.Interact_performed outer gates.
    pub controller_allows_interact: bool,
    pub actor: Actor,
    pub holding_object: bool,
    pub two_handed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct DoorButtonHint {
    pub collider: &'static str,
    pub original_trigger: &'static str,
    pub original_hover: &'static str,
    pub closes: bool,
}

#[derive(Debug)]
pub(crate) struct DoorButtonDelivery {
    button: usize,
}
impl DoorButtonDelivery {
    #[allow(dead_code)]
    pub(crate) fn original_trigger(&self) -> &'static str {
        BUTTONS[self.button].2
    }
}

fn original_button_trigger(two_handed: bool) -> Trigger {
    // All three original button components are active, interactable, non-hold,
    // non-ladder, no random gate, cooldown enabled at 0.5s, one hand allowed.
    let mut t = Trigger {
        interactable: true,
        one_handed_item_allowed: true,
        two_handed_item_allowed: two_handed,
        hold_interaction: false,
        time_to_hold: 0.5,
        time_to_hold_speed_multiplier: 1.0,
        held: false,
        trigger_once: false,
        has_triggered: false,
        cooldown_enabled: true,
        cooldown_time: 0.5,
        cooldown: 0.0,
        random_gate: false,
        random_chance: 0,
        playing_special_animation: false,
        allow_use_while_in_animation: false,
        special_character_animation: false,
        is_ladder: false,
        using_ladder: false,
    };
    t.on_enable();
    t
}

pub(crate) struct LiveDoor {
    source: DoorAssets,
    curves: HangarDoorAnimation,
    ship: ShipDoorState,
    active: Option<(&'static str, f64)>,
    hydraulics: Door,
    buttons: [Trigger; 3],
    frame: Option<DoorCollisionFrame>,
}

impl LiveDoor {
    pub(crate) fn load(original_assets: &Path) -> F<Self> {
        let source = DoorAssets::load(&original_assets.join("original-ship-door.json"))?;
        let curves =
            HangarDoorAnimation::load(original_assets.join("original-ship-door-curves.json"))?;
        check(
            source.id == "level3:6999"
                && source.animator.id == "level3:4510"
                && source.animator.controller_id == "sharedassets3.assets:1844",
            "HangarShipDoor original controller binding differs",
        )?;
        for (name, id, event, closed) in [
            (OPEN, "sharedassets3.assets:1272", "SetDoorOpen", false),
            (CLOSE, "sharedassets3.assets:1271", "SetDoorClosed", true),
        ] {
            let clip = source
                .animator
                .clips
                .iter()
                .find(|c| c.fields.name == name && c.id == id)
                .ok_or("missing bound original hangar door clip")?;
            let range = (clip.fields.start as f64, clip.fields.end as f64);
            check(
                curves.clip_range(name) == Some(range),
                "curve range differs from bound original clip",
            )?;
            let changes = clip
                .door_changes_between(f32::NEG_INFINITY, clip.fields.end)
                .collect::<Vec<_>>();
            check(
                changes.len() == 1
                    && changes[0].1 == closed
                    && clip.fields.events.iter().any(|e| e.function == event),
                "unexpected authored logical door event",
            )?;
        }
        let hydraulics = source.create_state()?;
        Ok(Self {
            source,
            curves,
            // StartOfRound's managed initializer is explicitly hangarDoorsClosed = true.
            ship: ShipDoorState {
                landed: false,
                logically_closed: true,
            },
            active: None,
            hydraulics,
            buttons: BUTTONS.map(|b| original_button_trigger(b.4)),
            frame: None,
        })
    }

    fn source_clip(&self, name: &str) -> &AnimationClip {
        self.source
            .animator
            .clips
            .iter()
            .find(|c| c.fields.name == name)
            .expect("validated clip")
    }

    /// The supplied game event must be the actual openingDoorsSequence SetBool after
    /// OpenShip, a frame, and the 0.2 / 0.05 / 0.8 authored waits. This is not a button.
    pub(crate) fn open_from_landing(&mut self, world: &mut ShipCollision) -> F<()> {
        self.begin_settled_clip(false, world).map(|_| ())
    }

    /// Source StartOfRound.ShipHasLeft issues Closed=true and disables buttons.
    #[cfg(feature = "live-return")]
    pub(crate) fn close_from_departure(&mut self, world: &mut ShipCollision) -> F<()> {
        check(
            self.active.is_none_or(|(name, _)| name == CLOSE),
            "unsupported stock Animator interruption while the hatch is opening",
        )?;
        self.begin_settled_clip(true, world)?;
        self.set_buttons_enabled(false);
        Ok(())
    }

    fn begin_settled_clip(&mut self, closed: bool, world: &mut ShipCollision) -> F<bool> {
        // Verified subset only: do not skip into a guessed halfway pose to emulate an interruption.
        if self.active.is_some() || self.ship.logically_closed == closed {
            return Ok(false);
        }
        let name = if closed { CLOSE } else { OPEN };
        let clip = self.source_clip(name);
        let start = clip.fields.start as f64;
        let changes = clip
            .door_changes_between(f32::NEG_INFINITY, start as f32)
            .map(|(_, c)| c)
            .collect::<Vec<_>>();
        let frame = world.apply_hangar_door_clip(&self.curves, name, start)?;
        for closed in changes {
            self.ship.set_closed(closed);
        }
        self.active = Some((name, start));
        self.frame = Some(frame);
        Ok(true)
    }

    /// Called once per game tick, before any movement queries using this collision world.
    /// A zero-delta idle call installs the initial closed authored pose once.
    pub(crate) fn advance(&mut self, dt: f32, world: &mut ShipCollision) -> F<()> {
        check(
            dt.is_finite() && (0.0..=0.25).contains(&dt),
            "invalid original door timeline delta",
        )?;
        for t in &mut self.buttons {
            t.update_cooldown(dt);
        }
        let Some((name, before)) = self.active else {
            if self.frame.is_none() {
                let at = self.source_clip(CLOSE).fields.end as f64;
                self.frame = Some(world.apply_hangar_door_clip(&self.curves, CLOSE, at)?);
            }
            return Ok(());
        };
        let clip = self.source_clip(name);
        let end = clip.fields.end as f64;
        let after = (before + dt as f64).min(end);
        if after == before {
            return Ok(());
        }
        let changes = clip
            .door_changes_between(before as f32, after as f32)
            .map(|(_, c)| c)
            .collect::<Vec<_>>();
        let frame = world.apply_hangar_door_clip(&self.curves, name, after)?;
        for closed in changes {
            self.ship.set_closed(closed);
        }
        self.active = (after < end).then_some((name, after));
        self.frame = Some(frame);
        Ok(())
    }

    /// Source StartOfRound calls SetDoorButtonsEnabled at the original 0.2s wait
    /// checkpoint, separately from its later OpenShip/Closed=false/callback.
    #[allow(dead_code)]
    pub(crate) fn set_buttons_enabled(&mut self, enabled: bool) {
        self.hydraulics.set_buttons_enabled(enabled);
    }

    fn pick_button(ray: DoorButtonRay, world: &ShipCollision) -> F<Option<usize>> {
        if !ray.controller_allows_interact {
            return Ok(None);
        }
        let hit = world.raycast(
            ray.eye,
            ray.forward,
            ray.grab_distance,
            CollisionFilter {
                layer_mask: ray.interact_mask,
                triggers: TriggerPolicy::Include,
                ..Default::default()
            },
        )?;
        let Some(hit) = hit else { return Ok(None) };
        Ok(BUTTONS.iter().position(|b| {
            b.0 == hit.source.collider_id
                && b.1 == hit.source.game_object_id
                && hit.source.layer == 9
        }))
    }

    /// The exact authored hover text is in original_hover. The windowed port can
    /// adapt LMB to its local binding E separately. No inactive/transition button
    /// advertises motion the current verified backend cannot apply.
    #[allow(dead_code)]
    pub(crate) fn button_hint(
        &self,
        ray: DoorButtonRay,
        world: &ShipCollision,
    ) -> F<Option<DoorButtonHint>> {
        let Some(button) = Self::pick_button(ray, world)? else {
            return Ok(None);
        };
        let (collider, _, original_trigger, closes, _) = BUTTONS[button];
        let mut probe = self.buttons[button];
        if button == 0 {
            probe.interactable = self.hydraulics.trigger_interactable;
        }
        if self.active.is_some()
            || self.ship.logically_closed == closes
            || self.hydraulics.play_door_animation(closes).is_none()
            || (ray.holding_object && !probe.one_handed_item_allowed)
            || (ray.two_handed && !probe.two_handed_item_allowed)
            || probe.interact(ray.actor, 0) != Interaction::Invoke
        {
            return Ok(None);
        }
        let original_hover = match button {
            0 => "Close door : [LMB]",
            1 => "Turn on/off : [LMB]",
            _ => "Open door : [LMB]",
        };
        Ok(Some(DoorButtonHint {
            collider,
            original_trigger,
            original_hover,
            closes,
        }))
    }

    /// The actual original pick ray must hit the closest authored button collider (no
    /// only_source filter, enlarged range, or behind-obstruction hits).
    #[allow(dead_code)]
    pub(crate) fn press_button(
        &mut self,
        ray: DoorButtonRay,
        world: &ShipCollision,
    ) -> F<Option<DoorButtonDelivery>> {
        let Some(button) = Self::pick_button(ray, world)? else {
            return Ok(None);
        };
        let bound = BUTTONS[button];
        let t = &mut self.buttons[button];
        if (ray.holding_object && !t.one_handed_item_allowed) || (ray.two_handed && !bound.4) {
            return Ok(None);
        }
        // Original HangarShipDoor overheat/recovery changes only its primary trigger link.
        if button == 0 {
            t.interactable = self.hydraulics.trigger_interactable;
        }
        if t.interact(ray.actor, 0) != Interaction::Invoke {
            return Ok(None);
        }
        Ok(Some(DoorButtonDelivery { button }))
    }

    /// Local authority should call only on the confirmed non-bool AnimatedObjectTrigger
    /// ClientRpc-equivalent delivery. Pressing the button itself changes no door shape.
    #[allow(dead_code)]
    pub(crate) fn deliver_button(
        &mut self,
        delivery: DoorButtonDelivery,
        world: &mut ShipCollision,
    ) -> F<bool> {
        let closed = BUTTONS[delivery.button].3;
        let Some(allowed) = self.hydraulics.play_door_animation(closed) else {
            return Ok(false);
        };
        self.begin_settled_clip(allowed, world)
    }

    /// Last successfully applied Rapier frame, suitable for identical render matrices.
    pub(crate) fn frame(&self) -> Option<&DoorCollisionFrame> {
        self.frame.as_ref()
    }

    /// Authored SetDoorOpen event, deliberately earlier than full physical clearance.
    pub(crate) fn logically_open(&self) -> bool {
        !self.ship.logically_closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lre_original_physics::{CollisionFilter, TriggerPolicy, Vec3};
    const ORIGIN: Vec3 = [-4.9, 1.9, -14.2];
    const FORWARD: Vec3 = [-1.0, 0.0, 0.0];
    const RANGE: f32 = 1.9;

    fn start() -> (LiveDoor, ShipCollision) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        (
            LiveDoor::load(&dir).unwrap(),
            ShipCollision::load(dir.join("ship-collision-fixture/manifest.json")).unwrap(),
        )
    }
    fn filter(w: &ShipCollision) -> CollisionFilter<'static> {
        let player = w.original_player_capsule("level3:4687").unwrap();
        w.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)
            .unwrap()
    }
    fn is_body_blocked(w: &ShipCollision) -> bool {
        let cap = w.original_player_capsule("level3:4687").unwrap().dimensions;
        w.sweep_capsule(ORIGIN, cap, FORWARD, RANGE, filter(w))
            .unwrap()
            .is_some()
    }
    fn frame_matches_world(d: &LiveDoor, w: &ShipCollision) {
        let f = d.frame().unwrap();
        assert_eq!(f.poses.len(), 3);
        for p in &f.poses {
            assert_eq!(p.world_bounds, w.world_bounds(p.collider_id).unwrap());
            assert!(p.unity_world.iter().flatten().all(|n| n.is_finite()));
        }
    }

    #[test]
    fn original_landing_callback_opens_the_same_saved_rapier_and_render_pose() {
        let (mut d, mut w) = start();
        d.advance(0., &mut w).unwrap();
        assert!(!d.logically_open() && is_body_blocked(&w));
        assert_eq!(d.frame().unwrap().source_clip, "sharedassets3.assets:1271");
        frame_matches_world(&d, &w);

        d.open_from_landing(&mut w).unwrap();
        assert!(!d.logically_open() && is_body_blocked(&w));
        assert_eq!(d.frame().unwrap().source_clip, "sharedassets3.assets:1272");
        assert_eq!(d.frame().unwrap().sampled_seconds, 0.);
        d.advance(1. / 60., &mut w).unwrap();
        assert!(!d.logically_open());
        d.advance(1. / 60., &mut w).unwrap();
        assert!(d.logically_open() && is_body_blocked(&w));
        let visual_at_event = d.frame().unwrap().poses[1].unity_world;
        frame_matches_world(&d, &w);
        for _ in 0..45 {
            d.advance(1. / 60., &mut w).unwrap();
            frame_matches_world(&d, &w);
        }
        assert!(!is_body_blocked(&w));
        assert!(w
            .raycast(ORIGIN, FORWARD, RANGE, filter(&w))
            .unwrap()
            .is_none());
        let end = d.frame().unwrap();
        assert_ne!(visual_at_event, end.poses[1].unity_world);
        assert_eq!(end.sampled_seconds, d.curves.clip_range(OPEN).unwrap().1);
        let time = end.sampled_seconds;
        d.advance(0.25, &mut w).unwrap();
        d.open_from_landing(&mut w).unwrap();
        assert_eq!(d.frame().unwrap().sampled_seconds, time);
        frame_matches_world(&d, &w);
    }

    #[test]
    fn invalid_dt_and_repeat_landing_do_not_move_or_restart_door() {
        let (mut d, mut w) = start();
        d.advance(0., &mut w).unwrap();
        let initial = d.frame().unwrap().poses[1].unity_world;
        assert!(d.advance(f32::NAN, &mut w).is_err());
        assert_eq!(d.frame().unwrap().poses[1].unity_world, initial);
        d.open_from_landing(&mut w).unwrap();
        d.advance(0.1, &mut w).unwrap();
        let before = d.frame().unwrap().sampled_seconds;
        d.open_from_landing(&mut w).unwrap();
        assert_eq!(d.frame().unwrap().sampled_seconds, before);
        frame_matches_world(&d, &w);
    }

    #[test]
    fn original_walk_ray_press_and_delivery_are_distinct_then_restore_door_collision() -> F<()> {
        use crate::{source::Source, sub, xy, Walk};
        use std::sync::Arc;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut walk = Walk::new(Arc::new(Source::load(&root)?))?;
        let mut d = LiveDoor::load(&root.join("assets"))?;
        let close_point = walk
            .s
            .world
            .source("level3:4207")
            .unwrap()
            .0
            .box_center()
            .unwrap();
        let open_point = walk
            .s
            .world
            .source("level3:4289")
            .unwrap()
            .0
            .box_center()
            .unwrap();
        let build_ray = |walk: &Walk, aim: Vec3| DoorButtonRay {
            eye: walk.eye(),
            forward: sub(aim, walk.eye()),
            grab_distance: walk.s.grab_distance,
            interact_mask: walk.s.interact_mask,
            controller_allows_interact: true,
            actor: Actor::default(),
            holding_object: false,
            two_handed: false,
        };
        let matching = |walk: &Walk, ray: DoorButtonRay, id: &str| {
            walk.s
                .world
                .raycast(
                    ray.eye,
                    ray.forward,
                    ray.grab_distance,
                    CollisionFilter {
                        layer_mask: ray.interact_mask,
                        triggers: TriggerPolicy::Include,
                        ..Default::default()
                    },
                )
                .unwrap()
                .is_some_and(|h| h.source.collider_id == id)
        };
        fn world(w: &mut Walk) -> &mut ShipCollision {
            &mut Arc::get_mut(&mut w.s)
                .expect("single live fixture owner")
                .world
        }
        // Walk from the actual original spawn using the existing capsule and per-tick steps.
        for _ in 0..12 {
            walk.tick([0.; 3])?;
        }
        let start = walk.center;
        for _ in 0..260 {
            if matching(&walk, build_ray(&walk, close_point), "level3:4207") {
                break;
            }
            let travel = xy(sub(close_point, walk.center))?;
            walk.tick(travel)?;
        }
        assert_ne!(walk.center, start);
        let close = build_ray(&walk, close_point);
        let open = build_ray(&walk, open_point);
        assert!(
            matching(&walk, close, "level3:4207"),
            "true close ray @ {:?}, nearer obstruction {:?}",
            walk.eye(),
            walk.wall
        );
        assert!(
            matching(&walk, open, "level3:4289"),
            "true open ray @ {:?}",
            walk.eye()
        );
        assert_eq!(walk.s.grab_distance, 3.);
        let actual_eye = walk.eye();

        d.advance(0., world(&mut walk))?;
        d.open_from_landing(world(&mut walk))?;
        for _ in 0..4 {
            d.advance(0.25, world(&mut walk))?;
        }
        assert!(d.logically_open() && !is_body_blocked(&walk.s.world));
        let miss = DoorButtonRay {
            forward: close.forward.map(|v| -v),
            ..close
        };
        assert!(d.press_button(miss, &walk.s.world)?.is_none());
        let t = d
            .press_button(close, &walk.s.world)?
            .expect("selected original button");
        assert_eq!(t.original_trigger(), "level3:6878");
        assert!(
            !d.deliver_button(t, world(&mut walk))?,
            "buttons not yet enabled"
        );
        assert!(d.logically_open());
        d.set_buttons_enabled(true);
        assert!(
            d.press_button(close, &walk.s.world)?.is_none(),
            "source 0.5s button cooldown"
        );
        for _ in 0..3 {
            d.advance(0.25, world(&mut walk))?;
        }
        let hint = d
            .button_hint(close, &walk.s.world)?
            .expect("visible ready original button");
        assert_eq!(
            (hint.collider, hint.original_trigger, hint.original_hover),
            ("level3:4207", "level3:6878", "Close door : [LMB]")
        );
        let selected = d
            .press_button(close, &walk.s.world)?
            .expect("active original close button");
        assert_eq!(selected.original_trigger(), "level3:6878");
        assert!(
            d.logically_open() && !is_body_blocked(&walk.s.world),
            "press alone changes no door shape"
        );
        assert!(d.deliver_button(selected, world(&mut walk))?);
        assert_eq!(d.frame().unwrap().source_clip, "sharedassets3.assets:1271");
        d.advance(0.25, world(&mut walk))?;
        d.advance(0.25, world(&mut walk))?;
        assert!(
            d.logically_open(),
            "authoritative SetDoorClosed occurs at 0.75 seconds"
        );
        d.advance(0.25, world(&mut walk))?;
        assert!(!d.logically_open());
        d.advance(0.25, world(&mut walk))?;
        assert!(is_body_blocked(&walk.s.world));
        frame_matches_world(&d, &walk.s.world);

        let selected = d
            .press_button(open, &walk.s.world)?
            .expect("active original open button");
        assert_eq!(selected.original_trigger(), "level3:6894");
        assert!(
            is_body_blocked(&walk.s.world),
            "press alone does not open doors"
        );
        assert!(d.deliver_button(selected, world(&mut walk))?);
        for _ in 0..3 {
            d.advance(0.25, world(&mut walk))?;
        }
        assert!(d.logically_open() && !is_body_blocked(&walk.s.world));
        frame_matches_world(&d, &walk.s.world);
        assert_eq!(
            actual_eye,
            walk.eye(),
            "door operation must not move the camera/capsule"
        );
        Ok(())
    }
}
