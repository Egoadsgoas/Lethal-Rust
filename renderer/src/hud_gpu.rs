//! Crisp original UGUI sprite pass emitted after the source 3D world/visor.
use lre_original_menu::{
    hud_sprite::{SourceSprites, mesh_for_quad},
    visor_hud::{HudQuad, authored_quads},
};
use serde_json::{Value, json};
use super::inventory_hud::ItemIcon;
use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Component, Path},
};
use wgpu as g;
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct V {
    clip: [f32; 3],
    uv: [f32; 2],
    tint: [f32; 4],
    sdf: [f32; 2],
}
struct Piece {
    role: String,
    texture: String,
    range: Range<u32>,
}

/// Project each bar inside its own tilted slot frame. Interpolate the
/// homogeneous clip coordinates, as for the existing inventory sprites.
fn add_charge_bar(
    frame: &HudQuad, display: [u32; 2], charge: f32,
    vertices: &mut Vec<V>, indices: &mut Vec<u16>,
) -> Result<(), String> {
    if !charge.is_finite() || !(0.0..=1.0).contains(&charge) || display.contains(&0) {
        return Err("invalid inventory charge or display dimensions".into());
    }
    let corners: [[f64; 3]; 4] = std::array::from_fn(|i| {
        let [x, y] = frame.pixels[i];
        let w = frame.camera_depths_m[i];
        [(2. * x / f64::from(display[0]) - 1.) * w,
         (2. * y / f64::from(display[1]) - 1.) * w, w]
    });
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let mut rect = |left, bottom, right, top, tint| {
        let start = vertices.len() as u16;
        for (u, v) in [(left, bottom), (right, bottom), (right, top), (left, top)] {
            let clip = std::array::from_fn(|axis| {
                let [bl, br, tr, tl] = corners.map(|c| c[axis]);
                mix(mix(bl, br, u), mix(tl, tr, u), v) as f32
            });
            vertices.push(V { clip, uv: [0.; 2], tint, sdf: [-1., 0.] });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|n| start + n));
    };
    // An exhausted item retains its dark track. Empty slots have no track.
    rect(0.115, 0.056, 0.885, 0.156, [0.006, 0.009, 0.012, 0.93]);
    if charge > 0. {
        let tint = if charge <= 0.15 {
            [1., 0.08, 0.035, 1.]
        } else if charge <= 0.4 {
            [1., 0.55, 0.07, 1.]
        } else {
            [0.23, 0.96, 0.64, 1.]
        };
        rect(0.13, 0.074, 0.13 + 0.74 * f64::from(charge), 0.138, tint);
    }
    Ok(())
}

pub(super) struct Hud {
    source: Value,
    sprites: SourceSprites,
    groups: BTreeMap<String, g::BindGroup>,
    pipe: g::RenderPipeline,
    vb: g::Buffer,
    ib: g::Buffer,
    pieces: Vec<Piece>,
    last: Option<([u32; 2], Option<u32>, bool, i32, u16, Option<u8>, Option<u32>, i32, Option<u8>, [Option<u32>; 4], [Option<&'static str>;5])>,
    item_sources:[Option<&'static str>;5],
    extra: Option<super::inventory_hud::Extras>,
    pub slot50: bool,
    pub normal_mask:u8,
    pub pro_mask:u8,
    pub apparatus_slot:Option<u8>,
    pub qa_hide_normal_icons:bool,
    pub weight_lb: i32,
    pub weight_kg_tenths: i32,
    pub active_slot: Option<u8>,
    // Authoritative current player meter; None preserves authored standalone preview.
    stamina: Option<f32>,
    pub charge: Option<f32>,
    pub slot_charges: [Option<f32>; 4],
    pub mask: u8,
    pub draws: usize,
    pub rebuilds: u64,
}
impl Hud {
    pub(super) fn has_pro(&self)->bool{self.groups.contains_key("inventory:ProFlashlightIcon")}
    pub fn bind_items(&mut self,ids:[Option<u64>;5],sources:[Option<&'static str>;5]){
        self.item_sources=std::array::from_fn(|i|ids[i].and(sources[i]));
        self.normal_mask=ids[..4].iter().enumerate().fold(0u8,|mask,(i,id)|mask|(u8::from(id.is_some())<<i));
        self.slot50=ids[4].is_some();
        self.pro_mask=self.item_sources.iter().enumerate().fold(0,|mask,(i,source)|mask|(u8::from(source.and_then(ItemIcon::for_source)==Some(ItemIcon::ProFlashlight))<<i));
        self.apparatus_slot=self.item_sources[..4].iter().position(|source|source.and_then(ItemIcon::for_source)==Some(ItemIcon::Apparatus)).map(|i|i as u8);
    }
    pub fn load(
        root: &Path,
        d: &g::Device,
        queue: &g::Queue,
        fmt: g::TextureFormat,
        use_items: bool,
    ) -> Result<Self, String> {
        let source: Value = serde_json::from_slice(
            &std::fs::read(root.join("assets/original-visor-hud-fixture/manifest.json"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let dir = root.join("menu/private/hud-sprites");
        let sprites = SourceSprites::load(&dir)?;
        let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("original UI sprite"),source:g::ShaderSource::Wgsl(r#"
@group(0) @binding(0) var tex:texture_2d<f32>;@group(0) @binding(1)var sm:sampler;
struct O{@builtin(position) pos:vec4<f32>,@location(0) uv:vec2<f32>,@location(1) tint:vec4<f32>,@location(2) sdf:vec2<f32>};
@vertex fn vs(@location(0)c:vec3<f32>,@location(1)uv:vec2<f32>,@location(2)t:vec4<f32>,@location(3) sdf:vec2<f32>)->O{var o:O;o.pos=vec4<f32>(c.xy,0.,c.z);o.uv=vec2<f32>(uv.x,1.-uv.y);o.tint=t;o.sdf=sdf;return o;}
@fragment fn fs(i:O)->@location(0) vec4<f32>{let texel=textureSample(tex,sm,i.uv);let w=max(.00001,fwidth(texel.a)*.5);if i.sdf.x<0.{return i.tint;}if i.sdf.x>0.{let a=smoothstep(i.sdf.y-w,i.sdf.y+w,texel.a);return vec4<f32>(i.tint.rgb,i.tint.a*a);}return texel*i.tint;}
"#.into())});
        let att = g::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x4,3=>Float32x2];
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("original Canvas 5526 sprite layer"),
            layout: None,
            vertex: g::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[g::VertexBufferLayout {
                    array_stride: std::mem::size_of::<V>() as u64,
                    step_mode: g::VertexStepMode::Vertex,
                    attributes: &att,
                }],
            },
            fragment: Some(g::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(g::ColorTargetState {
                    format: fmt,
                    blend: Some(g::BlendState::ALPHA_BLENDING),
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
        let layout = pipe.get_bind_group_layout(0);
        let smp = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let mut groups = BTreeMap::new();
        let extra = if use_items {
            Some(super::inventory_hud::Extras::load(root, &source)?)
        } else {
            None
        };
        let mut paths = BTreeMap::new();
        for q in authored_quads(&source, [1280, 720])? {
            if q.sprite.is_some() {
                let k = sprites.texture(&q)?;
                if !k.starts_with("textures/")
                    || !Path::new(k)
                        .components()
                        .all(|c| matches!(c, Component::Normal(_)))
                {
                    return Err("invalid source HUD file".into());
                }
                paths.insert(k.to_string(), dir.join(k));
            }
        }
        if let Some(e) = &extra {
            paths.insert(
                "inventory:TinyFlashlightIcon".into(),
                root.join("assets/flashlight-hud-fixture/normal-item-icon-original.png"),
            );
            if e.pro_icon.is_some(){paths.insert("inventory:ProFlashlightIcon".into(),root.join("assets/pro-flashlight-fixture/hud-icon-original.png"));}
            if e.apparatus_icon.is_some(){paths.insert("inventory:ApparatusIcon".into(),root.join("assets/private-factory-fixtures/seed139-apparatus/apparatus-icon.png"));}
            if !e.atlas.starts_with("atlases/")
                || !Path::new(&e.atlas)
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
            {
                return Err("invalid original font atlas".into());
            }
            paths.insert(
                "inventory:weight-atlas".into(),
                root.join("menu/private/hud-tmp").join(&e.atlas),
            );
        }
        for (k, path) in paths {
            let k = k.as_str();
            let (w, h, bytes) = super::load_png(&path)?;
            let dim = g::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            };
            let t = d.create_texture(&g::TextureDescriptor {
                label: Some(k),
                size: dim,
                mip_level_count: 1,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: g::TextureFormat::Rgba8UnormSrgb,
                usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                t.as_image_copy(),
                &bytes,
                g::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
                dim,
            );
            let view = t.create_view(&Default::default());
            let bg = d.create_bind_group(&g::BindGroupDescriptor {
                label: Some(k),
                layout: &layout,
                entries: &[
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(&view),
                    },
                    g::BindGroupEntry {
                        binding: 1,
                        resource: g::BindingResource::Sampler(&smp),
                    },
                ],
            });
            groups.insert(k.to_owned(), bg);
        }
        const BASE:[&str;6]=["textures/sharedassets3_assets_319.png","textures/sharedassets3_assets_432.png","textures/sharedassets3_assets_490.png","textures/sharedassets3_assets_491.png","textures/sharedassets3_assets_566.png","textures/sharedassets3_assets_754.png"];
        let pro=extra.as_ref().is_some_and(|e|e.pro_icon.is_some());let apparatus=extra.as_ref().is_some_and(|e|e.apparatus_icon.is_some());
        if !BASE.iter().all(|k|groups.contains_key(*k)) || groups.contains_key("inventory:weight-atlas")!=extra.is_some() || groups.contains_key("inventory:TinyFlashlightIcon")!=extra.is_some() || groups.contains_key("inventory:ProFlashlightIcon")!=pro || groups.contains_key("inventory:ApparatusIcon")!=apparatus || groups.len()!=6+2*usize::from(extra.is_some())+usize::from(pro)+usize::from(apparatus) {
            return Err("missing original HUD textures".into());
        }
        let buf = |n, u| {
            d.create_buffer(&g::BufferDescriptor {
                label: None,
                size: n,
                usage: u | g::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Ok(Self {
            source,
            extra,
            slot50: false,
            item_sources:[None;5], apparatus_slot:None, normal_mask:0,pro_mask:0, qa_hide_normal_icons:false,
            weight_lb: 0,
            weight_kg_tenths: 0,
            active_slot: None,
            stamina: None,
            sprites,
            groups,
            pipe,
            vb: buf(
                512 * std::mem::size_of::<V>() as u64,
                g::BufferUsages::VERTEX,
            ),
            ib: buf(2048, g::BufferUsages::INDEX),
            pieces: vec![],
            last: None,
            charge: None,
            slot_charges: [None; 4],
            mask: 127,
            draws: 0,
            rebuilds: 0,
        })
    }
    /// Bind from the existing local gameplay state; never integrate elapsed time in HUD.
    pub fn bind_stamina(&mut self, meter: f32) -> Result<(), String> {
        if !meter.is_finite() || !(0.0..=1.0).contains(&meter) {
            return Err("invalid physical player stamina".into());
        }
        self.stamina = Some(meter);
        Ok(())
    }
    fn rebuild(&mut self, display: [u32; 2], queue: &g::Queue) -> Result<(), String> {
        let key = (
            display,
            self.charge.map(f32::to_bits),
            self.slot50,
            self.weight_lb, u16::from(self.normal_mask)|(u16::from(self.pro_mask)<<8),self.apparatus_slot, self.stamina.map(f32::to_bits),self.weight_kg_tenths,self.active_slot,
            self.slot_charges.map(|c| c.map(f32::to_bits)),self.item_sources,
        );
        if self.last == Some(key) {
            return Ok(());
        }
        self.pieces.clear();
        let mut vertices = vec![];
        let mut indices = vec![];
        for q in authored_quads(&self.source, display)? {
            if q.sprite.is_none() || !q.initial_visible {
                continue;
            }
            if q.role.starts_with("battery") && self.charge.is_none() {
                continue;
            }
            let img = self.sprites.image(&q)?;
            let m = mesh_for_quad(
                &q,
                display,
                img,
                if q.role == "sprint" {
                    // PlayerControllerB directly assigns its meter as Image.fillAmount.
                    self.stamina
                } else if q.role == "batteryMeter" {
                    self.charge.map(|c| c / 1.3)
                } else {
                    None
                },
            )?;
            if m.indices.is_empty() { continue; }
            let color = &q.fields["m_Color"];
            let mut tint = [0.; 4];
            for (i, k) in ["r", "g", "b", "a"].iter().enumerate() {
                tint[i] = color[k].as_f64().ok_or("source image color")? as f32;
            }
            tint[3] *= q.inherited_alpha as f32;
            if self.active_slot.is_some_and(|slot|slot<4 && q.role==format!("inventory{slot}")) {
                tint[0]=1.;tint[1]=0.64;tint[2]=0.22;
                tint[3]=tint[3].max(0.85);
            }
            let b = vertices.len() as u16;
            let start = indices.len() as u32;
            for v in m.vertices {
                vertices.push(V {
                    clip: v.clip_xyw,
                    uv: v.uv,
                    tint,
                    sdf: [0., 0.],
                });
            }
            indices.extend(m.indices.iter().map(|v| b + v));
            self.pieces.push(Piece {
                role: q.role.clone(),
                texture: self.sprites.texture(&q)?.into(),
                range: start..indices.len() as u32,
            });
        }
        if let Some(extra) = &self.extra {
            let main = authored_quads(&self.source, display)?;
            let slots = main
                .iter()
                .find(|q| q.role == "inventory0")
                .ok_or("no original frame")?;
            for q in authored_quads(&extra.layout, display)? {
                let index=if let Some(ix)=q.role.strip_prefix("inventoryItem"){
                    let i=ix.parse::<usize>().map_err(|_|"invalid original item index")?;if i>=4{return Err("invalid original item slot".into())}Some(i)
                }else if q.role=="itemOnlySlotIcon"{Some(4)}else{None};
                let icon=index.and_then(|i|self.item_sources[i]).and_then(ItemIcon::for_source);
                if index.is_some() && icon.is_none_or(|v|!self.groups.contains_key(v.texture_key())){continue}
                let (m, k) = extra.utility_mesh(&q, slots, &self.sprites, display,icon)?;
                let color = q.fields["m_Color"]
                    .as_object()
                    .ok_or("missing source slot color")?;
                let mut tint = [0.; 4];
                for (i, c) in ["r", "g", "b", "a"].iter().enumerate() {
                    tint[i] = color[*c].as_f64().ok_or("invalid slot color")? as f32;
                }
                tint[3] *= q.inherited_alpha as f32;
            if self.active_slot.is_some_and(|slot|slot<4 && q.role==format!("inventory{slot}")) {
                tint[0]=1.;tint[1]=0.64;tint[2]=0.22;
                tint[3]=tint[3].max(0.85);
            }
                let start = indices.len();
                let b = vertices.len() as u16;
                vertices.extend(m.vertices.iter().map(|x| V {
                    clip: x.clip_xyw,
                    uv: x.uv,
                    tint,
                    sdf: [0., 0.],
                }));
                indices.extend(m.indices.iter().map(|n| b + n));
                self.pieces.push(Piece {
                    role: q.role,
                    texture: k,
                    range: start as u32..indices.len() as u32,
                });
            }
            for (i, charge) in self.slot_charges.iter().copied().enumerate() {
                let Some(charge) = charge else { continue };
                if self.normal_mask & (1 << i) == 0 || self.apparatus_slot == Some(i as u8) {
                    continue;
                }
                let role = format!("inventory{i}");
                let frame = main.iter().find(|q| q.role == role).ok_or("missing inventory frame")?;
                if !frame.initial_visible { continue; }
                let start = indices.len() as u32;
                add_charge_bar(frame, display, charge, &mut vertices, &mut indices)?;
                self.pieces.push(Piece {
                    role: format!("inventoryCharge{i}"),
                    texture: self.sprites.texture(frame)?.to_owned(),
                    range: start..indices.len() as u32,
                });
            }
            let q = main
                .iter()
                .find(|q| q.role == "weight")
                .ok_or("no source carry weight")?;
            if q.initial_visible {
                let run =
                    extra
                        .tmp
                        .run_for_quad(q, display, Some(&metric_weight_label(self.weight_kg_tenths)))?;
                for a in run.batches {
                    if a.atlas.file.as_ref() != Some(&extra.atlas)
                        || a.sdf.underlay_on
                        || a.sdf.outline_width != 0.
                    {
                        return Err("unsupported alternate weight material".into());
                    }
                    let mut tint = run.color.map(|x| x as f32 / 255.);
                    for (i, val) in tint.iter_mut().enumerate() {
                        *val *= a.sdf.face[i]
                    }
                    tint[3] *= q.inherited_alpha as f32;
            if self.active_slot.is_some_and(|slot|slot<4 && q.role==format!("inventory{slot}")) {
                tint[0]=1.;tint[1]=0.64;tint[2]=0.22;
                tint[3]=tint[3].max(0.85);
            }
                    let start = indices.len();
                    let b = vertices.len() as u16;
                    let center = 0.5
                        - (a.sdf.face_dilate + a.sdf.weight_normal * 0.25) * a.sdf.ratios[0] * 0.5;
                    vertices.extend(a.vertices.iter().map(|x| V {
                        clip: x.clip_xyw,
                        uv: x.uv,
                        tint,
                        sdf: [1., center],
                    }));
                    indices.extend(a.indices.iter().map(|n| b + n));
                    self.pieces.push(Piece {
                        role: q.role.clone(),
                        texture: "inventory:weight-atlas".into(),
                        range: start as u32..indices.len() as u32,
                    });
                }
            }
        }
        if vertices.len() > 512 || indices.len() > 1024 || indices.is_empty() {
            return Err("source HUD topology invalid".into());
        }
        queue.write_buffer(&self.vb, 0, bytemuck::cast_slice(&vertices));
        if indices.len() % 2 > 0 {
            indices.push(0);
        }
        queue.write_buffer(&self.ib, 0, bytemuck::cast_slice(&indices));
        self.last = Some(key);
        self.rebuilds += 1;
        Ok(())
    }
    pub fn draw(
        &mut self,
        dst: &g::TextureView,
        enc: &mut g::CommandEncoder,
        queue: &g::Queue,
        display: [u32; 2],
        terminal: bool,
    ) -> Result<(), String> {
        self.draws = 0;
        if terminal || self.mask == 0 {
            return Ok(());
        }
        self.rebuild(display, queue)?;
        let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
            label: Some("crisp source HUD"),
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
        p.set_vertex_buffer(0, self.vb.slice(..));
        p.set_index_buffer(self.ib.slice(..), g::IndexFormat::Uint16);
        p.set_pipeline(&self.pipe);
        for piece in &self.pieces {
            if self.qa_hide_normal_icons && piece.role.starts_with("inventoryItem"){continue}
            let bit = if piece.role == "itemOnlySlotIcon" {
                16
            } else if piece.role == "itemOnlySlotIconFrame" {
                32
            } else if piece.role == "weight" {
                64
            } else if piece.role == "silhouette" {
                1
            } else if piece.role == "sprint" {
                2
            } else if piece.role.starts_with("inventory") {
                4
            } else {
                8
            };
            if self.mask & bit == 0 {
                continue;
            }
            p.set_bind_group(0, &self.groups[&piece.texture], &[]);
            p.draw_indexed(piece.range.clone(), 0, 0..1);
            self.draws += 1;
        }
        Ok(())
    }
    pub fn report(&self) -> Value {
        json!({"canvas":"level3:5526","camera":"level3:3636","textures":self.groups.len(),"utility_slot_50_filled":self.slot50,"filled_normal_slots_mask":self.normal_mask,"actual_weight_lb":self.weight_lb,"display_weight_kg":self.weight_kg_tenths as f32/10.,"display_weight_label":metric_weight_label(self.weight_kg_tenths),"active_slot":self.active_slot,"actual_stamina":self.stamina,"slot_item_visuals":([0,1,2,3,50].into_iter().enumerate().map(|(i,slot)|{
            let item=self.item_sources[i];let icon=item.and_then(ItemIcon::for_source);
            let role=if slot==50{"itemOnlySlotIcon".into()}else{format!("inventoryItem{slot}")};
            json!({"slot":slot,"item":item,"sprite":icon.map(ItemIcon::sprite_id),"texture":icon.map(ItemIcon::texture_key),
                "render_bound":icon.is_some_and(|ic|self.pieces.iter().any(|p|p.role==role&&p.texture==ic.texture_key()))})
        }).collect::<Vec<_>>()),"visible_roles":self.pieces.iter().map(|p|&p.role).collect::<Vec<_>>(),"last_draws":self.draws,"geometry_rebuilds":self.rebuilds,"limits":"Original UGUI sprite shapes/tints, nine-sliced inventory, projected UVs. Optional source inventory includes original carry-weight TMP only. No moon intro animation, slot Animator alpha, hurt sprites or full TMP shader parity."})
    }
}

/// Unit conversion for UI only, before source pounds are rounded for the legacy audit field.
pub(super) fn metric_weight_tenths(raw_pounds:f32)->i32 {
    (raw_pounds.max(0.)*0.45359237*10.).round_ties_even() as i32
}
fn metric_weight_label(tenths:i32)->String{
    let n=tenths.max(0);format!("{}.{} кг",n/10,n%10)
}
#[cfg(test)]
mod metric_tests{
    use super::*;
    #[test]fn source_weight_converts_without_changing_gameplay(){
        assert_eq!(metric_weight_label(metric_weight_tenths(0.)),"0.0 кг");
        assert_eq!(metric_weight_label(metric_weight_tenths(31.5)),"14.3 кг");
        assert_eq!(metric_weight_label(metric_weight_tenths(18.74)),"8.5 кг");
    }
}
