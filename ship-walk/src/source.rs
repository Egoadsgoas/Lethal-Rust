use super::*;
pub(crate) struct Source {
    pub world: ShipCollision,
    pub player: PlayerCapsuleSpec,
    pub settings: PlayerTuning,
    pub start: Vec3,
    pub heading: Vec3,
    pub eye: Vec3,
    pub camera_forward: Vec3,
    pub config: Value,
    pub terminal_id: String,
    pub terminal_object: String,
    pub keyboard: String,
    pub grab_distance: f32,
    pub interact_mask: u32,
}
pub(crate) fn json_file(path: &Path) -> F<Value> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
fn s<'a>(v: &'a Value, k: &str) -> F<&'a str> {
    v[k].as_str()
        .ok_or_else(|| format!("missing JSON string {k}").into())
}
fn arr<'a>(v: &'a Value, k: &str) -> F<&'a Vec<Value>> {
    v[k].as_array()
        .ok_or_else(|| format!("missing JSON array {k}").into())
}
fn xyz(v: &Value) -> F<Vec3> {
    Ok([n(v, "x")?, n(v, "y")?, n(v, "z")?])
}
fn n(v: &Value, k: &str) -> F<f32> {
    v[k].as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("missing/nonfinite {k}").into())
}
pub(crate) fn transform(chain: &[Value], mut point: Vec3, mut vector: Vec3) -> F<(Vec3, Vec3)> {
    for r in chain.iter().rev() {
        let scale = xyz(&r["localScale"])?;
        let offset = xyz(&r["localPosition"])?;
        let q = xyz(&r["localRotation"])?;
        let w = n(&r["localRotation"], "w")?;
        let qlen = (dot(q, q) + w * w).sqrt();
        check((qlen - 1.).abs() < 1e-4, "quaternion is not unit")?;
        let rotate = |x: Vec3| {
            let v = cross(q, x);
            add(x, mul(add(mul(v, w), cross(q, v)), 2.0))
        };
        point = add(offset, rotate(hadamard(scale, point)));
        vector = rotate(vector); // direction is Unity rotation only (not nonuniform scale)
    }
    Ok((point, unit(vector)?))
}
impl Source {
    pub fn load(root: &Path) -> F<Self> {
        let a = root.join("assets");
        let j = json_file(&root.join("renderer/private-output/source-camera-6903.json"))?;
        let gameplay = json_file(&a.join("original-gameplay-serialized.json"))?;
        let movers = json_file(&a.join("original-player-serialized.json"))?;
        let binding = json_file(&root.join("ship-walk/private-output/source-interaction.json"))?;
        let phys = a.join("ship-collision-fixture/manifest.json");
        let cp = json_file(&phys)?;
        let build = ShipCollision::load(&phys)?;
        let pc = s(&j, "player_controller")?;
        let cc = s(&j, "character_controller")?;
        let go = s(&j, "player_object")?;
        let c = arr(&cp, "separate_player_shapes")?
            .iter()
            .find(|x| x["collider_id"] == cc)
            .ok_or("missing source CharacterController")?;
        let tune = arr(&movers["classes"], "PlayerControllerB")?
            .iter()
            .find(|x| x["id"] == pc)
            .ok_or("missing source controller script")?;
        check(
            c["game_object_id"] == go && tune["game_object"]["ref"] == go,
            "camera/shape/tuning disagree",
        )?;
        let t =
            lre_original_movement::assets::controllers(&a.join("original-player-serialized.json"))?
                .into_iter()
                .find(|x| x.id == pc)
                .ok_or("no verified tuning")?
                .fields;
        let player = build.original_player_capsule(cc)?;
        let sp = &j["source_player_spawn_binding"];
        let real = arr(&binding, "playerSpawnPositions")?;
        let listed = arr(sp, "bound_transforms")?;
        check(
            binding["startOfRound"] == sp["component"]
                && binding["player"] == pc
                && binding["gameplayCamera"] == j["camera_component"]
                && real == listed,
            "camera profile's links differ from original selected fields",
        )?;
        let chain = arr(&j, "spawn_anchors")?
            .first()
            .and_then(Value::as_array)
            .ok_or("first original spawn missing")?;
        check(
            chain.last().and_then(|v| v.get("id")) == listed.first(),
            "unbound first spawn",
        )?;
        let (start, heading) = transform(chain, [0.; 3], [0., 0., 1.])?;
        let (eye, camera_forward) =
            transform(arr(&j, "camera_trs_in_player")?, [0.; 3], [0., 0., 1.])?;
        let term = arr(&gameplay["classes"], "Terminal")?
            .first()
            .ok_or("missing script Terminal")?;
        let go = s(&term["game_object"], "ref")?.to_owned();
        let mut choices = build
            .sources()
            .filter(|(x, _)| x.game_object_id == go && x.is_active() && !x.fields.trigger)
            .map(|(x, _)| {
                Ok((
                    x.collider_id.clone(),
                    x.box_center().ok_or("Terminal collider is not a box")?,
                ))
            })
            .collect::<F<Vec<_>>>()?;
        choices.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
        let keyboard = choices
            .first()
            .ok_or("no original keyboard collider")?
            .0
            .clone();
        check(
            binding["terminal"] == term["id"]
                && binding["terminalObject"] == go
                && binding["terminalTag"] == "InteractTrigger"
                && binding["terminalTriggerInteractable"] == true,
            "original Terminal lacks verified interactable tag/component",
        )?;
        let grab_distance = n(&binding, "grabDistance")?;
        let interact_mask = u32::try_from(
            binding["interactableObjectsMask"]
                .as_u64()
                .ok_or("missing original interaction mask")?,
        )?;
        let config = json!({"sourceScene":build.source_scene,"spawn":real[0],"spawnBinding":sp,"camera":j["camera_component"],"player":pc,"playerObject":j["player_object"],"capsule":cc,
 "moveSpeed":t.movement_speed,"skinWidth":player.skin_width,"height":player.dimensions.height,"radius":player.dimensions.radius,
 "stepOffsetNotEmulated":player.step_offset,"minMoveDistance":player.min_move_distance,"fov":j["camera_parameters"]["field of view"],"grabDistance":grab_distance,"interactionMask":interact_mask,
 "terminal":term["id"],"terminalObject":go,"keyboard":keyboard,"terminalInteractTrigger":binding["terminalInteractTrigger"]});
        Ok(Self {
            world: build,
            player,
            settings: t,
            start,
            heading,
            eye,
            camera_forward,
            config,
            terminal_id: s(term, "id")?.into(),
            terminal_object: go,
            keyboard,
            grab_distance,
            interact_mask,
        })
    }
}
