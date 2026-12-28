//! Native deterministic half of the source Battery + FlashlightItem use/cooldown callbacks.
//! Lighting values and attachments come from the original asset, not from this simulation.
use super::{check, source::json_file, Path, F};
use serde_json::Value;
#[path="pro_flashlight.rs"] pub(crate) mod pro;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlashlightLight {
    pub source_id: &'static str,
    pub color_rgba: [f32; 4],
    pub color_temperature_kelvin: Option<f32>,
    pub hdrp_intensity_lumens: f32,
    pub native_intensity_candela: f32,
    pub apply_range_attenuation: bool,
    pub source_mount_id: &'static str,
    pub intensity: f32,
    pub range_m: f32,
    pub outer_angle_deg: f32,
    pub inner_angle_deg: f32,
    pub local_position: [f32; 3],
    pub local_rotation_xyzw: [f32; 4],
    pub cookie_source_id: Option<&'static str>,
    pub shadow_near_plane_m: f32,
    pub shadow_strength: f32,
    pub shadow_bias: f32,
    pub shadow_normal_bias: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlashlightBeam {
    pub spot: FlashlightLight,
    pub glow: FlashlightLight,
    pub charge: f32,
    pub slot: u8,
    pub uses_helmet_light: bool,
    pub has_glow: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquippedFlashlight {
    pub slot: u8,
    pub prefab_ref: &'static str,
    pub local_item_holder: &'static str,
    pub bulb_renderer: &'static str,
    pub bulb_material_slot: u8,
    pub bulb_material_ref: &'static str,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashlightEvent {
    /// GrabbableObject.UseItemOnClient delivered FlashlightItem.ItemActivate.
    Activated,
    Deactivated,
    /// Source UseUpBatteries. This is emitted once on the Update after charge crossed zero.
    BatteryExhausted,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct PowerProfile {
    pub initial_charge: f32,
    pub battery_seconds: f32,
    pub use_cooldown: f32,
    pub initial_cooldown: f32,
    pub spot: FlashlightLight,
    pub glow: FlashlightLight,
    pub helmet: FlashlightLight,
}
fn scalar(v: &Value, key: &str) -> F<f32> {
    v[key]
        .as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("missing original Flashlight field {key}").into())
}
fn flag(v: &Value, key: &str) -> F<bool> {
    v[key]
        .as_bool()
        .or_else(|| {
            v[key].as_u64().and_then(|a| match a {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            })
        })
        .ok_or_else(|| format!("missing original Flashlight flag {key}").into())
}
fn xyz(v: &Value) -> F<[f32; 3]> {
    Ok([scalar(v, "x")?, scalar(v, "y")?, scalar(v, "z")?])
}
fn read_light(
    profile: &Value,
    id: &'static str,
    kind: u64,
    cookie: Option<&'static str>,
    source_mount_id: &'static str,
    local_position: [f32; 3],
    q: &Value,
) -> F<FlashlightLight> {
    let f = &profile["native_fields"];
    let additional = &profile["hd_additional"]["source_fields"];
    check(
        f["m_Type"] == kind
            && !flag(f, "m_Enabled")?
            && cookie.map_or(f["m_Cookie"].is_null(), |want| f["m_Cookie"]["ref"] == want)
            && additional["m_LightUnit"] == 0,
        "source light type, initial enable, HDRP unit or cookie mismatch",
    )?;
    let colors = &f["m_Color"];
    let shadows = &f["m_Shadows"];
    let native_intensity_candela = scalar(f, "m_Intensity")?;
    let cfg = FlashlightLight {
        source_id: id,
        source_mount_id,
        color_rgba: [
            scalar(colors, "r")?,
            scalar(colors, "g")?,
            scalar(colors, "b")?,
            scalar(colors, "a")?,
        ],
        color_temperature_kelvin: if flag(f, "m_UseColorTemperature")? {
            Some(scalar(f, "m_ColorTemperature")?)
        } else {
            None
        },
        intensity: native_intensity_candela,
        native_intensity_candela,
        hdrp_intensity_lumens: scalar(additional, "m_Intensity")?,
        apply_range_attenuation: flag(additional, "m_ApplyRangeAttenuation")?,
        range_m: scalar(f, "m_Range")?,
        outer_angle_deg: scalar(f, "m_SpotAngle")?,
        inner_angle_deg: scalar(f, "m_InnerSpotAngle")?,
        local_position,
        local_rotation_xyzw: [
            scalar(q, "x")?,
            scalar(q, "y")?,
            scalar(q, "z")?,
            scalar(q, "w")?,
        ],
        cookie_source_id: cookie,
        shadow_near_plane_m: scalar(shadows, "m_NearPlane")?,
        shadow_strength: scalar(shadows, "m_Strength")?,
        shadow_bias: scalar(shadows, "m_Bias")?,
        shadow_normal_bias: scalar(shadows, "m_NormalBias")?,
    };
    check(
        cfg.range_m > 0. && cfg.intensity >= 0. && cfg.inner_angle_deg <= cfg.outer_angle_deg,
        "invalid original Flashlight light descriptor",
    )?;
    Ok(cfg)
}

impl PowerProfile {
    pub fn load(dir: &Path, fixture: &Value) -> F<Option<Self>> {
        let file = dir.join("original-flashlight-power-fields.json");
        if !file.is_file() {
            return Ok(None);
        }
        check(
            std::fs::metadata(&file)?.len() < 128_000,
            "oversized original Flashlight power fields",
        )?;
        let source = json_file(&file)?;
        check(
            source["schema"] == 1
                && source["source_item_id"] == "sharedassets1.assets:17510"
                && source["source_prefab_id"] == "sharedassets1.assets:6302",
            "wrong original Flashlight power source",
        )?;
        let item = &source["typed_item_fields"];
        check(
            flag(item, "requiresBattery")?
                && !flag(item, "holdButtonUse")?
                && !flag(item, "itemIsTrigger")?
                && flag(item, "automaticallySetUsingPower")?,
            "current source Flashlight does not use a supported battery toggle",
        )?;
        let original = &fixture["flashlight_behavior"]["fields"];
        let battery_seconds = scalar(item, "batteryUsage")?;
        let initial_charge = scalar(&original["insertedBattery"], "charge")?;
        let use_cooldown = scalar(original, "useCooldown")?;
        check(
            !flag(&original["insertedBattery"], "empty")?
                && initial_charge > 0.
                && initial_charge <= 1.
                && battery_seconds > 0.
                && use_cooldown >= 0.,
            "invalid source Flashlight battery/cooldown",
        )?;
        let cooldowns = &source["typed_flashlight_cooldown_fields"];
        let initial_cooldown = scalar(cooldowns, "currentUseCooldown")?;
        check(
            scalar(cooldowns, "useCooldown")? == use_cooldown && initial_cooldown == 0.,
            "original Flashlight item cooldown does not match the typed component",
        )?;
        let inputs = &source["input_source"];
        check(
            inputs["project_wide_asset"] == "globalgamemanagers.assets:3421"
                && inputs["asset_project_wide_flag"] == true
                && inputs["source_input_behaviour"] == "level0:196"
                && inputs["map"] == "Movement"
                && inputs["action"] == "ActivateItem"
                && inputs["bindings"].as_array().is_some_and(|b| {
                    b.iter().any(|r| {
                        r["m_Path"] == "<Mouse>/leftButton" && r["m_Action"] == "ActivateItem"
                    })
                }),
            "unexpected original Flashlight activation input source",
        )?;
        let manifest = dir.join("flashlight-beam-fixture/manifest.json");
        check(
            std::fs::metadata(&manifest)?.len() <= 512_000,
            "oversized original Flashlight beam manifest",
        )?;
        let verified = json_file(&manifest)?;
        let component = &verified["flashlight_component"];
        check(
            verified["schema"] == 1
                && verified["source_item_id"] == "sharedassets1.assets:17510"
                && verified["source_flashlight_item_id"] == "sharedassets1.assets:18240"
                && verified["item_flags"] == *item
                && component["changeMaterial"] == 1
                && component["flashlightTypeID"] == 1
                && component["flashlightMesh"]["ref"] == "sharedassets1.assets:13926"
                && component["bulbLight"]["ref"] == "sharedassets1.assets:125"
                && component["bulbDark"]["ref"] == "sharedassets1.assets:92"
                && verified["native_bulb_materials"]["bulbLight"]["source_id"]
                    == "sharedassets1.assets:125"
                && verified["native_bulb_materials"]["bulbDark"]["source_id"]
                    == "sharedassets1.assets:92"
                && verified["native_held_bulb_material_slot"] == 1
                && verified["original_cookie"]["source_texture_id"] == "sharedassets1.assets:665",
            "source Flashlight material or beam hierarchy mismatch",
        )?;
        let native = fixture["native_lights"]
            .as_array()
            .ok_or("missing original Flashlight lights")?;
        let resolve = |field: &str,
                       bind: &str,
                       id: &'static str,
                       light_type: u64,
                       cookie_source_id: Option<&'static str>|
         -> F<FlashlightLight> {
            check(
                original[field]["ref"] == id && component[field]["ref"] == id,
                "Flashlight script light binding mismatch",
            )?;
            let row = native
                .iter()
                .find(|r| r["source_id"] == id)
                .ok_or("original Flashlight light not found")?;
            let f = &row["original_fields"];
            let profile = &verified[bind];
            check(
                profile["source_light_id"] == id && profile["native_fields"] == *f,
                "original Light descriptors disagree",
            )?;
            let [root, child] = row["spawn_ancestry"]
                .as_array()
                .ok_or("missing source flashlight light transform")?
                .as_slice()
            else {
                return Err("unsupported source flashlight light transform hierarchy".into());
            };
            check(
                root["object_id"] == "sharedassets1.assets:6302"
                    && child["id"] == profile["source_transform_id"],
                "wrong source Light parent",
            )?;
            let pos = xyz(&child["localPosition"])?;
            let scale = xyz(&root["localScale"])?;
            let root_rotation = &root["localRotation"];
            check(
                xyz(&root["localPosition"])? == [0.; 3]
                    && xyz(root_rotation)? == [0.; 3]
                    && scalar(root_rotation, "w")? == 1.,
                "nonidentity source Flashlight root needs independent transform chain",
            )?;
            read_light(
                profile,
                id,
                light_type,
                cookie_source_id,
                "level3:2945",
                std::array::from_fn(|i| pos[i] * scale[i]),
                &child["localRotation"],
            )
        };
        let actor = verified["scene_player_held_and_helmet_refs"]
            .as_array()
            .and_then(|a| a.iter().find(|a| a["source_player"] == "level3:6903"))
            .ok_or("missing original current flashlight actor")?;
        let camera = &actor["original_gameplay_camera_transform"];
        let helmet = &actor["flashlight_type_1_helmet_light"];
        let helmet_chain = actor["helmet_light_transform"]["ancestry"]
            .as_array()
            .ok_or("missing authored Type1 helmet transforms")?;
        let offsets = helmet_chain
            .iter()
            .skip_while(|r| r["id"] != "level3:2886")
            .collect::<Vec<_>>();
        let [_, container, local] = offsets.as_slice() else {
            return Err("unsupported original camera-relative helmet hierarchy".into());
        };
        let cr = &container["localRotation"];
        check(
            actor["source_fields"]["allHelmetLights"][1]["ref"] == "level3:4651"
                && helmet["source_light_id"] == "level3:4651"
                && actor["source_fields"]["localItemHolder"]["ref"] == "level3:2945"
                && actor["original_local_item_holder"]["source_id"] == "level3:2945"
                && actor["source_fields"]["gameplayCamera"]["ref"] == "level3:3645"
                && camera["source_id"] == "level3:2886"
                && local["id"] == helmet["source_transform_id"]
                && xyz(&container["localPosition"])? == [0.; 3]
                && xyz(&container["localScale"])? == [1.; 3]
                && xyz(cr)? == [0.; 3]
                && scalar(cr, "w")? == 1.,
            "missing verified camera-relative normal Flashlight helmet pose",
        )?;
        // Camera carries uniform source scale; pose is consumed under the engine's full authored
        // camera world matrix, not under flashlight hand scale.
        let helmet = read_light(
            helmet,
            "level3:4651",
            0,
            Some("sharedassets1.assets:665"),
            "level3:2886",
            xyz(&local["localPosition"])?,
            &local["localRotation"],
        )?;
        Ok(Some(Self {
            initial_charge,
            battery_seconds,
            use_cooldown,
            initial_cooldown,
            spot: resolve(
                "flashlightBulb",
                "spotlight_source",
                "sharedassets1.assets:16744",
                0,
                Some("sharedassets1.assets:665"),
            )?,
            glow: resolve(
                "flashlightBulbGlow",
                "glow_source",
                "sharedassets1.assets:16745",
                2,
                None,
            )?,
            helmet,
        }))
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct PowerState {
    charge: f32,
    current_cooldown: f32,
    in_use: bool,
    empty: bool,
}
impl PowerState {
    pub fn new(source: &PowerProfile) -> Self {
        Self {
            charge: source.initial_charge,
            current_cooldown: source.initial_cooldown,
            in_use: false,
            empty: false,
        }
    }
    /// Resume the actual remaining battery, never a free recharge.
    pub(crate) fn from_saved(source:&PowerProfile,charge:f32)->F<Self>{
        check(charge.is_finite()&&(0.0..=1.0).contains(&charge),"invalid saved battery charge")?;
        let mut state=Self::new(source);state.charge=charge;state.empty=charge<=0.;Ok(state)
    }
    pub fn charge(&self) -> f32 {
        self.charge.clamp(0., 1.)
    }
    pub fn on(&self) -> bool {
        self.in_use
    }
    pub fn activate(&mut self, source: &PowerProfile) -> Option<FlashlightEvent> {
        // Original RequireCooldown runs before UseItemBatteries, even for an exhausted battery.
        if source.use_cooldown > 0. {
            if self.current_cooldown > 0. {
                return None;
            }
            self.current_cooldown = source.use_cooldown;
        }
        if self.empty {
            return None;
        }
        self.in_use = !self.in_use;
        Some(if self.in_use {
            FlashlightEvent::Activated
        } else {
            FlashlightEvent::Deactivated
        })
    }
    pub fn update(&mut self, delta: f32, source: &PowerProfile) -> Option<FlashlightEvent> {
        if self.current_cooldown >= 0. {
            self.current_cooldown -= delta;
        }
        if !self.in_use {
            return None;
        }
        if self.charge > 0. {
            // Original keeps the unrounded intermediate subtraction with no clamp.
            self.charge -= delta / source.battery_seconds;
            return None;
        }
        if !self.empty {
            self.empty = true;
            self.in_use = false;
            return Some(FlashlightEvent::BatteryExhausted);
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_flashlight_power_cooldown_depletion_and_light_parameters() -> F<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let fixture = json_file(&dir.join("flashlight-delivery-fixture/manifest.json"))?;
        let p = PowerProfile::load(&dir, &fixture)?.ok_or("new original power fixture missing")?;
        assert_eq!(p.use_cooldown, 0.35);
        assert_eq!(p.battery_seconds, 140.);
        assert_eq!(p.spot.color_temperature_kelvin, Some(4678.));
        assert_eq!(p.helmet.color_temperature_kelvin, Some(4398.));
        assert_eq!(p.spot.source_mount_id, "level3:2945");
        assert_eq!(p.helmet.source_mount_id, "level3:2886");
        assert!((p.spot.hdrp_intensity_lumens - 286.5685).abs() < 0.0001);

        assert_eq!(p.spot.intensity, 397.9603271484375_f32);
        assert_eq!(p.spot.range_m, 17.);
        assert_eq!(p.glow.range_m, 8.);
        let mut b = PowerState::new(&p);
        assert_eq!(b.activate(&p), Some(FlashlightEvent::Activated));
        assert_eq!(b.activate(&p), None);
        assert!(b.update(0.35, &p).is_none());
        let a = b.charge();
        assert_eq!(a, 1. - 0.35 / p.battery_seconds);
        assert_eq!(b.activate(&p), Some(FlashlightEvent::Deactivated));
        assert!(b.update(0.35, &p).is_none());
        assert_eq!(b.charge(), a);
        assert_eq!(b.activate(&p), Some(FlashlightEvent::Activated));
        assert_eq!(b.update(p.battery_seconds, &p), None);
        assert!(b.on());
        assert_eq!(b.charge(), 0.);
        assert_eq!(
            b.update(1. / 60., &p),
            Some(FlashlightEvent::BatteryExhausted)
        );
        assert!(!b.on());
        assert_eq!(b.activate(&p), None);
        assert!(b.update(1., &p).is_none());
        assert_eq!(b.activate(&p), None);
        Ok(())
    }
}
