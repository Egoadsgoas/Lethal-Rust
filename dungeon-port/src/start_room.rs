//! Isolated admission of the original StartRoom after the verified source ElevationConnector.
//! Scene inventory and native bounds constrain it. No player, connection props or gameplay transition.
use super::*;
use crate::entry::Factory;
use rapier3d::na::{Matrix3, Rotation3, UnitQuaternion};

const PREFAB: &str = "sharedassets3.assets:2840";
const TILE: &str = "sharedassets3.assets:35392";
const ROOT: &str = "sharedassets3.assets:18002";
const DOOR: &str = "sharedassets3.assets:36413";
const SOCKET: &str = "sharedassets3.assets:34463";
const FIRST_DOOR: &str = "sharedassets3.assets:35480";
const MESH: &str = "sharedassets3.assets:29662";
const SOURCE: &str = "sharedassets3.assets:36544";
const BOXES: [(&str, u8, bool); 9] = [
    ("sharedassets3.assets:31795", 13, true),
    ("sharedassets3.assets:29847", 24, false),
    ("sharedassets3.assets:31415", 11, false),
    ("sharedassets3.assets:31193", 11, false),
    ("sharedassets3.assets:30732", 11, false),
    ("sharedassets3.assets:30667", 11, false),
    ("sharedassets3.assets:31825", 24, false),
    ("sharedassets3.assets:31440", 24, false),
    ("sharedassets3.assets:30209", 24, false),
];
pub(super) enum NativeShape {
    Capsule{center:V3,radius:f64,height:f64,axis:usize},
    Mesh {
        points: Vec<V3>,
        triangles: Vec<[u32; 3]>,
    },
    Box {
        center: V3,
        size: V3,
    },
}
pub(super) struct Shape {
    pub(super) id: String,
    pub(super) geometry: String,
    pub(super) mask_layer: u8,
    pub(super) is_trigger: bool,
    pub(super) local: M4,
    pub(super) shape: NativeShape,
}
pub struct StartRoomSource {
    path: std::path::PathBuf,
    shapes: Vec<Shape>,
    connector_position: V3,
}
impl StartRoomSource {
    pub fn load(path: &Path) -> F<Self> {
        let data = read(path)?;
        check(
            data["schema"] == 1
                && data["source_prefab_id"] == PREFAB
                && data["native_tile_source_id"] == TILE
                && data["root"] == ROOT
                && data["initial_level3_and_level4_serialized_active_tiles"] == 0
                && data["prefab_contains_authored_entrance_teleport"] == false
                && vec(&data, "missing")?.is_empty(),
            "unverified original StartRoom asset/scene completeness",
        )?;
        let rows = vec(
            &data,
            "source_scene_static_preexisting_dungen_tile_instances",
        )?;
        let want = [
            "level4:5221",
            "level4:5222",
            "level4:5231",
            "level4:5245",
            "level4:5253",
            "level4:5261",
            "level4:5277",
        ];
        check(
            rows.len() == want.len(),
            "incomplete original static Tile census",
        )?;
        let mut tile_ids = BTreeSet::new();
        for r in rows {
            let id = string(r, "source_id")?;
            check(
                want.contains(&id)
                    && tile_ids.insert(id)
                    && flag(r, "enabled")?
                    && !flag(r, "source_active_hierarchy")?
                    && vec(r, "source_ancestry")?
                        .first()
                        .is_some_and(|x| x["id"] == "level4:1982" && x["active"] == false),
                "ambiguously active original pre-cached Tile",
            )?;
        }
        let source_door = &data["source_matching_connector_doorway"];
        let d = &source_door["original"];
        let a = vec(source_door, "ancestry")?;
        check(
            d["id"] == DOOR
                && d["gameObject"] == "sharedassets3.assets:3714"
                && ptr(&d["fields"]["socket"])?.as_deref() == Some(SOCKET)
                && a.len() == 2
                && a[0]["id"] == ROOT
                && a[1]["id"] == "sharedassets3.assets:14390"
                && a.iter().all(|x| x["active_self"] == true),
            "unverified original room connector owner",
        )?;
        let connector_position = xyz(&a[1]["position"])?;
        let mut shapes = Vec::new();
        let mut seen = BTreeSet::new();
        for row in vec(&data, "original_colliders")? {
            let id = string(row, "collider_id")?;
            check(seen.insert(id), "duplicate native StartRoom shape")?;
            let src = &row["source_serialized_shape"];
            let layer = u8::try_from(int(row, "layer")?).map_err(fail)?;
            let is_trigger = flag(src, "m_IsTrigger")?;
            check(
                row["source_id"] == id
                    && flag(src, "m_Enabled")?
                    && int(&src["m_IncludeLayers"], "m_Bits")? == 0
                    && int(&src["m_ExcludeLayers"], "m_Bits")? == 0,
                "unexpected original shape flags",
            )?;
            let a = vec(row, "tile_relative_ancestry")?;
            check(
                a.first()
                    .is_some_and(|x| x["id"] == ROOT && x["object_id"] == PREFAB)
                    && a.last().is_some_and(|x| {
                        x["id"] == row["transform_id"] && x["object_id"] == row["game_object_id"]
                    }),
                "unverified original StartRoom collider ancestry",
            )?;
            let local = chain(a)?;
            let observed: M4 =
                serde_json::from_value(row["worldMatrixUnityRowMajor"].clone()).map_err(fail)?;
            check(
                exactly_near(local, observed),
                "native StartRoom source collider TRS differs",
            )?;
            let (geometry, shape) = if id == MESH {
                let m = &row["collision_mesh"];
                check(
                    row["type"] == "MeshCollider"
                        && layer == 8
                        && !is_trigger
                        && !flag(src, "m_Convex")?
                        && int(src, "m_CookingOptions")? == 30
                        && src["m_Mesh"].is_null()
                        && m["source_mesh_pointer"].is_null()
                        && m["source_id"] == SOURCE
                        && m["vertices"] == 200
                        && m["triangles"] == 100
                        && m["source_representation"]
                            .as_str()
                            .is_some_and(|s| s.contains("ProBuilderMesh"))
                        && row["source_mesh_binding_explanation"]
                            .as_str()
                            .is_some_and(|s| s.contains("MeshCollider.sharedMesh")),
                    "missing exact original StartRoom mesh or ProBuilder source binding",
                )?;
                let (points, triangles) = bounded_obj(
                    path.parent().ok_or("missing fixture parent")?,
                    string(m, "mesh")?,
                    200,
                    100,
                )?;
                (SOURCE.into(), NativeShape::Mesh { points, triangles })
            } else {
                check(
                    row["type"] == "BoxCollider" && BOXES.contains(&(id, layer, is_trigger)),
                    "unknown source StartRoom primitive",
                )?;
                let center = xyz(&src["m_Center"])?;
                let size = xyz(&src["m_Size"])?;
                check(
                    size.into_iter().all(|x| x > 0.),
                    "nonpositive source box shape",
                )?;
                (id.into(), NativeShape::Box { center, size })
            };
            shapes.push(Shape {
                id: id.into(),
                geometry,
                mask_layer: layer,
                is_trigger,
                local,
                shape,
            });
        }
        check(
            shapes.len() == BOXES.len() + 1,
            "incomplete source StartRoom colliders",
        )?;
        Ok(Self {
            path: path.to_owned(),
            shapes,
            connector_position,
        })
    }
    pub fn source_manifest(&self) -> &Path {
        &self.path
    }
}
fn pt(p: V3) -> Point<f32> {
    Point::new(p[0] as f32, p[1] as f32, p[2] as f32)
}
fn shape_bounds(points: &[V3]) -> [V3; 2] {
    [
        std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min)),
        std::array::from_fn(|i| {
            points
                .iter()
                .map(|p| p[i])
                .fold(f64::NEG_INFINITY, f64::max)
        }),
    ]
}
pub(super) struct Prepared {
    pub(super) component: ColliderComponent,
    pub(super) collider: Collider,
    pub(super) point: [f32; 3],
    pub(super) direction: [f32; 3],
}
impl Shape {
    pub(super) fn prepare(&self, world: M4) -> F<Prepared> {
        let m = mul(world, self.local);
        let (builder, bounds, tris, from, dir, representation) = match &self.shape {
            NativeShape::Mesh { points, triangles } => {
                let positions: Vec<V3> = points.iter().map(|v| point(m, *v)).collect();
                let vertices = positions.iter().copied().map(pt).collect::<Vec<_>>();
                let [a, b, c] = triangles[0].map(|i| vertices[i as usize]);
                let n = (b - a)
                    .cross(&(c - a))
                    .try_normalize(1e-5)
                    .ok_or("degenerate source StartRoom face")?;
                let p = (a.coords + b.coords + c.coords) / 3.;
                (
                    ColliderBuilder::trimesh(vertices, triangles.clone()),
                    shape_bounds(&positions),
                    triangles.len(),
                    p + n * 0.1,
                    -n, "source-trimesh",
                )
            }
            NativeShape::Box { center, size } => {
                let basis: [Vector<f32>; 3] = std::array::from_fn(|i| {
                    Vector::new(m[0][i] as f32, m[1][i] as f32, m[2][i] as f32)
                });
                let lenses = basis.map(|v| v.norm());
                check(
                    lenses.into_iter().all(|a| a > 1e-5),
                    "degenerate source box orientation",
                )?;
                let unit = std::array::from_fn::<_, 3, _>(|i| basis[i] / lenses[i]);
                let orthogonal=unit[0].dot(&unit[1]).abs().max(unit[0].dot(&unit[2]).abs()).max(unit[1].dot(&unit[2]).abs())<=1e-5;
                let handedness=unit[0].cross(&unit[1]).dot(&unit[2]);
                check(handedness.abs()>1e-5,"degenerate box basis")?;
                let raw=Matrix3::from_columns(&[unit[0],unit[1],unit[2]*handedness.signum()]);
                let world_center = pt(point(m, *center));
                let ext = std::array::from_fn::<_, 3, _>(|i| lenses[i] * size[i] as f32 * 0.5);

                let mut corners = Vec::with_capacity(8);
                for i in 0..8 {
                    corners.push(point(
                        m,
                        std::array::from_fn(|j| {
                            center[j]
                                + if i & (1 << j) == 0 {
                                    -size[j] * 0.5
                                } else {
                                    size[j] * 0.5
                                }
                        }),
                    ));
                }
                let (builder,normal,tag)=if orthogonal{
                    let iso=Isometry::from_parts(world_center.coords.into(),UnitQuaternion::from_rotation_matrix(&Rotation3::from_matrix_unchecked(raw)));
                    (ColliderBuilder::cuboid(ext[0],ext[1],ext[2]).position(iso),unit[1],"source-cuboid")
                }else{
                    // All eight actual transformed corners; PhysX primitives under shear are NOT certified equivalent.
                    let pts=corners.iter().copied().map(pt).collect::<Vec<_>>();
                    let mut normal=unit[2].cross(&unit[0]).normalize();if normal.dot(&unit[1])<0.{normal=-normal;}
                    (ColliderBuilder::convex_hull(&pts).ok_or("invalid actual box vertices")?,normal,"source-affine-box-hull-physx-unverified")
                };
                (builder,shape_bounds(&corners),0,world_center.coords+unit[1]*ext[1]+normal*0.1,-normal,tag)
            }
            NativeShape::Capsule{center,radius,height,axis}=>{
                let basis:[Vector<f32>;3]=std::array::from_fn(|i|Vector::new(m[0][i] as f32,m[1][i] as f32,m[2][i] as f32));
                let lens=basis.map(|x|x.norm());check(lens.iter().all(|v|v.is_finite() && *v>1e-6),"degenerate capsule")?;
                let unit:[Vector<f32>;3]=std::array::from_fn(|i|basis[i]/lens[i]);
                check(unit[0].dot(&unit[1]).abs().max(unit[0].dot(&unit[2]).abs()).max(unit[1].dot(&unit[2]).abs())<=1e-5,"unsupported sheared capsule")?;
                let axis=*axis;let radius=*radius as f32*lens[(axis+1)%3].max(lens[(axis+2)%3]);
                let d=unit[axis]*(*height as f32*lens[axis]*0.5-radius).max(0.);let c=pt(point(m,*center));
                let ends=[c-d,c+d];let bounds=[std::array::from_fn(|i|f64::from(ends[0][i].min(ends[1][i])-radius)),
                    std::array::from_fn(|i|f64::from(ends[0][i].max(ends[1][i])+radius))];
                (ColliderBuilder::new(SharedShape::capsule(ends[0],ends[1],radius)),bounds,0,ends[1].coords+unit[axis]*(radius+0.1),-unit[axis],"source-axis-capsule")
            }
        };
        Ok(Prepared {
            component: ColliderComponent {
                representation,
                owner: Entity(u32::MAX),
                source: self.id.clone(),
                geometry: self.geometry.clone(),
                layer: self.mask_layer,
                triangle_count: tris,
                world_matrix: m,
                world_aabb: bounds,
                is_trigger: self.is_trigger,
            },
            collider: builder.sensor(self.is_trigger).build(),
            point: [from.x, from.y, from.z],
            direction: [dir.x, dir.y, dir.z],
        })
    }
}
impl FactoryEcs {
    /// In the isolated stock initial scene only. PhysX contact, door/blocker prefab generation,
    /// extra runtime Tile bounds/callbacks, and entrance/exit gameplay are not claimed.
    pub fn admit_second(
        &mut self,
        source: &StartRoomSource,
        factory: &Factory,
        plan: &MainPathPlan,
    ) -> F<Entity> {
        let old = Entity(1);
        let prev = self
            .tiles
            .get(&old)
            .ok_or("no verified original first tile")?;
        check(
            self.tiles.len() == 1
                && self.collider_components.len() == 3
                && self.physics.len() == 3
                && prev.connected_doorway.is_none()
                && prev.prefab == "sharedassets3.assets:8270"
                && prev.source_root == "level4:1681"
                && prev.local_position == [0.; 3],
            "not the isolated original entry state",
        )?;
        let p = factory.propose_second(plan)?;
        check(
            !p.predecessor_blocks
                && p.checks_other_dungeons
                && p.prefab == PREFAB
                && p.tile == TILE
                && p.previous_door == FIRST_DOOR
                && p.next_door == DOOR
                && p.socket == SOCKET
                && prev.doorway_component == p.previous_door
                && prev.doorway_socket == p.socket
                && p.next_local_door.map(f64::from) == source.connector_position,
            "original collision, known empty precache, or exact doorway verification failed",
        )?;
        let [x, y, z, w] = p.rotation_local_to_root.map(f64::from);
        let [u, v, s] = p.position_local_to_root.map(f64::from);
        let packed = serde_json::json!({"localPosition":{"x":u,"y":v,"z":s},"localRotation":{"x":x,"y":y,"z":z,"w":w},
            "localScale":{"x":1,"y":1,"z":1},"active":true});
        let world = mul(translation(prev.world_position), local(&packed)?);
        let door = point(world, source.connector_position);
        check(
            door.into_iter()
                .zip(prev.doorway_world_position)
                .all(|(a, b)| (a - b).abs() < 2e-6),
            "native reciprocal socket poses do not coincide",
        )?;
        let mut ready = Vec::new();
        for s in &source.shapes {
            ready.push(s.prepare(world)?);
        }
        let id = Entity(5);
        let tile = TileComponent {
            prefab: p.prefab,
            native_tile: p.tile,
            source_root: prev.source_root.clone(),
            flow: prev.flow.clone(),
            slot_tile_set: p.tile_set,
            local_position: [u, v, s],
            local_rotation: [x, y, z, w],
            world_position: origin(world),
            main_path_depth: 1,
            connected_doorway: Some(p.previous_door),
            doorway_component: p.next_door.clone(),
            doorway_socket: p.socket,
            doorway_world_position: door,
        };
        // Same order as source TryPlaceTile commits: doorway connection then add tile and bounds; all fallible checks precede mutation.
        self.links.push(DoorLink {
            previous_entity: old,
            next_entity: id,
            previous_door: FIRST_DOOR.into(),
            next_door: p.next_door.clone(),
            socket: SOCKET.into(),
        });
        self.tiles.get_mut(&old).unwrap().connected_doorway = Some(p.next_door);
        self.tiles.insert(id, tile);
        for (i, p) in ready.into_iter().enumerate() {
            let child = Entity((i + 6) as u32);
            let mut c = p.component;
            c.owner = id;
            let (index, _) = self.physics.insert(p.collider).into_raw_parts();
            self.by_handle.insert(index, child);
            self.collider_components.insert(child, c);
            self.probes.push((child, p.point, p.direction));
        }
        self.update_after_geometry();
        Ok(id)
    }
}
