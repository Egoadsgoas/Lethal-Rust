//! Factory's exact post-generation main entrance as a detached ordinary-gameplay component.
//! No player movement, Dungeon-complete simulation, remote spawning, or frame/sound callbacks.
use super::{
    chain, fail, local, mul, n, origin, point, translation, xyz, Entity, FactoryEcs, M4, V3,
};
use crate::{check, int, num, ptr, read, vec, Value, F};
use rapier3d::na::UnitQuaternion;
use rapier3d::prelude::*;
use serde::Serialize;
use std::path::Path;
#[cfg(feature = "entrance-runtime")]
#[path = "entrance_runtime.rs"]
pub mod runtime;
const ROOM: &str = "sharedassets3.assets:2840";
const SPAWNER: &str = "sharedassets3.assets:36045";
const PREFAB: &str = "sharedassets1.assets:5124";
const INSIDE: &str = "sharedassets1.assets:18289";
const OUTSIDE: &str = "level4:5053";
const FIRE: &str = "level4:5081";
const CONTAINER: &str = "level4:2045";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lifecycle {
    BeforeSpawnSyncedProps,
    /// External request representing the observed managed phase, not proof the Rust dungeon is finished.
    SpawnSyncedProps,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub component: String,
    pub interaction: String,
    pub collider: String,
    pub entrance_id: i32,
    pub to_inside: bool,
    pub interact_hold_seconds: f32,
    pub root_position: V3,
    pub target_position: V3,
    pub target_yaw_deg: f64,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spawned {
    pub endpoint: Endpoint,
    pub prefab: String,
    pub prefab_root: String,
    pub spawner: String,
    pub parent: String,
    pub placement_rotation: [f64; 4],
    pub spawn_position_in_parent: V3,
    pub world_interaction_box_min_max: [V3; 2],
    pub trigger_layer: u8,
}
/// Ordered practical equivalent of the original FindExitPoint body on an already-collected
/// active Unity enumeration and an optional still-live cached component. A no-match retains
/// the cached target when it has not been destroyed. Do not equate this with authorizing use.
pub fn resolve_exit_slot(
    entrance_id: i32,
    to_inside: bool,
    rows: &[(i32, bool)],
    cached: Option<usize>,
) -> Option<usize> {
    rows.iter()
        .rposition(|r| r.0 == entrance_id && r.1 != to_inside)
        .or(cached)
}
pub struct EntranceSource {
    outside: Endpoint,
    fire: Endpoint,
    marker: M4,
    marker_rot: [f64; 4],
    parent_pos: V3,
    root_scale: V3,
    point: M4,
    point_rot: [f64; 4],
    box_center: V3,
    box_size: V3,
    hold: f32,
}
fn f(v: &Value, k: &str) -> F<bool> {
    if let Some(b) = v[k].as_bool() {
        return Ok(b);
    }
    match int(v, k)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("invalid original bool {k}")),
    }
}
fn matrix(v: &Value) -> F<M4> {
    serde_json::from_value(v.clone()).map_err(fail)
}
fn q(v: &Value) -> F<[f64; 4]> {
    Ok([n(v, "x")?, n(v, "y")?, n(v, "z")?, n(v, "w")?])
}
fn row(position: V3, rot: [f64; 4], scale: V3) -> Value {
    let [x, y, z] = position;
    let [qx, qy, qz, qw] = rot;
    let [s, t, u] = scale;
    serde_json::json!({"localPosition":{"x":x,"y":y,"z":z},"localRotation":{"x":qx,"y":qy,"z":qz,"w":qw},
        "localScale":{"x":s,"y":t,"z":u},"active":true})
}
fn compare(a: M4, b: M4) -> bool {
    a.into_iter()
        .flatten()
        .zip(b.into_iter().flatten())
        .all(|(x, y)| (x - y).abs() < 2e-7)
}
pub(super) fn signed_local(v: &Value) -> F<M4> {
    check(
        f(v, "active")?,
        "disabled original entrance marker hierarchy",
    )?;
    let s = xyz(&v["localScale"])?;
    let mut m = local(&row(
        xyz(&v["localPosition"])?,
        q(&v["localRotation"])?,
        s.map(f64::abs),
    ))?;
    for r in &mut m[..3] {
        for (v, s) in r[..3].iter_mut().zip(s) {
            *v *= s.signum();
        }
    }
    Ok(m)
}
fn qmul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [x, y, z, w] = a;
    let [u, v, r, s] = b;
    [
        w * u + x * s + y * r - z * v,
        w * v + y * s + z * u - x * r,
        w * r + z * s + x * v - y * u,
        w * s - x * u - y * v - z * r,
    ]
}
fn transform_rotation(a: &[Value]) -> F<[f64; 4]> {
    a.iter().try_fold([0., 0., 0., 1.], |r, v| {
        Ok(qmul(r, q(&v["localRotation"])?))
    })
}
fn yaw_rotation(r: [f64; 4]) -> F<f64> {
    // Native Transform.eulerAngles reads rotation, not the scaled Transform.localToWorldMatrix.
    let m = local(&row([0.; 3], r, [1.; 3]))?;
    check(
        m[0][2].hypot(m[2][2]) > 1e-4,
        "unverified Unity Euler yaw singularity",
    )?;
    Ok(m[0][2].atan2(m[2][2]).to_degrees().rem_euclid(360.))
}

fn outside(v: &Value, id: &str, inter: &str, collider: &str, target: &str, i: i32) -> F<Endpoint> {
    let p = &v["entrance_anchor"];
    let host = &v["host"];
    let trigger = &v["trigger_flags"];
    check(
        v["teleport_source_id"] == id
            && v["source_interact_trigger_id"] == inter
            && v["physical_interaction_box"]["source_id"] == collider
            && v["entrance_id"] == i
            && f(v, "outside_to_inside")?
            && f(trigger, "interactable")?
            && f(trigger, "holdInteraction")?
            && p["transform_id"] == target
            && v["source_exit_script_pointer"].is_null()
            && ptr(&v["source_event"]["m_Target"])?.as_deref() == Some(id)
            && v["source_event"]["m_MethodName"] == "TeleportPlayer",
        "wrong original outside source or serialized event binding",
    )?;
    let h = chain(vec(host, "ancestry")?)?;
    let m = chain(vec(p, "ancestry")?)?;
    check(
        compare(h, matrix(&host["worldMatrixUnityRowMajor"])?)
            && compare(m, matrix(&p["worldMatrixUnityRowMajor"])?)
            && f(host, "initial_active_in_hierarchy")?
            && f(p, "initial_active_in_hierarchy")?,
        "outside original transform differs",
    )?;
    Ok(Endpoint {
        component: id.into(),
        interaction: inter.into(),
        collider: collider.into(),
        entrance_id: i,
        to_inside: true,
        interact_hold_seconds: num(trigger, "timeToHold")?,
        root_position: origin(h),
        target_position: origin(m),
        target_yaw_deg: yaw_rotation(transform_rotation(vec(p, "ancestry")?)?)?,
    })
}
impl EntranceSource {
    pub fn load(path: &Path) -> F<Self> {
        let v = read(path)?;
        check(
            v["schema"] == 1
                && v["linked_start_room"] == ROOM
                && v["spawn_synced_object"] == SPAWNER
                && v["spawn_script"]["class"] == "SpawnSyncedObject"
                && ptr(&v["spawn_fields"]["spawnPrefab"])?.as_deref() == Some(PREFAB)
                && v["managed_spawn_method"] == "RoundManager.SpawnSyncedProps"
                && v["managed_resolution_method"] == "EntranceTeleport.FindExitPoint",
            "wrong exact source for the ordinary entrance spawn",
        )?;
        let source_parents = vec(&v, "direct_matching_spawner_rows")?;
        let scanned = vec(&v, "spawn_prefab_tree_counts")?;
        check(
            v["direct_candidate_tiles_scanned"] == 22
                && v["direct_spawn_references_scanned"] == 114
                && vec(&v, "direct_authored_id_zero_components")?.is_empty()
                && source_parents
                    == &[serde_json::json!([
                        ROOM,
                        SPAWNER,
                        "sharedassets3.assets:10439"
                    ])]
                && scanned.len() == 7
                && scanned
                    .iter()
                    .filter(|x| x["interior_id_zero"] == INSIDE)
                    .count()
                    == 1,
            "original direct candidate interior entrance scan is incomplete",
        )?;
        let marker = &v["spawner"];
        let a = vec(marker, "tile_relative_ancestry")?;
        check(
            a.iter().map(|x| x["id"].as_str()).eq([
                Some("sharedassets3.assets:18002"),
                Some("sharedassets3.assets:19694"),
                Some("sharedassets3.assets:16306"),
            ]) && marker["source_object_id"] == "sharedassets3.assets:10439"
                && marker["source_transform_id"] == "sharedassets3.assets:16306"
                && xyz(&a[1]["localScale"])?[1] < 0.
                && xyz(&a[2]["localScale"])?[1] < 0.,
            "original authored marker ancestry or mirrored scales changed",
        )?;
        let (m, r) = a
            .iter()
            .try_fold((translation([0.; 3]), [0., 0., 0., 1.]), |(m, r), s| {
                Ok::<_, String>((mul(m, signed_local(s)?), qmul(r, q(&s["localRotation"])?)))
            })?;
        check(
            compare(m, matrix(&marker["matrix_tile_relative_unity_row_major"])?),
            "source marker signed transform does not reproduce original export",
        )?;
        let container = &v["parent"];
        let cp = chain(vec(container, "ancestry")?)?;
        check(
            v["tag_script_source"] == "globalgamemanagers:3"
                && v["parent_tag"] == "MapPropsContainer"
                && container["transform_id"] == CONTAINER
                && container["object_id"] == "level4:687"
                && f(container, "initial_active_in_hierarchy")?
                && compare(cp, translation(origin(cp)))
                && compare(cp, matrix(&container["worldMatrixUnityRowMajor"])?),
            "wrong original tagged MapPropsContainer",
        )?;
        let inside = &v["inside"];
        let raw = &inside["fields"];
        let sh = &inside["shape_raw"];
        let ir = &inside["interaction_fields"];
        check(
            inside["prefab"] == PREFAB
                && inside["teleport"] == INSIDE
                && inside["script"]["class"] == "EntranceTeleport"
                && inside["interaction"] == "sharedassets1.assets:18287"
                && inside["interaction_script"]["class"] == "InteractTrigger"
                && inside["shape_id"] == "sharedassets1.assets:15601"
                && inside["shape_type"] == "BoxCollider"
                && inside["layer"] == 9
                && f(sh, "m_Enabled")?
                && !f(sh, "m_IsTrigger")?
                && ptr(&sh["m_GameObject"])?.as_deref() == Some(PREFAB)
                && inside["interaction_event_target"] == INSIDE
                && inside["interaction_event_method"] == "TeleportPlayer"
                && raw["entranceId"] == 0
                && !f(raw, "isEntranceToBuilding")?
                && raw["exitScript"].is_null()
                && f(ir, "holdInteraction")?
                && f(ir, "interactable")?,
            "unverified original inside EntranceTeleport, InteractTrigger, or collider",
        )?;
        let root = &inside["prefab_root"];
        let child = &inside["point"];
        check(
            root["id"] == "sharedassets1.assets:10207"
                && root["object_id"] == PREFAB
                && f(root, "active")?
                && child["id"] == "sharedassets1.assets:10205"
                && ptr(&raw["entrancePoint"])?.as_deref() == Some("sharedassets1.assets:10205"),
            "wrong original inside target transform",
        )?;
        let scl = xyz(&root["localScale"])?;
        // A non-uniform/reflecting marker must not silently be treated as the prefab collider orientation.
        // For this exact pair, the two authored negative Y scales cancel and the marker's world scale
        // matches the spawned prefab scale. Verify against the rotation-only ancestry independently.
        check(
            compare(m, local(&row(origin(m), r, scl))?),
            "unverified original marker rotation/scale relation",
        )?;
        let box_center = xyz(&sh["m_Center"])?;
        let box_size = xyz(&sh["m_Size"])?;
        check(
            box_size.into_iter().all(|x| x > 0.),
            "zero original interaction collider",
        )?;
        Ok(Self {
            outside: outside(
                &v["outside"],
                OUTSIDE,
                "level4:4957",
                "level4:4525",
                "level4:1842",
                0,
            )?,
            fire: outside(
                &v["outside_fire_exit"],
                FIRE,
                "level4:4959",
                "level4:4610",
                "level4:1523",
                1,
            )?,
            marker: m,
            marker_rot: r,
            parent_pos: origin(cp),
            root_scale: scl,
            point: local(child)?,
            point_rot: q(&child["localRotation"])?,
            box_center,
            box_size,
            hold: num(ir, "timeToHold")?,
        })
    }
}
pub struct EntranceScene {
    endpoints: Vec<Endpoint>,
    pub spawned: Option<Spawned>,
    shape: Option<Collider>,
}
impl EntranceScene {
    pub fn new(s: &EntranceSource) -> Self {
        Self {
            endpoints: vec![s.outside.clone(), s.fire.clone()],
            spawned: None,
            shape: None,
        }
    }
    pub fn target(&self, source: &str) -> Option<&Endpoint> {
        let e = self.endpoints.iter().find(|e| e.component == source)?;
        let list = self
            .endpoints
            .iter()
            .map(|e| (e.entrance_id, e.to_inside))
            .collect::<Vec<_>>();
        resolve_exit_slot(e.entrance_id, e.to_inside, &list, None)
            .and_then(|i| self.endpoints.get(i))
    }
    /// Detached replay of just this game's true SpawnSyncedObject emission.
    pub fn apply(
        &mut self,
        phase: Lifecycle,
        assets: &EntranceSource,
        world: &FactoryEcs,
    ) -> F<Option<&Spawned>> {
        if phase == Lifecycle::BeforeSpawnSyncedProps {
            return Ok(None);
        }
        check(
            self.spawned.is_none() && self.endpoints.len() == 2,
            "duplicate original main entrance spawn replay",
        )?;
        let tile = world
            .tiles
            .get(&Entity(5))
            .ok_or("no accepted source StartRoom")?;
        check(
            tile.prefab == ROOM
                && tile.native_tile == "sharedassets3.assets:35392"
                && tile.source_root == "level4:1681"
                && tile.main_path_depth == 1
                && tile.doorway_component == "sharedassets3.assets:36413"
                && tile.connected_doorway.as_deref() == Some("sharedassets3.assets:35480"),
            "no accepted source Factory placement",
        )?;
        let tw = local(&row(tile.world_position, tile.local_rotation, [1.; 3]))?;
        let w = mul(tw, assets.marker);
        let rot = qmul(tile.local_rotation, assets.marker_rot);
        let root = local(&row(origin(w), rot, assets.root_scale))?;
        let target = mul(root, assets.point);
        let p = origin(root);
        let c = point(root, assets.box_center);
        let hs =
            std::array::from_fn::<_, 3, _>(|i| assets.root_scale[i] * assets.box_size[i] * 0.5);
        let [x, y, z, r] = rot;
        let orientation = UnitQuaternion::new_normalize(rapier3d::na::Quaternion::new(
            r as f32, x as f32, y as f32, z as f32,
        ));
        let iso = Isometry::from_parts(
            Vector::new(c[0] as f32, c[1] as f32, c[2] as f32).into(),
            orientation,
        );
        let shape = ColliderBuilder::cuboid(hs[0] as f32, hs[1] as f32, hs[2] as f32)
            .position(iso)
            .build();
        let bounds = shape.compute_aabb();
        let bx = || {
            [
                bounds.mins.coords.map(f64::from).into(),
                bounds.maxs.coords.map(f64::from).into(),
            ]
        };
        let endpoint = Endpoint {
            component: INSIDE.into(),
            interaction: "sharedassets1.assets:18287".into(),
            collider: "sharedassets1.assets:15601".into(),
            entrance_id: 0,
            to_inside: false,
            interact_hold_seconds: assets.hold,
            root_position: p,
            target_position: origin(target),
            target_yaw_deg: yaw_rotation(qmul(rot, assets.point_rot))?,
        };
        self.endpoints.push(endpoint.clone());
        self.spawned = Some(Spawned {
            endpoint,
            prefab: PREFAB.into(),
            prefab_root: "sharedassets1.assets:10207".into(),
            spawner: SPAWNER.into(),
            parent: CONTAINER.into(),
            placement_rotation: rot,
            spawn_position_in_parent: std::array::from_fn(|i| p[i] - assets.parent_pos[i]),
            world_interaction_box_min_max: bx(),
            trigger_layer: 9,
        });
        self.shape = Some(shape);
        Ok(self.spawned.as_ref())
    }
    pub fn probe_inside_box(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        distance_m: f32,
    ) -> F<Option<f32>> {
        check(
            origin.into_iter().chain(direction).all(|x| x.is_finite())
                && (0.01..=5.).contains(&distance_m),
            "invalid bounded interaction fixture ray",
        )?;
        let direction = Vector::from(direction)
            .try_normalize(1e-5)
            .ok_or("zero interaction ray")?;
        let ray = Ray::new(Point::from(origin), direction);
        Ok(self
            .shape
            .as_ref()
            .and_then(|c| c.shape().cast_ray(c.position(), &ray, distance_m, true)))
    }
}
