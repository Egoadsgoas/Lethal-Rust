//! Source Sun Animator MotionTime and directional scene fixture. It does not own mission time/weather.
use glam::{DQuat, DVec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
type R<T> = Result<T, String>;
const ROLES: [&str; 2] = ["Indirect", "SunWithShadows"];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum State {
    Clear = 0,
    Overcast = 1,
    Eclipse = 2,
}
impl State {
    const ALL: [Self; 3] = [Self::Clear, Self::Overcast, Self::Eclipse];
}
struct Track {
    constant: Option<f64>,
    keys: Vec<[f64; 5]>,
}
impl Track {
    fn sample(&self, t: f64) -> f64 {
        if let Some(v) = self.constant {
            return v;
        }
        let i = self.keys.partition_point(|k| k[0] <= t);
        if i == 0 {
            return self.keys[0][4];
        }
        let [at, a, b, c, d] = self.keys[i - 1];
        if i == self.keys.len() {
            return d;
        }
        let dt = t - at;
        ((a * dt + b) * dt + c) * dt + d
    }
}
struct Clip {
    id: String,
    length: f32,
    fields: BTreeMap<(String, String, String), Track>,
    volume_keys: BTreeMap<String, Track>,
}
struct Transition {
    guard: String,
    to: State,
}
#[derive(Clone, Copy)]
pub(crate) struct Directional {
    pub(crate) photon_forward_unity: DVec3,
    pub(crate) lux: f64,
    pub(crate) kelvin: f64,
}
impl Directional {
    pub(crate) fn toward_in_obj(&self) -> [f32; 3] {
        let p = self.photon_forward_unity;
        DVec3::new(p.x, -p.y, -p.z).as_vec3().to_array()
    }
}
#[derive(Clone)]
pub(crate) struct ClockSample {
    pub(crate) clock: f32,
    pub(crate) motion_seconds: f32,
    pub(crate) state: State,
    pub(crate) clips_id: String,
    pub(crate) lamps: [Directional; 2],
    pub(crate) volumes: BTreeMap<String, f64>,
}
type Chain = Vec<(String, DQuat)>;
pub(crate) struct Clock {
    base: String,
    chain: [Chain; 2],
    clips: [Clip; 3],
    controller: String,
    trans: [Vec<Transition>; 3],
    state: State,
    config: Value,
    pub(crate) sent_to_gpu: u32,
    pub(crate) last_gpu_sample: Option<ClockSample>,
}
fn num(v: &Value) -> R<f64> {
    v.as_f64()
        .filter(|x| x.is_finite())
        .ok_or("missing typed sun value".into())
}
fn text<'a>(v: &'a Value, k: &str) -> R<&'a str> {
    v[k].as_str()
        .ok_or_else(|| format!("missing sun field {k}"))
}
fn read(root: &Path, rel: &str) -> R<Value> {
    let p = root.join("atmosphere-source").join(rel);
    serde_json::from_slice(&std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)
        .map_err(|e| e.to_string())
}
fn array(v: &Value) -> R<&Vec<Value>> {
    v.as_array().ok_or("missing original sun list".into())
}
fn xyzw(v: &Value) -> R<DQuat> {
    if array(v)?.len() != 4 {
        return Err("invalid source quaternion".into());
    }
    let a = DQuat::from_xyzw(num(&v[0])?, num(&v[1])?, num(&v[2])?, num(&v[3])?);
    if a.length() < 0.1 {
        return Err("degenerate source quaternion".into());
    }
    Ok(a.normalize())
}
impl Clock {
    pub(crate) fn load(root: &Path, scene: &str) -> R<Self> {
        let s = read(root, "original-sun-clock.json")?;
        let resource = read(root, "original-exterior-color.json")?;
        if s["schema"] != 1
            || s["motion_time"]["timeofday_component"] != "level3:7069"
            || s["motion_time"]["lengthOfHours"] != 60.0
            || s["motion_time"]["numberOfHours"] != 18
        {
            return Err("unexpected original MotionTime clocks".into());
        }
        let lookup = |key| {
            array(&s["sources"])?
                .iter()
                .find(|x| x["scene"] == key)
                .ok_or("sun source scene missing".to_string())
        };
        let src = lookup(scene)?;
        let color = array(&resource["serialized_environment"])?
            .iter()
            .find(|x| x["scene"] == scene)
            .ok_or("color source scene missing")?;
        let c = &src["controller"];
        let required = match scene {
            "level4" => [
                "sharedassets4.assets:181",
                "sharedassets4.assets:155",
                "sharedassets4.assets:157",
                "sharedassets4.assets:156",
            ],
            "level9" => [
                "sharedassets6.assets:92",
                "sharedassets6.assets:82",
                "sharedassets6.assets:84",
                "sharedassets6.assets:83",
            ],
            _ => return Err("only typed Experimentation and March sun source".into()),
        };
        if text(c, "source_id")? != required[0]
            || c["default_state"] != 0
            || c["defaults"]["overcast"] != false
            || c["defaults"]["eclipse"] != false
            || c["preserve_weather_state"] != true
        {
            return Err(format!("unexpected original {scene} state controller"));
        }
        let states = array(&c["states"])?;
        if states.len() != 3 {
            return Err("source state graph not supported".into());
        }
        let mut transitions: [Vec<Transition>; 3] = std::array::from_fn(|_| vec![]);
        let mut clips = vec![];
        for (i, st) in states.iter().enumerate() {
            if st["index"] != i || st["motion_time"] != "timeOfDay" {
                return Err("animation not bound to authored normalized clock".into());
            }
            let id = text(st, "clip")?;
            if id != required[i + 1] {
                return Err(format!("sun state references unexpected source clip {id}"));
            }
            for tr in array(&st["outgoing"])? {
                let guard = text(tr, "guard_true")?;
                if !["eclipse", "overcast"].contains(&guard) {
                    return Err("unsupported original sun Animator guard".into());
                }
                let dst = tr["to_state"].as_u64().unwrap_or(99) as usize;
                transitions[i].push(Transition {
                    guard: guard.into(),
                    to: *State::ALL
                        .get(dst)
                        .ok_or("native sun transition destination")?,
                });
            }
            let src_clip = array(&c["clips"])?
                .iter()
                .find(|v| v["id"] == id)
                .ok_or("original clock clip missing")?;
            let mut fields = BTreeMap::new();
            let mut volume_keys = BTreeMap::new();
            for row in array(&src_clip["streams"])? {
                let encoding = text(row, "encoding")?;
                let prop = text(row, "property")?;
                if encoding == "discrete pointer, sentinel only" {
                    if prop != "serialized_material_pointer_slot_0"
                        || row["path"] != "SunTexture"
                        || row["source_pointer_index"] != 0
                        || row["source_ref"].as_str().is_none()
                    {
                        return Err("unexpected discrete source light material pointer".into());
                    }
                    // This probe never binds the source sun billboard material.
                    continue;
                }
                let track = match encoding {
                    "constant" => Track {
                        constant: Some(num(&row["value"])?),
                        keys: vec![],
                    },
                    "streamed cubic" => {
                        let keys = array(&row["keys"])?
                            .iter()
                            .map(|j| {
                                let a = array(&j["coefficients"])?;
                                if a.len() != 4 {
                                    return Err(
                                        "malformed original sun streaming coefficients".into()
                                    );
                                }
                                Ok([
                                    num(&j["time"])?,
                                    num(&a[0])?,
                                    num(&a[1])?,
                                    num(&a[2])?,
                                    num(&a[3])?,
                                ])
                            })
                            .collect::<R<Vec<_>>>()?;
                        if keys.is_empty() || keys.windows(2).any(|p| p[0][0] >= p[1][0]) {
                            return Err("missing or nonmonotone original sun keys".into());
                        }
                        Track {
                            constant: None,
                            keys,
                        }
                    }
                    _ => return Err("unsupported source sun storage".into()),
                };
                let dup = if prop == "weight" {
                    volume_keys.insert(text(row, "component")?.into(), track)
                } else {
                    fields.insert(
                        (
                            text(row, "path")?.into(),
                            prop.into(),
                            text(row, "axis")?.into(),
                        ),
                        track,
                    )
                };
                if dup.is_some() {
                    return Err("duplicate exact source sun animation target".into());
                }
            }
            clips.push(Clip {
                id: id.into(),
                length: num(&src_clip["length"])? as f32,
                fields,
                volume_keys,
            });
        }
        let collect_chain = |key| {
            array(&src["direction_rotation_chains_unity"][key])?
                .iter()
                .map(|p| {
                    Ok((
                        p[0].as_str()
                            .ok_or("identity chain missing original transforms")?
                            .into(),
                        xyzw(&p[1])?,
                    ))
                })
                .collect::<R<Chain>>()
        };
        let chain = [collect_chain("indirect")?, collect_chain("sun")?];
        let base = text(src, "root_transform")?.to_owned();
        for a in &chain {
            if a.iter().filter(|(id, _)| id == &base).count() != 1 {
                return Err("missing Original Sun root ancestor".into());
            }
        }
        let authored = array(&color["directional_lights"])?;
        let lamp = |role| {
            authored
                .iter()
                .find(|p| p["role"] == role)
                .ok_or("missing typed directional native light".to_string())
        };
        let indirect = lamp("Indirect")?;
        let main = lamp("SunWithShadows")?;
        let valid = |p: &Value| {
            p["light_unit"] == "Lux"
                && p["native"]["m_UseColorTemperature"]
                    .as_bool()
                    .unwrap_or(p["native"]["m_UseColorTemperature"] == 1)
                && p["hdrp"]["m_AffectDiffuse"] == 1
                && p["hdrp"]["m_LightDimmer"] == 1.0
        };
        if !valid(indirect)
            || !valid(main)
            || indirect["hdrp"]["m_AffectSpecular"] != 0
            || indirect["shadow_type"] != 0
        {
            return Err(
                "unshadowed original diffuse direction cannot be isolated faithfully".into(),
            );
        }
        let config = json!({"authored_controller":c["source_id"],"typed_lights":authored,"actual_time_source":s["motion_time"],"scope":"Only source :4846 shadowless scalar diffuse response. Kelvin is recorded, not converted to fabricated engine-native RGB; explicit diagnostic weather/time inputs, no stock adaptive exposure, no live weather/volume transitions, no shadows/specular/LUT applied."});
        // Preserve serialized ordering, including when both native booleans are true.
        let expected = match scene {
            "level4" => [("eclipse", State::Eclipse), ("overcast", State::Overcast)],
            "level9" => [("overcast", State::Overcast), ("eclipse", State::Eclipse)],
            _ => return Err(format!("unknown typed source daylight scene {scene}")),
        };
        if transitions[0].len() != expected.len()
            || transitions[0]
                .iter()
                .zip(expected)
                .any(|(actual, (guard, to))| actual.guard != guard || actual.to != to)
            || !transitions[1].is_empty()
            || !transitions[2].is_empty()
        {
            return Err(format!(
                "source weather state transition gates differ for {scene}"
            ));
        }
        Ok(Self {
            base,
            chain,
            clips: clips.try_into().map_err(|_| "3 source states required")?,
            controller: required[0].into(),
            trans: transitions,
            state: State::Clear,
            config,
            sent_to_gpu: 0,
            last_gpu_sample: None,
        })
    }
    /// Input is explicit current authored Animator parameter writes. No weather resets inferred.
    pub(crate) fn observed_authority(&mut self, overcast: bool, eclipse: bool) {
        if let Some(edge) =
            self.trans[self.state as usize]
                .iter()
                .find(|e| match e.guard.as_str() {
                    "overcast" => overcast,
                    "eclipse" => eclipse,
                    _ => false,
                })
        {
            self.state = edge.to;
        }
    }
    pub(crate) fn sample(&self, u: f32) -> R<ClockSample> {
        if !u.is_finite() {
            return Err("nonfinite original normalized time".into());
        }
        let f = u.clamp(0., 0.99);
        let c = &self.clips[self.state as usize];
        let motion_seconds = f * c.length;
        let t = f64::from(motion_seconds);
        let at = |path: &str, prop: &str, axis: &str| {
            c.fields
                .get(&(path.into(), prop.into(), axis.into()))
                .map(|tck| tck.sample(t))
                .ok_or_else(|| format!("missing original {path} {prop}.{axis} animated channel"))
        };
        let axis = |p| at("", "localRotation", p);
        let q = DQuat::from_xyzw(axis("x")?, axis("y")?, axis("z")?, axis("w")?);
        if q.length() < 0.1 {
            return Err("source compressed quaternion is degenerate".into());
        }
        let q = q.normalize();
        let turn = |p| at("Indirect", "localEulerAngles", p).map(f64::to_radians);
        let light_euler = DQuat::from_rotation_y(turn("y")?)
            * DQuat::from_rotation_x(turn("x")?)
            * DQuat::from_rotation_z(turn("z")?);
        let mut out = vec![];
        for (i, role) in ROLES.into_iter().enumerate() {
            let chain = &self.chain[i];
            let last = &chain.last().ok_or("empty native light ancestry")?.0;
            let mut composed = DQuat::IDENTITY;
            for (id, authored) in chain {
                composed *= if id == &self.base {
                    q
                } else if i == 0 && id == last {
                    light_euler
                } else {
                    *authored
                };
            }
            let photon_forward_unity = composed.normalize() * DVec3::Z;
            let lux = at(role, "m_Intensity", "scalar")?;
            let kelvin = at(role, "m_ColorTemperature", "scalar")?;
            if !photon_forward_unity.is_finite()
                || !(0.0..90.).contains(&lux)
                || !(1000.0..21000.).contains(&kelvin)
            {
                return Err("source sun sample outside native evidence bounds".into());
            }
            out.push(Directional {
                photon_forward_unity,
                lux,
                kelvin,
            });
        }
        let volumes = c
            .volume_keys
            .iter()
            .map(|(k, v)| (k.clone(), v.sample(t)))
            .collect();
        Ok(ClockSample {
            clock: f,
            motion_seconds,
            state: self.state,
            clips_id: c.id.clone(),
            lamps: out.try_into().ok().unwrap(),
            volumes,
        })
    }
    pub(crate) fn report(&self, s: &ClockSample) -> Value {
        json!({"authority_summary":self.config,"controller":self.controller,"known_state":format!("{:?}",s.state),"clip":s.clips_id,"normalized_clock":s.clock,"source_motion_seconds":s.motion_seconds,"numeric_source_volume_weights_unapplied":s.volumes,"gpu_bindings":self.sent_to_gpu,"lights":s.lamps.iter().zip(ROLES.into_iter()).map(|(l,r)|json!({"role":r,"photon_forward_unity":l.photon_forward_unity.to_array(),"to_light_x_mirrored":l.toward_in_obj(),"lux":l.lux,"source_kelvin_not_interpreted_as_gpu_rgb":l.kelvin})).collect::<Vec<_>>()})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_clear_and_sticky_weather_motion_fixtures() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let orig = read(&root, "original-sun-clock.json").unwrap();
        let mut tested = 0;
        for source in array(&orig["sources"]).unwrap() {
            let scene = text(source, "scene").unwrap();
            let clips = array(&source["controller"]["clips"]).unwrap();
            let mut competing = Clock::load(&root, scene).unwrap();
            competing.observed_authority(true, true);
            assert_eq!(
                competing.state,
                if scene == "level4" {
                    State::Eclipse
                } else {
                    State::Overcast
                }
            );
            competing.observed_authority(false, false);
            assert_ne!(competing.state, State::Clear);
            for state in State::ALL {
                let mut c = Clock::load(&root, scene).unwrap();
                c.observed_authority(state == State::Overcast, state == State::Eclipse);
                c.observed_authority(false, false);
                assert_eq!(c.state, state);
                let id = &c.clips[state as usize].id;
                let clip = clips.iter().find(|x| x["id"] == id.as_str()).unwrap();
                for p in array(&clip["probes"]).unwrap() {
                    let v = c
                        .sample(num(&p["motion_time_normalized"]).unwrap() as f32)
                        .unwrap();
                    assert_eq!(v.state, state);
                    assert!(
                        (f64::from(v.motion_seconds) - num(&p["curve_time_seconds"]).unwrap())
                            .abs()
                            < 1e-6
                    );
                    for (i, role) in ROLES.into_iter().enumerate() {
                        let a = &p["directional"][role];
                        let b = &v.lamps[i];
                        let expected = DVec3::new(
                            num(&a["photon_forward_unity"][0]).unwrap(),
                            num(&a["photon_forward_unity"][1]).unwrap(),
                            num(&a["photon_forward_unity"][2]).unwrap(),
                        );
                        assert!(expected.distance(b.photon_forward_unity) < 1.0e-10);
                        assert!((b.lux - num(&a["lux"]).unwrap()).abs() < 1.0e-9);
                        assert!((b.kelvin - num(&a["kelvin"]).unwrap()).abs() < 1.0e-9);
                        let m = b.toward_in_obj();
                        assert!((f64::from(m[0]) - expected.x).abs() < 4.0e-8);
                        tested += 1;
                    }
                }
            }
        }
        let mut both = Clock::load(&root, "level4").unwrap();
        both.observed_authority(true, true);
        assert_eq!(both.state, State::Eclipse);
        eprintln!(
            "checked {tested} native source directional poses, both maps + authored priority/sticky state"
        );
        assert_eq!(tested, 96);
    }
}
