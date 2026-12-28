//! Two original placed Factory render batches and a fail-closed detached ingress boundary.
//! No external game run, continuous route, generated level completion or live renderer integration.
use super::{
    chain,
    entrance::{self, EntranceScene, EntranceSource, Lifecycle},
    mul, origin, Entity, FactoryEcs, SourceTile, StartRoomSource, M4, V3,
};
use crate::{check, entry::Factory, fail, read, string, vec, Experimentation, Value, F};
use entrance::runtime::{EntranceRuntime, Frame, Outcome, Player, Step};
use lre_original_physics::ShipCollision;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};
const FIRST: &str = "factory-first-tile-fixture";
const SECOND: &str = "factory-start-room-fixture";
const BASE: [&str; 2] = [FIRST, SECOND];
const INPUT: [&str; 2] = ["sharedassets3.assets:8270", "sharedassets3.assets:2840"];
const TRANSFORM: [&str; 2] = ["sharedassets3.assets:18086", "sharedassets3.assets:18002"];
const BATCH_COUNTS: [(usize, u64); 2] = [(2, 12), (21, 9835)];
const DERIVED: &str = "lre-factory-detached-diagnostic-batch-v1";
const NAME: &str = "factory-ingress-detached.render.json";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Scene {
    ExperimentationOuter,
    FactoryTwoRoomDiagnostic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum LiveBlocker {
    ContinuousOriginalApproachUnverified,
    OriginalFullDungeonLifecycleUnverified,
    WindowAndOriginalEffectsNotIntegrated,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub room_prefab: String,
    pub source_fixture_relative_path: String,
    pub diagnostic_manifest_relative_path: String,
    pub root_world_unity: V3,
    pub instance_count: usize,
    pub triangle_instances: u64,
    pub document: Value,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Packet {
    pub scope: &'static str,
    pub map_seed: i32,
    pub diagnostic_only: bool,
    pub live_release_allowed: bool,
    pub live_blockers: [LiveBlocker; 3],
    pub batches: [Batch; 2],
    pub isolated_placement_colliders: Vec<super::ColliderComponent>,
    pub detached_entrance: Option<entrance::Spawned>,
    pub main_outside_interaction_box: &'static str,
    pub main_inside_interaction_box: &'static str,
    pub fire_exit_scope: &'static str,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundaryStep {
    pub result: Step,
    pub diagnostic_scene_change: Option<Scene>,
    pub may_publish_live: bool,
}
pub struct DetachedIngress {
    root: PathBuf,
    layout: FactoryEcs,
    real_outdoor: ShipCollision,
    entrance_source: EntranceSource,
    entrance: EntranceScene,
    runtime: EntranceRuntime,
    batches: [Batch; 2],
    map_seed: i32,
}
fn m(v: &Value) -> F<M4> {
    serde_json::from_value(v.clone()).map_err(fail)
}
fn reconstruct(ancestry: &[Value]) -> F<M4> {
    check(
        !ancestry.is_empty() && ancestry.len() <= 16,
        "outside verified Factory render hierarchy",
    )?;
    ancestry.iter().try_fold(
        [
            [1., 0., 0., 0.],
            [0., 1., 0., 0.],
            [0., 0., 1., 0.],
            [0., 0., 0., 1.],
        ],
        |p, v| Ok(mul(p, entrance::signed_local(v)?)),
    )
}
fn good(a: M4, b: M4) -> bool {
    a.into_iter()
        .flatten()
        .zip(b.into_iter().flatten())
        .all(|(x, y)| x.is_finite() && y.is_finite() && (x - y).abs() < 2e-6)
}
fn axis(p: [f64; 3]) -> Value {
    let [x, y, z] = p;
    serde_json::json!({"x":x,"y":y,"z":z})
}
fn q(v: [f64; 4]) -> Value {
    let [x, y, z, w] = v;
    serde_json::json!({"x":x,"y":y,"z":z,"w":w})
}
fn assert_asset(base: &Path, rel: &str, ext: &str) -> F<()> {
    let p = Path::new(rel);
    check(
        p.components().count() >= 2
            && p.components().count() <= 3
            && p.components().all(|c| matches!(c, Component::Normal(_)))
            && p.extension().is_some_and(|x| x == ext),
        "unexpected source render-relative asset path",
    )?;
    let full = base.join(rel).canonicalize().map_err(fail)?;
    check(
        full.starts_with(base) && full.is_file(),
        "renderer asset escapes source fixture",
    )?;
    Ok(())
}
fn check_references(base: &Path, id: &Value) -> F<()> {
    if id.is_null() {
        return Ok(());
    }
    if let Some(material) = id["material"].as_str() {
        assert_asset(base, material, "json")?;
        let source = read(&base.join(material))?;
        check(
            source["source_id"] == id["material_id"]
                && source["texture"] == id["texture"]
                && source["texture_id"] == id["texture_id"],
            "render material does not match original identifier/texture binding",
        )?;
    } else {
        check(
            id["texture"].is_null(),
            "render source texture without original material",
        )?;
    }
    if let Some(t) = id["texture"].as_str() {
        assert_asset(base, t, "png")?;
    }
    Ok(())
}
fn build_batch(
    root: &Path,
    stage: usize,
    f: &Value,
    gen_chain: &[Value],
    layout: &FactoryEcs,
) -> F<Batch> {
    let base = root
        .join("assets")
        .join(BASE[stage])
        .canonicalize()
        .map_err(fail)?;
    let entity = if stage == 0 { Entity(1) } else { Entity(5) };
    let tile = layout
        .tiles
        .get(&entity)
        .ok_or("missing genuine placed room")?;
    check(
        tile.prefab == INPUT[stage]
            && tile.main_path_depth == stage as u32
            && tile.source_root == "level4:1681",
        "render kind does not match verified original Factory placement",
    )?;
    let rows = vec(f, "instances")?;
    check(
        rows.len() == BATCH_COUNTS[stage].0,
        "renderer source instance count changed",
    )?;
    let mut result = Vec::new();
    let mut geometry_count = 0;
    let mut renderers = BTreeSet::new();
    for row in rows {
        let own = string(row, "renderer_id")?;
        check(
            renderers.insert(own),
            "duplicate genuine source renderer PPtr",
        )?;
        check(
            row["mesh_in_world_space"] == false && row["geometry"]["source_id"] == row["mesh_id"],
            "refuse world-baked or mismatched mesh",
        )?;
        let mesh = string(row, "mesh")?;
        assert_asset(&base, mesh, "obj")?;
        let original_chain = vec(row, "ancestry")?;
        let relative = if stage == 0 {
            vec(row, "tile_relative_ancestry")?
        } else {
            original_chain
        };
        check(
            relative.len() > 1
                && relative[0]["id"] == TRANSFORM[stage]
                && relative[0]["object_id"] == INPUT[stage]
                && relative
                    .last()
                    .is_some_and(|x| x["id"] == row["transform_id"]),
            "invalid source root/renderer ownership",
        )?;
        let mut mounted = relative.clone();
        let authored_m = reconstruct(original_chain)?;
        check(
            good(authored_m, m(&row["worldMatrixUnityRowMajor"])?),
            "source-only renderer reference matrix differs",
        )?;
        mounted[0]["localPosition"] = axis(tile.local_position);
        mounted[0]["localRotation"] = q(tile.local_rotation);
        // Keep real source scale and reflection. Prefix actual source level4 root from original manifest.
        let mut composed = gen_chain.to_vec();
        composed.extend(mounted);
        let world = reconstruct(&composed)?;
        check(
            good(
                world,
                mul(
                    reconstruct(&composed[..gen_chain.len() + 1])?,
                    reconstruct(&relative[1..])?,
                ),
            ),
            "mounted renderer hierarchy does not reconstruct",
        )?;
        if stage == 0 {
            check(
                good(world, authored_m),
                "first true runtime placement moved",
            )?;
        }
        let submeshes = vec(row, "materials_by_submesh")?;
        check(
            !submeshes.is_empty(),
            "no verified original source materials",
        )?;
        for material in submeshes {
            check_references(&base, material)?;
        }
        let tris = row["geometry"]["triangles"]
            .as_u64()
            .ok_or("missing real authored triangle count")?;
        geometry_count += tris;
        let mut item = row.clone();
        item["ancestry"] = serde_json::to_value(&composed).map_err(fail)?;
        item["worldMatrixUnityRowMajor"] = serde_json::to_value(world).map_err(fail)?;
        item["sourceAncestry"] = item["ancestry"].clone();
        item["sourceWorldMatrixUnityRowMajor"] = item["worldMatrixUnityRowMajor"].clone();
        item["originalFixtureAncestry"] = serde_json::to_value(original_chain).map_err(fail)?;
        item["originalFixtureMatrixUnityRowMajor"] = row["worldMatrixUnityRowMajor"].clone();
        item["runtimePlacementSource"] = serde_json::json!({"root":tile.source_root,"tile":tile.native_tile,"prefab":tile.prefab,"pathDepth":tile.main_path_depth});
        result.push(item);
    }
    check(
        geometry_count == BATCH_COUNTS[stage].1,
        "original renderer topology mismatch",
    )?;
    let source_scene = "level4-detached-factory-ingress";
    Ok(Batch {
        room_prefab: tile.prefab.clone(),
        source_fixture_relative_path: format!("assets/{}/manifest.json", BASE[stage]),
        diagnostic_manifest_relative_path: format!("assets/{}/{}", BASE[stage], NAME),
        root_world_unity: tile.world_position,
        instance_count: rows.len(),
        triangle_instances: geometry_count,
        document: serde_json::json!({"schema":1,"scope":DERIVED,"source_scene":source_scene,
            "room_prefab":tile.prefab,"diagnostic_only":true,"live_release_allowed":false,
            "scene_name":"Detached exact original Factory placement",
            "root":tile.source_root,"coordinates":"Original unmirrored Unity pose matrices; original OBJ mirrored in renderer exactly once",
            "instances":result}),
    })
}
impl DetachedIngress {
    /// Builds only the two authentic original initial tiles and binds known real colliders.
    /// No click can move a player across this entry until the caller explicitly activates detached replay.
    pub fn load(port_root: &Path, map_seed: i32) -> F<Self> {
        let root = port_root.canonicalize().map_err(fail)?;
        let assets = root.join("assets");
        let graph = assets.join("original-factory-dungen.json");
        let experiment =
            Experimentation::load(&graph, &assets.join("original-spawn-serialized.json"))?;
        let input = experiment.first_floor(map_seed, true);
        let factory = Factory::load(&graph)?;
        let plan = factory.first_main_path(&input)?; // rejects the other two variants; never synthesizes replacement room.
        let original_first = assets.join(FIRST).join("manifest.json");
        let original_second = assets.join(SECOND).join("manifest.json");
        let a = SourceTile::load(
            &original_first,
            &assets.join("ship-collision-fixture/manifest.json"),
        )?;
        let b = StartRoomSource::load(&original_second)?;
        let mut layout = FactoryEcs::default();
        layout.admit_first(&a, &plan)?;
        layout.admit_second(&b, &factory, &plan)?;
        let f = read(&original_first)?;
        let s = read(&original_second)?;
        let ref_root = &f["source_generation_origin"];
        let gen = vec(ref_root, "ancestry")?;
        let native_gen = chain(gen)?;
        check(
            good(native_gen, m(&ref_root["world_matrix_unity"])?)
                && origin(native_gen) == layout.tiles[&Entity(1)].world_position,
            "actual Experimentation runtime root is unavailable",
        )?;
        let batches = [
            build_batch(&root, 0, &f, gen, &layout)?,
            build_batch(&root, 1, &s, gen, &layout)?,
        ];
        let entrance_file = root.join("dungeon-port/private/entrance-source.json");
        let entrance_source = EntranceSource::load(&entrance_file)?;
        let entrance = EntranceScene::new(&entrance_source);
        let runtime = EntranceRuntime::load(
            &entrance_file,
            &root.join("ship-walk/private-output/source-interaction.json"),
        )?;
        let real_outdoor = ShipCollision::load_experimentation(
            assets.join("experimentation-world-fixture/collision-manifest.json"),
        )
        .map_err(fail)?;
        check(
            real_outdoor.world_bounds("level4:4525").is_some(),
            "actual original outside interaction shape not loaded",
        )?;
        Ok(Self {
            root,
            layout,
            real_outdoor,
            entrance_source,
            entrance,
            runtime,
            batches,
            map_seed,
        })
    }
    /// Explicit proof status for consumers planning a live integration. Diagnostic evidence never
    /// satisfies these missing dependencies and cannot be promoted by a CLI flag or caller input.
    pub fn readiness(&self) -> Result<(), [LiveBlocker; 3]> {
        Err(Self::live_blockers())
    }
    pub const fn live_blockers() -> [LiveBlocker; 3] {
        [
            LiveBlocker::ContinuousOriginalApproachUnverified,
            LiveBlocker::OriginalFullDungeonLifecycleUnverified,
            LiveBlocker::WindowAndOriginalEffectsNotIntegrated,
        ]
    }
    pub fn activate_detached_postgen_replay(&mut self) -> F<&entrance::Spawned> {
        self.entrance
            .apply(
                Lifecycle::SpawnSyncedProps,
                &self.entrance_source,
                &self.layout,
            )?
            .ok_or_else(|| "missing real detached inside collider after replay".to_owned())
    }
    pub fn pick(&self, frame: &Frame, player: &Player) -> F<Option<entrance::runtime::Hover>> {
        self.runtime.pick(
            frame,
            player.inside_factory,
            &self.real_outdoor,
            &self.layout,
            &self.entrance,
        )
    }
    pub fn step(&mut self, frame: Frame, player: &mut Player) -> F<BoundaryStep> {
        let result = self.runtime.step(
            frame,
            player,
            &self.real_outdoor,
            &self.layout,
            &self.entrance,
        )?;
        let diagnostic_scene_change = match result.outcome {
            Outcome::Travel {
                now_inside: true, ..
            } => Some(Scene::FactoryTwoRoomDiagnostic),
            Outcome::Travel {
                now_inside: false, ..
            } => Some(Scene::ExperimentationOuter),
            _ => None,
        };
        Ok(BoundaryStep {
            result,
            diagnostic_scene_change,
            may_publish_live: false,
        })
    }
    pub fn packet(&self) -> Packet {
        Packet {
            scope: "detached original two-room evidence; never a live mission or a proved route",
            map_seed: self.map_seed,
            diagnostic_only: true,
            live_release_allowed: false,
            live_blockers: Self::live_blockers(),
            batches: self.batches.clone(),
            isolated_placement_colliders: self
                .layout
                .collider_components
                .values()
                .cloned()
                .collect(),
            detached_entrance: self.entrance.spawned.clone(),
            main_outside_interaction_box: "level4:4525",
            main_inside_interaction_box: "sharedassets1.assets:15601",
            fire_exit_scope: "not linked or loaded for interaction",
        }
    }
    /// Emits only two derived JSON files next to their local immutable source fixtures.
    /// No mesh, texture, original instance manifest, or source material is copied or modified.
    pub fn emit_renderer_diagnostic_manifests(&self) -> F<[PathBuf; 2]> {
        let mut paths = Vec::new();
        for b in &self.batches {
            let p = self.root.join(&b.diagnostic_manifest_relative_path);
            let dir = p
                .parent()
                .ok_or("missing local renderer-fixture directory")?
                .canonicalize()
                .map_err(fail)?;
            check(
                dir.starts_with(&self.root) && p.file_name().and_then(|n| n.to_str()) == Some(NAME),
                "output escaped the bounded derived renderer fixture path",
            )?;
            if let Ok(meta) = std::fs::symlink_metadata(&p) {
                check(
                    meta.file_type().is_file(),
                    "refusing to overwrite a renderer alias or directory",
                )?;
                let found = read(&p)?;
                check(
                    found["scope"] == DERIVED && found["diagnostic_only"] == true,
                    "refusing to overwrite an unrelated file",
                )?;
            }
            // Reuse directory and original relative asset names to honor existing renderer integrity checks.
            std::fs::write(&p, serde_json::to_vec_pretty(&b.document).map_err(fail)?)
                .map_err(fail)?;
            paths.push(p);
        }
        paths
            .try_into()
            .map_err(|_| "invalid renderer diagnostic partition count".into())
    }
}
