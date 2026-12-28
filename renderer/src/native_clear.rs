//! Optional full-resolution world. No RawImage and no Sponge stage or point upscale.
use serde_json::{Value, json};
use wgpu as g;
pub(super) struct Clean {
    pub color: g::TextureView,
    pub z: g::TextureView,
    pub size: [u32; 2],
    pipe: g::RenderPipeline,
    group: g::BindGroup,
    conf: g::Buffer,
    stock: g::Buffer,
    reference: Option<(g::RenderPipeline, g::BindGroup)>,
    pub aa: bool,
    output: [u32; 2],
    scale: u16,
    exposure: i8,
    gamma: u16,
    contrast: u16,
    pub frames: u64,
}
fn targets(
    d: &g::Device,
    sz: [u32; 2],
    p: &g::RenderPipeline,
    conf: &g::Buffer,
    stock: &g::Buffer,
) -> (g::TextureView, g::TextureView, g::BindGroup) {
    let target = |format, label| {
        d.create_texture(&g::TextureDescriptor {
            label: Some(label),
            size: g::Extent3d {
                width: sz[0],
                height: sz[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format,
            usage: g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
    };
    let color = target(
        g::TextureFormat::Rgba16Float,
        "Native full-size linear world",
    );
    let z = target(
        g::TextureFormat::Depth32Float,
        "Native full-size reverse depth",
    );
    let linear = d.create_sampler(&g::SamplerDescriptor {
        label: Some("Linear HDR resampling, clamp to edge"),
        min_filter: g::FilterMode::Linear,
        mag_filter: g::FilterMode::Linear,
        ..Default::default()
    });
    let bg = d.create_bind_group(&g::BindGroupDescriptor {
        label: Some("Full-res resolve"),
        layout: &p.get_bind_group_layout(0),
        entries: &[
            g::BindGroupEntry {
                binding: 0,
                resource: g::BindingResource::TextureView(&color),
            },
            g::BindGroupEntry {
                binding: 1,
                resource: conf.as_entire_binding(),
            },
            g::BindGroupEntry {
                binding: 2,
                resource: stock.as_entire_binding(),
            },
            g::BindGroupEntry {
                binding: 3,
                resource: g::BindingResource::Sampler(&linear),
            },
        ],
    });
    (color, z, bg)
}
fn scaled_size(output: [u32; 2], percent: u16, limit: u32) -> [u32; 2] {
    // Preserve the aspect ratio when a dimension hits the device limit.
    let longest = output[0].max(output[1]).max(1);
    let ratio = (f64::from(percent) / 100.).min(f64::from(limit) / f64::from(longest));
    output.map(|n| ((f64::from(n) * ratio).round() as u32).clamp(1, limit))
}
#[test]
fn bounded_render_size() {
    assert_eq!(scaled_size([1920, 1080], 50, 8192), [960, 540]);
    assert_eq!(scaled_size([1281, 721], 100, 8192), [1281, 721]);
    assert_eq!(scaled_size([3840, 2160], 150, 8192), [5760, 3240]);
    assert_eq!(scaled_size([3840, 2160], 150, 4096), [4096, 2304]);
    assert_eq!(scaled_size([1, 1], 50, 4096), [1, 1]);
}
impl Clean {
    pub fn new(
        d: &g::Device,
        fmt: g::TextureFormat,
        size: [u32; 2],
        profile: &lre_original_menu::native::Profile,
        stock: g::Buffer,
    ) -> Self {
        let sh = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("Native HDR / optional directional edge resolve"),
            source: g::ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("native_tone.wgsl"),
                    include_str!("native_clear.wgsl")
                )
                .into(),
            ),
        });
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("Native HDR resolve"),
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
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let conf = d.create_buffer(&g::BufferDescriptor {
            label: Some("Clear mode edge UI"),
            size: 32,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let output = size;
        let size = scaled_size(size, profile.scale, d.limits().max_texture_dimension_2d);
        let (color, z, group) = targets(d, size, &pipe, &conf, &stock);
        Self {
            color,
            z,
            size,
            pipe,
            group,
            conf,
            stock,
            reference: None,
            aa: profile.aa,
            output,
            scale: profile.scale,
            exposure: profile.exposure,
            gamma: profile.gamma,
            contrast: profile.contrast,
            frames: 0,
        }
    }
    pub(crate) fn copy_color_settings(&self,p:&mut lre_original_menu::native::Profile){p.aa=self.aa;p.gamma=self.gamma;p.contrast=self.contrast;p.exposure=self.exposure;}
    pub fn apply(&mut self, d: &g::Device, p: &lre_original_menu::native::Profile) {
        self.aa = p.aa;
        self.gamma = p.gamma;
        self.contrast = p.contrast;
        self.exposure = p.exposure;
        self.scale = p.scale;
        self.resize(d, self.output);
    }
    pub fn resize(&mut self, d: &g::Device, size: [u32; 2]) {
        self.output = size;
        let size = scaled_size(size, self.scale, d.limits().max_texture_dimension_2d);
        if size != self.size {
            let (c, z, b) = targets(d, size, &self.pipe, &self.conf, &self.stock);
            self.reference = None;
            self.color = c;
            self.z = z;
            self.group = b;
            self.size = size
        }
    }
    pub fn qa_stock_reference(&mut self, d: &g::Device, pipe: Option<&g::RenderPipeline>) {
        self.reference = pipe.map(|p| {
            let bg = d.create_bind_group(&g::BindGroupDescriptor {
                label: Some("QA: original resolve on same full-size HDR color"),
                layout: &p.get_bind_group_layout(0),
                entries: &[
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(&self.color),
                    },
                    g::BindGroupEntry {
                        binding: 1,
                        resource: self.stock.as_entire_binding(),
                    },
                ],
            });
            (p.clone(), bg)
        });
    }
    pub fn finish(&mut self, q: &g::Queue, e: &mut g::CommandEncoder, dst: &g::TextureView) {
        q.write_buffer(
            &self.conf,
            0,
            bytemuck::cast_slice(&[
                if self.aa { 1.0f32 } else { 0.0 },
                2.0_f32.powf(f32::from(self.exposure) / 10.0),
                100.0 / f32::from(self.gamma),
                f32::from(self.contrast) / 100.0,
                self.output[0] as f32,
                self.output[1] as f32,
                0.0,
                0.0,
            ]),
        );
        let mut pass = e.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("Native full resolution output"),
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
        let (pipe, group) = self
            .reference
            .as_ref()
            .map_or((&self.pipe, &self.group), |(p, b)| (p, b));
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
        self.frames += 1
    }
    pub fn report(&self) -> Value {
        json!({"actual_hdr_size":self.size,"scale_percent":self.scale,"exposure_tenths":self.exposure,"gamma":self.gamma,"contrast":self.contrast,"native_resolves":self.frames,"edge_filter":self.aa,"tone_curve":"independent-native-rational"})
    }
}
