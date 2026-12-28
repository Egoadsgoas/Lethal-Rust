//! Read-only static collision queries over the locally exported original HangarShip.
mod march;
mod additional_terrain;
mod authored_sensor;
pub mod departure;
pub mod door;
pub mod supply;
mod company_counter;

use rapier3d::{
    na::{Matrix3, Rotation3, Translation3, UnitQuaternion},
    parry::query::ShapeCastOptions,
    prelude::*,
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fmt::Display,
    fs::File,
    io::{self, BufRead, BufReader, Read},
    path::{Component, Path},
};

const MAX_MANIFEST: u64 = 16 * 1024 * 1024;
const MAX_OBJ: u64 = 64 * 1024 * 1024;
const MAX_COLLIDERS: usize = 8192;
const MAX_VERTICES: usize = 1_000_000;
pub type Vec3 = [f32; 3];

#[derive(Debug)]
pub struct CollisionError(String);
impl CollisionError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
impl Display for CollisionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl Error for CollisionError {}

#[derive(Clone, Debug, Deserialize)]
pub struct MeshReference {
    pub source_id: String,
    pub mesh: String,
    pub vertices: usize,
    pub triangles: usize,
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Xyz {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
impl Xyz {
    fn vector(self) -> Vector<f32> {
        Vector::new(self.x, self.y, self.z)
    }
}
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct LayerMask {
    #[serde(rename = "m_Bits")]
    pub bits: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UnityFields {
    #[serde(rename = "m_Enabled")]
    pub enabled: bool,
    #[serde(rename = "m_IsTrigger")]
    pub trigger: bool,
    #[serde(rename = "m_ProvidesContacts")]
    pub provides_contacts: bool,
    #[serde(rename = "m_LayerOverridePriority")]
    pub override_priority: i32,
    #[serde(rename = "m_IncludeLayers")]
    pub include_layers: LayerMask,
    #[serde(rename = "m_ExcludeLayers")]
    pub exclude_layers: LayerMask,
    #[serde(rename = "m_Material")]
    pub material: Option<serde_json::Value>,
    #[serde(rename = "m_Center")]
    pub center: Option<Xyz>,
    #[serde(rename = "m_Size")]
    pub size: Option<Xyz>,
    #[serde(rename = "m_Radius")]
    pub radius: Option<f32>,
    #[serde(rename = "m_Height")]
    pub height: Option<f32>,
    #[serde(rename = "m_Direction")]
    pub direction: Option<u8>,
    #[serde(rename = "m_Mesh")]
    pub mesh: Option<serde_json::Value>,
    #[serde(rename = "m_Convex")]
    pub convex: Option<bool>,
    #[serde(rename = "m_CookingOptions")]
    pub cooking_options: Option<u32>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct SourceCollider {
    pub collider_id: String,
    pub game_object_id: String,
    pub transform_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub layer: u8,
    pub layer_name: String,
    pub hierarchy_active: bool,
    pub fields: UnityFields,
    pub collision_mesh: Option<MeshReference>,
    pub ancestry: Vec<serde_json::Value>,
    #[serde(rename = "worldMatrixUnityRowMajor")]
    pub unity_world: [[f64; 4]; 4],
}
impl SourceCollider {
    pub fn is_active(&self) -> bool {
        self.hierarchy_active && self.fields.enabled
    }
    pub fn world_point(&self, local: Vec3) -> Vec3 {
        xyz(transform(&self.unity_world, Vector::from(local)).coords)
    }
    pub fn box_center(&self) -> Option<Vec3> {
        self.fields
            .center
            .map(|c| self.world_point([c.x, c.y, c.z]))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct UnityPhysicsSettings {
    pub source_id: String,
    pub gravity_unity: Xyz,
    pub default_contact_offset: f32,
    pub layer_collision_matrix: [u32; 32],
    pub layer_names: BTreeMap<u8, String>,
}
impl UnityPhysicsSettings {
    fn valid(&self) -> bool {
        self.source_id == "globalgamemanagers:10"
            && [
                self.gravity_unity.x,
                self.gravity_unity.y,
                self.gravity_unity.z,
                self.default_contact_offset,
            ]
            .iter()
            .all(|v| v.is_finite())
            && self.default_contact_offset >= 0.0
            && self.layer_names.len() == 32
            && self.layer_names.keys().all(|&l| l < 32)
            && (0..32).all(|a| {
                (0..32).all(|b| {
                    (self.layer_collision_matrix[a] >> b) & 1
                        == (self.layer_collision_matrix[b] >> a) & 1
                })
            })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct PlayerCapsuleSpec {
    pub center_world: Vec3,
    pub center_local: Xyz,
    pub dimensions: Capsule,
    pub layer: u8,
    pub skin_width: f32,
    pub step_offset: f32,
    pub slope_limit_degrees: f32,
    pub min_move_distance: f32,
}
#[derive(Deserialize)]
struct PlayerShape {
    #[serde(rename = "type")]
    kind: String,
    layer: u8,
    fields: PlayerFields,
    #[serde(rename = "worldMatrixUnityRowMajor")]
    unity_world: [[f64; 4]; 4],
}
#[derive(Deserialize)]
struct PlayerFields {
    #[serde(rename = "m_Center")]
    center: Xyz,
    #[serde(rename = "m_Radius")]
    radius: f32,
    #[serde(rename = "m_Height")]
    height: f32,
    #[serde(rename = "m_SkinWidth")]
    skin_width: f32,
    #[serde(rename = "m_StepOffset")]
    step_offset: f32,
    #[serde(rename = "m_SlopeLimit")]
    slope_limit_deg: f32,
    #[serde(rename = "m_MinMoveDistance")]
    min_move_distance: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReferenceAnchor {
    pub name: String,
    pub source_role: String,
    pub object_id: String,
    pub position_unity: Vec3,
    #[serde(rename = "worldMatrixUnityRowMajor")]
    pub unity_world: [[f64; 4]; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixtureScene {
    HangarShip,
    Experimentation,
    Gordion,
    March,
    MappedOutdoor(OriginalMeshMoon),
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum OriginalMeshMoon{Assurance,Offense,Vow,Adamance}
impl OriginalMeshMoon{
 fn stock(self)->(&'static str,&'static str,&'static str,&'static str,usize,&'static str){match self{
 Self::Assurance=>("level5","level5:1443","Assets/Scenes/Level2Assurance.unity","sharedassets3.assets:34521",235,"level5:1228"),
 Self::Vow=>("level6","level6:3591","Assets/Scenes/Level3Vow.unity","sharedassets3.assets:34563",1337,"level6:3346"),
 Self::Adamance=>("level15","level15:3264","Assets/Scenes/Level10Adamance.unity","sharedassets3.assets:34519",584,"level15:2820"),
 Self::Offense=>("level12","level12:1411","Assets/Scenes/Level7Offense.unity","sharedassets3.assets:34537",246,"level12:1199"),}}
}

#[derive(Debug, Deserialize)]
struct Manifest {
    #[serde(default)]typed_selectable_level:serde_json::Value,
    schema: u32,
    source_scene: String,
    scene_name: String,
    root: String,
    #[serde(alias = "geometry_convention")]
    coordinate_conventions: String,
    colliders: Vec<SourceCollider>,
    missing: Vec<serde_json::Value>,
    #[serde(default)]
    separate_player_shapes: Vec<serde_json::Value>,
    #[serde(default)]
    reference_anchors: BTreeMap<String, ReferenceAnchor>,
    physics_settings: Option<UnityPhysicsSettings>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Representation {
    Cuboid,
    /// Full original affine corners; Unity primitive behavior under shear is not verified.
    AffineBoxHull,
    StaticTrimesh,
    /// Capsule reconstructed from the authored axial height and transverse radius.
    AxisCapsule,
    /// Source-space capsule under its full authored affine transform, trigger only; native PhysX parity unverified.
    AffineCapsuleTriggerApprox,
    Sphere,
    HeightField,
    /// Rapier's convex hull, not an assertion of identical PhysX cooking.
    UncookedConvexHull,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportStats {
    pub source_count: usize,
    pub active_solids: usize,
    pub active_sensors: usize,
    pub inactive: usize,
    pub cuboids: usize,
    pub authored_negative_box_sizes: usize,
    pub affine_box_hulls: usize,
    pub static_trimeshes: usize,
    pub convex_hulls: usize,
    pub unique_obj_files: usize,
    pub raw_player_shapes_not_imported: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerPolicy {
    #[default]
    Exclude,
    Include,
    Only,
}

/// This is geometric query filtering. It never silently pretends to implement
/// Unity query defaults, runtime IgnoreCollision/IgnoreLayerCollision, or contacts.
#[derive(Clone, Copy, Debug)]
pub struct CollisionFilter<'a> {
    pub layer_mask: u32,
    pub triggers: TriggerPolicy,
    /// For source verification/interaction pick; ordinary movement does not use this.
    pub only_source: Option<&'a str>,
    pub exclude_source: Option<&'a str>,
}
impl Default for CollisionFilter<'_> {
    fn default() -> Self {
        Self {
            layer_mask: u32::MAX,
            triggers: TriggerPolicy::Exclude,
            only_source: None,
            exclude_source: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub radius: f32,
    /// Whole capsule height including the hemisphere ends, not the segment length.
    pub height: f32,
}
impl Capsule {
    fn shape(self) -> Result<SharedShape, CollisionError> {
        if !self.radius.is_finite()
            || !self.height.is_finite()
            || self.radius <= 0.0
            || self.height < 2.0 * self.radius
            || self.height > 1000.0
        {
            return Err(CollisionError::new("unsupported capsule dimensions"));
        }
        Ok(SharedShape::capsule_y(
            self.height * 0.5 - self.radius,
            self.radius,
        ))
    }
}
#[derive(Debug)]
pub struct PointHit<'a> {
    pub source: &'a SourceCollider,
    pub distance_m: f32,
    pub world_point: Vec3,
    pub world_normal: Vec3,
}
#[derive(Debug)]
pub struct SweepHit<'a> {
    pub source: &'a SourceCollider,
    pub distance_m: f32,
    pub collider_witness_world: Vec3,
    pub collider_normal_world: Vec3,
    pub initial_penetration: bool,
}

#[derive(Debug)]
struct Imported {
    data: SourceCollider,
    shape: Representation,
    bounds: [Vec3; 2],
}
pub struct ShipCollision {
    pub source_scene: String,
    pub scene_name: String,
    pub root: String,
    pub physics_settings: Option<UnityPhysicsSettings>,
    pub raw_player_shapes_not_imported: Vec<serde_json::Value>,
    anchors: BTreeMap<String, ReferenceAnchor>,
    stats: ImportStats,
    imported: Vec<Imported>,
    by_handle: HashMap<ColliderHandle, usize>,
    by_id: BTreeMap<String, ColliderHandle>,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    query: QueryPipeline,
    authored_departure_sample_applied: bool,
}

impl ShipCollision {
    pub fn load(manifest: impl AsRef<Path>) -> Result<Self, CollisionError> {
        Self::load_fixture(manifest, FixtureScene::HangarShip)
    }

    /// Verified original outdoor level4 fixture only. It is not a loaded Unity scene
    /// and does not add the HangarShip or procedural interiors to this world.
    pub fn load_experimentation(manifest: impl AsRef<Path>) -> Result<Self, CollisionError> {
        Self::load_fixture(manifest, FixtureScene::Experimentation)
    }

    pub fn load_gordion(manifest: impl AsRef<Path>) -> Result<Self, CollisionError> {
        Self::load_fixture(manifest,FixtureScene::Gordion)
    }

    pub fn load_march(manifest: impl AsRef<Path>) -> Result<Self, CollisionError> {
        Self::load_fixture(manifest,FixtureScene::March)
    }

    /// Only actual, completely enumerated original mesh-based moon surfaces. No proxy plane.
    pub fn load_original_mesh_moon(manifest:impl AsRef<Path>,moon:OriginalMeshMoon)->Result<Self,CollisionError>{Self::load_fixture(manifest,FixtureScene::MappedOutdoor(moon))}

    fn load_fixture(
        manifest: impl AsRef<Path>,
        scene: FixtureScene,
    ) -> Result<Self, CollisionError> {
        let path = manifest
            .as_ref()
            .canonicalize()
            .map_err(|e| io_error(manifest.as_ref(), e))?;
        let source_root = path
            .parent()
            .ok_or_else(|| CollisionError::new("manifest has no parent"))?;
        let file = bounded(&path, MAX_MANIFEST)?;
        let manifest: Manifest =
            serde_json::from_reader(BufReader::new(file.take(MAX_MANIFEST + 1)))
                .map_err(|e| CollisionError::new(format!("invalid manifest: {e}")))?;
        let (source, root, name) = match scene {
            FixtureScene::HangarShip => ("level3", "level3:2750", None),
            FixtureScene::Gordion => ("level7","level7:1466",Some("Assets/Scenes/CompanyBuilding.unity")),
            FixtureScene::MappedOutdoor(p)=>{let(s,root,project,_,_,_)=p.stock();(s,root,Some(project))},
            FixtureScene::March => ("level9","level9:2690",Some("Assets/Scenes/Level4March.unity")),
            FixtureScene::Experimentation => (
                "level4",
                "level4:2082",
                Some("Assets/Scenes/Level1Experimentation.unity"),
            ),
        };
        if manifest.schema != 1
            || manifest.source_scene != source
            || manifest.root != root
            || name.is_some_and(|name| name != manifest.scene_name)
            || !manifest.coordinate_conventions.contains("mirrored X")
            || manifest.colliders.is_empty()
            || manifest.colliders.len() > MAX_COLLIDERS
            || !manifest.missing.is_empty()
            || matches!(scene, FixtureScene::MappedOutdoor(m) if {let(s,_,project,asset,count,door)=m.stock();manifest.colliders.len()!=count || manifest.physics_settings.is_none() || !manifest.reference_anchors.contains_key(door) || manifest.typed_selectable_level["source_id"]!=asset || manifest.typed_selectable_level["build_scene_path"]!=project || !manifest.colliders.iter().all(|c| c.collider_id.split_once(':').is_some_and(|(l,_)|l==s))})
            || (scene == FixtureScene::March && (manifest.colliders.len()!=756
                || manifest.physics_settings.is_none()
                || !manifest.colliders.iter().all(|c|c.collider_id.starts_with("level9:"))
                || !["level9:3979","level9:3349","level9:3666"].iter().all(|id|manifest.reference_anchors.contains_key(*id))))
            || (scene == FixtureScene::Gordion && (manifest.colliders.len()!=150
                || manifest.physics_settings.is_none()
                || !manifest.colliders.iter().all(|c|c.collider_id.starts_with("level7:"))
                || !["level7:1179","level7:1390","level7:1626"].iter().all(|id|manifest.reference_anchors.contains_key(*id))))
            || (scene == FixtureScene::Experimentation
                && (manifest.colliders.len() != 541
                    || manifest.physics_settings.is_none()
                    || !["level4:1817", "level4:1842", "level4:2141"]
                        .iter()
                        .all(|id| manifest.reference_anchors.contains_key(*id))))
            || manifest.reference_anchors.values().any(|a| {
                !affine(&a.unity_world)
                    || a.position_unity.iter().enumerate().any(|(i, x)| {
                        !x.is_finite() || (*x != a.unity_world[i][3] as f32 && (*x as f64 - a.unity_world[i][3]).abs() > 2e-5)
                    })
            })
        {
            return Err(CollisionError::new(format!(
                "unsupported or incomplete {source} collision manifest"
            )));
        }
        if manifest
            .physics_settings
            .as_ref()
            .is_some_and(|p| !p.valid())
        {
            return Err(CollisionError::new(
                "invalid serialized Unity physics settings",
            ));
        }
        let mut stats = ImportStats {
            raw_player_shapes_not_imported: manifest.separate_player_shapes.len(),
            ..Default::default()
        };
        let mut imported = Vec::new();
        let mut by_handle = HashMap::new();
        let mut by_id = BTreeMap::new();
        let bodies = RigidBodySet::new();
        let mut colliders = ColliderSet::new();
        let mut meshes: BTreeMap<String, SrcMesh> = BTreeMap::new();
        let mut shape_rows=manifest.colliders;
        let mut terrain_shape=None;
        if scene==FixtureScene::March {
            let (row,shape)=march::native_terrain(source_root)?;
            shape_rows.push(row);terrain_shape=Some(shape);
        }else if let FixtureScene::MappedOutdoor(m @ (OriginalMeshMoon::Vow | OriginalMeshMoon::Adamance))=scene{
            let (row,shape)=additional_terrain::load(source_root,m)?;shape_rows.push(row);terrain_shape=Some(shape);
        }
        for row in shape_rows {
            let id = row.collider_id.clone();
            if row.layer >= 32
                || row.ancestry.is_empty()
                || by_id.contains_key(&id)
                || !affine(&row.unity_world)
            {
                return Err(CollisionError::new(format!(
                    "invalid identity, layer or transform at {id}"
                )));
            }
            let (builder, representation) = match row.kind.as_str() {
                "BoxCollider" => box_builder(&row),
                "MeshCollider" => mesh_builder(source_root, &row, &mut meshes),
                "SphereCollider" if matches!(scene,FixtureScene::March|FixtureScene::MappedOutdoor(_)) => march::sphere(&row),
                "TerrainCollider" if matches!((scene,id.as_str()),(FixtureScene::March,"level9:6759")|(FixtureScene::MappedOutdoor(OriginalMeshMoon::Vow),"level6:9509")|(FixtureScene::MappedOutdoor(OriginalMeshMoon::Adamance),"level15:7266")) => terrain_shape.take()
                    .map(|s|(s,Representation::HeightField)).ok_or_else(||CollisionError::new("duplicate original heightfield")),
                "CapsuleCollider" if scene==FixtureScene::MappedOutdoor(OriginalMeshMoon::Adamance) && id=="level15:7176"=>authored_sensor::native_tree_sensor(&row),
                "CapsuleCollider" if matches!(scene,FixtureScene::Experimentation|FixtureScene::March|FixtureScene::MappedOutdoor(_)) => {
                    capsule_builder(&row)
                }
                _ => Err(CollisionError::new(format!(
                    "unsupported collider {}",
                    row.kind
                ))),
            }
            .map_err(|e| CollisionError::new(format!("{id} {}: {e}", row.name)))?;
            let membership = Group::from_bits_retain(1u32 << row.layer);
            let target_mask = manifest
                .physics_settings
                .as_ref()
                .map(|settings| {
                    Group::from_bits_retain(settings.layer_collision_matrix[row.layer as usize])
                })
                .unwrap_or(Group::ALL);
            let k = colliders.insert(
                builder
                    .enabled(row.is_active())
                    .sensor(row.fields.trigger)
                    .collision_groups(InteractionGroups::new(membership, target_mask))
                    .build(),
            );
            by_handle.insert(k, imported.len());
            by_id.insert(id, k);
            if row
                .fields
                .size
                .is_some_and(|s| s.x < 0.0 || s.y < 0.0 || s.z < 0.0)
            {
                stats.authored_negative_box_sizes += 1;
            }
            match representation {
                Representation::Cuboid => stats.cuboids += 1,
                Representation::AffineBoxHull => stats.affine_box_hulls += 1,
                Representation::StaticTrimesh => stats.static_trimeshes += 1,
                Representation::UncookedConvexHull => stats.convex_hulls += 1,
                Representation::AxisCapsule | Representation::AffineCapsuleTriggerApprox | Representation::Sphere | Representation::HeightField => {}
            }
            if row.is_active() {
                if row.fields.trigger {
                    stats.active_sensors += 1;
                } else {
                    stats.active_solids += 1;
                }
            } else {
                stats.inactive += 1;
            }
            let aabb = colliders.get(k).expect("just inserted").compute_aabb();
            imported.push(Imported {
                data: row,
                shape: representation,
                bounds: [xyz(aabb.mins.coords), xyz(aabb.maxs.coords)],
            });
        }
        stats.source_count = imported.len();
        stats.unique_obj_files = meshes.len();
        let mut query = QueryPipeline::new();
        query.update(&colliders);
        Ok(Self {
            source_scene: manifest.source_scene,
            scene_name: manifest.scene_name,
            root: manifest.root,
            physics_settings: manifest.physics_settings,
            raw_player_shapes_not_imported: manifest.separate_player_shapes,
            anchors: manifest.reference_anchors,
            stats,
            imported,
            by_handle,
            by_id,
            bodies,
            colliders,
            query,
            authored_departure_sample_applied: false,
        })
    }

    /// Static project matrix, without per-object overrides, runtime physics calls,
    /// controller contacts or Unity query-specific layer masks.
    pub fn filter_for_unity_layer(
        &self,
        layer: u8,
        triggers: TriggerPolicy,
    ) -> Result<CollisionFilter<'static>, CollisionError> {
        let p = self
            .physics_settings
            .as_ref()
            .ok_or_else(|| CollisionError::new("source project layer matrix unavailable"))?;
        let layer_mask = *p
            .layer_collision_matrix
            .get(layer as usize)
            .ok_or_else(|| CollisionError::new("source layer out of range"))?;
        Ok(CollisionFilter {
            layer_mask,
            triggers,
            ..Default::default()
        })
    }

    /// Certificate of dimensions/initial pose only. This shape is not inserted into
    /// the static world, and CharacterController behaviors are not implemented here.
    pub fn original_player_capsule(&self, id: &str) -> Result<PlayerCapsuleSpec, CollisionError> {
        let data = self
            .raw_player_shapes_not_imported
            .iter()
            .find(|r| r.get("collider_id").and_then(|v| v.as_str()) == Some(id))
            .ok_or_else(|| {
                CollisionError::new(format!("source character collider not found: {id}"))
            })?;
        let p: PlayerShape = serde_json::from_value(data.clone())
            .map_err(|e| CollisionError::new(format!("invalid original player shape: {e}")))?;
        if p.kind != "CharacterController" || p.layer >= 32 || !affine(&p.unity_world) {
            return Err(CollisionError::new(
                "not an original player character controller",
            ));
        }
        let dimensions = Capsule {
            radius: p.fields.radius,
            height: p.fields.height,
        };
        dimensions.shape()?;
        let c = xyz(transform(&p.unity_world, p.fields.center.vector()).coords);
        finite(c)?;
        Ok(PlayerCapsuleSpec {
            center_world: c,
            center_local: p.fields.center,
            dimensions,
            layer: p.layer,
            skin_width: p.fields.skin_width,
            step_offset: p.fields.step_offset,
            slope_limit_degrees: p.fields.slope_limit_deg,
            min_move_distance: p.fields.min_move_distance,
        })
    }

    pub fn anchor(&self, id: &str) -> Option<&ReferenceAnchor> {
        self.anchors.get(id)
    }

    pub fn capsule_count(&self) -> usize {
        self.imported
            .iter()
            .filter(|row| row.shape == Representation::AxisCapsule)
            .count()
    }

    pub fn stats(&self) -> ImportStats {
        self.stats
    }
    pub fn sources(&self) -> impl ExactSizeIterator<Item = (&SourceCollider, Representation)> {
        self.imported.iter().map(|x| (&x.data, x.shape))
    }
    pub fn source(&self, id: &str) -> Option<(&SourceCollider, Representation)> {
        let item = self.record(*self.by_id.get(id)?)?;
        Some((&item.data, item.shape))
    }
    pub fn world_bounds(&self, id: &str) -> Option<[Vec3; 2]> {
        self.record(*self.by_id.get(id)?).map(|row| row.bounds)
    }
    pub fn raycast(
        &self,
        origin: Vec3,
        dir: Vec3,
        distance_m: f32,
        filter: CollisionFilter<'_>,
    ) -> Result<Option<PointHit<'_>>, CollisionError> {
        let unit = direction(dir, distance_m)?;
        finite(origin)?;
        if let Some(id) = filter.only_source {
            // Rapier's QBVH already accelerates other casts. On an explicit
            // single-target ray, a conservative miss avoids traversing the ship.
            let Some(target) = self.by_id.get(id).and_then(|h| self.record(*h)) else {
                return Ok(None);
            };
            if !ray_may_reach(target.bounds, origin, xyz(unit), distance_m) {
                return Ok(None);
            }
        }
        let ray = Ray::new(Point::from(origin), unit);
        let predicate = |h, c: &Collider| self.permits(h, c, filter);
        let query = QueryFilter {
            predicate: Some(&predicate),
            ..Default::default()
        };
        Ok(self
            .query
            .cast_ray_and_get_normal(&self.bodies, &self.colliders, &ray, distance_m, true, query)
            .map(|(h, hit)| PointHit {
                source: &self.record(h).expect("internal source").data,
                distance_m: hit.time_of_impact,
                world_point: xyz(ray.point_at(hit.time_of_impact).coords),
                world_normal: xyz(hit.normal),
            }))
    }

    pub fn sweep_capsule(
        &self,
        center: Vec3,
        capsule: Capsule,
        dir: Vec3,
        distance_m: f32,
        filter: CollisionFilter<'_>,
    ) -> Result<Option<SweepHit<'_>>, CollisionError> {
        let unit = direction(dir, distance_m)?;
        finite(center)?;
        let pos = Isometry::translation(center[0], center[1], center[2]);
        let shape = capsule.shape()?;
        let predicate = |h, c: &Collider| self.permits(h, c, filter);
        let query = QueryFilter {
            predicate: Some(&predicate),
            ..Default::default()
        };
        let options = ShapeCastOptions {
            max_time_of_impact: distance_m,
            target_distance: 0.0,
            stop_at_penetration: true,
            compute_impact_geometry_on_penetration: true,
        };
        let Some((handle, hit)) = self.query.cast_shape(
            &self.bodies,
            &self.colliders,
            &pos,
            &unit,
            shape.as_ref(),
            options,
            query,
        ) else {
            return Ok(None);
        };
        // Parry can report PenetratingOrWithinTargetDist for a grazing triangle
        // even at positive TOI from a separated pose. Keep its blocking contact,
        // but label the start as embedded only when the two actual shapes intersect.
        let initial_penetration = if hit.status
            == rapier3d::parry::query::ShapeCastStatus::PenetratingOrWithinTargetDist
        {
            let other = &self.colliders[handle];
            rapier3d::parry::query::intersection_test(
                other.position(),
                other.shape(),
                &pos,
                shape.as_ref(),
            )
            .map_err(|_| CollisionError::new("unsupported initial-overlap shape pair"))?
        } else {
            false
        };
        Ok(Some(SweepHit {
            source: &self.record(handle).expect("internal source").data,
            distance_m: hit.time_of_impact,
            collider_witness_world: xyz(hit.witness1.coords),
            collider_normal_world: xyz(*hit.normal1),
            initial_penetration,
        }))
    }

    /// Exact overlap with the original shapes; used for RoundManager's audible-noise listener query.
    pub fn overlaps_sphere(&self,center:Vec3,radius:f32,filter:CollisionFilter<'_>)->Result<Vec<&SourceCollider>,CollisionError>{
        finite(center)?;if !radius.is_finite()||radius<=0.||radius>2048.{return Err(CollisionError::new("invalid source noise sphere"))}
        let at=Isometry::translation(center[0],center[1],center[2]);let shape=Ball::new(radius);
        let predicate=|h,c:&Collider|self.permits(h,c,filter);
        let q=QueryFilter{predicate:Some(&predicate),..Default::default()};
        let mut rows=Vec::new();self.query.intersections_with_shape(&self.bodies,&self.colliders,&at,&shape,q,|h|{
            rows.push(&self.record(h).expect("internal source").data);true});
        rows.sort_by(|a,b|a.collider_id.cmp(&b.collider_id));Ok(rows)
    }
    pub fn overlaps_capsule(
        &self,
        center: Vec3,
        capsule: Capsule,
        filter: CollisionFilter<'_>,
    ) -> Result<Vec<&SourceCollider>, CollisionError> {
        finite(center)?;
        let pos = Isometry::translation(center[0], center[1], center[2]);
        let shape = capsule.shape()?;
        let predicate = |h, c: &Collider| self.permits(h, c, filter);
        let query = QueryFilter {
            predicate: Some(&predicate),
            ..Default::default()
        };
        let mut rows = Vec::new();
        self.query.intersections_with_shape(
            &self.bodies,
            &self.colliders,
            &pos,
            shape.as_ref(),
            query,
            |h| {
                rows.push(&self.record(h).expect("internal source").data);
                true
            },
        );
        rows.sort_by(|a, b| a.collider_id.cmp(&b.collider_id));
        Ok(rows)
    }

    fn record(&self, h: ColliderHandle) -> Option<&Imported> {
        self.imported.get(*self.by_handle.get(&h)?)
    }
    fn permits(&self, h: ColliderHandle, c: &Collider, f: CollisionFilter<'_>) -> bool {
        let Some(row) = self.record(h) else {
            return false;
        };
        c.is_enabled()
            && (self.authored_departure_sample_applied || row.data.is_active())
            && f.layer_mask & (1u32 << row.data.layer) != 0
            && f.only_source.is_none_or(|id| id == row.data.collider_id)
            && f.exclude_source.is_none_or(|id| id != row.data.collider_id)
            && match f.triggers {
                TriggerPolicy::Exclude => !c.is_sensor(),
                TriggerPolicy::Only => c.is_sensor(),
                TriggerPolicy::Include => true,
            }
    }
}

fn ray_may_reach(bounds: [Vec3; 2], origin: Vec3, unit: Vec3, length: f32) -> bool {
    if !bounds.iter().flatten().all(|v| v.is_finite()) {
        // Uncertain bounds must not cull an otherwise valid query.
        return true;
    }
    let mut lo = 0.0_f64;
    let mut hi = length as f64;
    for i in 0..3 {
        let o = origin[i] as f64;
        let d = unit[i] as f64;
        let mn = bounds[0][i] as f64;
        let mx = bounds[1][i] as f64;
        let scale = o.abs().max(mn.abs()).max(mx.abs()).max(1.0);
        // Bounding boxes are recorded from Rapier's f32 colliders; expand to
        // leave room for their rotation/translation and the final narrow-phase.
        let pad = 1.0e-4 + 16.0 * f32::EPSILON as f64 * scale;
        let a = mn - pad - o;
        let b = mx + pad - o;
        if d == 0.0 {
            if a > 0.0 || b < 0.0 {
                return false;
            }
            continue;
        }
        let x = a / d;
        let y = b / d;
        lo = lo.max(x.min(y));
        hi = hi.min(x.max(y));
        if lo > hi {
            return false;
        }
    }
    true
}

fn transform(mat: &[[f64; 4]; 4], p: Vector<f32>) -> Point<f32> {
    let v = [p.x as f64, p.y as f64, p.z as f64, 1.0];
    Point::from(std::array::from_fn::<_, 3, _>(|i| {
        ((0..4).map(|j| mat[i][j] * v[j]).sum::<f64>()) as f32
    }))
}
fn affine(mat: &[[f64; 4]; 4]) -> bool {
    mat.iter().flatten().all(|v| v.is_finite() && v.abs() < 1e6) && mat[3] == [0.0, 0.0, 0.0, 1.0]
}
fn linear(mat: &[[f64; 4]; 4]) -> Matrix3<f32> {
    Matrix3::from_fn(|r, c| mat[r][c] as f32)
}
fn xyz(v: Vector<f32>) -> Vec3 {
    [v.x, v.y, v.z]
}
pub fn mirrored_x(point_or_dir: Vec3) -> Vec3 {
    [-point_or_dir[0], point_or_dir[1], point_or_dir[2]]
}
fn finite(v: Vec3) -> Result<(), CollisionError> {
    if v.iter().all(|v| v.is_finite() && v.abs() <= 1.0e6) {
        Ok(())
    } else {
        Err(CollisionError::new("invalid query coordinate"))
    }
}
fn direction(dir: Vec3, distance: f32) -> Result<Vector<f32>, CollisionError> {
    finite(dir)?;
    let v = Vector::from(dir);
    if !distance.is_finite() || !(0.0..=1.0e6).contains(&distance) || v.norm() <= 1e-8 {
        return Err(CollisionError::new(
            "invalid ray/shape sweep distance or direction",
        ));
    }
    Ok(v.normalize())
}
fn io_error(path: &Path, e: io::Error) -> CollisionError {
    CollisionError::new(format!("{}: {e}", path.display()))
}
fn bounded(path: &Path, max: u64) -> Result<File, CollisionError> {
    let file = File::open(path).map_err(|e| io_error(path, e))?;
    let meta = file.metadata().map_err(|e| io_error(path, e))?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > max {
        return Err(CollisionError::new(format!(
            "input is not a bounded regular file: {}",
            path.display()
        )));
    }
    Ok(file)
}

fn box_builder(row: &SourceCollider) -> Result<(ColliderBuilder, Representation), CollisionError> {
    let c = row
        .fields
        .center
        .ok_or_else(|| CollisionError::new("box center missing"))?
        .vector();
    let size = row
        .fields
        .size
        .ok_or_else(|| CollisionError::new("box size missing"))?
        .vector();
    if size
        .iter()
        .any(|x| !x.is_finite() || x.abs() <= 1e-8 || x.abs() > 1e6)
        || c.iter().any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err(CollisionError::new("invalid box geometry"));
    }
    // The unordered set of authored box corners is invariant to a signed axis.
    let size = size.map(|axis| axis.abs());
    let basis = linear(&row.unity_world);
    let sz = Vector::new(
        basis.column(0).norm(),
        basis.column(1).norm(),
        basis.column(2).norm(),
    );
    if sz.min() <= 1e-7 || basis.determinant().abs() <= 1e-15 {
        return Err(CollisionError::new("singular box transform"));
    }
    let u = basis.column(0) / sz.x;
    let v = basis.column(1) / sz.y;
    let w = basis.column(2) / sz.z;
    if u.dot(&v).abs().max(v.dot(&w).abs()).max(u.dot(&w).abs()) <= 1e-5 {
        // A cuboid is symmetric along each local axis; use a proper rotation even
        // if the world basis is mirrored. Box center still uses original signs.
        let z = if u.cross(&v).dot(&w) < 0.0 { -w } else { w };
        let basis = Rotation3::from_matrix_unchecked(Matrix3::from_columns(&[u, v, z]));
        let rot = UnitQuaternion::from_rotation_matrix(&basis);
        let p = transform(&row.unity_world, c);
        let half = (size * 0.5).component_mul(&sz);
        let position = Isometry::from_parts(Translation3::from(p.coords), rot);
        // Long, thin map boxes cause f32 capsule GJK to miss the supporting plane
        // by centimetres even when both shapes start separated. Subdivide only
        // along the long axis in box-local space. The union is the original solid,
        // with one collider id/filter; no capsule shrink or contact suppression.
        let major=half.imax();
        if half[major]>32.0 && half[major]>32.0*half.min() {
            let parts=((half[major]*2.0/8.0).ceil() as usize).next_power_of_two().clamp(2,256);
            let mut section=half; section[major]/=parts as f32;
            let block=SharedShape::cuboid(section.x,section.y,section.z);
            let pieces=(0..parts).map(|i|{
                let mut shift=Vector::zeros();
                shift[major]=section[major]*(2.0*i as f32+1.0-parts as f32);
                (Isometry::translation(shift.x,shift.y,shift.z),block.clone())
            }).collect();
            return Ok((ColliderBuilder::compound(pieces).position(position),Representation::Cuboid));
        }
        return Ok((
            ColliderBuilder::cuboid(half.x, half.y, half.z).position(position),
            Representation::Cuboid,
        ));
    }
    // Very long sheared boxes become convex hulls. GJK estimates on a single
    // 582 m support hull can disagree by centimetres for a player capsule.
    // Use adjacent equal parametric slices of the *same* affine solid, local
    // vertices near the part origin. Shared boundaries meet exactly in the
    // source parameterization. Keep a single source collider, filter and ID.
    let lengths=size.component_mul(&sz);
    let major=lengths.imax();
    if lengths[major]>64. && lengths[major]>32.*lengths.min() {
        let parts=((lengths[major]/8.).ceil() as usize).clamp(2,256);
        let mut seg_size=size;seg_size[major]/=parts as f32;
        let mut vertices=Vec::with_capacity(8);
        for x in [-0.5,0.5]{for y in [-0.5,0.5]{for z in [-0.5,0.5]{
            vertices.push(Point::from(basis*seg_size.component_mul(&Vector::new(x,y,z))));
        }}}
        let shape=SharedShape::convex_hull(&vertices)
            .ok_or_else(||CollisionError::new("degenerate affine box slice"))?;
        let subshapes=(0..parts).map(|i|{
            let mut p=c;p[major]+=size[major]*((i as f32+0.5)/parts as f32-0.5);
            let p=transform(&row.unity_world,p);
            (Isometry::translation(p.x,p.y,p.z),shape.clone())
        }).collect();
        return Ok((ColliderBuilder::compound(subshapes),Representation::AffineBoxHull));
    }

    let mut pts = Vec::with_capacity(8);
    for a in [-0.5, 0.5] {
        for b in [-0.5, 0.5] {
            for d in [-0.5, 0.5] {
                pts.push(transform(
                    &row.unity_world,
                    c + size.component_mul(&Vector::new(a, b, d)),
                ));
            }
        }
    }
    ColliderBuilder::convex_hull(&pts)
        .map(|b| (b, Representation::AffineBoxHull))
        .ok_or_else(|| CollisionError::new("could not preserve affine box corners"))
}

fn capsule_builder(
    row: &SourceCollider,
) -> Result<(ColliderBuilder, Representation), CollisionError> {
    let center = row
        .fields
        .center
        .ok_or_else(|| CollisionError::new("capsule center missing"))?
        .vector();
    let radius = row
        .fields
        .radius
        .ok_or_else(|| CollisionError::new("capsule radius missing"))?;
    let height = row
        .fields
        .height
        .ok_or_else(|| CollisionError::new("capsule height missing"))?;
    let axis = row
        .fields
        .direction
        .ok_or_else(|| CollisionError::new("capsule axis missing"))? as usize;
    if axis >= 3
        || !radius.is_finite()
        || !height.is_finite()
        || radius <= 0.0
        || height <= 0.0
        || radius > 1e6
        || height > 1e6
        || center.iter().any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err(CollisionError::new(
            "unsupported serialized capsule dimensions",
        ));
    }
    let basis = linear(&row.unity_world);
    let z = [
        basis.column(0).norm(),
        basis.column(1).norm(),
        basis.column(2).norm(),
    ];
    if z.iter().any(|v| !v.is_finite() || *v <= 1e-7) {
        return Err(CollisionError::new("singular capsule transform"));
    }
    let normals = [
        basis.column(0) / z[0],
        basis.column(1) / z[1],
        basis.column(2) / z[2],
    ];
    if normals[0]
        .dot(&normals[1])
        .abs()
        .max(normals[1].dot(&normals[2]).abs())
        .max(normals[0].dot(&normals[2]).abs())
        > 1e-5
    {
        return Err(CollisionError::new(
            "no verified primitive mapping for a sheared capsule",
        ));
    }
    // Unity's authored capsule dimensions include the hemispheres. The editor's
    // transform-scaled collider uses axial height and largest perpendicular radius.
    let radius = radius * z[(axis + 1) % 3].max(z[(axis + 2) % 3]);
    let half_segment = (height * z[axis] * 0.5 - radius).max(0.0);
    let center = transform(&row.unity_world, center);
    let extent = normals[axis] * half_segment;
    let shape = SharedShape::capsule(center - extent, center + extent, radius);
    Ok((ColliderBuilder::new(shape), Representation::AxisCapsule))
}
struct SrcMesh {
    source_id: String,
    points: Vec<Vector<f32>>,
    triangles: Vec<[u32; 3]>,
}
fn mesh_builder(
    root: &Path,
    row: &SourceCollider,
    cache: &mut BTreeMap<String, SrcMesh>,
) -> Result<(ColliderBuilder, Representation), CollisionError> {
    let r = row
        .collision_mesh
        .as_ref()
        .ok_or_else(|| CollisionError::new("mesh reference is missing"))?;
    if row
        .fields
        .mesh
        .as_ref()
        .and_then(|v| v.get("ref"))
        .and_then(|v| v.as_str())
        != Some(r.source_id.as_str())
    {
        return Err(CollisionError::new(
            "serialized mesh and exported source disagree",
        ));
    }
    if r.vertices == 0
        || r.triangles == 0
        || r.vertices > MAX_VERTICES
        || r.triangles > 2 * MAX_VERTICES
    {
        return Err(CollisionError::new("mesh counts exceed importer bounds"));
    }
    let relative = Path::new(&r.mesh);
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
        || relative.components().count() != 2
        || relative
            .components()
            .next()
            .is_none_or(|c| c.as_os_str() != "meshes")
        || relative.extension().is_none_or(|e| e != "obj")
    {
        return Err(CollisionError::new("invalid relative collision mesh path"));
    }
    let mesh_root = root
        .join("meshes")
        .canonicalize()
        .map_err(|e| io_error(root, e))?;
    let mesh_path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| io_error(&root.join(relative), e))?;
    if !mesh_root.starts_with(root) || !mesh_path.starts_with(&mesh_root) {
        return Err(CollisionError::new("mesh is outside fixture"));
    }
    if !cache.contains_key(&r.mesh) {
        let mesh = load_obj(&mesh_path, r)?;
        cache.insert(r.mesh.clone(), mesh);
    }
    let m = &cache[&r.mesh];
    if m.source_id != r.source_id
        || m.points.len() != r.vertices
        || m.triangles.len() != r.triangles
    {
        return Err(CollisionError::new(
            "a reused export mesh disagrees with its source",
        ));
    }
    let world: Vec<_> = m
        .points
        .iter()
        .map(|&v| transform(&row.unity_world, v))
        .collect();
    let cvx = row
        .fields
        .convex
        .ok_or_else(|| CollisionError::new("mesh convex flag missing"))?;
    let det = linear(&row.unity_world).determinant();
    if det.abs() <= 1e-15 {
        return Err(CollisionError::new("singular mesh transform"));
    }
    if cvx {
        return ColliderBuilder::convex_hull(&world)
            .map(|b| (b, Representation::UncookedConvexHull))
            .ok_or_else(|| {
                CollisionError::new("could not form a collision hull from authored mesh vertices")
            });
    }
    let mut inds = m.triangles.clone();
    if det < 0.0 {
        for tri in &mut inds {
            tri.swap(1, 2);
        }
    }
    Ok((
        ColliderBuilder::trimesh(world, inds),
        Representation::StaticTrimesh,
    ))
}

fn load_obj(path: &Path, r: &MeshReference) -> Result<SrcMesh, CollisionError> {
    let mut verts = Vec::with_capacity(r.vertices);
    let mut faces = Vec::with_capacity(r.triangles);
    let read = BufReader::new(bounded(path, MAX_OBJ)?.take(MAX_OBJ + 1));
    for (line_no, line) in read.lines().enumerate() {
        let line = line.map_err(|e| io_error(path, e))?;
        let err = || {
            CollisionError::new(format!(
                "unsupported OBJ data at {}:{}",
                path.display(),
                line_no + 1
            ))
        };
        let mut tokens = line.split_whitespace();
        match tokens.next() {
            Some("v") => {
                let mut v = [0.0_f32; 3];
                for c in &mut v {
                    *c = tokens.next().ok_or_else(&err)?.parse().map_err(|_| err())?;
                    if !c.is_finite() || c.abs() > 1e6 {
                        return Err(err());
                    }
                }
                if tokens.next().is_some() || verts.len() >= r.vertices {
                    return Err(err());
                }
                verts.push(Vector::from(mirrored_x(v)));
            }
            Some("f") => {
                let mut tri = [0u32; 3];
                for i in &mut tri {
                    let v = tokens
                        .next()
                        .ok_or_else(&err)?
                        .split('/')
                        .next()
                        .ok_or_else(&err)?;
                    *i = v
                        .parse::<u32>()
                        .ok()
                        .and_then(|x| x.checked_sub(1))
                        .ok_or_else(&err)?;
                    if *i as usize >= r.vertices {
                        return Err(err());
                    }
                }
                if tokens.next().is_some() || faces.len() >= r.triangles {
                    return Err(err());
                }
                tri.swap(1, 2); // export reversed the winding when it mirrored the X-axis
                faces.push(tri);
            }
            None | Some("vn" | "vt" | "g" | "o" | "s" | "usemtl" | "mtllib") => {}
            Some(prefix) if prefix.starts_with('#') => {}
            Some(_) => return Err(err()),
        }
    }
    if verts.len() != r.vertices || faces.len() != r.triangles {
        return Err(CollisionError::new(format!(
            "OBJ counts differ from manifest for {}",
            r.source_id
        )));
    }
    Ok(SrcMesh {
        source_id: r.source_id.clone(),
        points: verts,
        triangles: faces,
    })
}

#[cfg(test)]
mod targeted_culling_regression {
    use super::*;
    use std::path::Path;
    #[derive(Debug, PartialEq)]
    struct Snapshot<'a>(&'a str, u32, [u32; 3], [u32; 3]);
    fn snap<'a>(h: Option<PointHit<'a>>) -> Option<Snapshot<'a>> {
        h.map(|h| {
            Snapshot(
                &h.source.collider_id,
                h.distance_m.to_bits(),
                h.world_point.map(f32::to_bits),
                h.world_normal.map(f32::to_bits),
            )
        })
    }
    fn prior<'a>(
        w: &'a ShipCollision,
        o: Vec3,
        d: Vec3,
        n: f32,
        f: CollisionFilter<'_>,
    ) -> Option<Snapshot<'a>> {
        let ray = Ray::new(Point::from(o), direction(d, n).unwrap());
        let predicate = |h, c: &Collider| w.permits(h, c, f);
        let filter = QueryFilter {
            predicate: Some(&predicate),
            ..Default::default()
        };
        w.query
            .cast_ray_and_get_normal(&w.bodies, &w.colliders, &ray, n, true, filter)
            .map(|(h, r)| {
                Snapshot(
                    &w.record(h).unwrap().data.collider_id,
                    r.time_of_impact.to_bits(),
                    xyz(ray.point_at(r.time_of_impact).coords).map(f32::to_bits),
                    xyz(r.normal).map(f32::to_bits),
                )
            })
    }

    #[test]
    fn padded_source_bound_matches_prechange_rapier_output_edges_and_extremes() {
        let w = ShipCollision::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../assets/ship-collision-fixture/manifest.json"),
        )
        .unwrap();
        let mut count = 0;
        for (src, _) in w.sources() {
            let bounds = w.world_bounds(&src.collider_id).unwrap();
            let filter = CollisionFilter {
                only_source: Some(&src.collider_id),
                triggers: TriggerPolicy::Include,
                ..Default::default()
            };
            let excluded = CollisionFilter {
                exclude_source: filter.only_source,
                ..filter
            };
            let zero_layer = CollisionFilter {
                layer_mask: 0,
                ..filter
            };
            let a = bounds[0];
            let b = bounds[1];
            let center = std::array::from_fn(|i| (a[i] + b[i]) * 0.5);
            for (origin, dir, max) in [
                ([a[0] - 0.5, center[1], center[2]], [1.0, 0.0, 0.0], 0.5),
                ([a[0] - 0.5, center[1], center[2]], [1.0, 0.0, 0.0], 0.49999),
                ([b[0] + 1.0, b[1], b[2]], [-1.0, 0.0, 0.0], 2.0),
                ([b[0] + 1.0, b[1] + 1e-5, b[2]], [-1.0, 0.0, 0.0], 2.0),
                ([center[0], a[1] - 1.0, center[2]], [0.0, 1.0, 0.0], 5.0),
                ([a[0] - 0.5, center[1], center[2]], [1.0, 1e-30, 0.0], 1.0),
                (center, [0.0, 1.0, 0.0], 0.0),
                ([1.0e6, center[1], center[2]], [-1.0, 0.0, 0.0], 1.0e6),
                ([-1.0e6, center[1], center[2]], [1.0, 0.0, 0.0], 1.0e6),
                ([center[0], center[1], 1.0e6], [0.0, 0.0, -1.0], 1.0e6),
                ([1.0e6, 1.0e6, 1.0e6], [-1.0, -1.0, -1.0], 1.0e6),
            ] {
                for f in [filter, excluded, zero_layer] {
                    let got = snap(w.raycast(origin, dir, max, f).unwrap());
                    let expected = prior(&w, origin, dir, max, f);
                    assert_eq!(
                        got, expected,
                        "{} {origin:?} {dir:?} {max}",
                        src.collider_id
                    );
                    count += 1;
                }
            }
        }
        assert_eq!(count, 3861);
        assert!(ray_may_reach(
            [[0.0, 0.0, 0.0], [f32::INFINITY, 1.0, 1.0]],
            [3.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0
        ));
        assert!(ray_may_reach(
            [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
            [-1.0, 1.0, 0.5],
            [1.0, 0.0, 0.0],
            1.0
        ));
    }
}
