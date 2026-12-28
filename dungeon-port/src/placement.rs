//! The isolated Rust factory scene accepts and instantiates only the original unopened first tile.
//! No player spawn, entrance teleport, room-to-room connections, or native PhysX cooking are implied.
use super::{check, entry::MainPathPlan, fail, int, ptr, read, string, vec, Value, F};
use rapier3d::prelude::*;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path},
};

#[path = "entrance.rs"]
pub mod entrance;
#[cfg(feature = "entrance-runtime")]
#[path = "ingress_packet.rs"]
pub mod ingress_packet;
#[path = "room_fixture.rs"]
mod room_fixture;
#[path = "player_clearance.rs"]
mod player_clearance;
pub use player_clearance::PlayerCapsuleHit;
#[path = "full_floor.rs"]
pub mod full_floor;
#[path = "nav_build_inputs.rs"]
pub mod nav_build_inputs;
#[path = "prop_visibility.rs"]
pub mod prop_visibility;
#[path = "postgen_physics.rs"]
pub mod postgen_physics;
#[path = "recast_reference.rs"]
pub mod recast_reference;
#[path = "nav_operation.rs"]
pub mod nav_operation;
#[path = "startroom_power.rs"]
pub mod startroom_power;
pub use room_fixture::{DoorLink, OriginalRoomFixture};
#[path = "start_room.rs"]
mod start_room;
pub use start_room::StartRoomSource;

type M4 = [[f64; 4]; 4];
type V3 = [f64; 3];
const EXPECTED: [(&str, &str, i32, usize, usize); 3] = [
    (
        "sharedassets3.assets:29589",
        "sharedassets3.assets:36616",
        8,
        16,
        8,
    ),
    (
        "sharedassets3.assets:29683",
        "sharedassets3.assets:37357",
        15,
        8,
        4,
    ),
    (
        "sharedassets3.assets:29401",
        "unity default resources:10210",
        8,
        4,
        2,
    ),
];
fn n(v: &Value, k: &str) -> F<f64> {
    v[k].as_f64()
        .filter(|v| v.is_finite() && v.abs() < 1e6)
        .ok_or_else(|| format!("invalid original finite scalar {k}"))
}
fn xyz(v: &Value) -> F<V3> {
    Ok([n(v, "x")?, n(v, "y")?, n(v, "z")?])
}
fn v3(v: &Value) -> F<V3> {
    Ok(serde_json::from_value(v.clone()).map_err(fail)?)
}
fn flag(v: &Value, k: &str) -> F<bool> {
    if let Some(b) = v[k].as_bool() {
        return Ok(b);
    }
    match int(v, k)? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(format!("invalid original flag {k}")),
    }
}
fn identity() -> M4 {
    std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1. } else { 0. }))
}
fn mul(a: M4, b: M4) -> M4 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}
fn origin(m: M4) -> V3 {
    [m[0][3], m[1][3], m[2][3]]
}
fn point(m: M4, p: V3) -> V3 {
    std::array::from_fn(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
}
fn translation(p: V3) -> M4 {
    let mut m = identity();
    for i in 0..3 {
        m[i][3] = p[i]
    }
    m
}
fn exactly_near(a: M4, b: M4) -> bool {
    a.into_iter()
        .flatten()
        .zip(b.into_iter().flatten())
        .all(|(x, y)| x.is_finite() && y.is_finite() && (x - y).abs() < 3e-8)
}
fn local(r: &Value) -> F<M4> {
    check(flag(r, "active")?, "disabled original hierarchy")?;
    let pos = xyz(&r["localPosition"])?;
    let scl = xyz(&r["localScale"])?;
    let d = &r["localRotation"];
    let (mut x, mut y, mut z, mut w) = (n(d, "x")?, n(d, "y")?, n(d, "z")?, n(d, "w")?);
    let l = (x * x + y * y + z * z + w * w).sqrt();
    check(
        (l - 1.).abs() < 1e-4 && scl.into_iter().all(|x| x.is_finite() && x.abs()>1.0e-7_f64),
        "unsupported original local transform",
    )?;
    x /= l;
    y /= l;
    z /= l;
    w /= l;
    let mut m = [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y - z * w),
            2. * (x * z + y * w),
            pos[0],
        ],
        [
            2. * (x * y + z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z - x * w),
            pos[1],
        ],
        [
            2. * (x * z - y * w),
            2. * (y * z + x * w),
            1. - 2. * (x * x + y * y),
            pos[2],
        ],
        [0., 0., 0., 1.],
    ];
    for row in &mut m[..3] {
        for (entry, s) in row[..3].iter_mut().zip(scl) {
            *entry *= s;
        }
    }
    Ok(m)
}
fn chain(nodes: &[Value]) -> F<M4> {
    check(
        (1..=16).contains(&nodes.len()),
        "invalid original transform order",
    )?;
    nodes
        .iter()
        .try_fold(identity(), |m, x| Ok(mul(m, local(x)?)))
}
fn bounded_obj(
    parent: &Path,
    rel: &str,
    vertices: usize,
    tris: usize,
) -> F<(Vec<V3>, Vec<[u32; 3]>)> {
    let path = Path::new(rel);
    check(
        path.components().all(|x| matches!(x, Component::Normal(_)))
            && path.extension().is_some_and(|x| x == "obj"),
        "invalid local fixture mesh path",
    )?;
    let owner = parent.canonicalize().map_err(fail)?;
    let path = owner.join(path).canonicalize().map_err(fail)?;
    check(
        path.starts_with(&owner)
            && std::fs::metadata(&path).map_err(fail)?.len()
                <= (64 * 1024 + vertices as u64 * 128 + tris as u64 * 64).min(32 * 1024 * 1024),
        "outside bounded original fixture",
    )?;
    let mut points = Vec::new();
    let mut faces = Vec::new();
    for l in std::fs::read_to_string(path).map_err(fail)?.lines() {
        let mut p = l.split_whitespace();
        match p.next() {
            Some("v") => {
                let xyz = p
                    .map(|s| s.parse::<f64>().map_err(fail))
                    .collect::<F<Vec<_>>>()?;
                let [x, y, z] = xyz.as_slice() else {
                    return Err("non-XYZ source vertex".into());
                };
                check(
                    xyz.iter().all(|x| x.is_finite() && x.abs() < 1024.),
                    "nonfinite/large original vertex",
                )?;
                points.push([-x, *y, *z]); // mesh export mirrored X, unmirror exactly once
            }
            Some("f") => {
                let v = p
                    .map(|s| {
                        s.split('/')
                            .next()
                            .unwrap_or("")
                            .parse::<u32>()
                            .map_err(fail)
                            .and_then(|i| {
                                i.checked_sub(1).ok_or("invalid original OBJ face".into())
                            })
                    })
                    .collect::<F<Vec<_>>>()?;
                let [a, b, c] = v.as_slice() else {
                    return Err("not an original triangle list".into());
                };
                faces.push([*a, *c, *b]); // also restore native source winding
            }
            Some("g" | "o" | "vt" | "vn" | "s" | "mtllib" | "usemtl") | None => {}
            Some(k) if k.starts_with('#') => {}
            _ => return Err("unexpected local fixture OBJ command".into()),
        }
    }
    check(
        points.len() == vertices
            && faces.len() == tris
            && faces.iter().flatten().all(|&x| (x as usize) < vertices),
        "source OBJ topology does not match manifest",
    )?;
    Ok((points, faces))
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entity(pub u32);
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TileComponent {
    pub prefab: String,
    pub native_tile: String,
    pub source_root: String,
    pub flow: String,
    pub slot_tile_set: String,
    pub local_position: V3,
    pub local_rotation: [f64; 4],
    pub world_position: V3,
    pub main_path_depth: u32,
    pub connected_doorway: Option<String>,
    pub doorway_component: String,
    pub doorway_socket: String,
    pub doorway_world_position: V3,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColliderComponent {
    pub representation: &'static str,
    pub owner: Entity,
    pub source: String,
    pub geometry: String,
    pub layer: u8,
    pub triangle_count: usize,
    pub is_trigger: bool,
    pub world_matrix: M4,
    pub world_aabb: [V3; 2],
}
struct Template {
    component: ColliderComponent,
    points: Vec<Point<f32>>,
    indices: Vec<[u32; 3]>,
}
pub struct SourceTile {
    manifest: std::path::PathBuf,
    tile: TileComponent,
    templates: Vec<Template>,
    player_mask: u32,
}
impl SourceTile {
    pub fn load(manifest: &Path, physics_project: &Path) -> F<Self> {
        let f = read(manifest)?;
        let data = read(physics_project)?;
        check(
            f["schema"] == 1
                && f["source_scene"] == "level4"
                && f["scene_name"] == "Experimentation - first Factory connector"
                && f["root"] == "level4:1681"
                && f["source_flow_id"] == "sharedassets3.assets:34472"
                && f["sole_weighted_start_prefab"] == "sharedassets3.assets:8270"
                && f["serialized_tile_root"] == "sharedassets3.assets:18086"
                && f["prefab_contains_teleportable_game_entrance"] == false
                && vec(&f, "missing")?.is_empty(),
            "unexpected original factory first tile fixture",
        )?;
        let g = &f["actual_experimentation_dungeon_generator"];
        let p = ptr(&g["root"])?;
        check(
            g["source_id"] == "level4:4993" && p.as_deref() == Some("level4:323"),
            "active native RuntimeDungeon Root not proved",
        )?;
        let tr = &f["source_generation_origin"];
        let ancestry = vec(tr, "ancestry")?;
        check(
            tr["transform_id"] == "level4:1681"
                && ancestry
                    .last()
                    .is_some_and(|x| x["object_id"] == "level4:323"),
            "original generation transform mismatch",
        )?;
        let root = chain(ancestry)?;
        let world: M4 = serde_json::from_value(tr["world_matrix_unity"].clone()).map_err(fail)?;
        check(
            exactly_near(root, world)
                && exactly_near(root, translation(origin(root)))
                && exactly_near(
                    translation(origin(root)),
                    translation(v3(&f["first_tile_world_position_unity"])?),
                ),
            "original factory root must match verified identity rotation and world translation",
        )?;
        let door = &f["sole_socket"];
        let door_id = string(&door["source_doorway"], "id")?;
        let socket = ptr(&door["source_doorway"]["fields"]["socket"])?
            .ok_or("original connector socket missing")?;
        let dw = point(root, xyz(&door["tile_local_position_unity"])?);
        check(
            door_id == "sharedassets3.assets:35480"
                && door["source_transform_id"] == "sharedassets3.assets:13492"
                && socket == "sharedassets3.assets:34463"
                && exactly_near(
                    translation(dw),
                    translation(v3(&door["conditional_world_position_unity"])?),
                ),
            "unresolved original doorway transform",
        )?;
        let node = &f["source_start_node"];
        let ts = vec(node, "TileSets")?;
        let [set] = ts.as_slice() else {
            return Err("original entry has multiple tile sets".into());
        };
        let set = ptr(set)?.ok_or("original start set pointer missing")?;
        check(
            set == "sharedassets3.assets:34478"
                && node["Label"] == "Start"
                && node["NodeType"] == 1,
            "original StartRooms branch mismatch",
        )?;
        let ni = vec(&f, "prefab_typed_behaviours")?;
        check(
            ni.iter().any(|r| {
                r["component_id"] == "sharedassets3.assets:36678"
                    && r["object_id"] == "sharedassets3.assets:8270"
                    && r["type"] == "Tile"
            }),
            "native original Tile behavior not located",
        )?;
        let tile = TileComponent {
            prefab: "sharedassets3.assets:8270".into(),
            native_tile: "sharedassets3.assets:36678".into(),
            source_root: "level4:1681".into(),
            flow: "sharedassets3.assets:34472".into(),
            slot_tile_set: set,
            local_position: [0.; 3],
            local_rotation: [0., 0., 0., 1.],
            world_position: origin(root),
            main_path_depth: 0,
            connected_doorway: None,
            doorway_component: door_id.into(),
            doorway_socket: socket,
            doorway_world_position: dw,
        };
        let cols = vec(&f, "original_colliders")?;
        check(
            cols.len() == EXPECTED.len(),
            "incomplete first physical shapes",
        )?;
        let mut templates = Vec::new();
        let mut seen = BTreeSet::new();
        for row in cols {
            let id = string(row, "collider_id")?;
            check(seen.insert(id), "duplicate original collider")?;
            let exp = EXPECTED
                .iter()
                .find(|x| x.0 == id)
                .ok_or("not an original ElevatorConnector collider")?;
            let raw = &row["source_serialized_shape"];
            let mesh = &row["collision_mesh"];
            check(
                row["type"] == "MeshCollider"
                    && flag(raw, "m_Enabled")?
                    && !flag(raw, "m_IsTrigger")?
                    && !flag(raw, "m_Convex")?
                    && int(raw, "m_CookingOptions")? == 30
                    && int(row, "layer")? == exp.2
                    && mesh["source_id"] == exp.1
                    && mesh["vertices"] == exp.3
                    && mesh["triangles"] == exp.4,
                "unexpected source original mesh collider",
            )?;
            if exp.1.starts_with("unity default resources:") {
                check(
                    ptr(&raw["m_Mesh"])?.as_deref() == Some(exp.1),
                    "builtin collider mesh pointer differs",
                )?;
            } else {
                check(
                    raw["m_Mesh"].is_null()
                        && mesh["source_mesh_pointer"].is_null()
                        && mesh["source_representation"]
                            .as_str()
                            .is_some_and(|x| x.contains("ProBuilderMesh"))
                        && !row["runtime_ownership_evidence"].is_null(),
                    "null serialized collider must be proved rebuilt by original ProBuilder",
                )?;
            }
            let local = vec(row, "tile_relative_ancestry")?;
            check(
                local
                    .first()
                    .is_some_and(|x| x["id"] == "sharedassets3.assets:18086")
                    && local.last().is_some_and(|x| x["id"] == row["transform_id"]),
                "mismatched Collider owner ancestry",
            )?;
            let m = mul(root, chain(local)?);
            let expected: M4 =
                serde_json::from_value(row["worldMatrixUnityRowMajor"].clone()).map_err(fail)?;
            check(
                exactly_near(m, expected) && exactly_near(m, chain(vec(row, "ancestry")?)?),
                "mismatched expanded collider transform",
            )?;
            let (pts, indices) = bounded_obj(
                manifest.parent().ok_or("missing source fixture parent")?,
                string(mesh, "mesh")?,
                exp.3,
                exp.4,
            )?;
            let world: Vec<V3> = pts.into_iter().map(|p| point(m, p)).collect();
            let min =
                std::array::from_fn(|i| world.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
            let max = std::array::from_fn(|i| {
                world.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max)
            });
            let points = world
                .into_iter()
                .map(|p| Point::new(p[0] as f32, p[1] as f32, p[2] as f32))
                .collect();
            templates.push(Template {
                component: ColliderComponent {
                    representation:"source-trimesh",
                    owner: Entity(u32::MAX),
                    source: id.into(),
                    geometry: exp.1.into(),
                    layer: exp.2 as u8,
                    triangle_count: indices.len(),
                    is_trigger: false,
                    world_matrix: m,
                    world_aabb: [min, max],
                },
                points,
                indices,
            });
        }
        let p = &data["physics_settings"];
        let matrix = vec(p, "layer_collision_matrix")?;
        check(
            matrix.len() == 32 && p["layer_names"]["3"] == "Player",
            "missing original physics project layers",
        )?;
        let player_mask = u32::try_from(
            matrix[3]
                .as_u64()
                .ok_or("missing original player layer mask")?,
        )
        .map_err(fail)?;
        check(
            player_mask & (1 << 8) != 0 && player_mask & (1 << 15) == 0,
            "altered original player/collider filtering",
        )?;
        Ok(Self {
            manifest: manifest.to_owned(),
            tile,
            templates,
            player_mask,
        })
    }
    pub fn source_manifest(&self) -> &Path {
        &self.manifest
    }
}
pub struct FactoryEcs {
    // Dense ECS handles are distinct from source AllTiles slots; branch path depth is the main anchor.
    branch_slots: BTreeMap<Entity, usize>,
    links: Vec<DoorLink>,
    // Separate component stores; the tile entity is the parent of all three native geometry instances.
    pub tiles: BTreeMap<Entity, TileComponent>,
    pub collider_components: BTreeMap<Entity, ColliderComponent>,
    by_handle: BTreeMap<u32, Entity>,
    queries: QueryPipeline,
    // Bulk loader is private and cannot expose an unfinished scene.
    defer_query_build: bool,
    query_build_count: usize,
    // Set only after the transactional, reference-matched full geometry mount returns successfully.
    mounted_map_seed: Option<i32>,
    physics: ColliderSet,
    bodies: RigidBodySet,
    probes: Vec<(Entity, [f32; 3], [f32; 3])>,
    player_mask: Option<u32>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceHit {
    pub entity: Entity,
    pub original_collider: String,
    pub layer: u8,
    pub distance_m: f32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
}
impl Default for FactoryEcs {
    fn default() -> Self {
        Self {
            tiles: BTreeMap::new(),
            branch_slots: BTreeMap::new(),
            links: Vec::new(),
            collider_components: BTreeMap::new(),
            by_handle: BTreeMap::new(),
            queries: QueryPipeline::new(),
            defer_query_build:false,
            query_build_count:0,
            mounted_map_seed:None,
            physics: ColliderSet::new(),
            bodies: RigidBodySet::new(),
            probes: Vec::new(),
            player_mask: None,
        }
    }
}
impl FactoryEcs {
    pub fn query_build_count(&self)->usize { self.query_build_count }
    pub fn certified_map_seed(&self)->Option<i32> { self.mounted_map_seed }
    fn update_after_geometry(&mut self) { if !self.defer_query_build {self.queries.update(&self.physics);self.query_build_count+=1;} }
    pub fn admit_first(&mut self, s: &SourceTile, plan: &MainPathPlan) -> F<Entity> {
        let tile = &s.tile;
        let p = &plan.entry_pair;
        check(
            self.tiles.is_empty() && self.collider_components.is_empty() && self.physics.is_empty(),
            "first placement may only consume an empty isolated source dungeon",
        )?;
        check(
            plan.flow == tile.flow
                && plan.slots.first().is_some_and(|x| {
                    x.slot == 0
                        && x.special_node.as_deref() == Some("Start")
                        && x.tile_sets.as_slice() == std::slice::from_ref(&tile.slot_tile_set)
                })
                && p.prefab == tile.prefab
                && p.tile_component == tile.native_tile
                && p.tile_set == tile.slot_tile_set
                && p.doorway_component == tile.doorway_component
                && p.socket == tile.doorway_socket,
            "planned candidate is not the proven original start tile",
        )?;
        let mut ready = Vec::new();
        for t in &s.templates {
            let first = t.indices[0];
            let (a, b, c) = (
                t.points[first[0] as usize],
                t.points[first[1] as usize],
                t.points[first[2] as usize],
            );
            let center = (a.coords + b.coords + c.coords) / 3.;
            let normal = (b - a)
                .cross(&(c - a))
                .try_normalize(1e-5)
                .ok_or("degenerate original triangle")?;
            let origin = center + normal * 0.1;
            let collider = ColliderBuilder::trimesh(t.points.clone(), t.indices.clone()).build();
            ready.push((
                t.component.clone(),
                collider,
                [origin.x, origin.y, origin.z],
                [-normal.x, -normal.y, -normal.z],
            ));
        }
        // Original TryPlaceTile's first no-previous-door branch skips socket alignment and collision rejection:
        // register authenticated source geometry and its native root transform; do not make a room-to-room connection.
        let id = Entity(1);
        self.tiles.insert(id, tile.clone());
        self.player_mask = Some(s.player_mask);
        for (i, (mut c, shape, start, direction)) in ready.into_iter().enumerate() {
            let child = Entity((i + 2) as u32);
            c.owner = id;
            let handle = self.physics.insert(shape);
            let (ix, _generation) = handle.into_raw_parts();
            self.by_handle.insert(ix, child);
            self.collider_components.insert(child, c);
            self.probes.push((child, start, direction));
        }
        self.update_after_geometry();
        Ok(id)
    }
    pub fn probe_rays(&self) -> &[(Entity, [f32; 3], [f32; 3])] {
        &self.probes
    }
    pub fn player_layers(&self) -> Option<u32> {
        self.player_mask
    }
    pub fn raycast(
        &self,
        point: [f32; 3],
        dir: [f32; 3],
        distance: f32,
        mask: u32,
        only: Option<Entity>,
    ) -> F<Option<SurfaceHit>> {
        self.raycast_with_triggers(point, dir, distance, mask, only, false)
    }
    pub fn raycast_with_triggers(
        &self,
        point: [f32; 3],
        dir: [f32; 3],
        distance: f32,
        mask: u32,
        only: Option<Entity>,
        include_triggers: bool,
    ) -> F<Option<SurfaceHit>> {
        check(
            point.into_iter().chain(dir).all(|x| x.is_finite())
                && distance.is_finite()
                && distance > 0.
                && distance <= 500.,
            "invalid source query bounds",
        )?;
        let dir = Vector::from(dir)
            .try_normalize(1e-5)
            .ok_or("zero source ray direction")?;
        let ray = Ray::new(Point::from(point), dir);
        let pred = |h: ColliderHandle, collider: &Collider| {
            if !collider.is_enabled(){ return false }
            let ix = h.into_raw_parts().0;
            self.by_handle.get(&ix).is_some_and(|id| {
                only.is_none_or(|x| x == *id)
                    && self.collider_components.get(id).is_some_and(|c| {
                        mask & (1 << c.layer) != 0 && (include_triggers || !c.is_trigger)
                    })
            })
        };
        let out = self.queries.cast_ray_and_get_normal(
            &self.bodies,
            &self.physics,
            &ray,
            distance,
            true,
            QueryFilter {
                predicate: Some(&pred),
                ..Default::default()
            },
        );
        Ok(out.map(|(h, r)| {
            let id = self.by_handle[&h.into_raw_parts().0];
            let c = &self.collider_components[&id];
            let p = ray.point_at(r.time_of_impact);
            SurfaceHit {
                entity: id,
                original_collider: c.source.clone(),
                layer: c.layer,
                distance_m: r.time_of_impact,
                point: [p.x, p.y, p.z],
                normal: [r.normal.x, r.normal.y, r.normal.z],
            }
        }))
    }
}
