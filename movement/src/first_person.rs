//! First-person arm rig placement operations from the installed PlayerControllerB.
//! Caller keeps Unity axes here and applies Update, then LateUpdate with fresh transforms.
//! No Animator/skin evaluation or invented animation pose is performed here.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RotationOp {
    LerpWorldToTarget { factor: f32 },
    SetWorldToTarget,
    SetLocalEulerDegrees([f32; 3]),
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RigOps {
    pub root_world_position: Option<[f32; 3]>,
    pub metarig_rotation: Option<RotationOp>,
}

fn offset(p: [f32; 3], axis: [f32; 3], d: f32) -> [f32; 3] {
    [p[0] + axis[0] * d, p[1] + axis[1] * d, p[2] + axis[2] * d]
}

/// PlayerControllerB.Update: root position is sampled before metarig rotation is changed.
/// `factor` is the input to Unity's clamped Quaternion.Lerp, not a slerp coefficient.
#[must_use]
pub fn update_rig(
    special: bool,
    matches_camera: bool,
    metarig_pos: [f32; 3],
    metarig_forward: [f32; 3],
    dt: f32,
) -> RigOps {
    if special {
        return RigOps {
            root_world_position: None,
            metarig_rotation: Some(RotationOp::SetLocalEulerDegrees([-90., 0., 0.])),
        };
    }
    if matches_camera {
        return RigOps::default();
    }
    RigOps {
        root_world_position: Some(offset(metarig_pos, metarig_forward, -0.445)),
        metarig_rotation: Some(RotationOp::LerpWorldToTarget {
            factor: (15. * dt).clamp(0., 1.),
        }),
    }
}

/// PlayerControllerB.LateUpdate: container center and gameplay camera up are distinct inputs.
#[must_use]
pub fn late_update_rig(
    special: bool,
    matches_camera: bool,
    container_origin: [f32; 3],
    camera_up: [f32; 3],
) -> RigOps {
    if special || !matches_camera {
        return RigOps::default();
    }
    RigOps {
        root_world_position: Some(offset(container_origin, camera_up, -0.5)),
        metarig_rotation: Some(RotationOp::SetWorldToTarget),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_camera_moves_only_in_late_update_and_respects_tilt() {
        assert_eq!(
            update_rig(false, true, [5., 6., 7.], [0., 0., 1.], 1. / 60.),
            RigOps::default()
        );
        let x = late_update_rig(false, true, [1., 2., 3.], [0.6, 0.8, 0.]);
        assert_eq!(x.metarig_rotation, Some(RotationOp::SetWorldToTarget));
        assert_eq!(x.root_world_position, Some([0.7, 1.6, 3.]));
    }

    #[test]
    fn non_camera_match_uses_pre_rotation_hull_axes_and_clamped_lerp() {
        let x = update_rig(false, false, [0., 0., 0.], [0., 0., 1.], 1. / 60.);
        assert_eq!(x.root_world_position, Some([0., 0., -0.445]));
        assert_eq!(
            x.metarig_rotation,
            Some(RotationOp::LerpWorldToTarget { factor: 0.25 })
        );
        assert_eq!(
            update_rig(false, false, [0.; 3], [0.; 3], 1.).metarig_rotation,
            Some(RotationOp::LerpWorldToTarget { factor: 1. })
        );
        assert_eq!(
            late_update_rig(false, false, [1.; 3], [0., 1., 0.]),
            RigOps::default()
        );
    }

    #[test]
    fn special_interaction_uses_only_original_local_euler_override() {
        for camera in [false, true] {
            assert_eq!(
                update_rig(true, camera, [1.; 3], [0., 0., 1.], 1. / 60.),
                RigOps {
                    root_world_position: None,
                    metarig_rotation: Some(RotationOp::SetLocalEulerDegrees([-90., 0., 0.]))
                }
            );
            assert_eq!(
                late_update_rig(true, camera, [1.; 3], [0., 1., 0.]),
                RigOps::default()
            );
        }
    }
}
