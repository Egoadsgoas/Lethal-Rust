//! Native target :28 and actual full-UV RawImage on the source Canvas.
//! The material/volumetric pipeline is separate; no approximate posterization here.
use serde_json::{Value, json};
use std::path::Path;
use wgpu as g;
pub(super) struct Screen {
    pub size: [u32; 2],
    pub color: g::TextureView,
    pub z: g::TextureView,
    pipe: g::RenderPipeline,
    bg: g::BindGroup,
    quad: g::Buffer,
    logical: [f32; 2],
    panel: f32,
    offset: [f32; 2],
    extra: [f32; 2],
    pub last_quad: [f32; 4],
    pub passes: u64,
    pub active: bool,
}
fn j(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
fn xy(v: &Value) -> Result<[f32; 2], String> {
    Ok([
        v["x"].as_f64().ok_or("missing source rect X")? as f32,
        v["y"].as_f64().ok_or("missing source rect Y")? as f32,
    ])
}
impl Screen {
    pub fn load(
        root: &Path,
        d: &g::Device,
        fmt: g::TextureFormat,
        preset: usize,
    ) -> Result<Self, String> {
        let a = j(&root.join("atmosphere-source/original-atmosphere.json"))?;
        let p = &a["pixel_resolution"];
        let tgt = &p["target"];
        let raw = &p["hud_raw_image"];
        let mat = &raw["values"];
        if tgt["source_id"] != "sharedassets0.assets:28"
            || tgt["fields"]["m_TextureSettings"]["m_FilterMode"] != 0
            || tgt["fields"]["m_AntiAliasing"] != 1
            || p["player_camera"]["fields"]["m_TargetTexture"]["ref"] != tgt["source_id"]
            || raw["source_id"] != "level3:7059"
            || mat["m_Texture"]["ref"] != tgt["source_id"]
            || mat["m_UVRect"]["width"] != 1.
            || mat["m_UVRect"]["height"] != 1.
        {
            return Err("unexpected source PlayerScreen target".into());
        }
        let wh = &p["pixel_res_handlers_pixels"][preset];
        let size = [
            wh[0].as_u64().ok_or("unknown authored resolution")? as u32,
            wh[1].as_u64().ok_or("unknown authored resolution")? as u32,
        ];
        let graph = j(&root.join("assets/scene-graphs/level3.json"))?;
        let ui = j(&root.join("menu/private/original-ui.json"))?;
        let comps = ui["scenes"]["level3"]["components"]
            .as_array()
            .ok_or("missing Canvas records")?;
        let c = |id: &str| {
            comps
                .iter()
                .find(|r| r["id"] == id)
                .ok_or("missing original UI source")
        };
        let fitter = &c("level3:6908")?["fields"];
        let scaler = &c("level3:7234")?["fields"];
        if fitter["m_AspectMode"] != 2
            || scaler["m_UiScaleMode"] != 1
            || scaler["m_ScreenMatchMode"] != 1
        {
            return Err("unexpected source PlayerScreen fitter".into());
        }
        let ts = graph["transforms"].as_array().ok_or("missing rects")?;
        let t = |id: &str| {
            ts.iter()
                .find(|r| r["id"] == id)
                .ok_or("missing PlayerScreen rect")
        };
        let local = t("level3:5699")?;
        let chain = [
            ("level3:5540", "level3:5902"),
            ("level3:5994", "level3:5540"),
            ("level3:5699", "level3:5994"),
        ];
        for (id, parent) in chain {
            let row = t(id)?;
            if row["m_Father"]["ref"] != parent
                || xy(&row["m_AnchorMin"])? != [0., 0.]
                || xy(&row["m_AnchorMax"])? != [1., 1.]
                || xy(&row["m_Pivot"])? != [0.5, 0.5]
            {
                return Err("unbound original projected PlayerScreen rect".into());
            }
        }
        let color = d
            .create_texture(&g::TextureDescriptor {
                label: Some("source PlayerScreen sharedassets0:28"),
                size: g::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: fmt,
                usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let z = super::client_graphics::zbuf(d, size[0], size[1]);
        let quad = d.create_buffer(&g::BufferDescriptor {
            label: Some("source RawImage screen rect"),
            size: 16,
            usage: g::BufferUsages::COPY_DST | g::BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let sh=d.create_shader_module(g::ShaderModuleDescriptor{label:None,source:g::ShaderSource::Wgsl(r#"
@group(0) @binding(0) var t:texture_2d<f32>;@group(0) @binding(1)var<uniform> rect:vec4<f32>;
struct O{@builtin(position)p:vec4<f32>,@location(0)uv:vec2<f32>};@vertex fn vs(@builtin(vertex_index)i:u32)->O{let uv=array<vec2<f32>,6>(vec2<f32>(0,0),vec2<f32>(1,0),vec2<f32>(0,1),vec2<f32>(0,1),vec2<f32>(1,0),vec2<f32>(1,1))[i];var o:O;o.uv=vec2<f32>(uv.x,1.-uv.y);o.p=vec4<f32>(rect.xy+(uv*2.-1.)*rect.zw,0.,1.);return o;}
@fragment fn fs(i:O)->@location(0)vec4<f32>{let d=textureDimensions(t);return textureLoad(t,clamp(vec2<i32>(i.uv*vec2<f32>(d)),vec2<i32>(0),vec2<i32>(d)-1),0);}
"#.into())});
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("source point RawImage present"),
            layout: None,
            vertex: g::VertexState {
                module: &sh,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(g::FragmentState {
                module: &sh,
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
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let bg = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: g::BindingResource::TextureView(&color),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: quad.as_entire_binding(),
                },
            ],
        });
        Ok(Self {
            size,
            color,
            z,
            pipe,
            bg,
            quad,
            logical: xy(&scaler["m_ReferenceResolution"])?,
            panel: fitter["m_AspectRatio"]
                .as_f64()
                .ok_or("missing fitted aspect")? as f32,
            offset: xy(&local["m_AnchoredPosition"])?,
            extra: xy(&local["m_SizeDelta"])?,
            last_quad: [0.; 4],
            passes: 0,
            active: true,
        })
    }
    pub fn present(
        &mut self,
        display: [u32; 2],
        dst: &g::TextureView,
        enc: &mut g::CommandEncoder,
        queue: &g::Queue,
    ) {
        let [w, h] = display.map(|v| v as f32);
        let sc = (w / self.logical[0]).min(h / self.logical[1]);
        let rect = [
            2. * self.offset[0] * sc / w,
            2. * self.offset[1] * sc / h,
            (h * self.panel + self.extra[0] * sc) / w,
            (h + self.extra[1] * sc) / h,
        ];
        self.last_quad = rect;
        queue.write_buffer(&self.quad, 0, bytemuck::cast_slice(&rect));
        let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("original resolution point composite"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: g::LoadOp::Clear(g::Color::BLACK),
                    store: g::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &self.bg, &[]);
        pass.draw(0..6, 0..1);
        self.passes += 1;
    }
    pub fn report(&self) -> Value {
        json!({"source":"sharedassets0.assets:28","original_camera":"level3:3645","raw_image":"level3:7059","image_transform":"level3:5699","panel_height_controls_width":"level3:6908","original_target_px":self.size,"original_pixel_filter":"Point","full_uv":true,"quad_ndc_xy_half_size":self.last_quad,"passes":self.passes,"limits":"Direct source-sized target and source RawImage/Canvas scaling. Source HUD is separate full-resolution pass. No posterization or fog imported by this pass; native material pipeline separately bounded."})
    }
}
