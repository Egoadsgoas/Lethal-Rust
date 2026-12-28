//! Native original HDRI binding for the selected exterior volume, not a substitute for volumetric fog or GI.
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use serde_json::{Value, json};
use std::path::Path;
use wgpu::{self as g, util::DeviceExt};
type R<T> = Result<T, String>;
const SOURCE: &str = "sharedassets3.assets:1839";
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Push {
    inv_vp: [f32; 16],
    eye: [f32; 4],
    sky: [f32; 4],
    motion: [f32; 4],
}
// HDRISkyRenderer: submit the old scroll factor, then advance from HDCamera.time.
#[derive(Default)]
struct ScrollClock { last_camera_s:f64, next_s:f64, prior_s:f64 }
impl ScrollClock {
    fn observe(&mut self, time_s:f64, animate:bool) {
        if !time_s.is_finite(){return}
        self.prior_s=self.next_s;
        if animate && time_s>=self.last_camera_s {self.next_s+=time_s-self.last_camera_s;}
        self.last_camera_s=time_s;
    }
}
pub(super) struct Sky {
    march_clock: Option<ScrollClock>,
    pipe: g::RenderPipeline,
    group: g::BindGroup,
    ub: g::Buffer,
    orientation: [f32; 2],
    intensity: f32,
    wind: [f32; 2],
    speed: f32,
    pub active: bool,
    pub source_clock_s: f32,
    pub presentation_draws: u64,
    source: Value,
}
impl Sky {
    pub(super) fn load(root: &Path, d: &g::Device, q: &g::Queue, fmt: g::TextureFormat) -> R<Self> {
        Self::load_bound(root,d,q,fmt,"level4","level4:5044",false)
    }
    pub(super) fn load_march(root:&Path,d:&g::Device,q:&g::Queue) -> R<Self> {
        Self::load_bound(root,d,q,g::TextureFormat::Rgba16Float,"level9","level9:7123",true)
    }
    pub(super) fn load_mesh_moon(root:&Path,d:&g::Device,q:&g::Queue,scene:&str) -> R<Self> {
        let v=match scene{"level5"=>"level5:3188","level12"=>"level12:3248","level6"=>"level6:10038","level15"=>"level15:7611",_=>return Err("no authored HDRI binding for this scene".into())};
        Self::load_bound(root,d,q,g::TextureFormat::Rgba16Float,scene,v,true)
    }
    fn load_bound(root:&Path,d:&g::Device,q:&g::Queue,fmt:g::TextureFormat,scene:&str,volume:&str,active:bool) -> R<Self> {
        if !d.features().contains(g::Features::TEXTURE_COMPRESSION_BC) {
            return Err("original HDR cubemap not supported by this device".into());
        }
        if fmt != g::TextureFormat::Rgba16Float {
            return Err("original BC6H sky requires native HDR scene color".into());
        }
        let dir = root.join("atmosphere-source");
        let m: Value = serde_json::from_slice(
            &std::fs::read(dir.join("original-sky-cubemaps.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let get = |v: &Value| {
            v.as_f64()
                .filter(|x| x.is_finite())
                .map(|x| x as f32)
                .ok_or("missing source sky number".to_owned())
        };
        let extra:Value;
        let expect=if matches!(scene,"level5"|"level12"|"level6"|"level15"){
            let (fixture,go)=match scene{"level5"=>("assurance-world-fixture","level5:305"),"level12"=>("offense-world-fixture","level12:299"),"level6"=>("vow-world-fixture","level6:411"),_=>("adamance-world-fixture","level15:582")};
            extra=serde_json::from_slice(&std::fs::read(root.join("assets").join(fixture).join("native-outdoor-volume.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            let v=&extra["volume"];
            if extra["scene"]!=scene || v["source_id"]!=volume || v["game_object"]!=go || v["script"]!="globalgamemanagers.assets:566"{return Err("mismatched native outdoor Volume identity".into())}
            v
        }else{m["scene_candidate_volumes"][scene]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["source_id"] == volume))
            .ok_or("no matching original outdoor volume")?};
        let key = expect["profile"]
            .as_str()
            .ok_or("bad original sky profile")?;
        if key != "sharedassets4.assets:205"
            || (scene!="level4" && get(&expect["priority"])? != 1.)
            || expect["layer"] != 0
            || expect["active"] != true
            || expect["enabled"] != true
            || expect["global_volume"] != true
            || get(&expect["weight"])? != 1.
        {
            return Err("unexpected native outdoor volume resolution".into());
        }
        let list = m["profiles"][key]["components"]
            .as_array()
            .ok_or("bad original sky profile components")?;
        let source = list
            .iter()
            .find(|x| x["source_id"] == "sharedassets4.assets:188")
            .ok_or("original active HDRISky missing")?;
        let vis = list
            .iter()
            .find(|x| x["source_id"] == "sharedassets4.assets:199")
            .ok_or("original VisualEnvironment missing")?;
        let p = &source["fields"];
        let w = &vis["fields"];
        let u = |k: &str| &p[k]["m_Value"];
        if source["component_active"] != true
            || vis["component_active"] != true
            || w["skyType"]["m_Value"] != 1
            || u("hdriSky")["ref"] != SOURCE
            || u("skyIntensityMode") != &json!(0)
            || u("distortionMode") != &json!(1)
            || u("scrollSpeed")["mode"] != 3
            || u("scrollOrientation")["mode"] != 1
            || u("enableBackplate") != &json!(0)
        {
            return Err("unsupported/replaced original sky variant".into());
        }
        let rotation = get(u("rotation"))?;
        let exposure = get(u("exposure"))?;
        let wind = get(&w["windOrientation"]["m_Value"])?;
        let speed = get(&w["windSpeed"]["m_Value"])? * get(&u("scrollSpeed")["multiplyValue"])?;
        let phi = -rotation.to_radians();
        let wind_phi = (wind - rotation).to_radians();
        let intensity = exposure.exp2() / 1.2; // stock Core.ColorUtils lens attenuation initializer .65.
        let cube = m["cubemaps"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["source_id"] == SOURCE))
            .ok_or("original HDR cubemap manifest missing")?;
        let (w, h, mi) = (1024, 1024, 11);
        let payload = "cedar_bridge_4k.native-bc";
        if cube["format"] != "BC6H_RGB_UFloat"
            || cube["width"] != w
            || cube["height"] != h
            || cube["mip_count"] != mi
            || cube["payload"] != payload
            || cube["source_sampler"]["m_FilterMode"] != 1
        {
            return Err("original HDR image descriptor mismatch".into());
        }
        let raw =
            std::fs::read(dir.join("sky-private").join(payload)).map_err(|e| e.to_string())?;
        let slices = cube["subresources"]
            .as_array()
            .ok_or("no original cubemap subresource map")?;
        let mut total = 0usize;
        if slices.len() != 66 {
            return Err("incomplete original cubemap".into());
        }
        for (i, s) in slices.iter().enumerate() {
            let mip = i % 11;
            let layer = i / 11;
            let side = (1024 >> mip).max(4) / 4;
            if s["layer"] != layer
                || s["mip"] != mip
                || s["size"] != side * side * 16
                || s["offset"] != total
                || s["row_bytes"] != side * 16
            {
                return Err("invalid original BC6H upload order".into());
            }
            total += side * side * 16;
        }
        if raw.len() != total {
            return Err("truncated original native sky radiance".into());
        }
        let tex = d.create_texture_with_data(
            q,
            &g::TextureDescriptor {
                label: Some("original :1839 local BC6H payload"),
                size: g::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 6,
                },
                mip_level_count: mi,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Bc6hRgbUfloat,
                usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            g::util::TextureDataOrder::LayerMajor,
            &raw,
        );
        let view = tex.create_view(&g::TextureViewDescriptor {
            dimension: Some(g::TextureViewDimension::Cube),
            ..Default::default()
        });
        let sampler = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            mipmap_filter: g::FilterMode::Nearest,
            ..Default::default()
        });
        let ub = d.create_buffer(&g::BufferDescriptor {
            label: Some("native view rays / raw HDR intensity"),
            size: std::mem::size_of::<Push>() as u64,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("true HDRI camera cube"),
            entries: &[
                g::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Texture {
                        sample_type: g::TextureSampleType::Float { filterable: true },
                        view_dimension: g::TextureViewDimension::Cube,
                        multisampled: false,
                    },
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Sampler(g::SamplerBindingType::Filtering),
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Buffer {
                        ty: g::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let group = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: g::BindingResource::TextureView(&view),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::Sampler(&sampler),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: ub.as_entire_binding(),
                },
            ],
        });
        let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let module = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("source HDRI normalized camera rays and directional transport"),
            source: g::ShaderSource::Wgsl(include_str!("source_sky.wgsl").into()),
        });
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("source HDRI in opaque world background"),
            layout: Some(&pl),
            vertex: g::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(g::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(g::ColorTargetState {
                    format: fmt,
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
                depth_write_enabled: false,
                depth_compare: g::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let source = json!({"sky_renderer":m["shader"]["source_id"],"source_scene":scene,"main_volume_priority":expect["priority"],"active_outdoor_volume":expect["source_id"],"profile":key,"source_hdris_ky":source["source_id"],"source_cube":SOURCE,"format":"native BC6H/11 mip levels, sample authored 0","width":w,"vertically_split_wind":true,"original_layer":0,"rotation":rotation,"EV_source_sky":exposure,"source_intensity_lens_initializer_065":intensity,"orientation_from_source_global_wind":wind,"actual_speed_source_wind60_times_5":speed,"bound_native_texture_decode":"hardware BC6H linear; no Unity _Cubemap_HDR frame binding captured","hdr_display_exposure":"diagnostic 1.0, not reconstructed stock adaptive exposure","scope":"Native authored static HDR sky on the identified moon only; live weather blend, atmosphere lighting, ambient-probe and Unity exposure parity not claimed."});
        Ok(Self {
            march_clock: (scene=="level9").then(ScrollClock::default),
            pipe,
            group,
            ub,
            orientation: [phi.cos(), phi.sin()],
            intensity,
            wind: [-wind_phi.cos(), -wind_phi.sin()],
            speed,
            active,
            source_clock_s: 0.,
            presentation_draws: 0,
            source,
        })
    }
    pub(super) fn observe_camera_seconds(&mut self, time_s:f64){
        if let Some(c)=&mut self.march_clock{c.observe(time_s,true);self.source_clock_s=c.prior_s as f32;}
    }
    pub(super) fn draw(
        &mut self,
        pass: &mut g::RenderPass<'_>,
        q: &g::Queue,
        world_vp: Mat4,
        eye: Vec3,
    ) -> R<()> {
        if !self.active {
            return Ok(());
        }
        let inv = world_vp.inverse();
        if !inv.is_finite() || !eye.is_finite() || !self.source_clock_s.is_finite() {
            return Err("bad diagnostic camera rays".into());
        }
        let push = Push {
            inv_vp: inv.to_cols_array(),
            eye: eye.extend(0.).to_array(),
            sky: [self.orientation[0], self.orientation[1], self.intensity, 1.],
            motion: [
                self.source_clock_s * self.speed * 0.01 / 200.,
                self.wind[0],
                self.wind[1],
                0.,
            ],
        };
        q.write_buffer(&self.ub, 0, bytemuck::bytes_of(&push));
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
        self.presentation_draws += 1;
        Ok(())
    }
    pub(super) fn report(&self) -> Value {
        let mut evidence = self.source.clone();
        if self.march_clock.is_some(){ evidence["wind_clock"]="previous scaled gameplay camera time; native HDRI writes previous scroll factor before advancing it".into(); }
        evidence["source_clock_s"] = self.source_clock_s.into();
        evidence["actual_draws"] = self.presentation_draws.into();
        evidence
    }
}


#[cfg(test)] mod source_wind_tests {
    use super::ScrollClock;
    #[test] fn stock_upload_precedes_advance_and_pause_does_not_integrate_wall_time() {
        let mut a=ScrollClock::default();
        a.observe(3600.,true);assert_eq!(a.prior_s,0.);
        a.observe(3600.,true);assert_eq!(a.prior_s,3600.);
        for _ in 0..240{a.observe(3600.,true);assert_eq!(a.next_s,3600.);}
        a.observe(3600.25,true);assert_eq!(a.prior_s,3600.);assert_eq!(a.next_s,3600.25);
        a.observe(3600.5,false);assert_eq!(a.next_s,3600.25);
        a.observe(3600.75,true);assert_eq!(a.next_s,3600.5);
        a.observe(1.,true);assert_eq!(a.next_s,3600.5);
        a.observe(f64::NAN,true);assert_eq!(a.last_camera_s,1.);
    }
}
