//! Generic isolated fixture admission after original MainPath proxy selection.
use super::{
    start_room::{NativeShape, Shape},
    *,
};
use crate::entry::Factory;
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoorLink {
    pub previous_entity: Entity,
    pub next_entity: Entity,
    pub previous_door: String,
    pub next_door: String,
    pub socket: String,
}
pub struct OriginalRoomFixture {
    manifest: std::path::PathBuf,
    prefab: String,
    tile: String,
    shapes: Vec<Shape>,
    connector_positions: BTreeMap<String, V3>,
}
impl OriginalRoomFixture {
    pub fn load(manifest: &Path, factory: &Factory) -> F<Self> {
        let f = read(manifest)?;
        let prefab = string(&f, "source_prefab_id")?;
        let root = string(&f, "root")?;
        let tile = string(&f, "native_tile_source_id")?;
        let original = factory.original_tile_record(prefab)?;
        check(
            f["schema"] == 1
                && f["root"] == original["root_transform"]
                && f["native_tile_source_id"] == original["tile"]["id"]
                && vec(&f, "missing")?.is_empty()
                && f["native_tile_authored_fields"] == original["tile"]["fields"],
            "room fixture does not match the extracted original source tile",
        )?;
        let transforms = vec(&f, "source_tile_transform_nodes")?;
        check(
            transforms.len() == int(original, "descendant_transforms")? as usize,
            "original hierarchy census differs from the real room fixture",
        )?;
        let mut active = BTreeSet::new();
        let mut all = BTreeSet::new();
        for r in transforms {
            let t = string(r, "source_transform_id")?;
            let a = vec(r, "tile_relative_ancestry")?;
            check(
                all.insert(t)
                    && a.first()
                        .is_some_and(|x| x["id"] == root && x["object_id"] == prefab)
                    && a.last()
                        .is_some_and(|x| x["id"] == t && x["object_id"] == r["source_object_id"]),
                "unexpected source proof for a room descendant",
            )?;
            if a.iter().all(|x| x["active"] == true) {
                active.insert(t);
            }
        }
        let dependencies = vec(original, "collider_dependencies")?;
        let mut available = BTreeMap::new();
        for r in dependencies {
            let id = string(r, "component")?;
            if active.contains(string(r, "transform_id")?) && flag(&r["fields"], "m_Enabled")? {
                check(
                    available.insert(id, r).is_none(),
                    "nonunique exact source collider dependency",
                )?;
            }
        }
        let mut shapes = Vec::new();
        for c in vec(&f, "original_colliders")? {
            let id = string(c, "collider_id")?;
            let graph = available
                .remove(id)
                .ok_or("collider does not belong to exact active source prefab")?;
            let raw = &c["source_serialized_shape"];
            check(
                c["source_id"] == id
                    && c["transform_id"] == graph["transform_id"]
                    && c["game_object_id"] == graph["game_object_id"]
                    && c["type"] == graph["kind"]
                    && flag(raw, "m_Enabled")?
                    && int(&raw["m_IncludeLayers"], "m_Bits")? == 0
                    && int(&raw["m_ExcludeLayers"], "m_Bits")? == 0,
                "original collider ownership or source override mismatch",
            )?;
            let layer = u8::try_from(int(c, "layer")?).map_err(fail)?;
            check(layer < 32, "unexpected original collision layer")?;
            let is_trigger = flag(raw, "m_IsTrigger")?;
            let a = vec(c, "tile_relative_ancestry")?;
            check(
                a.first()
                    .is_some_and(|x| x["id"] == root && x["object_id"] == prefab)
                    && a.last().is_some_and(|x| {
                        x["id"] == c["transform_id"] && x["object_id"] == c["game_object_id"]
                    }),
                "unverified original collider owner transform",
            )?;
            let local = chain(a)?;
            let observed: M4 =
                serde_json::from_value(c["worldMatrixUnityRowMajor"].clone()).map_err(fail)?;
            check(
                exactly_near(local, observed),
                "new source fixture shape matrix mismatch",
            )?;
            let (geometry, shape) = match string(c, "type")? {
                "MeshCollider" => {
                    let m = &c["collision_mesh"];
                    let source = string(m, "source_id")?;
                    let raw_id = ptr(&raw["m_Mesh"])?;
                    check(
                        !is_trigger
                            && !flag(raw, "m_Convex")?
                            && int(raw, "m_CookingOptions")? == 30
                            && raw_id == ptr(&graph["fields"]["m_Mesh"])?,
                        "unsupported new source MeshCollider",
                    )?;
                    if let Some(pointed) = raw_id {
                        check(
                            pointed == source
                                && (m["source_mesh_pointer"].is_null()
                                    || ptr(&m["source_mesh_pointer"])?.as_deref() == Some(source)),
                            "new source MeshCollider target pointer mismatch",
                        )?;
                    } else {
                        check(
                            m["source_mesh_pointer"].is_null()
                                && m["source_representation"]
                                    .as_str()
                                    .is_some_and(|s| s.contains("ProBuilderMesh"))
                                && c["source_mesh_binding_explanation"]
                                    .as_str()
                                    .is_some_and(|s| s.contains("MeshCollider.sharedMesh")),
                            "no original ProBuilder rebinding proof for null MeshCollider",
                        )?;
                    }
                    let n = usize::try_from(int(m, "vertices")?).map_err(fail)?;
                    let k = usize::try_from(int(m, "triangles")?).map_err(fail)?;
                    check(
                        (3..=128_000).contains(&n) && (1..=128_000).contains(&k),
                        "source collision topology outside port limits",
                    )?;
                    let (points, triangles) = bounded_obj(
                        manifest.parent().ok_or("missing source room directory")?,
                        string(m, "mesh")?,
                        n,
                        k,
                    )?;
                    (source.into(), NativeShape::Mesh { points, triangles })
                }
                "BoxCollider" => {
                    check(
                        raw["m_Center"] == graph["fields"]["m_Center"]
                            && raw["m_Size"] == graph["fields"]["m_Size"],
                        "native box shape does not match source authored dependency",
                    )?;
                    let center = xyz(&raw["m_Center"])?;
                    let size = xyz(&raw["m_Size"])?;
                    check(size.into_iter().all(|x| x > 0.), "zero native box extent")?;
                    (id.into(), NativeShape::Box { center, size })
                }
                "CapsuleCollider" => {
                    for k in ["m_Center","m_Radius","m_Height","m_Direction"]{check(raw[k]==graph["fields"][k],"capsule fields disagree")?;}
                    let radius=n(raw,"m_Radius")?;let height=n(raw,"m_Height")?;let axis=int(raw,"m_Direction")?;
                    check(radius>0. && height>0. && (0..=2).contains(&axis),"invalid original capsule dimensions")?;
                    (id.into(),NativeShape::Capsule{center:xyz(&raw["m_Center"])?,radius,height,axis:axis as usize})
                }
                _ => return Err("unsupported original physical shape for next room".into()),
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
            available.is_empty() && !shapes.is_empty(),
            "fixture omits enabled original shapes",
        )?;
        let doors = vec(&f, "typed_source_doorways")?;
        check(
            doors.as_slice() == vec(original, "doors")?.as_slice(),
            "original ordered doorway records differ from fixture",
        )?;
        let mut connector_positions = BTreeMap::new();
        for d in doors {
            let ancestors = vec(d, "ancestry")?;
            if !ancestors.iter().all(|x| x["active_self"] == true) {
                continue;
            }
            let last = ancestors.last().ok_or("original socket lacks transform")?;
            let trs = transforms
                .iter()
                .find(|x| x["source_transform_id"] == last["id"])
                .ok_or("no original connector transform in source fixture")?;
            let mat: M4 =
                serde_json::from_value(trs["matrix_tile_relative_unity_row_major"].clone())
                    .map_err(fail)?;
            let independently = chain(vec(trs, "tile_relative_ancestry")?)?;
            check(
                exactly_near(mat, independently)
                    && connector_positions
                        .insert(string(&d["original"], "id")?.into(), origin(mat))
                        .is_none(),
                "invalid original doorway fixture transform",
            )?;
        }
        Ok(Self {
            manifest: manifest.to_owned(),
            prefab: prefab.into(),
            tile: tile.into(),
            shapes,
            connector_positions,
        })
    }
    pub fn source_manifest(&self) -> &Path {
        &self.manifest
    }
}
impl FactoryEcs {
    pub fn doorway_links(&self) -> &[DoorLink] {
        &self.links
    }
    /// Mount actual source geometry only when a controlled vanilla prefix accepted this exact prefab in order.
    /// No door/blocker mesh/UI or gameplay scripts are created. Activating physics for any unknown prefab fails closed.
    pub fn admit_next_room(
        &mut self,
        source: &OriginalRoomFixture,
        factory: &Factory,
        plan: &MainPathPlan,
    ) -> F<Entity> {
        let next = self.tiles.len()-self.branch_slots.len();
        check(
            (2..32).contains(&next) && self.links.len() + 1 == self.tiles.len(),
            "not a verified append-only original Factory room layout",
        )?;
        let prefix = factory.plan_proxy_prefix(plan, next + 1)?;
        let candidate = prefix
            .placements
            .get(next)
            .ok_or("native proxy result did not accept a room in this slot")?;
        check(
            candidate.prefab == source.prefab && candidate.tile == source.tile,
            "fixture does not match the non-hardcoded native chosen next room",
        )?;
        // The layout is verified by authored slot identity, precise poses and previous reciprocal links.
        for p in &prefix.placements[..next] {
            let v = self
                .tiles
                .iter()
                .find(|(e,t)| !self.branch_slots.contains_key(e) && t.main_path_depth as usize == p.slot)
                .map(|(_,t)|t)
                .ok_or("missing earlier source tile in actual scene")?;
            check(
                v.prefab == p.prefab
                    && v.native_tile == p.tile
                    && v.local_position == p.position_local_to_root.map(f64::from)
                    && v.local_rotation == p.rotation_local_to_root.map(f64::from),
                "actual source zone diverged from native logical prefix",
            )?;
        }
        let (&prev_id, _) = self
            .tiles
            .iter()
            .find(|(e, t)| !self.branch_slots.contains_key(e) && t.main_path_depth as usize == next - 1)
            .ok_or("missing previous real room entity")?;
        self.mount_fixture(source,candidate,prev_id,next,None)
    }
    /// Return the original proxy AllTiles identity of a mounted physical clone. Not an engine handle.
    pub fn source_slot(&self,entity:Entity)->Option<usize>{
        self.tiles.get(&entity).map(|t|self.branch_slots.get(&entity).copied().unwrap_or(t.main_path_depth as usize))
    }
    /// Admit a surviving branch room with actual collider data and a physically present matching parent.
    /// No empty rooms, filler rooms, invented doors, or offscreen teleport. A subset, never a full dungeon.
    pub fn admit_verified_branch(&mut self,source:&OriginalRoomFixture,
        layout:&crate::entry::second::continuation::branches::final_proxy::MatchedFinalProxies,slot:usize)->F<Entity>{
        check(layout.room(slot).is_some_and(|r|r.is_branch()),"not a final branch")?;
        self.admit_verified_room(source,layout,slot)
    }
    /// Admit a real source fixture at a final, reference-matched main or branch position.
    pub fn admit_verified_room(&mut self,source:&OriginalRoomFixture,
        layout:&crate::entry::second::continuation::branches::final_proxy::MatchedFinalProxies,slot:usize)->F<Entity>{
        let r=layout.room(slot).ok_or("room was pruned or never accepted")?;
        let p=r.placement();
        check(slot>=2 && source.prefab==p.prefab && source.tile==p.tile,"not the admitted branch's original fixture")?;
        for (&entity,tile) in &self.tiles{
            let i=self.source_slot(entity).ok_or("unmapped room entity")?;
            check(i!=slot,"same source branch already mounted")?;
            let witness=layout.room(i).ok_or("already mounted an absent room")?.placement();
            check(tile.prefab==witness.prefab && tile.native_tile==witness.tile &&
                tile.local_position==witness.position_local_to_root.map(f64::from) &&
                tile.local_rotation==witness.rotation_local_to_root.map(f64::from),"mounted layout belongs to a different generation")?;
        }
        let parent=r.parent_slot().ok_or("branch has no parent")?;
        let id=self.tiles.keys().copied().find(|e|self.source_slot(*e)==Some(parent)).ok_or("branch parent not physically present")?;
        self.mount_fixture(source,p,id,r.path_depth(),if r.is_branch(){Some(slot)}else{None})
    }
    fn mount_fixture(&mut self,source:&OriginalRoomFixture,candidate:&crate::entry::second::continuation::Placement,prev_id:Entity,
        main_depth:usize,branch_slot:Option<usize>)->F<Entity>{
        let prev=self.tiles.get(&prev_id).ok_or("no parent geometry")?;
        let root = self
            .tiles
            .get(&Entity(1))
            .ok_or("original Factory root unavailable")?;
        check(
            root.source_root == "level4:1681",
            "wrong actual Experimentation generation root",
        )?;
        let door = candidate
            .incoming_door
            .clone()
            .ok_or("native accepted proxy lacks incoming door")?;
        let previous_door = candidate
            .previous_door
            .clone()
            .ok_or("native accepted proxy lacks paired previous door")?;
        check(
            !self.links.iter().any(|d| {
                d.previous_entity == prev_id && d.previous_door == previous_door
                    || d.next_entity == prev_id && d.next_door == previous_door
            }),
            "original unused doorway already has a connection",
        )?;
        let local_door = *source
            .connector_positions
            .get(&door)
            .ok_or("exact native selected doorway not in room fixture")?;
        let [x, y, z, w] = candidate.rotation_local_to_root.map(f64::from);
        let [u, v, s] = candidate.position_local_to_root.map(f64::from);
        let row = serde_json::json!({"localPosition":{"x":u,"y":v,"z":s},"localRotation":{"x":x,"y":y,"z":z,"w":w},
            "localScale":{"x":1,"y":1,"z":1},"active":true});
        let m = mul(translation(root.world_position), local(&row)?);
        let door_world = point(m, local_door);
        let expected = point(
            translation(root.world_position),
            candidate.world_socket_point_local_to_root.map(f64::from),
        );
        check(
            door_world
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 2e-5),
            "real native fixture doorway missed source alignment",
        )?;
        let mut ready = Vec::with_capacity(source.shapes.len());
        for shape in &source.shapes {
            ready.push(shape.prepare(m)?);
        }
        let id = Entity(
            self.collider_components
                .keys()
                .chain(self.tiles.keys())
                .max()
                .ok_or("empty scene")?
                .0
                + 1,
        );
        let attached = TileComponent {
            prefab: candidate.prefab.clone(),
            native_tile: candidate.tile.clone(),
            source_root: prev.source_root.clone(),
            flow: prev.flow.clone(),
            slot_tile_set: candidate.tile_set.clone(),
            local_position: [u, v, s],
            local_rotation: [x, y, z, w],
            world_position: origin(m),
            main_path_depth: main_depth as u32,
            connected_doorway: Some(previous_door.clone()),
            doorway_component: door.clone(),
            doorway_socket: candidate.source_socket.clone(),
            doorway_world_position: door_world,
        };
        self.links.push(DoorLink {
            previous_entity: prev_id,
            next_entity: id,
            previous_door,
            next_door: door,
            socket: candidate.source_socket.clone(),
        });
        self.tiles.insert(id, attached);
        if let Some(slot)=branch_slot{self.branch_slots.insert(id,slot);}
        for (i, p) in ready.into_iter().enumerate() {
            let child = Entity(id.0 + i as u32 + 1);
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
