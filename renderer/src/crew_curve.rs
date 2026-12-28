//! Unity native hull clip; distinct from the ItemDropship.
use glam::{Mat4, Quat, Vec3};
use serde_json::Value as V;
use std::path::Path;
struct Channel {
    before: f64,
    keys: Vec<(f64, [f64; 4])>,
}
impl Channel {
    fn eval(&self, t: f64) -> f32 {
        let i = self.keys.partition_point(|(s, _)| *s <= t);
        if i == 0 {
            return self.before as f32;
        }
        let (s, c) = self.keys[i - 1];
        let d = t - s;
        (((c[0] * d + c[1]) * d + c[2]) * d + c[3]) as f32
    }
}
fn n(v: &V) -> Result<f64, String> {
    v.as_f64()
        .filter(|x| x.is_finite())
        .ok_or("invalid original clip coefficient".into())
}
fn v3(v: &V) -> Result<Vec3, String> {
    Ok(Vec3::new(
        n(&v[0])? as f32,
        n(&v[1])? as f32,
        n(&v[2])? as f32,
    ))
}
pub struct Clip {
    channels: Vec<Channel>,
    parent: Mat4,
    inverse_rest: Mat4,
    pub duration: f64,
}
impl Clip {
    pub fn load(root: &Path) -> Result<Self, String> {
        let j: V = serde_json::from_slice(
            &std::fs::read(root.join("assets/original-crew-landing.json"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let h = &j["scene3_hull"];
        if h["transform_id"] != "level3:2750"
            || j["level4_additive_alignment"]["same_origin_transform_as_scene3_environment"] != true
        {
            return Err("unverified additive hull/level4 alignment".into());
        }
        let clip = j["motion_clips"]
            .as_array()
            .and_then(|a| {
                a.iter().find(|c| {
                    c["source_id"] == "sharedassets3.assets:1259" && c["name"] == "HangarShipLandB"
                })
            })
            .ok_or("missing typed landing clip")?;
        let tracks = clip["transform_channels"]
            .as_array()
            .ok_or("missing transform channels")?;
        let mut channels = vec![];
        for prop in ["localPosition", "localEulerAngles"] {
            for axis in ["x", "y", "z"] {
                let v = tracks
                    .iter()
                    .find(|v| {
                        v["transform_id"] == "level3:2750"
                            && v["property"] == prop
                            && v["axis"] == axis
                    })
                    .ok_or("missing hull transform channel")?;
                let keys = v["keys"]
                    .as_array()
                    .ok_or("missing streamed keys")?
                    .iter()
                    .map(|k| {
                        Ok((
                            n(&k["time"])?,
                            [
                                n(&k["coefficients"][0])?,
                                n(&k["coefficients"][1])?,
                                n(&k["coefficients"][2])?,
                                n(&k["coefficients"][3])?,
                            ],
                        ))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                if keys.is_empty() || keys.windows(2).any(|p| p[1].0 <= p[0].0) {
                    return Err("nonmonotone hull curve".into());
                }
                channels.push(Channel {
                    before: n(&v["source_before_first_key_value"])?,
                    keys,
                });
            }
        }
        let graph = h["ancestry"]
            .as_array()
            .ok_or("missing original hierarchy")?;
        let parent = super::scene::world(&V::Array(
            graph[..graph.len().checked_sub(1).ok_or("empty hierarchy")?].to_vec(),
        ))?;
        let rest = super::scene::world(&h["ancestry"])?;
        let duration = n(&clip["end_s"])?;
        let c = Self {
            channels,
            parent,
            inverse_rest: rest.inverse(),
            duration,
        };
        let start = v3(&j["physical_hull_pose"]["start_of_visual_landing_world_position_unity"])?;
        let end = v3(&j["physical_hull_pose"]["landed_world_position_unity"])?;
        if start.distance(c.pose(0.).transform_point3(Vec3::ZERO)) > 0.001
            || end.distance(c.pose(duration).transform_point3(Vec3::ZERO)) > 0.001
            || !c.delta_obj(duration).abs_diff_eq(Mat4::IDENTITY, 0.0002)
        {
            return Err("animated hull fails original boundary matrices".into());
        }
        Ok(c)
    }
    pub fn pose(&self, t: f64) -> Mat4 {
        let t = t.clamp(0., self.duration);
        let e = |i: usize| self.channels[i].eval(t);
        let q = Quat::from_rotation_y(e(4).to_radians())
            * Quat::from_rotation_x(e(3).to_radians())
            * Quat::from_rotation_z(e(5).to_radians());
        self.parent * Mat4::from_rotation_translation(q, Vec3::new(e(0), e(1), e(2)))
    }
    pub fn delta_obj(&self, t: f64) -> Mat4 {
        let m = Mat4::from_scale(Vec3::new(-1., 1., 1.));
        m * self.pose(t) * self.inverse_rest * m
    }
}
