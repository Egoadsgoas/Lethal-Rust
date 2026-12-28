//! Diagnostic only: a hidden native swapchain, no normal game progression and no sound device.
use super::{read,must,source_eye,R};
use crate::{client_graphics::Gpu,client_ui::Data};
use serde_json::{json,Value}; use std::{path::Path,sync::Arc};
#[cfg(feature="factory-source-qa")] #[path="factory_lamp_probe.rs"] mod lamp_probe;
use winit::{dpi::PhysicalSize,event_loop::EventLoop,window::Window};
pub fn run(root:&Path,receipt:&Path,image:&Path)->R<Value>{
    let c=read(receipt,1<<20)?;
    must(c==read(&root.join("dungeon-port/private/seed139-inside-camera.json"),1<<20)?,"not the admitted local entry")?;
    let floor=read(&root.join("dungeon-port/private/verified-full-physical-seed139.json"),1<<20)?;
    must(floor["roomInstances"][1]["original"]==c["sourceStartRoom"],"entry not from actual StartRoom")?;
    let(eye,_)=source_eye(&c)?;let look=super::v3(&c["cameraLookWorld"])?.to_array();
    let cam=read(&root.join("renderer/private-output/source-camera-6903.json"),4<<20)?;let cp=&cam["camera_parameters"];let fov=super::num(&cp["field of view"])?;let near=super::num(&cp["near clip plane"])?;let far=super::num(&cp["far clip plane"])?;must(fov==66. && near>0. && far>near,"unsupported gameplay camera")?;
    let ev=EventLoop::new().map_err(|e|e.to_string())?;
    #[allow(deprecated)]
    let window=Arc::new(ev.create_window(Window::default_attributes().with_title("LRE Factory private GPU QA").with_visible(false).with_active(false).with_inner_size(PhysicalSize::new(960,540))).map_err(|e|e.to_string())?);
    let mut gpu=Gpu::new(window,root,true,true,true,true,Some(0),true,true,true,true,false,false,false,true)?;
    must(gpu.prepare_factory(root,42).is_err()&&!gpu.factory_active(),"unsupported seed fallback")?;
    let p=gpu.prepare_factory(root,139)?;let cull=gpu.factory_cull_proof()?;
    must(gpu.set_factory_active(139,true).is_err()&&!gpu.factory_active(),"without exterior accepted")?;
    gpu.prepare_experimentation(root)?;gpu.activate_landed_experimentation()?;
    must(gpu.set_factory_active(42,true).is_err()&&!gpu.factory_active(),"mismatched room activated")?;
    gpu.set_factory_active(139,true)?;
    let ui=Data{authored_hud:true,..Default::default()};
    gpu.save_next_png=Some(image.to_owned());
    must(gpu.draw(eye,look,fov,near,far,&ui,true)?,"native hidden surface not ready")?;
    let sections=gpu.factory_draw_count();let varying=gpu.readback_varying;let exterior=gpu.exterior_draws;
    must(gpu.factory_active()&&sections>10&&exterior==0&&varying.unwrap_or(0)>1&&image.is_file(),"no readback or no exclusive visible Factory surface")?;
    #[cfg(feature="factory-source-qa")] let lighting=lamp_probe::prove(root,&mut gpu,eye,look,[fov,near,far],&ui)?;
    #[cfg(not(feature="factory-source-qa"))] let lighting=Value::Null;
    let info=gpu.info.clone();gpu.set_factory_active(139,false)?;gpu.detach_factory();
    must(!gpu.factory_active()&&gpu.factory_packet().is_none(),"could not unload private Factory")?;
    Ok(json!({"status":"pass","native_hidden_window":true,"normal_entry":false,"pose_source":receipt,"eye_unity":eye,"look_unity":look,"layout":p,"culling_comparison":cull,"source_lamp_probe":lighting,"gpu":{"adapter":info,"submitted_material_sections":sections,"exterior_draws":exterior,"readback_distinct_sampled_rgb":varying,"screen":[960,540]},"scope":"Factory GPU adapter only. Uses native gameplay renderer/HUD/visor and source entrance camera; not an actual walk from ship. No input, audio, sky, fake props, or claimed original room-light parity."}))
}
