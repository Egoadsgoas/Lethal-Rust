//! Independent native HDR pass; original grading and post-process shaders are not distributed.
use g::util::DeviceExt;
use serde_json::{Value, json};
use std::path::Path;
use wgpu as g;
pub(super) struct Sponge {
    pub opaque: g::TextureView,
    pub post: g::TextureView,
    pub z: g::TextureView,
    pass: g::RenderPipeline,
    pub(crate) resolve: g::RenderPipeline,
    pub(crate) stock_curve: g::Buffer,
    group: g::BindGroup,
    final_group: g::BindGroup,
    conf: g::Buffer,
    params: [f32; 12],
    pub enabled: bool,
    pub steps: u64,
    size: [u32; 2],
}
fn view(d: &g::Device, sz: g::Extent3d, fmt: g::TextureFormat, label: &str) -> g::TextureView {
    d.create_texture(&g::TextureDescriptor {
        label: Some(label),
        size: sz,
        mip_level_count: 1,
        sample_count: 1,
        dimension: g::TextureDimension::D2,
        format: fmt,
        usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
    .create_view(&Default::default())
}
const VS: &str = r#"@vertex fn v(@builtin(vertex_index)i:u32)->@builtin(position) vec4f{let uv=vec2f(f32((i<<1u)&2u),f32(i&2u));return vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);}"#;
impl Sponge {
    pub fn load(
        _root: &Path,
        d: &g::Device,
        fmt: g::TextureFormat,
        size: [u32; 2],
    ) -> Result<Self, String> {
        // Independent, optional depth contrast. No original DXBC, grading LUT,
        // volume values or shader implementation is read or reconstructed here.
        let mut params=[0f32;12];
        params[0]=0.28;params[1]=0.008;params[7]=1.;params[8]=size[0] as f32;params[9]=size[1] as f32;
        let sz=g::Extent3d{width:size[0],height:size[1],depth_or_array_layers:1};
        let hdr=g::TextureFormat::Rgba16Float;
        let opaque=view(d,sz,hdr,"Native opaque linear color");
        let post=view(d,sz,hdr,"Independent outline output");
        let z=view(d,sz,g::TextureFormat::Depth32Float,"Native reverse depth");
        let conf=d.create_buffer_init(&g::util::BufferInitDescriptor{label:Some("Independent native outline controls"),contents:bytemuck::cast_slice(&params),usage:g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST});
        let pass_wgsl=format!("{}\n{}",VS,r#"
struct NativeParams{a:vec4f,b:vec4f,display:vec4f};
@group(0) @binding(0) var t:texture_2d<f32>;
@group(0) @binding(1)var z:texture_depth_2d;
@group(0) @binding(2)var sm:sampler;
@group(0) @binding(3)var<uniform> c:NativeParams;
@fragment fn fs(@builtin(position)p:vec4f)->@location(0) vec4f{
  let size=vec2i(textureDimensions(t)); let q=clamp(vec2i(p.xy),vec2i(0),size-vec2i(1));
  let base=textureSampleLevel(t,sm,p.xy/vec2f(size),0.0);
  if c.b.w==0.0 {return base;}
  let a=textureLoad(z,q,0);
  let dx=abs(a-textureLoad(z,min(q+vec2i(1,0),size-vec2i(1)),0));
  let dy=abs(a-textureLoad(z,min(q+vec2i(0,1),size-vec2i(1)),0));
  let shade=clamp(c.a.x,0.0,0.5)*smoothstep(c.a.y,c.a.y*4.0,max(dx,dy));
  return vec4f(base.rgb*(1.0-shade),base.a);
}"#);
        let stock=d.create_buffer_init(&g::util::BufferInitDescriptor{label:Some("Independent native tone control"),contents:bytemuck::cast_slice(&[1.0f32,0.,0.,0.]),usage:g::BufferUsages::UNIFORM});
        let resolve_wgsl=format!("{}\n{}\n{}",VS,include_str!("native_tone.wgsl"),r#"
@group(0) @binding(0)var t:texture_2d<f32>;@group(0) @binding(1)var<uniform> c:NativeTone;
@fragment fn fs(@builtin(position)p:vec4f)->@location(0) vec4f{let rgb=max(vec3f(0.),textureLoad(t,vec2i(p.xy),0).rgb);return vec4f(native_tone(rgb.r,c),native_tone(rgb.g,c),native_tone(rgb.b,c),1.);}"#);
        let pipe = |src: String, out: g::TextureFormat, label: &str| {
            let s = d.create_shader_module(g::ShaderModuleDescriptor {
                label: Some(label),
                source: g::ShaderSource::Wgsl(src.into()),
            });
            d.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some(label),
                layout: None,
                vertex: g::VertexState {
                    module: &s,
                    entry_point: Some("v"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(g::FragmentState {
                    module: &s,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(g::ColorTargetState {
                        format: out,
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
            })
        };
        let pass = pipe(
            pass_wgsl,
            hdr,
            "exact Sponge no-fog ReadColor native, RGBA16Float",
        );
        let resolve = pipe(
            resolve_wgsl,
            fmt,
            "local HDR resolve into original PlayerScreen pre-HUD target",
        );
        let sm = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let group = d.create_bind_group(&g::BindGroupDescriptor {
            label: Some("source ReadColor pretransparent attachments"),
            layout: &pass.get_bind_group_layout(0),
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: g::BindingResource::TextureView(&opaque),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(&z),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::Sampler(&sm),
                },
                g::BindGroupEntry {
                    binding: 3,
                    resource: conf.as_entire_binding(),
                },
            ],
        });
        let final_group = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &resolve.get_bind_group_layout(0),
            entries: &[g::BindGroupEntry {
                binding: 0,
                resource: g::BindingResource::TextureView(&post),
            },g::BindGroupEntry {binding:1,resource:stock.as_entire_binding()}],
        });
        Ok(Self {
            opaque,
            post,
            z,
            pass,
            resolve,
            group,
            final_group,
            stock_curve: stock,
            conf,
            params,
            enabled: true,
            steps: 0,
            size,
        })
    }
    fn full(&self, enc: &mut g::CommandEncoder, view: &g::TextureView, which: bool) {
        let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some(if which {
                "linear source ReadColor before transparents"
            } else {
                "resolve after transparent geometry"
            }),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: g::LoadOp::Clear(g::Color::BLACK),
                    store: g::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let (p, b) = if which {
            (&self.pass, &self.group)
        } else {
            (&self.resolve, &self.final_group)
        };
        pass.set_pipeline(p);
        pass.set_bind_group(0, b, &[]);
        pass.draw(0..3, 0..1);
    }
    pub fn process(&mut self, enc: &mut g::CommandEncoder, q: &g::Queue) {
        self.params[7] = if self.enabled { 1. } else { 0. };
        q.write_buffer(&self.conf, 0, bytemuck::cast_slice(&self.params));
        self.full(enc, &self.post, true);
        self.steps += 1;
    }
    pub fn finish(&self, enc: &mut g::CommandEncoder, dst: &g::TextureView) {
        self.full(enc, dst, false);
    }
    pub fn report(&self) -> Value {
        json!({"implementation":"independent native depth contrast","hdr_resolution":self.size,"native_outline_passes":self.steps,"final_resolve":"independent rational tone map","original_shader_reproduced":false})
    }
}
