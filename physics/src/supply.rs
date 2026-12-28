//! Atomic application of the five verified original ItemShip BoxCollider poses in scene level4.
use super::{affine, box_builder, xyz, CollisionError, ShipCollision};
use std::collections::BTreeSet;

const ITEM_SHIP_BOXES: [(&str, &str, &str, u8, bool); 5] = [
    ("level4:4380", "level4:1466", "level4:108", 8, false),
    ("level4:4590", "level4:1963", "level4:605", 0, true),
    ("level4:4612", "level4:2011", "level4:653", 9, false),
    ("level4:4785", "level4:2151", "level4:827", 8, false),
    ("level4:4786", "level4:2151", "level4:827", 8, false),
];
#[derive(Clone, Copy, Debug)]
pub struct ItemShipBoxPose {
    pub collider_id: &'static str,
    pub transform_id: &'static str,
    pub unity_world: [[f64; 4]; 4],
    pub active: bool,
}
impl ShipCollision {
    /// Apply one already-verified clip sample. All checks precede any mutation.
    /// Source definitions stay immutable; activeSelf affects native query/collision availability
    /// via Rapier's enabled bit, not by modifying extracted metadata.
    pub fn apply_item_ship_world_poses(
        &mut self,
        poses: &[ItemShipBoxPose],
    ) -> Result<(), CollisionError> {
        fn invalid(m: impl Into<String>) -> CollisionError {
            CollisionError::new(m)
        }
        if self.source_scene != "level4"
            || self.scene_name != "Assets/Scenes/Level1Experimentation.unity"
            || poses.len() != ITEM_SHIP_BOXES.len()
        {
            return Err(invalid(
                "wrong original scene or number of ItemShip physical poses",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut updates = Vec::with_capacity(poses.len());
        for p in poses {
            let &(_, tr, object, layer, trigger) = ITEM_SHIP_BOXES
                .iter()
                .find(|r| r.0 == p.collider_id)
                .ok_or_else(|| invalid("non-ItemShip collider in animation sample"))?;
            if !seen.insert(p.collider_id)
                || p.transform_id != tr
                || !affine(&p.unity_world)
                || p.unity_world
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() > 1e5)
            {
                return Err(invalid("invalid original ItemShip physical pose"));
            }
            let h = *self
                .by_id
                .get(p.collider_id)
                .ok_or_else(|| invalid("missing animated collider in level4"))?;
            let index = *self
                .by_handle
                .get(&h)
                .ok_or_else(|| invalid("missing ItemShip original handle"))?;
            let r = &self.imported[index];
            let collider = &r.data;
            if collider.transform_id != tr
                || collider.game_object_id != object
                || collider.layer != layer
                || collider.fields.trigger != trigger
                || collider.kind != "BoxCollider"
                || !collider.is_active()
                || !collider.ancestry.iter().any(|a| a["id"] == "level4:1466")
            {
                return Err(invalid(format!(
                    "original ItemShip collider owner mismatch: {}",
                    p.collider_id
                )));
            }
            let mut clone = collider.clone();
            clone.unity_world = p.unity_world;
            let (builder, repr) = box_builder(&clone)?;
            if repr != r.shape {
                return Err(invalid("native ItemShip box representation changed"));
            }
            let pose = builder.build();
            let aabb = pose.compute_aabb();
            updates.push((
                h,
                index,
                [xyz(aabb.mins.coords), xyz(aabb.maxs.coords)],
                pose,
                p.active,
            ));
        }
        for (h, i, bounds, pose, active) in updates {
            let current = self
                .colliders
                .get_mut(h)
                .expect("ItemShip physical handles validated");
            current.set_position(*pose.position());
            current.set_shape(pose.shared_shape().clone());
            current.set_enabled(active);
            self.imported[i].bounds = bounds;
        }
        self.query.update(&self.colliders);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CollisionFilter, TriggerPolicy};
    #[test]
    fn original_item_ship_box_updates_are_atomic_and_immutable() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/experimentation-world-fixture/collision-manifest.json");
        let mut w = ShipCollision::load_experimentation(path).unwrap();
        let static_center = w.source("level4:4612").unwrap().0.box_center().unwrap();
        let pose_for = |w: &ShipCollision| {
            ITEM_SHIP_BOXES
                .into_iter()
                .map(|(id, tr, _, _, _)| {
                    let mut constant = w.source(id).unwrap().0.unity_world;
                    constant[1][3] += 20.;
                    ItemShipBoxPose {
                        collider_id: id,
                        transform_id: tr,
                        unity_world: constant,
                        active: true,
                    }
                })
                .collect::<Vec<_>>()
        };
        let mut poses = pose_for(&w);
        let f = CollisionFilter {
            only_source: Some("level4:4612"),
            triggers: TriggerPolicy::Include,
            ..Default::default()
        };
        let origin = [static_center[0], static_center[1], static_center[2] + 2.];
        assert!(w.raycast(origin, [0., 0., -1.], 3., f).unwrap().is_some());
        let original = w.world_bounds("level4:4612").unwrap();
        let mut rejected = poses.clone();
        rejected[4].transform_id = "level4:2011";
        assert!(w.apply_item_ship_world_poses(&rejected).is_err());
        assert_eq!(w.world_bounds("level4:4612").unwrap(), original);
        w.apply_item_ship_world_poses(&poses).unwrap();
        let lifted = [origin[0], origin[1] + 20., origin[2]];
        assert!(w.raycast(origin, [0., 0., -1.], 3., f).unwrap().is_none());
        assert!(w.raycast(lifted, [0., 0., -1.], 3., f).unwrap().is_some());
        poses[2].active = false;
        w.apply_item_ship_world_poses(&poses).unwrap();
        assert!(w.raycast(lifted, [0., 0., -1.], 3., f).unwrap().is_none());
        assert_eq!(
            w.source("level4:4612").unwrap().0.box_center().unwrap(),
            static_center
        );
    }
}
