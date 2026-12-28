//! One source-backed HangarShip hard spot shadow. This is native rasterization, not HDRP.
use glam::{Mat4, Vec3};
use serde_json::{Value as V, json};
use std::collections::BTreeMap;
use std::path::Path;
use wgpu as g;
use wgpu::util::DeviceExt;
const ID: &str = "level3:4610";
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
struct Data {
    vp: [f32; 16],
    settings: [f32; 4],
    bias: [f32; 4],
}
pub(super) struct Shadow {
    pub reader_layout: g::BindGroupLayout,
    pub reader: g::BindGroup,
    pub writer: g::BindGroup,
    pub pipeline: g::RenderPipeline,
    pub depth: g::TextureView,
    pub vp: Mat4,
    pub dirty: bool,
    pub cast: BTreeMap<String, bool>,
    pub skip: Option<String>,
    pub map_passes: u64,
    pub drawn: usize,
    pub report: V,
    ub: g::Buffer,
}
impl Shadow {
    pub fn load(
        root: &Path,
        d: &g::Device,
        mat: &g::BindGroupLayout,
        report: &V,
    ) -> Result<Self, String> {
        let raw = std::fs::read(root.join("assets/original-ship-lighting.json"))
            .map_err(|e| e.to_string())?;
        let j: V = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let light = j["lights"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["source_id"] == ID))
            .ok_or("missing source spot")?;
        let l = &light["light"];
        let h = &light["hdAdditional"];
        let pipeline = &j["hdrp_pipeline"]["shadows"];
        let f = |v: &V| {
            v.as_f64()
                .filter(|x| x.is_finite())
                .map(|x| x as f32)
                .ok_or("missing source shadow scalar")
        };
        let flag = |v: &V| v.as_bool().or_else(|| v.as_u64().map(|n| n == 1));
        let xyz =
            |v: &V| -> Result<Vec3, String> { Ok(Vec3::new(-f(&v[0])?, f(&v[1])?, f(&v[2])?)) };
        if light["native_type"] != "spot"
            || flag(&light["enabled"]) != Some(true)
            || flag(&light["active_in_hierarchy"]) != Some(true)
            || l["m_Shadows"]["m_Type"] != 1
            || pipeline["punctualLightShadowAtlas"]["shadowAtlasDepthBits"] != 16
        {
            return Err("unsupported or inactive original spot/shadow format".into());
        }
        let res = &h["m_ShadowResolution"];
        let size = if flag(&res["m_UseOverride"]) == Some(true) {
            res["m_Override"].as_u64()
        } else {
            let n = res["m_Level"]
                .as_u64()
                .ok_or("missing shadow quality tier")?;
            pipeline["shadowResolutionPunctual"]["m_Values"][n as usize].as_u64()
        }
        .ok_or("no authored punctual resolution")? as u32;
        if !(64..=2048).contains(&size) || !size.is_power_of_two() {
            return Err("invalid shadow resolution".into());
        }
        let near = f(&h["m_ShadowNearPlane"])?;
        let range = f(&l["m_Range"])?;
        let angle = f(&l["m_SpotAngle"])?;
        let dim = f(&h["m_ShadowDimmer"])? * f(&l["m_Shadows"]["m_Strength"])?;
        let normal = f(&h["m_NormalBias"])?;
        let slope = f(&h["m_SlopeBias"])?;
        let pos = xyz(&light["positionUnity"])?;
        let forward = xyz(&light["forwardUnity"])?;
        if near <= 0.
            || range <= near
            || !(1.0..179.).contains(&angle)
            || !(0.0..=1.).contains(&dim)
        {
            return Err("bad projection in source spotlight".into());
        }
        let up = if forward.dot(Vec3::Y).abs() > 0.98 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let vp = Mat4::perspective_rh(angle.to_radians(), 1., near, range)
            * Mat4::look_at_rh(pos, pos + forward, up);
        let idx = report["selected"]
            .as_array()
            .and_then(|a| a.iter().position(|v| v == ID))
            .ok_or("unselected source light")?;
        let data = Data {
            vp: vp.to_cols_array(),
            settings: [1., idx as f32, dim, 0.],
            bias: [
                normal,
                2. * (angle.to_radians() * 0.5).tan() / size as f32,
                0.,
                0.,
            ],
        };
        let ub = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some("source shadow projection"),
            contents: bytemuck::bytes_of(&data),
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
        });
        let tex = d.create_texture(&g::TextureDescriptor {
            label: Some("real spot hard shadow"),
            size: g::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Depth16Unorm,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth = tex.create_view(&Default::default());
        let cmp = d.create_sampler(&g::SamplerDescriptor {
            label: Some("native low-tier ship shadow tent / four bilinear comparisons"),
            min_filter:g::FilterMode::Linear,mag_filter:g::FilterMode::Linear,
            compare: Some(g::CompareFunction::LessEqual),
            ..Default::default()
        });
        let u = g::BindGroupLayoutEntry {
            binding: 0,
            visibility: g::ShaderStages::VERTEX_FRAGMENT,
            ty: g::BindingType::Buffer {
                ty: g::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let writer_layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("depth pass original spot matrix"),
            entries: &[u],
        });
        let reader_layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("lit material spot lookup"),
            entries: &[
                u,
                g::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Texture {
                        sample_type: g::TextureSampleType::Depth,
                        view_dimension: g::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                g::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Sampler(g::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let e = g::BindGroupEntry {
            binding: 0,
            resource: ub.as_entire_binding(),
        };
        let writer = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &writer_layout,
            entries: std::slice::from_ref(&e),
        });
        let reader = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &reader_layout,
            entries: &[
                e,
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(&depth),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::Sampler(&cmp),
                },
            ],
        });
        let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("authored depth-only pass"),
            bind_group_layouts: &[mat, &writer_layout],
            push_constant_ranges: &[],
        });
        let shader = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("spot depth/alpha test"),
            source: g::ShaderSource::Wgsl(include_str!("spot_depth.wgsl").into()),
        });
        let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("original spot shadow casters"),
            layout: Some(&pl),
            vertex: g::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[g::VertexBufferLayout {
                    array_stride: std::mem::size_of::<super::obj::Vertex>() as u64,
                    step_mode: g::VertexStepMode::Vertex,
                    attributes: &attrs,
                }],
            },
            fragment: Some(g::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive: g::PrimitiveState {
                cull_mode: Some(g::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(g::DepthStencilState {
                format: g::TextureFormat::Depth16Unorm,
                depth_write_enabled: true,
                depth_compare: g::CompareFunction::Less,
                stencil: Default::default(),
                bias: g::DepthBiasState {
                    constant: 0,
                    slope_scale: slope,
                    clamp: 0.,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let mut cast = BTreeMap::new();
        for row in j["renderers_under_ship"]
            .as_array()
            .ok_or("no original renderer flags")?
        {
            let id = row["source_id"].as_str().ok_or("missing source renderer")?;
            let fields = &row["fields"];
            if let Some(receive) = flag(&fields["m_ReceiveShadows"]) {
                if receive {
                    cast.insert(id.to_string(), fields["m_CastShadows"].as_i64() == Some(1));
                }
            }
        }
        let evidence = json!({"source":ID,"name":light["name"],"type":"spot","quality_resolution":size,"depth_bits":16,"native_range":range,"native_cone_degrees":angle,"hd_near":near,"hd_normal_offset_texels":normal,"hd_depth_slope":slope,"hd_shadow_dimmer_times_legacy_strength":dim,"legacy_shadow_fields":l["m_Shadows"],"reflection_x":true,"limits":"One original punctual light. Bounded native 3x3 tent (4 bilinear comparisons) and projected receiver-plane depth correction for D16; not full HDRP shadow atlas, PCSS or GI."});
        Ok(Self {
            reader_layout,
            reader,
            writer,
            pipeline: pipe,
            depth,
            vp,
            dirty: true,
            cast,
            skip: None,
            map_passes: 0,
            drawn: 0,
            report: evidence,
            ub,
        })
    }
    pub fn enabled(&self, q: &g::Queue, on: bool) {
        q.write_buffer(
            &self.ub,
            64,
            bytemuck::bytes_of(&(if on { 1.0f32 } else { 0.0f32 })),
        )
    }
}
