//! Serialized HangarShip point/spot rig, not an HDRP light-loop or shadow implementation.
use serde_json::{Value, json};
use std::path::Path;
pub const CAP: usize = 24;
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Light {
    pub pos_range: [f32; 4],
    pub dir_outer: [f32; 4],
    pub rgb_cd: [f32; 4],
    pub inner_spot: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Rig {
    pub count: [u32; 4],
    pub data: [Light; CAP],
}
fn num(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .filter(|x| x.is_finite() && x.abs() <= f32::MAX as f64)
        .map(|x| x as f32)
        .ok_or("missing numeric light field".into())
}
fn yes(v: &Value) -> bool {
    v.as_bool().unwrap_or(v.as_i64() == Some(1))
}
fn xyz(v: &Value) -> Result<[f32; 3], String> {
    if v.as_array().is_none_or(|a| a.len() != 3) {
        return Err("invalid transform vector".into());
    }
    Ok([-num(&v[0])?, num(&v[1])?, num(&v[2])?])
}
pub(super) fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
// A three-wavelength black-body approximation normalized against daylight; this is not Unity's LUT.
pub(super) fn kelvin(k: f32) -> [f32; 3] {
    let sample = |nm: f64, t: f64| 1. / ((14_387_769. / (nm * t)).exp_m1());
    let mut c = [0.; 3];
    for (i, nm) in [610., 550., 460.].into_iter().enumerate() {
        c[i] = (sample(nm, k as f64) / sample(nm, 6500.)) as f32;
    }
    let m = c.iter().copied().fold(0., f32::max);
    c.map(|x| x / m)
}
/// GPU light-conversion boundary verified against the installed v81 HDGpuLightsBuilder.
pub(super) fn hd_spot_cone(outer: f32, inner_percent: f32) -> Result<[f32; 4], String> {
    if !outer.is_finite() || !(0.0..180.0).contains(&outer) || !inner_percent.is_finite() || !(0.0..=100.0).contains(&inner_percent) {
        return Err("unsupported HDRP spot cone".into());
    }
    let half = outer * 0.5;
    let outer_cos = half.to_radians().cos().clamp(0., 1.);
    let inner_cos = (half * (inner_percent / 100.)).to_radians().cos().clamp(0., 1.);
    let scale = 1. / (inner_cos - outer_cos).max(0.0001);
    Ok([outer_cos, inner_cos, scale, -outer_cos * scale])
}
pub fn load(root: &Path) -> Result<(Rig, Value), String> {
    use bytemuck::Zeroable;
    let read = |s: &str| -> Result<Value, String> {
        serde_json::from_slice(&std::fs::read(root.join(s)).map_err(|e| format!("{s}: {e}"))?)
            .map_err(|e| e.to_string())
    };
    let j = read("assets/original-ship-lighting.json")?;
    let mesh = read("assets/ship-static-fixture/manifest.json")?;
    if j["source_scene"] != "level3" || j["root"] != "level3:2750" {
        return Err("wrong original light rig".into());
    }
    let rs = j["renderers_under_ship"]
        .as_array()
        .ok_or("missing renderer source masks")?;
    let ins = mesh["instances"]
        .as_array()
        .ok_or("missing source instances")?;
    for i in ins {
        let r = rs
            .iter()
            .find(|r| r["source_id"] == i["renderer_id"])
            .ok_or("renderer ID not found in source rig")?;
        if (r["fields"]["m_RenderingLayerMask"]
            .as_u64()
            .ok_or("bad light layer")?
            & 1)
            == 0
        {
            return Err("per-object filtering required for nondefault fixture mask".into());
        }
    }
    let mut rig = Rig::zeroed();
    let mut ids = Vec::new();
    let mut shadow_sources = 0;
    let mut spot_count = 0;
    let all = j["lights"].as_array().ok_or("missing lights")?;
    for e in all
        .iter()
        .filter(|v| yes(&v["enabled"]) && yes(&v["active_in_hierarchy"]))
    {
        let n = &e["light"];
        let h = &e["hdAdditional"];
        if !yes(&h["m_AffectDiffuse"]) {
            continue;
        }
        if n["m_CullingMask"]["m_Bits"].as_u64() != Some(u32::MAX as u64)
            || h["m_LightlayersMask"].as_u64() != Some(1)
        {
            return Err("unsupported non-global culling mask".into());
        }
        let spot = match e["native_type"].as_str() {
            Some("point") => false,
            Some("spot") => true,
            _ => return Err("unknown active original light kind".into()),
        };
        let p = xyz(&e["positionUnity"])?;
        let d = xyz(&e["forwardUnity"])?;
        let norm = d.iter().map(|x| x * x).sum::<f32>().sqrt();
        if (norm - 1.).abs() > 0.002 {
            return Err("source light direction not normalized".into());
        }
        let near = num(&n["m_InnerSpotAngle"])?;
        let outer = num(&n["m_SpotAngle"])?;
        let range = num(&n["m_Range"])?;
        let cd = num(&n["m_Intensity"])?;
        let dim = num(&h["m_LightDimmer"])?;
        if !(range > 0. && cd >= 0. && dim >= 0. && near >= 0. && near <= outer && outer < 180.) {
            return Err("invalid source point/spot photometry".into());
        }
        let temp = if yes(&n["m_UseColorTemperature"]) {
            let k = num(&n["m_ColorTemperature"])?;
            if !(1000.0..=20000.0).contains(&k) {
                return Err("invalid temperature".into());
            }
            kelvin(k)
        } else {
            [1.; 3]
        };
        let col = &n["m_Color"];
        let mut rgb = [0.; 3];
        for (i, key) in ["r", "g", "b"].into_iter().enumerate() {
            rgb[i] = linear(num(&col[key])?) * temp[i]
        }
        let id = e["source_id"].as_str().ok_or("missing light id")?;
        if ids.len() >= CAP || ids.contains(&id) {
            return Err("overflow or duplicate original lights".into());
        }
        let cone = if spot {
            if h["m_SpotLightShape"] != 0 { return Err("non-conical ship spot".into()); }
            hd_spot_cone(outer, num(&h["m_InnerSpotPercent"])?)?
        } else { [(outer.to_radians() * 0.5).cos(), (near.to_radians() * 0.5).cos(), 0., 1.] };
        rig.data[ids.len()] = Light {
            pos_range: [p[0], p[1], p[2], range],
            dir_outer: [d[0], d[1], d[2], cone[0]],
            rgb_cd: [rgb[0], rgb[1], rgb[2], cd * dim],
            inner_spot: [
                cone[1],
                if spot { 1. } else { 0. },
                cone[2],
                cone[3],
            ],
        };
        ids.push(id);
        spot_count += spot as usize;
        shadow_sources += n["m_Shadows"]["m_Type"].as_i64().is_some_and(|x| x != 0) as usize;
    }
    if Some(ids.len() as u64) != j["coverage"]["initially_source_active_and_enabled"].as_u64() {
        return Err("missing original active lights".into());
    }
    rig.count = [ids.len() as u32, 0, 0, 0];
    let control = &j["initial_ship_lights_control"];
    let clip = control["clips"]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["name"] == "ShipLightsOnOff"))
        .ok_or("source ship light-switch clip missing")?;
    let mut tracks = Vec::new();
    let mut other = Vec::new();
    for t in clip["typed_target_bindings"]
        .as_array()
        .ok_or("missing source light-switch bindings")?
    {
        if t["binding"]["typeID"] == 108 && t["literal_property"] == "m_Enabled" {
            let target = t["component"].as_str().ok_or("no light switch target")?;
            let idx = ids
                .iter()
                .position(|&x| x == target)
                .ok_or("unmapped original switch light")?;
            let keys = t["source_step_keys"].as_array().ok_or("missing steps")?;
            if keys.is_empty()
                || keys.iter().any(|k| {
                    k["time_s"]
                        .as_f64()
                        .is_none_or(|x| !x.is_finite() || x < 0.)
                        || !k["enabled"].is_boolean()
                })
                || !keys
                    .windows(2)
                    .all(|s| s[0]["time_s"].as_f64() < s[1]["time_s"].as_f64())
            {
                return Err("invalid or nonmonotone original switch keys".into());
            }
            tracks.push(json!({"index":idx,"target":target,"keys":keys}));
        } else {
            other.push(t["component"].clone())
        }
    }
    let switch = json!({"id":clip["source_id"],"name":clip["name"],"tracks":tracks,"start":clip["start_s"],"end":clip["end_s"],"material_binding_targets_not_applied":other,"serialized_start_lights_on":control["areLightsOn"]});
    Ok((
        rig,
        json!({"switch_clip":switch,"all_ship_lights":all.len(),"selected":ids,"point":ids.len()-spot_count,"spot":spot_count,"authored_shadow_sources":shadow_sources,"renderer_masks_validated":ins.len(),"units":"native cd × serialized dimmer; original ranges in metres; half-angle cosines; reflected world X","limits":"unshadowed direct Lambert + approximate color temperature, ambient floor and fixed display exposure; not HDRP, original GI, fog, adaptive metering, dynamic lights, or occlusion"}),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temp_trend() {
        let a = kelvin(4427.);
        let b = kelvin(14884.);
        assert!(a[0] > a[2] && b[2] > b[0]);
        assert_eq!(kelvin(6500.), [1.; 3]);
    }
    #[test]
    fn original_v81_render_cones_use_hd_percent_not_native_legacy_inner() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (rig, report) = load(root).unwrap();
        let rows = report["selected"].as_array().unwrap();
        let mut found = 0;
        for (i,id) in rows.iter().enumerate() {
            let (deg,pct) = match id.as_str().unwrap() {
                "level3:4610"|"level3:4613"|"level3:4632" => (160.0_f64, 82.7_f64),
                "level3:4618"|"level3:4621" => (116.7_f64, 78.3_f64),
                _ => { assert_eq!(rig.data[i].inner_spot[1],0.); continue; }
            };
            let lo=(deg*0.5).to_radians().cos();
            let hi=(deg*0.5*pct/100.).to_radians().cos();
            let l=rig.data[i];
            assert!((l.dir_outer[3] as f64-lo).abs()<2e-6);
            assert!((l.inner_spot[0] as f64-hi).abs()<2e-6);
            for k in -8..=72 {
                let t=k as f64/64.; let c=(lo+(hi-lo)*t) as f32;
                let x=(c*l.inner_spot[2]+l.inner_spot[3]).clamp(0.,1.);
                assert!(((x*x) as f64 - t.clamp(0.,1.).powi(2)).abs()<2e-5);
            }
            found+=1;
        }
        assert_eq!(found,5);
        for (deg,pct) in [(55.4,56.5),(55.4,0.),(55.4,100.)] {
            let [lo,hi,s,o]=hd_spot_cone(deg,pct).unwrap();
            assert!(s.is_finite() && o.is_finite() && hi>=lo && s<=10000.);
            assert!((lo*s+o).abs()<1e-5);
        }
        assert!(hd_spot_cone(45.,f32::NAN).is_err());
    }
    #[test]
    fn uniform_std140() {
        assert_eq!(std::mem::size_of::<Light>(), 64);
        assert_eq!(std::mem::size_of::<Rig>(), 16 + CAP * 64);
    }
}
