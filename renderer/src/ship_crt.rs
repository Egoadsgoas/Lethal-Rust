//! A single actual orbit-phase ship camera and its original material. No made-up radar image.
//! Source little RT renders to a separate attachment before copy, so repeated CCTV views
//! can read their previous frame without simultaneous sample/write hazards.
use super::*;
#[path="ship_orbit_display.rs"] mod orbit;
use serde_json::{Value, json};
use std::collections::BTreeMap;
type R<T> = Result<T, String>;
const CAMERA: &str = "level3:3641";
const RT: &str = "sharedassets3.assets:1834";
const MONITOR: &str = "level3:3832";
fn read(p: &Path) -> R<Value> {
    serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn number(v: &Value) -> R<f32> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .map(|n| n as f32)
        .ok_or("missing source number".into())
}
fn bind(
    d: &g::Device,
    l: &g::BindGroupLayout,
    ub: &g::Buffer,
    tex: &g::TextureView,
    sm: &g::Sampler,
    cam: &g::Buffer,
) -> g::BindGroup {
    d.create_bind_group(&g::BindGroupDescriptor {
        label: Some("ship CRT genuine view/material"),
        layout: l,
        entries: &[
            g::BindGroupEntry {
                binding: 0,
                resource: ub.as_entire_binding(),
            },
            g::BindGroupEntry {
                binding: 1,
                resource: g::BindingResource::TextureView(tex),
            },
            g::BindGroupEntry {
                binding: 2,
                resource: g::BindingResource::Sampler(sm),
            },
            g::BindGroupEntry {
                binding: 3,
                resource: cam.as_entire_binding(),
            },
        ],
    })
}
pub(super) struct Crt {
    pub(crate) orbit:orbit::OrbitDisplay,
    pub draw: usize,
    pub shown: bool,
    pub captures: u64,
    pub ticks: Vec<u64>,
    pub eligible: u64,
    pub last_draws: usize,
    pub(super) remote_draws:usize,
    pub(super) camera_uniform:g::Buffer,
    pub(super) camera_eye:Vec3,
    pub(super) actor_allowed:bool,
    pub play: g::BindGroup,
    pub evidence: Value,
    feedback: g::BindGroup,
    cam_groups: Vec<g::BindGroup>,
    geometry: Vec<bool>,
    vp: Mat4,
    target: g::Texture,
    previous: g::Texture,
    view: g::TextureView,
    depth: g::TextureView,
    pipe: g::RenderPipeline,
    elapsed: f32,
    hz: f32,
    clear: g::Color,
}
impl Crt {
    pub(super) fn load(
        root: &Path,
        ship: &World,
        d: &g::Device,
        l: &g::BindGroupLayout,
        source_sampler: &g::Sampler,
        main_camera: &g::Buffer,
        lights_layout: &g::BindGroupLayout,
    ) -> R<Self> {
        let source = read(&root.join("assets/original-ship-monitors.json"))?;
        let data = source["native_camera_producers"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["source_camera_id"] == CAMERA))
            .ok_or("no original ship camera")?;
        let cam = &data["source_camera_fields"];
        let hd = &data["source_hd_fields"];
        let rt = &source["authored_runtime_texture_descriptors"][RT];
        let binding = source["native_scene_monitor_material_bindings"]
            .as_array()
            .and_then(|a| {
                a.iter().find(|x| {
                    x["source_renderer_id"] == MONITOR && x["source_mesh_material_slot"] == 2
                })
            })
            .ok_or("missing CRT material binding")?;
        let ctrl = &source["source_manual_camera_behaviors"]["level3:7398"]["native"];
        if data["source_rt"] != RT
            || data["owner"]["transform_id"] != "level3:2606"
            || data["source_behavior_id"] != "level3:7398"
            || cam["m_TargetTexture"]["ref"] != RT
            || cam["orthographic"] != false
            || rt["m_Width"] != 40
            || rt["m_Height"] != 45
            || rt["m_ColorFormat"] != 8
            || rt["m_SRGB"] != false
            || rt["m_TextureSettings"]["m_FilterMode"] != 1
            || rt["m_TextureSettings"]["m_WrapU"] != 1
            || rt["m_TextureSettings"]["m_WrapV"] != 1
            || binding["source_material_id"] != "sharedassets3.assets:152"
            || binding["target_texture"] != RT
            || ctrl["mesh"]["ref"] != MONITOR
            || ctrl["currentCameraDisabled"] != 0
            || ctrl["overrideCameraForOtherUse"] != 0
            || ctrl["renderAtLowerFramerate"] != 1
        {
            return Err("unsupported original camera/material/format/gates".into());
        }
        let width = 40;
        let height = 45;
        let hz = number(&ctrl["fps"])?;
        let fov = number(&cam["field of view"])?;
        let near = number(&cam["near clip plane"])?;
        let far = number(&cam["far clip plane"])?;
        let mask = cam["m_CullingMask"]["m_Bits"]
            .as_u64()
            .ok_or("no native camera layer mask")? as u32;
        let native = &data["owner"]["worldMatrixUnityRowMajor"];
        let col = |i: usize| -> R<Vec3> {
            Ok(Vec3::new(
                number(&native[0][i])?,
                number(&native[1][i])?,
                number(&native[2][i])?,
            ))
        };
        let handed = Vec3::new(-1., 1., 1.);
        let eye = col(3)? * handed;
        let up = col(1)?.normalize() * handed;
        let forward = col(2)?.normalize() * handed;
        let vp = Mat4::perspective_rh(fov.to_radians(), width as f32 / height as f32, near, far)
            * Mat4::look_at_rh(eye, eye + forward, up);
        if !vp.is_finite() || up.dot(forward).abs() > 1.0e-4 || !hz.is_finite() || hz <= 0. {
            return Err("invalid original camera lens/transform".into());
        }
        let cam_ub = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some("original level3:3641 lens pose"),
            contents: bytemuck::cast_slice(&vp.to_cols_array()),
            usage: g::BufferUsages::UNIFORM,
        });
        let texture = |label, use_| {
            d.create_texture(&g::TextureDescriptor {
                label: Some(label),
                size: g::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Rgba8Unorm,
                usage: use_,
                view_formats: &[],
            })
        };
        let target = texture(
            "internal source 40x45 camera attachment",
            g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::COPY_SRC,
        );
        let previous = texture(
            "sharedassets3.assets:1834 completed source camera frame",
            g::TextureUsages::TEXTURE_BINDING
                | g::TextureUsages::COPY_DST
                | g::TextureUsages::COPY_SRC,
        );
        let view = target.create_view(&Default::default());
        let sampled = previous.create_view(&Default::default());
        let depth = zbuf(d, width, height);
        let sampler = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            address_mode_u: g::AddressMode::ClampToEdge,
            address_mode_v: g::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let map = &binding["native_texture_bindings"]["_UnlitColorMap"];
        if map["m_Texture"]["ref"] != RT {
            return Err("wrong original UnlitColorMap".into());
        }
        let tint = &binding["native_material_colors"]["_UnlitColor"];
        let emit = &binding["native_material_colors"]["_EmissiveColor"];
        let ub_values = [
            1.,
            0.,
            1.,
            0.,
            number(&tint["r"])?,
            number(&tint["g"])?,
            number(&tint["b"])?,
            number(&tint["a"])?,
            number(&map["m_Scale"]["x"])?,
            number(&map["m_Scale"]["y"])?,
            number(&map["m_Offset"]["x"])?,
            number(&map["m_Offset"]["y"])?,
            number(&emit["r"])?,
            number(&emit["g"])?,
            number(&emit["b"])?,
            -1.,
            0.,
            0.,
            0.,
            0.,
            1.,
            1.,
            0.,
            0.,
        ];
        let ub = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some("original :152 unlit RT color/emission"),
            contents: bytemuck::cast_slice(&ub_values),
            usage: g::BufferUsages::UNIFORM,
        });
        let play = bind(d, l, &ub, &sampled, &sampler, main_camera);
        let feedback = bind(d, l, &ub, &sampled, &sampler, &cam_ub);
        let (draw, mats) = ship
            .crt_sections
            .as_ref()
            .ok_or("requires extended source HangarShip")?;
        let draw = *draw;
        if mats.len() != ship.groups.len() || ship.draw_owner[draw] != MONITOR {
            return Err("CRT original source draw map mismatch".into());
        }
        let cam_groups = mats
            .iter()
            .map(|(buf, img)| bind(d, l, buf, img, source_sampler, &cam_ub))
            .collect();
        let full = read(&root.join("assets/ship-visible-interior-fixture/manifest.json"))?;
        let by_id: BTreeMap<&str, u32> = full["instances"]
            .as_array()
            .ok_or("no source geometry")?
            .iter()
            .map(|m| {
                let id = m["renderer_id"].as_str().ok_or("no mesh owner")?;
                let layer = m["source_layer"]
                    .as_u64()
                    .filter(|x| *x < 32)
                    .ok_or("invalid original layer")?;
                Ok((id, 1u32 << layer))
            })
            .collect::<R<_>>()?;
        let geometry = ship
            .draw_owner
            .iter()
            .map(|id| {
                by_id
                    .get(id.as_str())
                    .map(|layer| mask & layer != 0)
                    .ok_or("CCTV source culling layer missing".into())
            })
            .collect::<R<Vec<_>>>()?;
        let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
        let module = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("native ship CCTV original-punctual subset"),
            source: g::ShaderSource::Wgsl(include_str!("source_lights.wgsl").into()),
        });
        let layout = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[l, lights_layout],
            push_constant_ranges: &[],
        });
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("source ship CRT opaque geometry"),
            layout: Some(&layout),
            vertex: g::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[g::VertexBufferLayout {
                    array_stride: std::mem::size_of::<obj::Vertex>() as u64,
                    step_mode: g::VertexStepMode::Vertex,
                    attributes: &attrs,
                }],
            },
            fragment: Some(g::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(g::ColorTargetState {
                    format: g::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: g::ColorWrites::ALL,
                })],
            }),
            primitive: g::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(g::DepthStencilState {
                format: g::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: g::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let b = &hd["backgroundColorHDR"];
        let clear = g::Color {
            r: number(&b["r"])? as f64,
            g: number(&b["g"])? as f64,
            b: number(&b["b"])? as f64,
            a: number(&b["a"])? as f64,
        };
        // Read the actual source renderer layer, rather than assume all actors
        // belong to this camera. The imported body :4677 is on layer 0.
        let graph=read(&root.join("assets/scene-graphs/level3.json"))?;
        let actor_owner=graph["game_objects"].as_array().ok_or("no camera-culling source graph")?
            .iter().find(|o|o["components"].as_array().is_some_and(|a|a.iter().any(|i|i=="level3:4677")))
            .ok_or("missing source skinned actor owner")?;
        let body_layer=actor_owner["layer"].as_u64().filter(|l|*l<32).ok_or("unknown body camera layer")?;
        let actor_allowed=(mask&(1u32<<body_layer))!=0;
        let evidence = json!({"camera":CAMERA,"behavior":"level3:7398","transform":data["owner"]["transform_id"],"eye_unity":(eye*handed).to_array(),"forward_unity":(forward*handed).to_array(),"fov":fov,"near_far":[near,far],"culling_mask":mask,"source_rt":RT,"dimensions":[width,height],"hz":hz,"mode":"render live, previously finished frame fed back; original bilinear/clamp unlit surface","renderer":MONITOR,"material":"sharedassets3.assets:152","slot":2,"scope":"Orbit HangarShip static opaque source geometry and source room lighting; source remote crew actors when local crew active; no map/radar, exterior CCTV, sky, transparents, HDRP exposure/shadow, terminal video or original Unity occlusion scheduling. Conservative player-frustum / terminal gate. Post-arrival updates withheld."});
        let orbit=orbit::OrbitDisplay::load(root,&source,ship,d,l,main_camera)?;
        Ok(Self {
            orbit,
            play,
            feedback,
            cam_groups,
            draw,
            shown: true,
            captures: 0,
            ticks: Vec::new(),
            eligible: 0,
            last_draws: 0,
            remote_draws:0,camera_uniform:cam_ub,camera_eye:eye,actor_allowed,
            geometry,
            vp,
            target,
            previous,
            view,
            depth,
            pipe,
            evidence,
            elapsed: 0.,
            hz,
            clear,
        })
    }
    pub(super) fn due(&mut self, dt: f32, orbit: bool, visible: bool, terminal: bool) -> bool {
        if !orbit || !(terminal || visible) {
            return false;
        }
        self.eligible += 1;
        self.elapsed += dt;
        if self.elapsed > 1. / self.hz {
            self.elapsed = 0.;
            return true;
        }
        false
    }
    pub(super) fn capture(
        &mut self,
        w: &World,
        d: &g::Device,
        q: &g::Queue,
        light: &g::BindGroup,
        remote:Option<&super::remote_body_gpu::RemoteCrew>,
    ) -> R<()> {
        let mut enc = d.create_command_encoder(&Default::default());
        let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("source internal hull camera :3641"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: &self.view,
                resolve_target: None,
                depth_slice: None,
                ops: g::Operations {
                    load: g::LoadOp::Clear(self.clear),
                    store: g::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(g::Operations {
                    load: g::LoadOp::Clear(1.),
                    store: g::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        p.set_pipeline(&self.pipe);
        p.set_vertex_buffer(0, w.vb.slice(..));
        p.set_index_buffer(w.ib.slice(..), g::IndexFormat::Uint32);
        p.set_bind_group(1, light, &[]);
        self.last_draws = 0;
        for (i, (r, k, b)) in w.draws.iter().enumerate() {
            if !self.geometry[i] || *k != 0 || w.draw_hidden[i] || outside_frustum(self.vp, *b) {
                continue;
            }
            let bg = if i == self.draw {
                &self.feedback
            } else {
                &self.cam_groups[w.groups_for[i]]
            };
            p.set_bind_group(0, bg, &[]);
            p.draw_indexed(r.clone(), 0, 0..1);
            self.last_draws += 1
        }
        self.remote_draws=if self.actor_allowed {remote.map_or(0,|r|r.draw_cctv(&mut p))}else{0};
        drop(p);
        enc.copy_texture_to_texture(
            self.target.as_image_copy(),
            self.previous.as_image_copy(),
            self.target.size(),
        );
        q.submit(Some(enc.finish()));
        self.captures += 1;
        if self.ticks.len() < 32 {
            self.ticks.push(self.eligible)
        }
        Ok(())
    }
    /// QA-only paired camera captures sharing exactly the same previous-frame texture.
    pub(super) fn backup_frame(&self,d:&g::Device,q:&g::Queue)->g::Texture{
        let copy=d.create_texture(&g::TextureDescriptor{label:Some("CCTV test baseline"),size:self.previous.size(),
          mip_level_count:1,sample_count:1,dimension:g::TextureDimension::D2,format:g::TextureFormat::Rgba8Unorm,
          usage:g::TextureUsages::COPY_SRC|g::TextureUsages::COPY_DST,view_formats:&[]});
        let mut enc=d.create_command_encoder(&Default::default());
        enc.copy_texture_to_texture(self.previous.as_image_copy(),copy.as_image_copy(),copy.size());
        q.submit(Some(enc.finish()));copy
    }
    pub(super) fn restore_frame(&self,d:&g::Device,q:&g::Queue,copy:&g::Texture){
        let mut enc=d.create_command_encoder(&Default::default());
        enc.copy_texture_to_texture(copy.as_image_copy(),self.previous.as_image_copy(),copy.size());
        q.submit(Some(enc.finish()));
    }
    pub(super) fn pixels(&self, d: &g::Device, q: &g::Queue) -> R<Vec<u8>> {
        let sz = self.previous.size();
        let row = (sz.width * 4).div_ceil(256) * 256;
        let buf = d.create_buffer(&g::BufferDescriptor {
            label: Some("ship CRT exact pixel probe"),
            size: u64::from(row) * u64::from(sz.height),
            usage: g::BufferUsages::COPY_DST | g::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.previous.as_image_copy(),
            g::TexelCopyBufferInfo {
                buffer: &buf,
                layout: g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            sz,
        );
        q.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(g::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(g::PollType::Wait).map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mapped = buf.slice(..).get_mapped_range();
        let mut out = Vec::new();
        for rowbytes in mapped.chunks_exact(row as usize) {
            out.extend_from_slice(&rowbytes[..(sz.width * 4) as usize]);
        }
        drop(mapped);
        buf.unmap();
        Ok(out)
    }
}
