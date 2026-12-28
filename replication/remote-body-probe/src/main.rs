use glam::{Mat4, Quat, Vec3, Vec4};
use lre_original_remote_body::{JOINTS, R, RemoteBody, SkinIn, SkinOut, ck};
use lre_original_replication::crew_motion::CrewPose;
use serde_json::{Value as J, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[path = "../../../renderer/src/crawler_skin_gpu.rs"]
mod gpu;
fn crew_pose(j: &J, phase: &str, remote: bool) -> R<CrewPose> {
    let s = &j[phase];
    let own = s["peer"].as_u64().ok_or("missing native peer")?;
    let peers = s["snapshot"]["crew"]
        .as_object()
        .ok_or("missing native crew snapshot")?;
    let v = if remote {
        peers
            .iter()
            .find(|(id, _)| id.parse::<u64>().ok() != Some(own))
            .map(|(_, v)| v)
    } else {
        peers.get(&own.to_string())
    }
    .ok_or("missing replicated avatar pose")?;
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn delta_error(a: &[SkinOut], b: &[SkinOut], pa: CrewPose, pb: CrewPose) -> f32 {
    let t = |p: CrewPose| Vec3::from_array(p.root_mm.map(|v| v as f32 / 1000.));
    let d = (pb.yaw_cdeg as f32 - pa.yaw_cdeg as f32) * 0.01;
    let q = Quat::from_rotation_y(d.to_radians());
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            let p = Vec4::from_array(a.p).truncate();
            let x = q * (p - t(pa)) + t(pb);
            let nx = q * Vec4::from_array(a.n).truncate();
            (x - Vec4::from_array(b.p).truncate())
                .abs()
                .max_element()
                .max((nx - Vec4::from_array(b.n).truncate()).abs().max_element())
        })
        .fold(0., f32::max)
}
fn pose_error(a: &[SkinOut], b: &[SkinOut]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| {
            (Vec4::from_array(a.p) - Vec4::from_array(b.p))
                .abs()
                .max_element()
                .max(
                    (Vec4::from_array(a.n) - Vec4::from_array(b.n))
                        .abs()
                        .max_element(),
                )
        })
        .fold(0., f32::max)
}
fn main_run(root: &Path, proof: &Path) -> R<J> {
    let j: J = serde_json::from_slice(&fs::read(proof).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    ck(
        j["status"] == "pass" && j["native_swapchain"] == true && j["remote_pose_ingested"] == true,
        "not a verified native crew receipt",
    )?;
    let p0 = crew_pose(&j, "initial", false)?;
    let p1 = crew_pose(&j, "walk", false)?;
    let r0 = crew_pose(&j, "initial", true)?;
    let r1 = crew_pose(&j, "land", true)?;
    ck(
        p0.root_mm != p1.root_mm && r0.yaw_cdeg != r1.yaw_cdeg,
        "receipt does not establish distinct real replicated poses",
    )?;
    let b = RemoteBody::load(root)?;
    let g = gpu::Skinner::for_bones(&b.vertices, JOINTS)?;
    let mut max_error = 0.;
    let mut rows = vec![];
    for (id, name) in [
        (1323, "Idle"),
        (1365, "Walk"),
        (1364, "Sprint"),
        (1348, "Jump"),
    ] {
        let id = format!("sharedassets3.assets:{id}");
        let (duration, bound, ignored) = b.clip_info(&id)?;
        let mut start: Option<Vec<SkinOut>> = None;
        let mut changed = 0;
        let mut bounds = [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)];
        for fraction in [0., 0.19, 0.51, 0.83] {
            let palette = b.palette(r0, &id, duration * fraction)?;
            let cpu = b.cpu_skin(&palette)?;
            let gpu = g.run(&palette, &b.vertices)?;
            max_error = f32::max(max_error, pose_error(&cpu, &gpu));
            let rendered = RemoteBody::renderer_stream(&gpu);
            for (p, n) in &rendered {
                let p = Vec3::from_array(*p);
                let n = Vec3::from_array(*n);
                ck(
                    p.is_finite() && n.is_finite(),
                    "invalid render-space vertex",
                )?;
                bounds[0] = bounds[0].min(p);
                bounds[1] = bounds[1].max(p);
            }
            if start.is_none() {
                start = Some(gpu)
            } else {
                let c = gpu
                    .iter()
                    .zip(start.as_ref().unwrap())
                    .filter(|(a, b)| {
                        (Vec4::from_array(a.p) - Vec4::from_array(b.p)).length() > 1e-4
                    })
                    .count();
                changed = changed.max(c);
            }
        }
        ck(changed > 0, "source curve did not move body")?;
        rows.push(json!({"name":name,"source":id,"changed_vertices":changed,"body_tracks":bound,"nonbody_tracks_not_solved":ignored,"bounds":bounds.map(|v|v.to_array())}));
    }
    ck(max_error < 0.0002, "GPU skin mismatch vs CPU")?;
    let f = |p| b.cpu_skin(&b.palette(p, "sharedassets3.assets:1323", 0.25)?);
    let a = f(p0)?;
    let w = f(p1)?;
    let r = f(r0)?;
    let rw = f(r1)?;
    let t_err = delta_error(&a, &w, p0, p1);
    let y_err = delta_error(&r, &rw, r0, r1);
    ck(
        t_err < 0.0002 && y_err < 0.0002,
        "authoritative transform mismatch",
    )?;
    let tri = b.indices_for_renderer();
    ck(
        tri.len() == b.indices.len() && tri.iter().zip(&b.indices).any(|(a, b)| a != b),
        "missing mirrored winding",
    )?;
    Ok(
        json!({"status":"pass","body":"sharedassets1.assets:922","mesh_sha_from_private_manifest":b.mesh_manifest_hash,"vertices":b.vertices.len(),"indices":b.indices.len(),"joints":JOINTS,
 "gpu_adapter":g.adapter,"complete_vertex_gpu_cpu_max_abs":max_error,"sampled_curves":rows,
 "network_source_receipt":proof.to_string_lossy(),"real_host_root_translation_error_m":t_err,"real_remote_yaw_transform_error_m":y_err,
 "confirmed_walk_translation_mm":[p1.root_mm[0]-p0.root_mm[0],p1.root_mm[1]-p0.root_mm[1],p1.root_mm[2]-p0.root_mm[2]],
 "confirmed_remote_yaw_delta_cdeg":r1.yaw_cdeg as i32-r0.yaw_cdeg as i32,"renderer_space_winding_checked":true,
 "scope":"Direct original clip samples and verified live-network poses; LOD0 GPU skin compute/readback, no remote-body swapchain rendering, no live Animator blends/IK/remote clock or gameplay co-op claimed"}),
    )
}
fn main() {
    let mut a = std::env::args_os().skip(1);
    let root = PathBuf::from(a.next().expect("project root"));
    let proof = PathBuf::from(a.next().expect("native crew receipt"));
    match main_run(&root, &proof) {
        Ok(j) => println!("{}", serde_json::to_string_pretty(&j).unwrap()),
        Err(e) => {
            eprintln!("remote body proof: {e}");
            std::process::exit(1)
        }
    }
}
