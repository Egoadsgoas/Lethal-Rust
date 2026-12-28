//! Native vanilla candidate, socket transform and predecessor collision gate for Factory slot one.
//! This is a proposed placement, never a scene mutation or a complete native collision verdict.
use super::{flag, ids, Draws, Factory, MainPathPlan};
use crate::{check, int, num, ptr, string, vec, ExplicitLevelRandom, Value, F};
use serde::Serialize;

#[path = "continuation.rs"]
pub mod continuation;
const FLOW: &str = "sharedassets3.assets:34472";
const PREDECESSOR: &str = "sharedassets3.assets:8270";
const SUCCESSOR: &str = "sharedassets3.assets:2840";
const PREVIOUS_DOOR: &str = "sharedassets3.assets:35480";
const NEXT_DOOR: &str = "sharedassets3.assets:36413";
const SOCKET: &str = "sharedassets3.assets:34463";

pub type Vec3 = [f32; 3];
pub type Quat = [f32; 4];
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bounds {
    pub center: Vec3,
    pub extents: Vec3,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub prefab: String,
    pub tile: String,
    pub tile_set: String,
    pub previous_door: String,
    pub next_door: String,
    pub socket: String,
    pub weighted_order: Vec<String>,
    pub tile_weight: f32,
    pub doorway_weight: f32,
    pub consumed_draws: u32,
    pub previous_local_door: Vec3,
    pub next_local_door: Vec3,
    pub position_local_to_root: Vec3,
    pub rotation_local_to_root: Quat,
    pub previous_proxy_bounds: Bounds,
    pub proposed_proxy_bounds: Bounds,
    pub predecessor_axis_overlap: Vec3,
    pub predecessor_blocks: bool,
    pub checks_other_dungeons: bool,
}
fn xyz(v: &Value) -> F<Vec3> {
    Ok([num(v, "x")?, num(v, "y")?, num(v, "z")?])
}
fn xyzw(v: &Value) -> F<Quat> {
    let a = xyz(v)?;
    let q = [a[0], a[1], a[2], num(v, "w")?];
    check(
        (q.into_iter().map(|x| x * x).sum::<f32>() - 1.).abs() <= 1e-4,
        "nonunit authored quaternion",
    )?;
    Ok(q)
}
fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn scale(a: Vec3, k: f32) -> Vec3 {
    a.map(|x| x * k)
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: Vec3) -> F<Vec3> {
    let d = dot(a, a).sqrt();
    check(d > 1e-5 && d.is_finite(), "degenerate original socket axis")?;
    Ok(scale(a, 1. / d))
}
fn qmul(a: Quat, b: Quat) -> Quat {
    let (x, y, z, w) = (a[0], a[1], a[2], a[3]);
    let (u, v, r, s) = (b[0], b[1], b[2], b[3]);
    [
        w * u + x * s + y * r - z * v,
        w * v + y * s + z * u - x * r,
        w * r + z * s + x * v - y * u,
        w * s - x * u - y * v - z * r,
    ]
}
fn qinv(a: Quat) -> Quat {
    let norm = a.into_iter().map(|x| x * x).sum::<f32>();
    [-a[0] / norm, -a[1] / norm, -a[2] / norm, a[3] / norm]
}
fn rot(q: Quat, p: Vec3) -> Vec3 {
    // Managed UnityEngine.Quaternion * Vector3 and Matrix4x4.TRS unit-scale rotation.
    let [x, y, z, w] = q;
    let (xx, yy, zz) = (x * 2., y * 2., z * 2.);
    let (a, b, c) = (x * xx, y * yy, z * zz);
    let (d, e, f) = (x * yy, x * zz, y * zz);
    let (g, h, i) = (w * xx, w * yy, w * zz);
    [
        (1. - (b + c)) * p[0] + (d - i) * p[1] + (e + h) * p[2],
        (d + i) * p[0] + (1. - (a + c)) * p[1] + (f - g) * p[2],
        (e - h) * p[0] + (f + g) * p[1] + (1. - (a + b)) * p[2],
    ]
}
fn look_horizontal(forward: Vec3, up: Vec3) -> F<Quat> {
    let f = norm(forward)?;
    let u = norm(up)?;
    check(
        f[1].abs() < 1e-6 && (u[1] - 1.).abs() < 1e-6,
        "unverified non-horizontal socket orientation",
    )?;
    let r = norm(cross(u, f))?;
    let y = cross(f, r);
    let trace = r[0] + y[1] + f[2];
    let q = if trace > 0. {
        let s = (trace + 1.).sqrt() * 2.;
        [
            (y[2] - f[1]) / s,
            (f[0] - r[2]) / s,
            (r[1] - y[0]) / s,
            0.25 * s,
        ]
    } else {
        // This only supports the authored near-negative-X heading with positive Y as the dominant diagonal.
        check(
            y[1] > r[0] && y[1] > f[2],
            "unverified rotation matrix case",
        )?;
        let s = (1. + y[1] - r[0] - f[2]).sqrt() * 2.;
        [
            (r[1] + y[0]) / s,
            0.25 * s,
            (y[2] + f[1]) / s,
            (f[0] - r[2]) / s,
        ]
    };
    Ok(q)
}
#[derive(Clone, Debug)]
struct Door {
    id: String,
    socket: String,
    position: Vec3,
    rotation: Quat,
}
fn doors(t: &Value) -> F<Vec<Door>> {
    let mut result = Vec::new();
    for d in vec(t, "doors")? {
        let original = &d["original"];
        let full = vec(d, "ancestry")?;
        let [root, rel @ ..] = full.as_slice() else {
            return Err("unavailable source doorway hierarchy".into());
        };
        if !full.iter().all(|x| x["active_self"] == true) {
            continue;
        }
        check(
            root["id"] == t["root_transform"]
                && root["game_object"] == t["prefab"]
                && xyz(&root["scale"])? == [1.; 3]
                && full
                    .last()
                    .is_some_and(|x| x["game_object"] == original["gameObject"]),
            "unverified original doorway ancestry, source parent or scale",
        )?;
        let mut p = [0.; 3];
        let mut q = [0., 0., 0., 1.];
        // TileProxy explicitly sets prefab root position/rotation to zero/identity.
        for r in rel {
            check(
                xyz(&r["scale"])? == [1.; 3],
                "unverified scaled doorway ancestry",
            )?;
            p = add(p, rot(q, xyz(&r["position"])?));
            q = qmul(q, xyzw(&r["rotation"])?);
        }
        result.push(Door {
            id: string(original, "id")?.into(),
            socket: ptr(&original["fields"]["socket"])?.ok_or("missing source doorway socket")?,
            position: p,
            rotation: q,
        });
    }
    Ok(result)
}
fn bounds(t: &Value) -> F<Bounds> {
    let b = &t["tile"]["fields"]["placement"]["localBounds"];
    let result = Bounds {
        center: xyz(&b["m_Center"])?,
        extents: xyz(&b["m_Extent"])?,
    };
    // Original HasValidBounds is extents.sqrMagnitude > 0. Keep strictly positive original inputs only.
    check(
        result.extents.into_iter().all(|x| x > 0.),
        "unsupported original automatic bounds recalculation",
    )?;
    Ok(result)
}
impl Bounds {
    fn min(self) -> Vec3 {
        sub(self.center, self.extents)
    }
    fn max(self) -> Vec3 {
        add(self.center, self.extents)
    }
    fn transformed_like_tile_proxy(self, p: Vec3, q: Quat) -> Self {
        // RecalculateTransform intentionally transforms just min and max corners, unlike a true eight-corner AABB.
        let a = add(rot(q, self.min()), p);
        let b = sub(add(rot(q, self.max()), p), a);
        Self {
            center: add(a, scale(b, 0.5)),
            extents: scale(b.map(f32::abs), 0.5),
        }
    }
    pub fn native_axis_overlap(self, b: Self) -> Vec3 {
        let (amax, amin, bmax, bmin) = (self.max(), self.min(), b.max(), b.min());
        std::array::from_fn(|i| (amax[i] - bmin[i]).min(bmax[i] - amin[i]))
    }
}
fn curve(v: &Value, t: f32) -> F<f32> {
    check(
        int(v, "m_PreInfinity")? == 2 && int(v, "m_PostInfinity")? == 2,
        "unsupported source curve wrapping",
    )?;
    let keys = vec(v, "m_Curve")?;
    check(
        keys.len() >= 2
            && keys.len() <= 8
            && num(&keys[0], "time")? == 0.
            && num(&keys[keys.len() - 1], "time")? == 1.,
        "unknown original curve domain",
    )?;
    for k in keys {
        check(
            int(k, "weightedMode")? == 0,
            "unsupported weighted original curve",
        )?;
    }
    for s in keys.windows(2) {
        let start = num(&s[0], "time")?;
        let end = num(&s[1], "time")?;
        check(end > start, "unordered original curve keys")?;
        if t < start || t > end {
            continue;
        }
        let dt = end - start;
        let u = (t - start) / dt;
        let u2 = u * u;
        let u3 = u2 * u;
        let a = num(&s[0], "value")?;
        let b = num(&s[1], "value")?;
        let m = num(&s[0], "outSlope")? * dt;
        let n = num(&s[1], "inSlope")? * dt;
        return Ok((2. * u3 - 3. * u2 + 1.) * a
            + (u3 - 2. * u2 + u) * m
            + (-2. * u3 + 3. * u2) * b
            + (u3 - u2) * n);
    }
    Err("source depth escaped authored curve".into())
}
fn tags(t: &Value) -> F<Vec<i32>> {
    vec(&t["tile"]["fields"]["Tags"], "Tags")?
        .iter()
        .map(|x| int(x, "id"))
        .collect()
}
fn tags_match(flow: &Value, a: &Value, b: &Value) -> F<bool> {
    let (a, b) = (tags(a)?, tags(b)?);
    let rules = vec(flow, "TileConnectionTags")?;
    if rules.is_empty() {
        return Ok(true);
    }
    let mut pair = false;
    for rule in rules {
        let u = int(&rule["TagA"], "id")?;
        let v = int(&rule["TagB"], "id")?;
        pair |= a.contains(&u) && b.contains(&v) || a.contains(&v) && b.contains(&u);
    }
    Ok(match int(flow, "TileTagConnectionMode")? {
        0 => pair,
        1 => !pair,
        _ => return Err("unknown original tag mode".into()),
    })
}
impl Factory {
    /// Proposal for the first passage from the genuine ElevatorConnector. Vanilla no custom rules/delegates,
    /// no attachment, no injected tile, no retries. Checks only the known preceding generated tile.
    pub fn propose_second(&self, plan: &MainPathPlan) -> F<Proposal> {
        let e = &plan.entry_pair;
        check(
            plan.flow == FLOW
                && e.prefab == PREDECESSOR
                && e.doorway_component == PREVIOUS_DOOR
                && e.socket == SOCKET
                && (1..=64).contains(&e.consumed_draws),
            "no original predecessor for vanilla second-slot proposal",
        )?;
        let slot = plan.slots.get(1).ok_or("missing original second slot")?;
        check(
            slot.slot == 1
                && slot.special_node.is_none()
                && slot.placed_archetype.as_deref() == Some("sharedassets3.assets:34469")
                && slot.tile_sets == ["sharedassets3.assets:34475", "sharedassets3.assets:34477"]
                && (0.05..0.07).contains(&slot.normalized_depth),
            "unverified second-slot topology",
        )?;
        let flow = &self.flows[FLOW]["fields"];
        check(
            vec(flow, "TileInjectionRules")?.is_empty()
                && !flag(flow, "RestrictConnectionToSameSection")?,
            "unknown original injection/restriction at second slot",
        )?;
        let choices = self.ordered_candidates(slot)?;
        check(
            choices.len() == 19,
            "original slot has unverified set of candidates",
        )?;
        let weights = choices
            .iter()
            .map(|r| {
                Ok(r.main_path_weight * curve(&r.raw_depth_weight_curve, slot.normalized_depth)?)
            })
            .collect::<F<Vec<f32>>>()?;
        let mut rng = Draws {
            r: ExplicitLevelRandom::new(plan.dungeon_seed),
            n: 0,
        };
        for _ in 0..e.consumed_draws {
            let _ = rng.next();
        }
        let mut remaining: Vec<usize> = (0..weights.len()).collect();
        let mut order = Vec::new();
        // Native weighted selection draws by ordered float sums and removes that specific serialized row.
        for _ in 0..128 {
            if !remaining.iter().any(|&i| weights[i] > 0.) {
                break;
            }
            let total = remaining
                .iter()
                .map(|&i| weights[i])
                .fold(0f32, |a, b| a + b);
            let mut draw = (rng.next() * f64::from(total)) as f32;
            let chosen = remaining.iter().position(|&i| {
                if draw < weights[i] {
                    true
                } else {
                    draw -= weights[i];
                    false
                }
            });
            if let Some(ix) = chosen {
                order.push(remaining.remove(ix));
            }
        }
        check(
            !remaining.iter().any(|&i| weights[i] > 0.),
            "original weighted draw exceeded verification budget",
        )?;
        let arc = &self.archetypes[&slot.active_archetype]["fields"]["StraighteningSettings"];
        let global = &flow["GlobalStraighteningSettings"];
        let main = if flag(arc, "OverrideCanStraightenMainPath")? {
            flag(arc, "CanStraightenMainPath")?
        } else {
            flag(global, "CanStraightenMainPath")?
        };
        let chance = if flag(arc, "OverrideStraightenChance")? {
            num(arc, "StraightenChance")?
        } else {
            num(global, "StraightenChance")?
        };
        if main {
            let _ = rng.next() < f64::from(chance);
        }
        // At depth 0 the authentic predecessor has no used doorways, so there is no straightening direction.
        let prev = &self.tiles[PREDECESSOR];
        let previous = doors(prev)?;
        let [first] = previous.as_slice() else {
            return Err("unexpected original predecessor doorways".into());
        };
        check(
            first.id == PREVIOUS_DOOR
                && first.socket == SOCKET
                && ids(&prev["tile"]["fields"], "Exits")?.is_empty(),
            "invalid predecessor entrance/exit branch",
        )?;
        let prev_forward = rot(first.rotation, [0., 0., 1.]);
        let prev_up = rot(first.rotation, [0., 1., 0.]);
        check(
            prev_forward[1].abs() < 0.01,
            "unexpected source vertical predecessor",
        )?;
        let mut pairs = Vec::new();
        for (i, c) in choices.iter().enumerate() {
            let Some(rank) = order.iter().position(|&x| x == i) else {
                continue;
            };
            let t = &self.tiles[&c.prefab];
            let tf = &t["tile"]["fields"];
            let allow = match int(tf, "RepeatMode")? {
                0 => true,
                1 | 2 => c.prefab != PREDECESSOR,
                _ => return Err("unknown original repeat mode".into()),
            };
            if !allow || !tags_match(flow, prev, t)? {
                continue;
            }
            let enters = ids(tf, "Entrances")?;
            let exits = ids(tf, "Exits")?;
            for d in doors(t)? {
                if d.socket != first.socket
                    || !enters.is_empty() && !enters.contains(&d.id)
                    || exits.len() == 1 && exits[0] == d.id
                {
                    continue;
                }
                check(
                    flag(tf, "AllowRotation")?,
                    "next native socket no-rotation orientation branch unverified",
                )?;
                let weight = rng.next() as f32;
                if weight > 0. {
                    pairs.push((t, c, d, (order.len() - rank) as f32, weight));
                }
            }
        }
        let [(t, c, d, tile_weight, doorway_weight)] = pairs.as_slice() else {
            return Err("original second-slot socket queue is not the proven singleton".into());
        };
        check(
            c.prefab == SUCCESSOR && d.id == NEXT_DOOR,
            "unverified original second-room socket proposal",
        )?;
        let rot_to = look_horizontal(scale(prev_forward, -1.), prev_up)?;
        let rotation = qmul(rot_to, qinv(d.rotation));
        let p = sub(first.position, rot(rotation, d.position));
        let previous_proxy_bounds =
            bounds(prev)?.transformed_like_tile_proxy([0.; 3], [0., 0., 0., 1.]);
        let proposed_proxy_bounds = bounds(t)?.transformed_like_tile_proxy(p, rotation);
        let overlap = proposed_proxy_bounds.native_axis_overlap(previous_proxy_bounds);
        let settings = &self.native_collision_settings;
        check(
            !flag(settings, "DisallowOverhangs")? && num(settings, "Padding")? == 0.,
            "unverified original collision settings",
        )?;
        Ok(Proposal {
            prefab: c.prefab.clone(),
            tile: string(&t["tile"], "id")?.into(),
            tile_set: c.tile_set.clone(),
            previous_door: first.id.clone(),
            next_door: d.id.clone(),
            socket: d.socket.clone(),
            weighted_order: order
                .into_iter()
                .map(|x| choices[x].prefab.clone())
                .collect(),
            tile_weight: *tile_weight,
            doorway_weight: *doorway_weight,
            consumed_draws: rng.n,
            previous_local_door: first.position,
            next_local_door: d.position,
            position_local_to_root: p,
            rotation_local_to_root: rotation,
            previous_proxy_bounds,
            proposed_proxy_bounds,
            predecessor_axis_overlap: overlap,
            predecessor_blocks: overlap.into_iter().reduce(f32::min).unwrap_or(0.)
                > num(settings, "OverlapThreshold")?,
            checks_other_dungeons: flag(settings, "AvoidCollisionsWithOtherDungeons")?,
        })
    }
}
