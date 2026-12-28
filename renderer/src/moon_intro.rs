//! Source controller clip projection for the Experimentation arrival's planet-description phase.
//! Layout/stencil mask and atlas data are original; the WGPU SDF material is a bounded presentation.
use crate::load_png;
use bytemuck::{Pod, Zeroable};
use lre_original_menu::{hud_tmp::SourceTmp, visor_hud::authored_quads};
use serde_json::{Value, json};
use std::path::{Component, Path};
use wgpu as g;
type R<T> = Result<T, String>;
const N: u64 = 8192;
struct Track {
    transform: String,
    property: String,
    first_value: f64,
    keys: Vec<[f64; 5]>,
}
impl Track {
    fn sample(&self, t: f64) -> f64 {
        let i = self.keys.partition_point(|k| k[0] <= t);
        if i == 0 {
            return self.first_value;
        }
        let [at, a, b, c, d] = self.keys[i - 1];
        if i == self.keys.len() {
            return d;
        }
        let dt = t - at;
        ((a * dt + b) * dt + c) * dt + d
    }
}
struct Clip {
    length: f64,
    tracks: Vec<Track>,
}
impl Clip {
    fn parse(v: &Value) -> R<Self> {
        fn number(v: &Value) -> R<f64> {
            v.as_f64()
                .filter(|x| x.is_finite())
                .ok_or("bad source clip scalar".into())
        }
        let tracks = v["tracks"]
            .as_array()
            .ok_or("source clip tracks")?
            .iter()
            .map(|m| {
                let tr = m["transform"].as_str().ok_or("source clip transform")?;
                let p = m["property"].as_str().ok_or("source clip property")?;
                let rows = m["keys"].as_array().ok_or("source clip key table")?;
                let keys = rows
                    .iter()
                    .map(|row| {
                        if row.as_array().is_none_or(|a| a.len() != 5) {
                            return Err("bad source coefficient tuple".into());
                        }
                        Ok([
                            number(&row[0])?,
                            number(&row[1])?,
                            number(&row[2])?,
                            number(&row[3])?,
                            number(&row[4])?,
                        ])
                    })
                    .collect::<R<Vec<_>>>()?;
                if keys.windows(2).any(|p| p[0][0] >= p[1][0]) {
                    return Err("nonmonotone native keys".into());
                }
                Ok(Track {
                    transform: tr.into(),
                    property: p.into(),
                    first_value: number(&m["first_value"])?,
                    keys,
                })
            })
            .collect::<R<Vec<_>>>()?;
        Ok(Self {
            length: number(&v["length"])?,
            tracks,
        })
    }

    fn get(&self, tf: &str, p: &str, t: f64) -> R<f64> {
        let mut m = self
            .tracks
            .iter()
            .filter(|x| x.transform == tf && x.property == p);
        let v = m
            .next()
            .ok_or("missing source clip channel")?
            .sample(t.clamp(0., self.length));
        if m.next().is_some() || !v.is_finite() {
            return Err("duplicate or invalid source clip channel".into());
        }
        Ok(v)
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vert {
    clip: [f32; 3],
    uv: [f32; 2],
    alpha: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    edges: [[f32; 4]; 4],
    face: [f32; 4],
    underlay: [f32; 4],
    dist: [f32; 4],
    options: [f32; 4],
}
pub(super) struct Intro {
    stock: Value,
    clip: Clip,
    hidden: Clip,
    tmp: SourceTmp,
    atlas: String,
    groups: [g::BindGroup; 4],
    ub: [g::Buffer; 4],
    ornament_uv: [f32; 4],
    ornament_padding: [f32; 4],
    pipe: g::RenderPipeline,
    vb: g::Buffer,
    ib: g::Buffer,
    each: [std::ops::Range<u32>; 4],
    last: Option<([u32; 2], [u64; 6], bool)>,
    pub elapsed: Option<f32>,
    pub diagnostic_show: bool,
    pub glyphs: [usize; 2],
    pub active: bool,
    pub site_active: bool,
    pub mask_height: f64,
    pub rendered_stacks: u64,
}
impl Intro {
    pub(super) fn load(
        root: &Path,
        d: &g::Device,
        queue: &g::Queue,
        fmt: g::TextureFormat,
    ) -> R<Self> {
        let rd = |p: &Path| -> R<Value> {
            serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        };
        let source = rd(&root.join("renderer/private-output/moon-intro-source.json"))?;
        if source["schema"] != 1
            || source["source_animator"] != "level3:4548"
            || source["controller"] != "sharedassets3.assets:1872"
            || source["source_trigger"] != "introAnimation"
            || source["source_mask"] != "level3:7111"
            || source["default_state"] != 0
            || source["states"][0]["on_trigger"] != 2
            || source["states"][0]["clip"] != 1395
            || source["states"][2]["clip"] != 1394
            || source["states"][2]["loop"] != false
            || source["states"][2]["speed"] != 1.0
        {
            return Err("unmatched original intro controller state machine".into());
        }
        let clip = Clip::parse(&source["clips"]["1394"])?;
        let hidden = Clip::parse(&source["clips"]["1395"])?;
        if clip.length != 8.25
            || clip.tracks.len() != 12
            || hidden.tracks.len() != 12
            || clip.get("level3:5757", "active", 0.)? != 1.
            || clip.get("level3:5757", "active", 5.2)? != 0.
            || clip.get("level3:5840", "active", 6.)? != 1.
        {
            return Err("missing original intro active-window transitions".into());
        }
        let tmp_dir = root.join("menu/private/hud-tmp");
        let tmp = SourceTmp::load(&tmp_dir)?;
        let mut stock = source["layout"].clone();
        if let Some(site) = tmp.site_layout() {
            if site["site"] != "level3:5840" || site["level_asset"] != "sharedassets3.assets:34528"
            {
                return Err("wrong original Site layout or source item".into());
            }
            let src = site["hud"]["nodes"]
                .as_array()
                .ok_or("missing source Site labels")?;
            if src.len() != 2 || tmp.experimentation().risk_level.as_deref().is_none() {
                return Err("incomplete original Site dataset".into());
            }
            stock["hud"]["nodes"]
                .as_array_mut()
                .ok_or("missing original intro target tree")?
                .extend(src.iter().cloned());
        }
        if tmp.experimentation().source != "sharedassets3.assets:34528" {
            return Err("HUD memo not original Experimentation".into());
        }
        let meta = rd(&tmp_dir.join("metadata.json"))?;
        let page = &meta["fonts"]["sharedassets3.assets:34504"]["pages"][0];
        let atlas = page["file"]
            .as_str()
            .ok_or("no original 3270-HUDIngame atlas")?;
        if page["source"] != "sharedassets3.assets:300"
            || !atlas.starts_with("atlases/")
            || !Path::new(atlas)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err("wrong original celestial SDF atlas".into());
        }
        let (w, h, bytes) = load_png(&tmp_dir.join(atlas))?;
        if [w, h] != [1024, 1024] {
            return Err("unexpected native intro atlas shape".into());
        }
        let texture = d.create_texture(&g::TextureDescriptor {
            label: Some("native celestial SDF atlas :300"),
            size: g::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Rgba8Unorm,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            texture.size(),
        );
        let img = texture.create_view(&Default::default());
        let meta = &source["ornament"];
        let wa = 224u32;
        let (lw, lh, line_bytes) =
            load_png(&root.join("renderer/private-output/moon-intro-source-Line.png"))?;
        if [lw, lh] != [wa, wa]
            || meta["sprite"] != "sharedassets3.assets:2044"
            || meta["texture"] != "sharedassets1.assets:602"
        {
            return Err("only original source Line sprite supported".into());
        }
        let mut r = [0.; 4];
        for (i, x) in r.iter_mut().enumerate() {
            *x = meta["uv_rect_pixels"][i]
                .as_f64()
                .ok_or("source Line trim")? as f32;
        }
        let [x, y, a, b] = r;
        let ornament_uv = [x / 224., y / 224., (x + a) / 224., (y + b) / 224.];
        let ornament_padding = [x, y, (224. - x - a).max(0.), (224. - y - b).max(0.)];
        let line = d.create_texture(&g::TextureDescriptor {
            label: Some("scene cyan Line sprite backing :602"),
            size: g::Extent3d {
                width: wa,
                height: wa,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Rgba8UnormSrgb,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            line.as_image_copy(),
            &line_bytes,
            g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(wa * 4),
                rows_per_image: Some(wa),
            },
            line.size(),
        );
        let line_view = line.create_view(&Default::default());

        let samp = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let buffer = |label, size, usage| {
            d.create_buffer(&g::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | g::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let ub = std::array::from_fn(|_| {
            buffer(
                "source celestial text mask/material",
                std::mem::size_of::<Uniform>() as u64,
                g::BufferUsages::UNIFORM,
            )
        });
        let layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("source celestial TMP"),
            entries: &[
                g::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: g::ShaderStages::FRAGMENT,
                    ty: g::BindingType::Texture {
                        sample_type: g::TextureSampleType::Float { filterable: true },
                        view_dimension: g::TextureViewDimension::D2,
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
        let groups = std::array::from_fn(|i| {
            d.create_bind_group(&g::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(if i < 2 {
                            &img
                        } else {
                            &line_view
                        }),
                    },
                    g::BindGroupEntry {
                        binding: 1,
                        resource: g::BindingResource::Sampler(&samp),
                    },
                    g::BindGroupEntry {
                        binding: 2,
                        resource: ub[i].as_entire_binding(),
                    },
                ],
            })
        });
        let shader = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("celestial source TMP stock face/underlay and clip rectangle"),
            source: g::ShaderSource::Wgsl(include_str!("moon_intro.wgsl").into()),
        });
        let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32];
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("original planet intro HUD"),
            layout: Some(&pl),
            vertex: g::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[g::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vert>() as u64,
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
                    blend: Some(g::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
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
        let vb = buffer(
            "actual TMP glyphs",
            N * std::mem::size_of::<Vert>() as u64,
            g::BufferUsages::VERTEX,
        );
        let ib = buffer("original TMP quad indices", N * 6, g::BufferUsages::INDEX);
        Ok(Self {
            stock,
            clip,
            hidden,
            tmp,
            atlas: atlas.to_string(),
            groups,
            ub,
            pipe,
            vb,
            ib,
            each: std::array::from_fn(|_| 0..0),
            ornament_uv,
            ornament_padding,
            last: None,
            elapsed: None,
            diagnostic_show: true,
            glyphs: [0, 0],
            active: false,
            site_active: false,
            mask_height: 0.,
            rendered_stacks: 0,
        })
    }
    fn write_geometry(&mut self, display: [u32; 2], queue: &g::Queue) -> R<()> {
        let c = if self.elapsed.is_some() {
            &self.clip
        } else {
            &self.hidden
        };
        let t = self.elapsed.unwrap_or(0.) as f64;
        let prop = |tf, p| c.get(tf, p, t);
        let description = prop("level3:5757", "active")? > 0.5;
        let site = prop("level3:5840", "active")? > 0.5 && self.tmp.site_layout().is_some();
        if description && site {
            return Err("unexpected overlapping original intro panels".into());
        }
        self.site_active = site;
        self.active = description || site;
        self.mask_height = prop("level3:5741", "height")?;
        if !self.active {
            return Ok(());
        }
        let y = prop("level3:5741", "anchor_y")?;
        let line_xy = [
            prop("level3:6002", "scale_y")?,
            prop("level3:6002", "anchor_y")?,
            prop("level3:6231", "scale_y")?,
            prop("level3:6231", "anchor_y")?,
        ];
        let key = (
            display,
            [
                self.mask_height,
                y,
                line_xy[0],
                line_xy[1],
                line_xy[2],
                line_xy[3],
            ]
            .map(f64::to_bits),
            site,
        );
        if self.last == Some(key) {
            return Ok(());
        }
        let mut tree = self.stock.clone();
        for n in tree["hud"]["nodes"]
            .as_array_mut()
            .ok_or("original intro typed leaves missing")?
        {
            for parent in n["root_to_leaf"]
                .as_array_mut()
                .ok_or("original intro transform missing")?
            {
                match parent["transform"]["id"].as_str() {
                    Some("level3:5757") => parent["active"] = description.into(),
                    Some("level3:5840") => parent["active"] = site.into(),
                    Some("level3:5741") => {
                        parent["transform"]["m_SizeDelta"]["y"] = self.mask_height.into();
                        parent["transform"]["m_AnchoredPosition"]["y"] = y.into();
                    }
                    Some("level3:6002") => {
                        parent["transform"]["m_LocalScale"]["y"] = line_xy[0].into();
                        parent["transform"]["m_AnchoredPosition"]["y"] = line_xy[1].into();
                    }
                    Some("level3:6231") => {
                        parent["transform"]["m_LocalScale"]["y"] = line_xy[2].into();
                        parent["transform"]["m_AnchoredPosition"]["y"] = line_xy[3].into();
                    }
                    _ => {}
                }
            }
        }
        let quads = authored_quads(&tree, display)?;
        let mask = quads
            .iter()
            .find(|q| q.component == "level3:7112")
            .ok_or("missing projected source mask")?;
        let top = |p: [f64; 2]| [p[0], display[1] as f64 - p[1]];
        // Y-down viewport versus Y-up original Canvas: inward is now edge-right.
        let edges = std::array::from_fn(|i| {
            let a = top(mask.pixels[i]);
            let b = top(mask.pixels[(i + 1) % 4]);
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            [dy as f32, -dx as f32, (dx * a[1] - dy * a[0]) as f32, 0.]
        });
        let name = self.tmp.experimentation();
        let edges = if site { [[0., 0., 1., 0.]; 4] } else { edges };
        let texts = if site {
            [
                ("level3:6690", None),
                (
                    "level3:6696",
                    Some(
                        name.risk_level
                            .as_deref()
                            .ok_or("missing original moon hazard level")?,
                    ),
                ),
            ]
        } else {
            [
                ("level3:6689", Some(name.header.as_str())),
                ("level3:6695", Some(name.summary.as_str())),
            ]
        };
        let line_ids = if site {
            ["level3:7205", "level3:7102"]
        } else {
            ["level3:7323", "level3:7542"]
        };
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (i, (id, text)) in texts.into_iter().enumerate() {
            let q = quads
                .iter()
                .find(|q| q.component == id)
                .ok_or("projected celestial labels missing")?;
            let r = self.tmp.run_for_quad(q, display, text)?;
            if r.batches.len() != 1 || !r.substitutions.is_empty() || !q.initial_visible {
                return Err("unverified introduction font/visibility".into());
            }
            let b = &r.batches[0];
            self.glyphs[i] = r.glyph_count;
            if b.atlas.file.as_deref() != Some(&self.atlas)
                || b.font != "sharedassets3.assets:34504"
                || !b.sdf.underlay_on
            {
                return Err("wrong original introduction TMP material".into());
            }
            let a = q.inherited_alpha as f32;
            let base = vertices.len() as u16;
            vertices.extend(b.vertices.iter().map(|x| Vert {
                clip: x.clip_xyw,
                uv: x.uv,
                alpha: a,
            }));
            let lo = indices.len() as u32;
            indices.extend(b.indices.iter().map(|x| x + base));
            self.each[i] = lo..indices.len() as u32;
            let mut face = std::array::from_fn(|i| f32::from(r.color[i]) / 255. * b.sdf.face[i]);
            for c in &mut face[..3] {
                *c = super::source_lights::linear(*c);
            }
            let threshold =
                0.5 - (b.sdf.face_dilate + b.sdf.weight_normal * 0.25) * b.sdf.ratios[0] * 0.5;
            let shadow = threshold - b.sdf.underlay_dilate * b.sdf.ratios[2] * 0.5;
            let [dx, dy] = b.sdf.underlay_offset;
            let px = b.sdf.ratios[2] * b.sdf.gradient_scale;
            let dist = [
                threshold,
                shadow,
                -dx * px / b.atlas.size[0] as f32,
                dy * px / b.atlas.size[1] as f32,
            ];
            queue.write_buffer(
                &self.ub[i],
                0,
                bytemuck::bytes_of(&Uniform {
                    edges,
                    face,
                    underlay: b.sdf.underlay,
                    dist,
                    options: [0.; 4],
                }),
            );
        }
        for (i, id) in line_ids.into_iter().enumerate() {
            use lre_original_menu::hud_sprite::{Shape, SpriteImage, mesh_for_quad};
            let q = quads
                .iter()
                .find(|q| q.component == id)
                .ok_or("source animated Line missing")?;
            if !q.initial_visible || q.sprite.as_deref() != Some("sharedassets3.assets:2044") {
                return Err("mismatched source ornamental Image".into());
            }
            let authored = tree["hud"]["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["source_component"]["id"] == id)
                .unwrap()["root_to_leaf"]
                .as_array()
                .unwrap()
                .last()
                .unwrap()["transform"]
                .clone();
            let vec = |k: &str| -> R<[f32; 2]> {
                Ok([
                    authored[k]["x"].as_f64().ok_or("no original line rect")? as f32,
                    authored[k]["y"].as_f64().ok_or("no original line rect")? as f32,
                ])
            };
            let mesh = mesh_for_quad(
                q,
                display,
                SpriteImage {
                    size: vec("m_SizeDelta")?,
                    pivot: vec("m_Pivot")?,
                    sprite_size: [224.; 2],
                    padding: self.ornament_padding,
                    border: [0.; 4],
                    outer_uv: self.ornament_uv,
                    inner_uv: self.ornament_uv,
                    multiplied_pixels_per_unit: 1.,
                    preserve_aspect: false,
                    fill_center: true,
                    shape: Shape::Simple,
                    origin: 0,
                    clockwise: true,
                    fill: 1.,
                },
                None,
            )?;
            let base = vertices.len() as u16;
            let lo = indices.len() as u32;
            vertices.extend(mesh.vertices.iter().map(|x| Vert {
                clip: x.clip_xyw,
                uv: x.uv,
                alpha: q.inherited_alpha as f32,
            }));
            indices.extend(mesh.indices.iter().map(|x| x + base));
            self.each[i + 2] = lo..indices.len() as u32;
            let col = &q.fields["m_Color"];
            let mut face = [0.; 4];
            for (j, key) in ["r", "g", "b", "a"].into_iter().enumerate() {
                let v = col[key].as_f64().ok_or("no original cyan tint")? as f32;
                face[j] = if j < 3 {
                    super::source_lights::linear(v)
                } else {
                    v
                };
            }
            queue.write_buffer(
                &self.ub[i + 2],
                0,
                bytemuck::bytes_of(&Uniform {
                    edges: [[0., 0., 1., 0.]; 4],
                    face,
                    underlay: [0.; 4],
                    dist: [0.; 4],
                    options: [1., 0., 0., 0.],
                }),
            );
        }
        if vertices.len() as u64 > N || indices.len() as u64 > N * 3 {
            return Err("source glyph mesh exceeds capacity".into());
        }
        if indices.len() % 2 != 0 {
            return Err("expected original quad indices multiply by six".into());
        }
        queue.write_buffer(&self.vb, 0, bytemuck::cast_slice(&vertices));
        queue.write_buffer(&self.ib, 0, bytemuck::cast_slice(&indices));
        self.last = Some(key);
        Ok(())
    }
    pub(super) fn draw(
        &mut self,
        dst: &g::TextureView,
        enc: &mut g::CommandEncoder,
        queue: &g::Queue,
        display: [u32; 2],
    ) -> R<()> {
        self.write_geometry(display, queue)?;
        if !self.active || !self.diagnostic_show {
            return Ok(());
        }
        let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("actual moon arrival celestial text"),
            color_attachments: &[Some(g::RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: g::Operations {
                    load: g::LoadOp::Load,
                    store: g::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        p.set_pipeline(&self.pipe);
        p.set_vertex_buffer(0, self.vb.slice(..));
        p.set_index_buffer(self.ib.slice(..), g::IndexFormat::Uint16);
        for i in [2, 3, 0, 1] {
            p.set_bind_group(0, &self.groups[i], &[]);
            p.draw_indexed(self.each[i].clone(), 0, 0..1);
        }
        self.rendered_stacks += 1;
        Ok(())
    }
    pub(super) fn report(&self) -> Value {
        json!({"controller":"sharedassets3.assets:1872","animator":"level3:4548","trigger":"introAnimation","clip":if self.elapsed.is_some(){"sharedassets3.assets:1394"}else{"sharedassets3.assets:1395"},"mission_elapsed":self.elapsed,"active":self.active,"authored_clip_height":self.mask_height,"original_mask":"level3:7111","actual_glyph_counts":self.glyphs,"original_level":self.tmp.experimentation().source,"authored_components":if self.site_active{["level3:6690","level3:6696","level3:7205","level3:7102"]}else{["level3:6689","level3:6695","level3:7323","level3:7542"]},"original_site_active":self.site_active,"site_risk":if self.site_active{self.tmp.experimentation().risk_level.as_deref()}else{None},"ornament_source":"sharedassets3.assets:2044","atlas":"sharedassets3.assets:300","presented_native_description_passes":self.rendered_stacks,"scope":"Original two-track celestial and Site risk cards, actual source rect animation and hidden mask; bounded WGSL TMP face and underlay. No sound or exact TMP fragment shading."})
    }
}
