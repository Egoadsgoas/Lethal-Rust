use g::util::DeviceExt;
use glam::{Mat4, Vec3};
use std::{
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
};
use wgpu as g;
mod camera;
mod material;
mod obj;
mod scene;
use obj::Mesh;
mod texture_decode;
use texture_decode::load_png;
#[derive(Clone, Copy, Debug)]
pub struct MaterialFx {
    pub premul: bool,
    pub additive: bool,
    pub cutoff: f32,
    pub emission: [f32; 3],
    pub emission_st: Option<[f32; 4]>,
}
impl Default for MaterialFx {
    fn default() -> Self {
        Self {
            additive: false,
            premul: false,
            cutoff: -1.0,
            emission: [0.; 3],
            emission_st: None,
        }
    }
}
pub struct Draw {
    pub fx: MaterialFx,
    pub range: std::ops::Range<u32>,
    pub tex: Option<PathBuf>,
    pub tint: [f32; 4],
    pub st: [f32; 4],
    pub wh: Option<[u32; 2]>,
    pub flat_source: bool,
}
fn outside_frustum(vp: Mat4, b: [Vec3; 2]) -> bool {
    let mut all = [true; 6];
    for x in [b[0].x, b[1].x] {
        for y in [b[0].y, b[1].y] {
            for z in [b[0].z, b[1].z] {
                let q = vp * Vec3::new(x, y, z).extend(1.);
                for (j, s) in [q.w + q.x, q.w - q.x, q.w + q.y, q.w - q.y, q.z, q.w - q.z]
                    .into_iter()
                    .enumerate()
                {
                    all[j] &= s < -1e-4;
                }
            }
        }
    }
    all.into_iter().any(|c| c)
}
#[cfg(test)]
mod bounds_tests {
    use super::*;
    #[test]
    fn conservative_cull() {
        let v = Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0);
        assert!(!outside_frustum(
            v,
            [Vec3::new(-1., -1., -3.), Vec3::new(1., 1., -1.)]
        ));
        assert!(outside_frustum(
            v,
            [Vec3::new(6., -1., -3.), Vec3::new(9., 1., -1.)]
        ));
        assert!(!outside_frustum(v, [Vec3::new(-1., -1., -1.), Vec3::ONE]));
    }
}
fn render(
    mesh: &Mesh,
    draws: &[Draw],
    out: &Path,
    width: u32,
    height: u32,
    az: f32,
    view: Option<&camera::View>,
    sequence: Option<&[camera::View]>,
) -> Result<serde_json::Value, String> {
    let instance = g::Instance::new(&g::InstanceDescriptor {
        backends: g::Backends::VULKAN | g::Backends::DX12,
        ..Default::default()
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&g::RequestAdapterOptions::default()))
            .map_err(|e| e.to_string())?;
    let info = adapter.get_info();
    let (d, q) = pollster::block_on(adapter.request_device(&g::DeviceDescriptor {
        label: Some("Original asset verification"),
        required_features: g::Features::empty(),
        required_limits: g::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        memory_hints: g::MemoryHints::MemoryUsage,
        trace: g::Trace::Off,
    }))
    .map_err(|e| e.to_string())?;
    let texture2d = |w, h, format, usage| {
        d.create_texture(&g::TextureDescriptor {
            label: None,
            size: g::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let sampler = d.create_sampler(&g::SamplerDescriptor {
        address_mode_u: g::AddressMode::Repeat,
        address_mode_v: g::AddressMode::Repeat,
        mag_filter: g::FilterMode::Linear,
        min_filter: g::FilterMode::Linear,
        ..Default::default()
    });
    let center = (mesh.bounds[0] + mesh.bounds[1]) * 0.5;
    let radius = 0.5 * (mesh.bounds[1] - mesh.bounds[0]).length();
    if radius <= 0. || !radius.is_finite() {
        return Err("bad bounds".into());
    }
    let dir = Vec3::new(az.to_radians().sin(), 0.45, az.to_radians().cos()).normalize();
    let views: Vec<Option<&camera::View>> = if let Some(seq) = sequence {
        seq.iter().map(Some).collect()
    } else {
        vec![view]
    };
    let diag = Mat4::orthographic_rh(
        -radius * 1.1,
        radius * 1.1,
        -radius * 1.1,
        radius * 1.1,
        radius * 0.1,
        radius * 8.,
    ) * Mat4::look_at_rh(center + dir * radius * 3., center, Vec3::Y);
    let matrices = views
        .iter()
        .map(|v| v.map(|c| c.matrix(width, height)).unwrap_or(Ok(diag)))
        .collect::<Result<Vec<_>, String>>()?;
    let buffer = |label, usage, bytes: &[u8]| {
        d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage,
        })
    };
    let cam_ub = buffer(
        "camera",
        g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
        bytemuck::cast_slice(&matrices[0].to_cols_array()),
    );
    let vb = buffer(
        "original-mesh",
        g::BufferUsages::VERTEX,
        bytemuck::cast_slice(&mesh.v),
    );
    let ib = buffer(
        "source-index",
        g::BufferUsages::INDEX,
        bytemuck::cast_slice(&mesh.i),
    );
    let shader = d.create_shader_module(g::ShaderModuleDescriptor {
        label: None,
        source: g::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let fmt = g::TextureFormat::Rgba8UnormSrgb;
    let depth_fmt = g::TextureFormat::Depth32Float;
    let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
    let layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
        label: Some("Source-material uniform/texture layout"),
        entries: &[
            g::BindGroupLayoutEntry {
                binding: 0,
                visibility: g::ShaderStages::VERTEX_FRAGMENT,
                ty: g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            g::BindGroupLayoutEntry {
                binding: 1,
                visibility: g::ShaderStages::FRAGMENT,
                ty: g::BindingType::Texture {
                    sample_type: g::TextureSampleType::Float { filterable: true },
                    view_dimension: g::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            g::BindGroupLayoutEntry {
                binding: 2,
                visibility: g::ShaderStages::FRAGMENT,
                ty: g::BindingType::Sampler(g::SamplerBindingType::Filtering),
                count: None,
            },
            g::BindGroupLayoutEntry {
                binding: 3,
                visibility: g::ShaderStages::VERTEX,
                ty: g::BindingType::Buffer {
                    ty: g::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let pipeline = |mode: u8| {
        let add = mode != 0;
        d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: None,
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
                    write_mask: g::ColorWrites::ALL,
                    blend: if add {
                        Some(g::BlendState {
                            color: g::BlendComponent {
                                src_factor: g::BlendFactor::One,
                                dst_factor: if mode == 2 {
                                    g::BlendFactor::OneMinusSrcAlpha
                                } else {
                                    g::BlendFactor::One
                                },
                                operation: g::BlendOperation::Add,
                            },
                            alpha: g::BlendComponent {
                                src_factor: g::BlendFactor::Zero,
                                dst_factor: g::BlendFactor::One,
                                operation: g::BlendOperation::Add,
                            },
                        })
                    } else {
                        None
                    },
                })],
            }),
            primitive: g::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(g::DepthStencilState {
                format: depth_fmt,
                depth_write_enabled: !add,
                depth_compare: if add {
                    g::CompareFunction::LessEqual
                } else {
                    g::CompareFunction::Less
                },
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        })
    };
    let pipe = pipeline(0);
    let additive = draws.iter().any(|d| d.fx.additive).then(|| pipeline(1));
    let premul = draws.iter().any(|d| d.fx.premul).then(|| pipeline(2));
    if draws
        .iter()
        .any(|d| d.range.end as usize > mesh.i.len() || d.range.start >= d.range.end)
    {
        return Err("invalid draw range".into());
    }
    let bounds: Vec<[Vec3; 2]> = draws
        .iter()
        .map(|draw| {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &idx in &mesh.i[draw.range.start as usize..draw.range.end as usize] {
                let p = Vec3::from_array(mesh.v[idx as usize].pos);
                lo = lo.min(p);
                hi = hi.max(p)
            }
            [lo, hi]
        })
        .collect();
    let vis: Vec<Vec<bool>> = matrices
        .iter()
        .zip(&views)
        .map(|(vp, v)| {
            bounds
                .iter()
                .map(|b| v.is_none() || !outside_frustum(*vp, *b))
                .collect()
        })
        .collect();
    let required: Vec<bool> = (0..draws.len())
        .map(|i| vis.iter().any(|vs| vs[i]))
        .collect();
    let mut groups = Vec::new();
    let mut group_key = std::collections::BTreeMap::new();
    let mut draw_groups = Vec::new();
    let mut cached = std::collections::BTreeMap::new();
    let mut sizes = Vec::new();
    for (di, draw) in draws.iter().enumerate() {
        if !required[di] {
            draw_groups.push(usize::MAX);
            sizes.push([0, 0]);
            continue;
        }
        if draw.range.end > mesh.i.len() as u32 || draw.range.start >= draw.range.end {
            return Err("invalid draw range".into());
        }
        if !cached.contains_key(&draw.tex) {
            let (w, h, bytes) = if let Some(path) = draw.tex.as_deref() {
                load_png(path)?
            } else {
                (1, 1, vec![255; 4])
            };
            let albedo = texture2d(
                w,
                h,
                g::TextureFormat::Rgba8UnormSrgb,
                g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            );
            q.write_texture(
                albedo.as_image_copy(),
                &bytes,
                g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                albedo.size(),
            );
            let av = albedo.create_view(&Default::default());
            cached.insert(draw.tex.clone(), (av, [w, h]));
        }
        let (av, wh) = &cached[&draw.tex];
        if draw.wh.is_some_and(|s| &s != wh) {
            return Err("actual texture dimensions differ from source".into());
        }
        sizes.push(*wh);
        let mut uniform = Vec::<f32>::new();
        uniform.extend_from_slice(&[
            if draw.tex.is_some() || draw.flat_source {
                1.
            } else {
                0.
            },
            0.,
            0.,
            0.,
        ]);
        uniform.extend_from_slice(&draw.tint);
        uniform.extend_from_slice(&draw.st);
        uniform.extend_from_slice(&[
            draw.fx.emission[0],
            draw.fx.emission[1],
            draw.fx.emission[2],
            draw.fx.cutoff,
        ]);
        uniform.extend_from_slice(&[
            if draw.fx.premul {
                2.
            } else if draw.fx.additive {
                1.
            } else {
                0.
            },
            0.,
            0.,
            0.,
        ]);
        uniform[1] = if draw.fx.emission_st.is_some() {
            1.
        } else {
            0.
        };
        uniform.extend_from_slice(&draw.fx.emission_st.unwrap_or([1., 1., 0., 0.]));
        let key = (
            draw.tex.clone(),
            uniform.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        );
        if let Some(&j) = group_key.get(&key) {
            draw_groups.push(j);
            continue;
        }
        let j = groups.len();
        group_key.insert(key, j);
        draw_groups.push(j);
        let ub = buffer(
            "view",
            g::BufferUsages::UNIFORM,
            bytemuck::cast_slice(&uniform),
        );
        let bg = d.create_bind_group(&g::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[
                g::BindGroupEntry {
                    binding: 0,
                    resource: ub.as_entire_binding(),
                },
                g::BindGroupEntry {
                    binding: 1,
                    resource: g::BindingResource::TextureView(av),
                },
                g::BindGroupEntry {
                    binding: 2,
                    resource: g::BindingResource::Sampler(&sampler),
                },
                g::BindGroupEntry {
                    binding: 3,
                    resource: cam_ub.as_entire_binding(),
                },
            ],
        });
        groups.push(bg);
    }
    let color = texture2d(
        width,
        height,
        fmt,
        g::TextureUsages::RENDER_ATTACHMENT | g::TextureUsages::COPY_SRC,
    );
    let z = texture2d(
        width,
        height,
        depth_fmt,
        g::TextureUsages::RENDER_ATTACHMENT,
    );
    let cv = color.create_view(&Default::default());
    let zv = z.create_view(&Default::default());
    let row = (width * 4).next_multiple_of(256);
    let rb = d.create_buffer(&g::BufferDescriptor {
        label: None,
        size: row as u64 * height as u64,
        usage: g::BufferUsages::MAP_READ | g::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut logs = vec![];
    let mut selected = vec![];
    let mut actual = 0;
    for (fi, vp) in matrices.iter().enumerate() {
        let visible = &vis[fi];
        let save =
            sequence.is_none() || fi == 0 || fi == matrices.len() / 2 || fi == matrices.len() - 1;
        if fi > 0 {
            q.write_buffer(&cam_ub, 0, bytemuck::cast_slice(&vp.to_cols_array()));
        }
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: &cv,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Clear(g::Color::TRANSPARENT),
                        store: g::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &zv,
                    depth_ops: Some(g::Operations {
                        load: g::LoadOp::Clear(1.),
                        store: g::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&pipe);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), g::IndexFormat::Uint32);
            for mode in 0..3 {
                if mode != 0 {
                    if let Some(p) = if mode == 1 {
                        additive.as_ref()
                    } else {
                        premul.as_ref()
                    } {
                        pass.set_pipeline(p)
                    } else {
                        continue;
                    }
                }
                let mut prev = None;
                for ((draw, &j), _) in
                    draws
                        .iter()
                        .zip(draw_groups.iter())
                        .zip(visible)
                        .filter(|((d, _), v)| {
                            (if d.fx.premul {
                                2
                            } else if d.fx.additive {
                                1
                            } else {
                                0
                            }) == mode
                                && **v
                        })
                {
                    if j == usize::MAX {
                        continue;
                    }
                    if prev != Some(j) {
                        pass.set_bind_group(0, &groups[j], &[]);
                        prev = Some(j)
                    }
                    pass.draw_indexed(draw.range.clone(), 0, 0..1);
                }
            }
        }
        let submitted = visible.iter().filter(|v| **v).count();
        if sequence.is_some() {
            logs.push(serde_json::json!({"tick":fi,"submitted_draws":submitted,"culled_draws":draws.len()-submitted,"eye_unity":views[fi].map(|v|v.report(width,height)["eye_unity"].clone())}));
        }
        if !save {
            q.submit(Some(enc.finish()));
            continue;
        }
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            g::TexelCopyBufferInfo {
                buffer: &rb,
                layout: g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            color.size(),
        );
        q.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        rb.slice(..).map_async(g::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        d.poll(g::PollType::Wait).map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let mapping = rb.slice(..).get_mapped_range();
        let mut pixels = Vec::new();
        for r in mapping.chunks_exact(row as usize) {
            pixels.extend_from_slice(&r[..width as usize * 4]);
        }
        drop(mapping);
        rb.unmap();
        actual = pixels.chunks_exact(4).filter(|p| p[3] == 255).count();
        if actual == 0
            || (views[fi].is_none() && actual == width as usize * height as usize)
            || pixels
                .chunks_exact(4)
                .step_by(103)
                .all(|p| p == &pixels[..4])
        {
            return Err("empty or fully filled render".into());
        }
        let framefile = if sequence.is_some() {
            out.with_file_name(format!(
                "{}-tick-{fi:04}.png",
                out.file_stem()
                    .and_then(|v| v.to_str())
                    .ok_or("bad output stem")?
            ))
        } else {
            out.to_owned()
        };
        let f = File::create(&framefile).map_err(|e| e.to_string())?;
        let mut e = png::Encoder::new(BufWriter::new(f), width, height);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(&pixels)
            .map_err(|e| e.to_string())?;
        if sequence.is_some() {
            selected.push(serde_json::json!({"tick":fi,"png":framefile,"coverage_pixels":actual,"submitted_draws":submitted}))
        }
    }
    let visible = vis.last().unwrap();
    Ok(
        serde_json::json!({"submitted_frames":matrices.len(),"device_creations":1,"vertex_index_upload_count":1,"unique_asset_texture_uploads":cached.keys().filter(|t|t.is_some()).count(),"camera_uniform_updates":matrices.len(),"frame_statistics":logs,"sample_pngs":selected,"backend":format!("{:?}",info.backend),"adapter":info.name,"resolution":[width,height],"camera_mode":if views[0].is_some(){"perspective_source_player"}else{"orthographic_diagnostic"},"coverage_pixels":actual,"uv_sampled":draws.iter().any(|d|d.tex.is_some()),"texture_dimensions":if draws.len()==1&&draws[0].tex.is_some(){Some(sizes[0])}else{None},"draws":draws.len(),"submitted_draws":visible.iter().filter(|v|**v).count(),"skipped_outside_frustum":visible.iter().filter(|v|!**v).count(),"submitted_triangles":draws.iter().zip(visible).filter(|(_,vis)|**vis).map(|(d,_)|(d.range.end-d.range.start)/3).sum::<u32>(),"material_bind_groups":groups.len(),"bind_group_allocations_avoided":required.iter().filter(|v|**v).count()-groups.len(),"vertex_index_upload_bytes":mesh.v.len()*std::mem::size_of::<obj::Vertex>()+mesh.i.len()*4,"unique_albedo_upload_bytes":cached.values().map(|(_,wh)|u64::from(wh[0])*u64::from(wh[1])*4).sum::<u64>(),"additive_draws":draws.iter().filter(|d|d.fx.additive).count(),"cutout_draws":draws.iter().filter(|d|d.fx.cutoff>=0.).count(),"constant_emission_draws":draws.iter().filter(|d|d.fx.emission!=[0.;3]).count(),"unique_textures":cached.keys().filter(|t|t.is_some()).count(),"azimuth_deg":az}),
    )
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let input = PathBuf::from(
        args.next()
            .ok_or("Usage: lre_original_mesh mesh.obj output.png [texture.png or -] [azimuth]")?,
    );
    if input == Path::new("--first-person")
        || input == Path::new("--walk-frame")
        || input == Path::new("--walk-sequence")
    {
        let seq = input == Path::new("--walk-sequence");
        let walk = input == Path::new("--walk-frame") || seq;
        let manifest = PathBuf::from(args.next().ok_or("missing scene manifest")?);
        let profile = PathBuf::from(args.next().ok_or("missing camera profile")?);
        let wr = if walk {
            Some(PathBuf::from(args.next().ok_or("missing walk report")?))
        } else {
            None
        };
        let out = PathBuf::from(args.next().ok_or("missing output PNG")?);
        if !out
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        {
            return Err("expected output.png".into());
        }
        let v = if seq {
            std::ffi::OsString::from("0")
        } else {
            args.next()
                .ok_or("missing path fraction [0..1] / walk-frame index")?
        };
        let v = v.to_string_lossy();
        let w = args
            .next()
            .ok_or("missing width")?
            .to_string_lossy()
            .parse::<u32>()
            .map_err(|e| e.to_string())?;
        let h = args
            .next()
            .ok_or("missing height")?
            .to_string_lossy()
            .parse::<u32>()
            .map_err(|e| e.to_string())?;
        if !(128..=3840).contains(&w) || !(128..=2160).contains(&h) || args.next().is_some() {
            return Err("invalid size or arguments".into());
        }
        if seq {
            let cams = camera::sequence(&profile, wr.as_ref().unwrap())?;
            return scene::run(&manifest, &out, 0., true, None, w, h, Some(&cams));
        }
        let cam = if let Some(report) = wr {
            camera::from_walk(
                &profile,
                &report,
                v.parse::<usize>().map_err(|e| e.to_string())?,
            )?
        } else {
            camera::from_profile(&profile, v.parse::<f32>().map_err(|e| e.to_string())?)?
        };
        return scene::run(&manifest, &out, 0., true, Some(&cam), w, h, None);
    }
    if input == Path::new("--scene") || input == Path::new("--scene-materials") {
        let srcmat = input == Path::new("--scene-materials");
        let manifest = PathBuf::from(args.next().ok_or("missing scene manifest")?);
        let out = PathBuf::from(args.next().ok_or("missing output.png")?);
        if !out
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        {
            return Err("expected output.png".into());
        }
        let az = args
            .next()
            .map(|s| s.to_string_lossy().parse::<f32>())
            .transpose()
            .map_err(|e| e.to_string())?
            .unwrap_or(35.);
        if !az.is_finite() || args.next().is_some() {
            return Err("bad scene arguments".into());
        }
        return scene::run(&manifest, &out, az, srcmat, None, 768, 768, None);
    }
    let verified = if input == Path::new("--manifest") {
        Some(material::load(&PathBuf::from(
            args.next().ok_or("missing sample manifest")?,
        ))?)
    } else {
        None
    };
    let input = verified.as_ref().map(|v| v.mesh.clone()).unwrap_or(input);
    let out = PathBuf::from(args.next().ok_or("missing output.png")?);
    if input
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
        != Some("obj")
        || out
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
            != Some("png")
    {
        return Err("expected input.obj and output.png".into());
    }
    let tex = if let Some(v) = &verified {
        Some(v.texture.clone())
    } else {
        args.next()
            .map(PathBuf::from)
            .filter(|p| p != Path::new("-"))
    };
    if tex.as_deref() == Some(&out) {
        return Err("cannot overwrite texture".into());
    }
    let az = args
        .next()
        .and_then(|s| s.into_string().ok())
        .map(|s| s.parse::<f32>())
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(35.);
    if !az.is_finite() || args.next().is_some() {
        return Err("bad arguments".into());
    }
    let m = obj::parse(&std::fs::read_to_string(&input).map_err(|e| e.to_string())?)?;
    if verified
        .as_ref()
        .is_some_and(|v| v.pos != m.pos || v.triangles != m.i.len() / 3)
    {
        return Err("OBJ geometry counts mismatch original mesh".into());
    }
    if tex.is_some() && (!m.complete_uv || m.materials.len() > 1) {
        return Err("incomplete UV or multiple OBJ materials for one texture".into());
    }
    let draw = Draw {
        fx: Default::default(),
        range: 0..m.i.len() as u32,
        tex: tex.clone(),
        tint: verified.as_ref().map(|v| v.tint).unwrap_or([1.; 4]),
        st: verified
            .as_ref()
            .map(|v| v.scale_offset)
            .unwrap_or([1., 1., 0., 0.]),
        wh: verified.as_ref().map(|v| v.wh),
        flat_source: false,
    };
    let gpu = render(&m, &[draw], &out, 768, 768, az, None, None)?;
    let r = serde_json::json!({"mesh_file":input,"texture_file":tex,"frame":out,"source_positions":m.pos,"source_normals":m.normal_count,"source_uv":m.tex_count,"corner_vertices":m.v.len(),"triangles":m.i.len()/3,"degenerate_triangles":m.zero,"bounds":[m.bounds[0].to_array(),m.bounds[1].to_array()],"groups":m.groups,"materials":m.materials,"gpu":gpu,"unity_provenance":verified.as_ref().map(|x|&x.provenance),"scope":"Source mesh in OBJ object space; default diagnostic orthographic camera, neutral illumination, no Unity shader or scene transform parity claimed."});
    let text = serde_json::to_string_pretty(&r).unwrap();
    std::fs::write(out.with_extension("json"), &text).map_err(|e| e.to_string())?;
    println!("{text}");
    Ok(())
}
pub fn cli_main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}

#[cfg(feature = "live-client")]
mod arm_fixture;
#[cfg(feature = "live-client")]
mod client_graphics;
#[cfg(feature = "live-client")]
mod client_ui;
#[cfg(feature = "live-client")]
mod terminal_index;
#[cfg(feature = "live-client")]
pub mod client_window;
#[cfg(feature = "live-client")]
pub mod voice_scene;
#[cfg(feature = "live-client")]
mod client_media;
#[cfg(feature = "live-client")]
mod terminal_source_media;
#[cfg(feature = "live-client")]
mod media_device;
#[cfg(feature = "live-client")]
mod user_media;
#[cfg(feature = "live-client")]
mod crew_curve;
#[cfg(feature = "live-client")]
mod inventory_hud;
#[cfg(feature = "live-client")]
mod posed_arms;
#[cfg(feature = "live-client")]
mod source_lights;
#[cfg(feature = "live-client")]
mod spot_shadow;
#[cfg(feature = "live-client")]
mod visor_surface;

#[cfg(feature = "live-client")]
mod hud_gpu;

#[cfg(feature = "live-client")]
mod player_screen;
#[cfg(feature="live-client")]
mod native_clear;

#[cfg(feature = "live-client")]
mod torch;

#[cfg(feature = "live-client")]
mod sponge;

#[cfg(feature = "live-client")]
mod moon_intro;

#[cfg(any(test, feature = "live-client"))]
mod departure_view;

#[cfg(feature = "live-client")]
mod source_sky;

#[cfg(feature = "live-client")]
mod exterior_camera_mask;

// Original source tone implementation deliberately not included in public tree.

#[cfg(any(test, feature = "live-client"))]
mod source_sun_clock;

pub mod factory_gpu;
pub mod crawler_gpu;
