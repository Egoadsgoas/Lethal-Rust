//! World-space source helmet materials, original mesh silhouettes, and camera-following physical transforms.
use super::{load_png, obj};
use g::util::DeviceExt;
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value as V, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path};
use wgpu as g;
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Param {
    tint: [f32; 4],
    base: [f32; 4],
    normal: [f32; 4],
    mask: [f32; 4],
    surface: [f32; 4],
    modes: [f32; 4],
    remap: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Frame {
    vp: [f32; 16],
    model: [f32; 16],
    normal: [f32; 16],
    eye: [f32; 4],
}
struct Piece {
    id: String,
    range: std::ops::Range<u32>,
    mat: g::BindGroup,
    mode: usize,
}
pub(super) struct Visor {
    pieces: Vec<Piece>,
    vb: g::Buffer,
    ib: g::Buffer,
    globals: g::BindGroup,
    frame: g::Buffer,
    pipe: Vec<g::RenderPipeline>,
    root_scale: Vec3,
    target_pos: Vec3,
    target_rot: Quat,
    cam_scale: Vec3,
    rotation: Quat,
    position: Vec3,
    pub report: V,
    pub visible: bool,
    opacity: u8,
    pub mask: u8,
    pub draws: usize,
    pub ticks: u64,
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn f(v: &V) -> Result<f32, String> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .map(|n| n as f32)
        .ok_or("missing finite visor scalar".into())
}
fn v3(v: &V) -> Result<Vec3, String> {
    Ok(Vec3::new(f(&v["x"])?, f(&v["y"])?, f(&v["z"])?))
}
fn q4(v: &V) -> Result<Quat, String> {
    let q = Quat::from_xyzw(f(&v["x"])?, f(&v["y"])?, f(&v["z"])?, f(&v["w"])?);
    if (q.length() - 1.).abs() > 0.002 {
        return Err("invalid source rotation".into());
    }
    Ok(q.normalize())
}
fn prop<'a>(v: &'a V, group: &str, k: &str) -> Result<&'a V, String> {
    v["properties"][group]
        .as_array()
        .and_then(|a| a.iter().find(|r| r[0] == k))
        .map(|r| &r[1])
        .ok_or_else(|| format!("source visor material {} missing {k}", v["name"]))
}
fn float(v: &V, k: &str) -> Result<f32, String> {
    f(prop(v, "m_Floats", k)?)
}
fn mat(v: &V) -> Result<Mat4, String> {
    let mut a = [0.; 16];
    for r in 0..4 {
        for c in 0..4 {
            a[c * 4 + r] = f(&v[r][c])?
        }
    }
    let m = Mat4::from_cols_array(&a);
    if m.determinant().abs() < 1e-10 {
        return Err("invalid visor transform".into());
    }
    Ok(m)
}
fn safe<'a>(s: &'a str, base: &str) -> Result<&'a str, String> {
    let p = Path::new(s);
    if !s.starts_with(base) || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("invalid local visor path".into());
    }
    Ok(s)
}
fn read(p: &Path) -> Result<V, String> {
    serde_json::from_slice(&std::fs::read(p).map_err(err)?).map_err(err)
}
fn source_world(t: &BTreeMap<&str, &V>, id: &str) -> Result<Mat4, String> {
    let mut current = id;
    let mut parts = vec![];
    while let Some(n) = t.get(current) {
        if parts.len() > 80 {
            return Err("cyclic original visor transform".into());
        }
        parts.push(Mat4::from_scale_rotation_translation(
            v3(&n["m_LocalScale"])?,
            q4(&n["m_LocalRotation"])?,
            v3(&n["m_LocalPosition"])?,
        ));
        if n["m_Father"]["path_id"] == "0" || n["m_Father"].is_null() {
            break;
        }
        if let Some(k) = n["m_Father"]["ref"].as_str() {
            current = k
        } else {
            break;
        }
    }
    if parts.is_empty() {
        return Err("original visor transform unresolved".into());
    }
    Ok(parts.into_iter().rev().fold(Mat4::IDENTITY, |p, c| p * c))
}
fn field_uv(s: &V) -> Result<[f32; 4], String> {
    if s.is_null() {
        return Ok([1., 1., 0., 0.]);
    }
    Ok([
        f(&s["scale"]["x"])?,
        f(&s["scale"]["y"])?,
        f(&s["offset"]["x"])?,
        f(&s["offset"]["y"])?,
    ])
}
fn as_bool(v: &V) -> bool {
    v.as_bool()
        .or_else(|| v.as_u64().map(|n| n != 0))
        .unwrap_or(false)
}
impl Visor {
    pub fn load(
        root: &Path,
        d: &g::Device,
        queue: &g::Queue,
        fmt: g::TextureFormat,
        rig: &g::Buffer,
        hdr: bool,
    ) -> Result<Self, String> {
        let dir = root.join("assets/original-visor-hud-fixture");
        let fixture = read(&dir.join("manifest.json"))?;
        let visor = &fixture["visor"];
        let links = &visor["source_player_links"]["level3:6903"];
        if links["localVisor"] != "level3:2623"
            || links["localVisorTargetPoint"] != "level3:3518"
            || links["gameplayCamera"] != "level3:3645"
            || links["visorCamera"] != "level3:3653"
        {
            return Err("no authoritative local camera to visor mapping".into());
        }
        let graph = read(&root.join("assets/scene-graphs/level3.json"))?;
        let tt = graph["transforms"]
            .as_array()
            .ok_or("no transform records")?
            .iter()
            .filter_map(|t| t["id"].as_str().map(|id| (id, t)))
            .collect::<BTreeMap<_, _>>();
        let target = tt.get("level3:3518").ok_or("missing local visor target")?;
        if target["m_Father"]["ref"] != "level3:2886" {
            return Err("visor target is not a direct child of local gameplay camera".into());
        }
        let game_obj = graph["game_objects"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["id"] == "level3:1277"))
            .ok_or("source player camera GO missing")?;
        let ids = game_obj["components"]
            .as_array()
            .ok_or("source local camera/transform missing")?;
        if !ids.iter().any(|v| v == "level3:3645") || !ids.iter().any(|v| v == "level3:2886") {
            return Err("wrong local camera origin".into());
        }
        let root_world = source_world(&tt, "level3:2623")?;
        let (root_scale, rot0, pos0) = root_world.to_scale_rotation_translation();
        let cam_scale = source_world(&tt, "level3:2886")?
            .to_scale_rotation_translation()
            .0;
        let target_pos = v3(&target["m_LocalPosition"])?;
        let target_rot = q4(&target["m_LocalRotation"])?;
        let u = |binding, visibility| g::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: g::BindingType::Buffer {
                ty: g::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture_entry = |binding| g::BindGroupLayoutEntry {
            binding,
            visibility: g::ShaderStages::FRAGMENT,
            ty: g::BindingType::Texture {
                sample_type: g::TextureSampleType::Float { filterable: true },
                view_dimension: g::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let vl = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("visor materials albedo/XY normal + mask"),
            entries: &[
                u(0, g::ShaderStages::FRAGMENT),
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
                g::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Sampler(g::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let gl = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("source main camera and helmet pose"),
            entries: &[
                u(0, g::ShaderStages::VERTEX_FRAGMENT),
                u(1, g::ShaderStages::FRAGMENT),
            ],
        });
        let frame = d.create_buffer(&g::BufferDescriptor {
            label: Some("visor root, camera and inverse transpose"),
            size: std::mem::size_of::<Frame>() as u64,
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &gl,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: rig.as_entire_binding(),
                },
            ],
        });
        let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("native original visor"),
            bind_group_layouts: &[&vl, &gl],
            push_constant_ranges: &[],
        });
        let shader = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("visor source properties"),
            source: g::ShaderSource::Wgsl(
                if hdr {
                    include_str!("visor_surface.wgsl")
                        .replace(
                            "let mapped=color/(vec3<f32>(1.)+color);",
                            "let mapped=color;",
                        )
                        .replace("q/(vec3<f32>(1.)+q),ab.a", "q,ab.a")
                } else {
                    include_str!("visor_surface.wgsl").to_owned()
                }
                .into(),
            ),
        });
        let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
        // 0: original opaque; 1/2: source additive/premul; 3: partial opaque depth only;
        // 4: partial opaque premul at the nearest depth selected by pass 3.
        let pipe = (0..5)
            .map(|mode| {
                let blend = g::BlendComponent {
                    src_factor: g::BlendFactor::One,
                    dst_factor: if mode == 1 {
                        g::BlendFactor::One
                    } else {
                        g::BlendFactor::OneMinusSrcAlpha
                    },
                    operation: g::BlendOperation::Add,
                };
                d.create_render_pipeline(&g::RenderPipelineDescriptor {
                    label: Some("visor source material blend"),
                    layout: Some(&pl),
                    vertex: g::VertexState {
                        module: &shader,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[g::VertexBufferLayout {
                            array_stride: std::mem::size_of::<obj::Vertex>() as u64,
                            step_mode: g::VertexStepMode::Vertex,
                            attributes: &attrs,
                        }],
                    },
                    fragment: Some(g::FragmentState {
                        module: &shader,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(g::ColorTargetState {
                            format: fmt,
                            write_mask: if mode == 3 {g::ColorWrites::empty()} else {g::ColorWrites::ALL},
                            blend: (mode != 0 && mode != 3).then_some(g::BlendState {
                                color: blend,
                                alpha: blend,
                            }),
                        })],
                    }),
                    primitive: g::PrimitiveState {
                        cull_mode: Some(g::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(g::DepthStencilState {
                        format: g::TextureFormat::Depth32Float,
                        depth_write_enabled: mode == 0 || mode == 3,
                        depth_compare: if mode == 4 {
                            g::CompareFunction::Equal
                        } else if hdr {
                            g::CompareFunction::GreaterEqual
                        } else {
                            g::CompareFunction::LessEqual
                        },
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview: None,
                    cache: None,
                })
            })
            .collect();
        let samp = d.create_sampler(&g::SamplerDescriptor {
            address_mode_u: g::AddressMode::Repeat,
            address_mode_v: g::AddressMode::Repeat,
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let mut cache = HashMap::<(String, u8), g::TextureView>::new();
        let mut binding_tex = |slot: &V, typ: u8| -> Result<g::TextureView, String> {
            let id = slot["source"].as_str().unwrap_or("");
            let key = (id.to_string(), typ);
            if let Some(x) = cache.get(&key) {
                return Ok(x.clone());
            }
            let (wi, he, bytes) = if id.is_empty() {
                (
                    1,
                    1,
                    if typ == 1 {
                        vec![128, 128, 255, 255]
                    } else {
                        vec![255; 4]
                    },
                )
            } else {
                let entry = &visor["textures"][id];
                let path = safe(
                    entry["file"]
                        .as_str()
                        .ok_or("missing original visor texture")?,
                    "textures/",
                )?;
                let z = load_png(&dir.join(path))?;
                if entry["width"] != z.0 || entry["height"] != z.1 {
                    return Err("source visor texture dimensions disagree".into());
                }
                z
            };
            let tex = d.create_texture(&g::TextureDescriptor {
                label: Some("verified private visor texture"),
                size: g::Extent3d {
                    width: wi,
                    height: he,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: if typ == 0 {
                    g::TextureFormat::Rgba8UnormSrgb
                } else {
                    g::TextureFormat::Rgba8Unorm
                },
                usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                tex.as_image_copy(),
                &bytes,
                g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(wi * 4),
                    rows_per_image: Some(he),
                },
                tex.size(),
            );
            let view = tex.create_view(&Default::default());
            cache.insert(key, view.clone());
            Ok(view)
        };
        let mut pieces = vec![];
        let mut vertices = vec![];
        let mut indices = vec![];
        let mut sources = vec![];
        let mirror = Mat4::from_scale(Vec3::new(-1., 1., 1.));
        for instance in visor["instances"]
            .as_array()
            .ok_or("missing original visor")?
        {
            if !as_bool(&instance["active_self"]) || !as_bool(&instance["renderer_enabled"]) {
                continue;
            }
            let rid = instance["renderer"]
                .as_str()
                .ok_or("missing source visor id")?;
            let layer = instance["layer"].as_u64().ok_or("no source layer")?;
            if ![0, 7].contains(&layer) {
                return Err("unexpected visor layer".into());
            }
            let path = safe(
                instance["mesh_file"].as_str().ok_or("no visor mesh")?,
                "meshes/",
            )?;
            let mesh = obj::parse(&std::fs::read_to_string(dir.join(path)).map_err(err)?)?;
            if instance["geometry"]["vertices"] != mesh.pos
                || instance["geometry"]["triangles"] != mesh.i.len() / 3
            {
                return Err("visor mesh integrity failed".into());
            }
            let m = mirror * mat(&instance["relative_to_visor_root_unity"])? * mirror;
            let nm = m.inverse().transpose();
            let base = u32::try_from(vertices.len()).map_err(err)?;
            let start = u32::try_from(indices.len()).map_err(err)?;
            for mut v in mesh.v {
                v.pos = m.transform_point3(Vec3::from_array(v.pos)).to_array();
                v.n = nm
                    .transform_vector3(Vec3::from_array(v.n))
                    .normalize_or_zero()
                    .to_array();
                vertices.push(v)
            }
            indices.extend(mesh.i.into_iter().map(|i| i + base));
            let materials = instance["materials"]
                .as_array()
                .ok_or("visor materials missing")?;
            for (group, range) in mesh.sections {
                let slot = group
                    .rsplit('_')
                    .next()
                    .ok_or("missing visor submesh")?
                    .parse::<usize>()
                    .map_err(err)?;
                let mat = materials.get(slot).ok_or("visor material order mismatch")?;
                let name = mat["name"].as_str().ok_or("unnamed visor material")?;
                let color = prop(mat, "m_Colors", "_BaseColor")?;
                let slots = &mat["texture_slots"];
                let textures = [
                    binding_tex(&slots["_BaseColorMap"], 0)?,
                    binding_tex(&slots["_NormalMap"], 1)?,
                    binding_tex(&slots["_MaskMap"], 2)?,
                ];
                let mode = if float(mat, "_SurfaceType")? == 0. {
                    0
                } else if float(mat, "_DstBlend")? == 1. {
                    1
                } else if float(mat, "_DstBlend")? == 10. {
                    2
                } else {
                    return Err("unsupported original visor blend".into());
                };
                if float(mat, "_SrcBlend")? != 1.
                    || float(mat, "_ZWrite")? != if mode == 0 { 1. } else { 0. }
                    || float(mat, "_CullModeForward")? != 2.
                {
                    return Err("unsupported actual visor depth/culling".into());
                }
                let arg = Param {
                    tint: [
                        f(&color["r"])?,
                        f(&color["g"])?,
                        f(&color["b"])?,
                        f(&color["a"])?,
                    ],
                    base: field_uv(&slots["_BaseColorMap"])?,
                    normal: field_uv(&slots["_NormalMap"])?,
                    mask: field_uv(&slots["_MaskMap"])?,
                    surface: [
                        float(mat, "_Metallic")?,
                        float(mat, "_Smoothness")?,
                        float(mat, "_NormalScale")?,
                        if float(mat, "_AlphaCutoffEnable")? > 0.5 {
                            float(mat, "_AlphaCutoff")?
                        } else {
                            -1.
                        },
                    ],
                    modes: [
                        mode as f32,
                        (!slots["_NormalMap"].is_null()) as u32 as f32,
                        (!slots["_MaskMap"].is_null()) as u32 as f32,
                        float(mat, "_EnableBlendModePreserveSpecularLighting")?,
                    ],
                    remap: [
                        float(mat, "_MetallicRemapMin")?,
                        float(mat, "_MetallicRemapMax")?,
                        float(mat, "_SmoothnessRemapMin")?,
                        float(mat, "_SmoothnessRemapMax")?,
                    ],
                };
                let ub = d.create_buffer_init(&g::util::BufferInitDescriptor {
                    label: Some("original helmet material"),
                    contents: bytemuck::bytes_of(&arg),
                    usage: g::BufferUsages::UNIFORM,
                });
                let bg = d.create_bind_group(&g::BindGroupDescriptor {
                    label: Some(name),
                    layout: &vl,
                    entries: &[
                        g::BindGroupEntry {
                            binding: 0,
                            resource: ub.as_entire_binding(),
                        },
                        g::BindGroupEntry {
                            binding: 1,
                            resource: g::BindingResource::TextureView(&textures[0]),
                        },
                        g::BindGroupEntry {
                            binding: 2,
                            resource: g::BindingResource::TextureView(&textures[1]),
                        },
                        g::BindGroupEntry {
                            binding: 3,
                            resource: g::BindingResource::TextureView(&textures[2]),
                        },
                        g::BindGroupEntry {
                            binding: 4,
                            resource: g::BindingResource::Sampler(&samp),
                        },
                    ],
                });
                sources.push(json!({"renderer":rid,"layer":layer,"id":mat["source"],"name":name,"mesh":instance["mesh"],"triangles":(range.end-range.start)/3,"blend":mode,"normal":slots["_NormalMap"]["source"],"mask":slots["_MaskMap"]["source"],"base":slots["_BaseColorMap"]["source"]}));
                pieces.push(Piece {
                    id: rid.into(),
                    range: start + range.start..start + range.end,
                    mat: bg,
                    mode,
                });
            }
        }
        if pieces.len() != 5 || indices.len() != 3 * (4527 + 252 + 200) {
            return Err(format!(
                "original visor submesh count mismatch: {} {}",
                pieces.len(),
                indices.len()
            ));
        }
        let vb = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some("actual ScavengerHelmet meshes"),
            contents: bytemuck::cast_slice(&vertices),
            usage: g::BufferUsages::VERTEX,
        });
        let ib = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&indices),
            usage: g::BufferUsages::INDEX,
        });
        Ok(Self {
            pieces,
            vb,
            ib,
            globals,
            frame,
            pipe,
            root_scale,
            target_pos,
            target_rot,
            cam_scale,
            rotation: rot0,
            position: pos0,
            visible: true,
            opacity: 100,
            mask: 7,
            draws: 0,
            ticks: 0,
            report: json!({"actual_player":"level3:6903","visor_root":"level3:2623","target":"level3:3518","camera":"level3:3645","separate_visor_camera":"level3:3653","triangles":indices.len()/3,"root_scale":root_scale.to_array(),"camera_scale":cam_scale.to_array(),"target_local_position":target_pos.to_array(),"materials":sources,"hidden_goop_source":"level3:3746","limits":"Source geometry and per-material native hard depth/additive/alpha blend, two normal/mask texture pairs, direct-light GGX approximation. Not HDRP color grading, exposure, refraction or exact original separate camera stack."}),
        })
    }
    pub fn set_opacity(&mut self, percent: u8) -> Result<(), String> {
        if percent > 100 { return Err("visor opacity outside 0..100".into()); }
        self.opacity = percent;
        Ok(())
    }
    pub fn opacity(&self) -> u8 { self.opacity }
    pub fn tick(&mut self, eye: [f32; 3], look: [f32; 3], dt: f32) {
        let e = Vec3::from_array(eye);
        let dir = (Vec3::from_array(look) - e).normalize_or_zero();
        if dir.length_squared() < 0.5 {
            return;
        }
        let cam = Mat4::look_to_lh(Vec3::ZERO, dir, Vec3::Y)
            .inverse()
            .to_scale_rotation_translation()
            .1;
        self.position = e + cam * (self.cam_scale * self.target_pos);
        let mut rot = cam * self.target_rot;
        if self.rotation.dot(rot) < 0. {
            rot = -rot
        }
        let t = (53. * dt.clamp(0.0167, 20.)).clamp(0., 1.);
        self.rotation = self.rotation.lerp(rot, t).normalize();
        self.ticks += 1;
    }
    pub fn draw(
        &mut self,
        dst: &g::TextureView,
        z: &g::TextureView,
        enc: &mut g::CommandEncoder,
        queue: &g::Queue,
        vp: Mat4,
        e: Vec3,
        modes: std::ops::Range<usize>,
    ) {
        if modes.start == 0 {
            self.draws = 0;
        }
        if !self.visible || self.opacity == 0 {
            return;
        }
        let partial = self.opacity < 100;
        // In HDR, do not occlude world transparent geometry with a partly see-through helmet.
        // Render the full partial visor after the transparent world pass. The existing z is
        // still loaded, so close geometry can occlude the helmet normally.
        if partial && modes.end == 1 { return; }
        let mirror = Mat4::from_scale(Vec3::new(-1., 1., 1.));
        let m = mirror
            * Mat4::from_scale_rotation_translation(self.root_scale, self.rotation, self.position)
            * mirror;
        queue.write_buffer(
            &self.frame,
            0,
            bytemuck::bytes_of(&Frame {
                vp: vp.to_cols_array(),
                model: m.to_cols_array(),
                normal: m.inverse().transpose().to_cols_array(),
                eye: e.extend(f32::from(self.opacity) / 100.).to_array(),
            }),
        );
        let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("actual first-person visor in game camera depth"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: g::LoadOp::Load,
                    store: g::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                view: z,
                depth_ops: Some(g::Operations {
                    load: g::LoadOp::Load,
                    store: g::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        p.set_vertex_buffer(0, self.vb.slice(..));
        p.set_index_buffer(self.ib.slice(..), g::IndexFormat::Uint32);
        p.set_bind_group(1, &self.globals, &[]);
        let passes: &[(usize,usize)] = if partial {
            &[(0,3),(0,4),(1,1),(2,2)]
        } else { &[(0,0),(1,1),(2,2)] };
        for &(mode,pipeline) in passes {
            if !partial && !modes.contains(&mode) {continue;}
            p.set_pipeline(&self.pipe[pipeline]);
            for v in &self.pieces {
                if v.mode != mode {
                    continue;
                }
                let b = if v.mode == 0 {
                    1
                } else if v.id == "level3:3837" {
                    4
                } else {
                    2
                };
                if self.mask & b == 0 {
                    continue;
                }
                p.set_bind_group(0, &v.mat, &[]);
                p.draw_indexed(v.range.clone(), 0, 0..1);
                self.draws += 1
            }
        }
    }
}
