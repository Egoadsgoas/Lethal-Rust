//! Original pinned Unity Animation Rigging ChainIK managed-coordinate rules, in Unity axes.
pub mod fixtures;
pub mod math;
use math::*;
pub use math::{M, Q, V};
use serde::{Deserialize, Serialize};
pub type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Pose {
    pub position: V,
    pub rotation: Q,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Joint {
    pub translation: V,
    pub rotation: Q,
    pub scale: V,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChainStream {
    pub parent_world: M,
    pub parent_rotation: Q,
    pub locals: Vec<Joint>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Binding {
    /// Like ChainIKConstraintJobBinder.Create, final slot is zero and lengths are held across frames.
    pub lengths: Vec<f32>,
    pub reach: f32,
    pub translation_offset: V,
    pub rotation_offset: Q,
}
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
pub struct Parameters {
    pub job_weight: f32,
    pub chain_weight: f32,
    pub tip_weight: f32,
    pub max_iterations: i32,
    pub tolerance: f32,
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct SolveOutcome {
    pub rotated: bool,
    pub unreachable: bool,
    pub iterations: u32,
}
#[derive(Debug, Clone, Serialize)]
pub struct Frame {
    pub solver: Option<SolveOutcome>,
    /// FABRIK's requested world positions: not the post-rotation live results in general.
    pub desired: Vec<V>,
    pub positions: Vec<V>,
    pub rotations: Vec<Q>,
    pub world: Vec<M>,
}
fn limited(v: f32) -> bool {
    v.is_finite() && v.abs() < 1.0e6
}
fn xyz(v: V) -> bool {
    v.into_iter().all(limited)
}
impl Parameters {
    pub fn default_constraint() -> Self {
        Self {
            job_weight: 1.,
            chain_weight: 1.,
            tip_weight: 1.,
            max_iterations: 15,
            tolerance: 0.0001,
        }
    }
    fn valid(self) -> bool {
        [self.job_weight, self.chain_weight, self.tip_weight]
            .into_iter()
            .all(|x| x.is_finite() && (0.0..=1.0).contains(&x))
            && (1..=50).contains(&self.max_iterations)
            && self.tolerance.is_finite()
            && (0.0..=0.01).contains(&self.tolerance)
    }
}

impl Binding {
    pub fn bind(
        world_positions: &[V],
        world_tip_rotation: Q,
        target: Pose,
        keep_position: bool,
        keep_rotation: bool,
    ) -> Result<Self> {
        if !(3..=64).contains(&world_positions.len())
            || !world_positions.iter().copied().all(xyz)
            || !xyz(target.position)
            || !qnear_unit(world_tip_rotation)
            || !qnear_unit(target.rotation)
        {
            return Err("invalid world-space bind transforms".into());
        }
        let mut lengths = Vec::with_capacity(world_positions.len());
        let mut reach = 0.;
        for p in world_positions.windows(2) {
            let d = mag(sub(p[0], p[1]));
            lengths.push(d);
            reach += d;
        }
        lengths.push(0.);
        let translation_offset = if keep_position {
            sub(*world_positions.last().unwrap(), target.position)
        } else {
            [0.; 3]
        };
        let rotation_offset = if keep_rotation {
            qmul(qinverse(target.rotation), world_tip_rotation)
        } else {
            ID_Q
        };
        Ok(Self {
            lengths,
            reach,
            translation_offset,
            rotation_offset,
        })
    }
    fn valid(&self, n: usize) -> bool {
        self.lengths.len() == n
            && self.lengths.last() == Some(&0.)
            && self.lengths.iter().all(|v| limited(*v) && *v >= 0.)
            && limited(self.reach)
            && self.reach >= 0.
            && qnear_unit(self.rotation_offset)
            && xyz(self.translation_offset)
    }
}

pub fn solve_fabrik(
    points: &mut [V],
    lengths: &[f32],
    target: V,
    tolerance: f32,
    reach: f32,
    max_iterations: i32,
) -> Result<SolveOutcome> {
    if !(2..=64).contains(&points.len())
        || lengths.len() < points.len() - 1
        || !points.iter().copied().all(xyz)
        || !xyz(target)
        || lengths.iter().any(|&v| !limited(v) || v < 0.)
        || !limited(reach)
        || reach < 0.
        || !limited(tolerance)
        || tolerance < 0.
        || !(-100..=50).contains(&max_iterations)
    {
        return Err("invalid bounded FABRIK arguments".into());
    }
    let delta = sub(target, points[0]);
    let end = points.len() - 1;
    if sq(delta) > reach * reach {
        let dir = norm(delta);
        for i in 1..points.len() {
            points[i] = add(points[i - 1], mul(dir, lengths[i - 1]));
        }
        return Ok(SolveOutcome {
            rotated: true,
            unreachable: true,
            iterations: 0,
        });
    }
    let threshold = tolerance * tolerance;
    if sq(sub(target, points[end])) <= threshold {
        return Ok(SolveOutcome {
            rotated: false,
            unreachable: false,
            iterations: 0,
        });
    }
    let root = points[0];
    let mut count = 0;
    loop {
        points[end] = target;
        for i in (0..end).rev() {
            points[i] = add(
                points[i + 1],
                mul(norm(sub(points[i], points[i + 1])), lengths[i]),
            );
        }
        points[0] = root;
        for i in 1..points.len() {
            points[i] = add(
                points[i - 1],
                mul(norm(sub(points[i], points[i - 1])), lengths[i - 1]),
            );
        }
        count += 1;
        if sq(sub(target, points[end])) <= threshold || count >= max_iterations {
            break;
        }
    }
    Ok(SolveOutcome {
        rotated: true,
        unreachable: false,
        iterations: count as u32,
    })
}
impl ChainStream {
    pub fn valid(&self) -> bool {
        (3..=64).contains(&self.locals.len())
            && self.parent_world[3] == [0., 0., 0., 1.]
            && self.parent_world.iter().flatten().copied().all(limited)
            && qnear_unit(self.parent_rotation)
            && self
                .locals
                .iter()
                .all(|j| xyz(j.translation) && xyz(j.scale) && qnear_unit(j.rotation))
    }
    pub fn world(&self) -> (Vec<M>, Vec<Q>) {
        let (mut m, mut q) = (self.parent_world, self.parent_rotation);
        let mut matrices = Vec::with_capacity(self.locals.len());
        let mut rotations = Vec::with_capacity(self.locals.len());
        for j in &self.locals {
            m = mmul(m, trs(j.translation, j.rotation, j.scale));
            q = qnorm(qmul(q, j.rotation));
            matrices.push(m);
            rotations.push(q);
        }
        (matrices, rotations)
    }
    fn set_world_rotation(&mut self, idx: usize, parent: Q, q: Q) {
        self.locals[idx].rotation = qnorm(qmul(qinverse(parent), q));
    }
    /// Mutates only chain local rotations, matching the original transform-stream write.
    /// Native Unity handles / Animator retargeting and blend order are outside this module.
    pub fn apply(&mut self, bind: &Binding, target: Pose, p: Parameters) -> Result<Frame> {
        if !self.valid()
            || !bind.valid(self.locals.len())
            || !xyz(target.position)
            || !qnear_unit(target.rotation)
            || !p.valid()
        {
            return Err("invalid bounded ChainIK stream parameters".into());
        }
        let (m, _) = self.world();
        let original = m.into_iter().map(pos).collect::<Vec<_>>();
        let mut desired = original;
        let mut solver = None;
        if p.job_weight > 0. {
            let end = self.locals.len() - 1;
            let outcome = solve_fabrik(
                &mut desired,
                &bind.lengths,
                add(target.position, bind.translation_offset),
                p.tolerance,
                bind.reach,
                p.max_iterations,
            )?;
            solver = Some(outcome);
            if outcome.rotated {
                let t = p.chain_weight * p.job_weight;
                for i in 0..end {
                    // Re-read both handles from the current stream after the preceding rotation.
                    let (m, q) = self.world();
                    let from = sub(pos(m[i + 1]), pos(m[i]));
                    let to = sub(desired[i + 1], desired[i]);
                    let parent = if i == 0 {
                        self.parent_rotation
                    } else {
                        q[i - 1]
                    };
                    self.set_world_rotation(
                        i,
                        parent,
                        qlerp(q[i], qmul(from_to(from, to), q[i]), t),
                    );
                }
            }
            let (_, q) = self.world();
            self.set_world_rotation(
                end,
                q[end - 1],
                qlerp(
                    q[end],
                    qmul(target.rotation, bind.rotation_offset),
                    p.tip_weight * p.job_weight,
                ),
            );
        }
        let (world, rotations) = self.world();
        let positions = world.iter().copied().map(pos).collect::<Vec<_>>();
        Ok(Frame {
            solver,
            desired,
            positions,
            rotations,
            world,
        })
    }
}
