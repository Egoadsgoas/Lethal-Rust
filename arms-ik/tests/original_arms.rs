use lre_original_arms_ik::{
    fixtures,
    math::{mag, sub},
    Binding, ChainStream, Joint, Parameters, Pose,
};
use std::path::PathBuf;
fn load() -> Vec<fixtures::AuthoredCase> {
    fixtures::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets")).unwrap()
}
#[test]
fn bind_pose_and_idle_t0_authored_transform_matrices_match_both_original_arms() {
    let cases = load();
    assert_eq!(cases.len(), 6);
    for c in cases {
        assert!(c.pre_ik_error() <= 1e-5);
        let frame = c.evaluate().unwrap();
        assert_eq!(frame.positions.len(), 3);
        assert_eq!(frame.world.len(), 3);
        assert!(frame
            .world
            .iter()
            .flatten()
            .flatten()
            .all(|n| n.is_finite()));
        if c.parameters.job_weight == 0. {
            assert!(frame.solver.is_none());
            assert_eq!(frame.world, c.stream.world().0);
        } else {
            assert!(frame.solver.is_some());
            let error = mag(sub(frame.positions[2], c.target.position));
            assert!(
                error < 0.7,
                "unexpected arm envelope: {} {} {error}",
                c.constraint,
                c.sample
            );
        }
    }
}
#[test]
fn no_offset_is_identity_and_original_link_lengths_are_bound_once() {
    let cases = load();
    let r = cases
        .iter()
        .find(|f| f.constraint == "level3:7609")
        .unwrap();
    let l = cases
        .iter()
        .find(|f| f.constraint == "level3:7778")
        .unwrap();
    assert!((r.binding.lengths[0] - 0.3956419).abs() < 4e-6);
    assert!((r.binding.lengths[1] - 0.3678813).abs() < 4e-6);
    assert!((l.binding.lengths[0] - 0.403669).abs() < 4e-6);
    assert!((l.binding.lengths[1] - 0.3747781).abs() < 4e-6);
    assert_eq!(r.binding.rotation_offset, lre_original_arms_ik::math::ID_Q);
    assert_eq!(r.binding.translation_offset, [0.; 3]);
}
#[test]
fn original_when_full_reach_keeps_root_and_never_teleports_local_translations() {
    let q = lre_original_arms_ik::math::ID_Q;
    let locals = [
        Joint {
            translation: [0.; 3],
            rotation: q,
            scale: [1.; 3],
        },
        Joint {
            translation: [1., 0., 0.],
            rotation: q,
            scale: [1.; 3],
        },
        Joint {
            translation: [1., 0., 0.],
            rotation: q,
            scale: [1.; 3],
        },
    ];
    let mut c = ChainStream {
        parent_world: lre_original_arms_ik::math::ID_M,
        parent_rotation: q,
        locals: locals.to_vec(),
    };
    let t = Pose {
        position: [0., 8., 0.],
        rotation: q,
    };
    let b = Binding::bind(
        &[[0., 0., 0.], [1., 0., 0.], [2., 0., 0.]],
        q,
        t,
        false,
        false,
    )
    .unwrap();
    let r = c.apply(&b, t, Parameters::default_constraint()).unwrap();
    assert!(r.solver.unwrap().unreachable);
    assert_eq!(r.positions[0], [0.; 3]);
    assert!(mag(sub(r.positions[2], [0., 2., 0.])) < 0.00001);
    for (a, o) in c.locals.iter().zip(locals) {
        assert_eq!(a.translation, o.translation);
        assert_eq!(a.scale, o.scale);
    }
}
#[test]
fn strict_tolerance_returns_without_target_position_override_but_tip_rotation_still_applies() {
    let mut p = [[0., 0., 0.], [1., 0., 0.], [2., 0., 0.]];
    let r =
        lre_original_arms_ik::solve_fabrik(&mut p, &[1., 1., 0.], [2., 0., 0.], 0.0001, 2.0, 15)
            .unwrap();
    assert!(!r.rotated);
    assert_eq!(r.iterations, 0);
    let q = lre_original_arms_ik::math::ID_Q;
    let mut c = ChainStream {
        parent_world: lre_original_arms_ik::math::ID_M,
        parent_rotation: q,
        locals: vec![
            Joint {
                translation: [0., 0., 0.],
                rotation: q,
                scale: [1.; 3],
            },
            Joint {
                translation: [1., 0., 0.],
                rotation: q,
                scale: [1.; 3],
            },
            Joint {
                translation: [1., 0., 0.],
                rotation: q,
                scale: [1.; 3],
            },
        ],
    };
    let goal = Pose {
        position: [2., 0., 0.],
        rotation: [0., 0., 1., 0.],
    };
    let bind = Binding::bind(&p, q, goal, false, false).unwrap();
    let frame = c
        .apply(&bind, goal, Parameters::default_constraint())
        .unwrap();
    assert!(!frame.solver.unwrap().rotated);
    assert_eq!(frame.positions[2], goal.position);
    assert_eq!(frame.rotations[2], goal.rotation);
}
