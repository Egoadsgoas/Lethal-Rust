//! RECOVERY CANDIDATE. This is a reconstruction from saved slices and public source receipts,
//! not a byte-identical restored file and not a publishable source baseline yet.
use super::{load_png, obj, outside_frustum, scene};
use g::util::DeviceExt;
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::{collections::BTreeMap, ops::Range, path::Path, sync::Arc};
use wgpu as g;
use winit::window::Window;
#[path="apparatus_gpu.rs"] mod apparatus_gpu;
#[path="march_surface.rs"] mod march_surface;
#[path="additional_surface.rs"] mod additional_surface;
#[path="march_water.rs"] mod march_water;
#[path = "remote_body_gpu.rs"]
mod remote_body_gpu;
#[path = "recovery_gpu_anim.rs"]
mod gpu_anim;
pub(super) use gpu_anim::ArrivalLoad;
#[path = "recovery_gpu_draw.rs"]
mod gpu_draw;
#[path = "factory_client.rs"]
mod factory_client;
pub(crate) use factory_client::FactoryLoad;
#[path="factory_cull.rs"] mod factory_cull;
#[path="weather_fx.rs"] pub(crate) mod weather_fx;
#[path="jeb_visual.rs"] mod jeb_visual;
#[path="company_desk_gpu.rs"] mod company_desk_gpu;
#[path = "recovery_gpu_qa.rs"]
mod gpu_qa;
#[path = "recovery_gpu_qa_extra.rs"]
mod gpu_qa_extra;
#[path = "ship_crt.rs"]
mod ship_crt;
#[path="terminal_monitor.rs"] mod terminal_monitor;
pub(crate) use terminal_monitor::SIZE as TERMINAL_CANVAS_SIZE;
type R<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn src_read(p: &Path) -> R<Value> {
    serde_json::from_slice(&std::fs::read(p).map_err(err)?).map_err(err)
}
fn mirrored() -> Mat4 {
    Mat4::from_scale(Vec3::new(-1., 1., 1.))
}
fn from_rows(rows: &[[f64; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(&std::array::from_fn(|c| {
        std::array::from_fn(|r| rows[r][c] as f32)
    }))
}
fn from_col_values(vals: &Value) -> R<Mat4> {
    let mut a = [0.; 16];
    for (i, x) in a.iter_mut().enumerate() {
        *x = vals[i]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or("invalid original model matrix")? as f32;
    }
    Ok(Mat4::from_cols_array(&a))
}
fn buf(d: &g::Device, label: &str, usage: g::BufferUsages, bytes: &[u8]) -> g::Buffer {
    d.create_buffer_init(&g::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage,
    })
}
#[path = "world_mips.rs"]
mod world_mips;
#[path = "texture_upload.rs"]
mod texture_upload;
#[cfg(test)]
#[path = "world_mips_gpu.rs"]
mod world_mips_gpu;
fn make_world_sampler(d: &g::Device) -> g::Sampler {
    d.create_sampler(&g::SamplerDescriptor {
            address_mode_u: g::AddressMode::Repeat,
            address_mode_v: g::AddressMode::Repeat,
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            mipmap_filter: g::FilterMode::Linear,
            ..Default::default()
        })
}
fn put_tex(d: &g::Device, q: &g::Queue, w: u32, h: u32, rgba: &[u8]) -> g::TextureView {
    let levels = world_mips::mip_count(w, h, rgba);
    let t = d.create_texture(&g::TextureDescriptor {
        label: Some("original world albedo and linear-light minification chain"),
        size: g::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: levels, sample_count: 1, dimension: g::TextureDimension::D2,
        format: g::TextureFormat::Rgba8UnormSrgb,
        usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let upload = |level, width, height, data: &[u8]| {
        let mut dst = t.as_image_copy(); dst.mip_level = level;
        q.write_texture(dst, data, g::TexelCopyBufferLayout {
            offset: 0, bytes_per_row: Some(width*4), rows_per_image: Some(height),
        }, g::Extent3d { width, height, depth_or_array_layers: 1 });
    };
    upload(0, w, h, rgba);
    let (mut width, mut height, mut temp) = (w, h, Vec::new());
    for level in 1..levels {
        let src = if level == 1 { rgba } else { &temp };
        (width, height, temp) = world_mips::next(width, height, src);
        upload(level, width, height, &temp);
    }
    t.create_view(&Default::default())
}
fn geom_bounds(v: &[obj::Vertex]) -> [Vec3; 2] {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for v in v {
        let p = Vec3::from_array(v.pos);
        lo = lo.min(p);
        hi = hi.max(p)
    }
    [lo, hi]
}
fn set_matrix(verts: &mut [obj::Vertex], source: &[obj::Vertex], m: Mat4) -> R<[Vec3; 2]> {
    if verts.len() != source.len() || !m.is_finite() || m.determinant().abs() < 1e-14 {
        return Err("invalid original dynamic mesh transform".into());
    }
    let n = m.inverse().transpose();
    for (out, in_) in verts.iter_mut().zip(source) {
        *out = *in_;
        out.pos = m.transform_point3(Vec3::from_array(in_.pos)).to_array();
        out.n = n
            .transform_vector3(Vec3::from_array(in_.n))
            .normalize_or_zero()
            .to_array();
    }
    Ok(geom_bounds(verts))
}
type Span = (Range<usize>, Range<usize>);
fn span(r: &Value) -> R<Span> {
    let f = |k: &str, i| {
        r[k][i]
            .as_u64()
            .map(|n| n as usize)
            .ok_or("invalid original mesh/draw range")
    };
    Ok((
        f("gpu_vertex_range", 0usize)?..f("gpu_vertex_range", 1usize)?,
        f("gpu_draw_range", 0usize)?..f("gpu_draw_range", 1usize)?,
    ))
}
fn material_group(
    d: &g::Device,
    layout: &g::BindGroupLayout,
    ub: &g::Buffer,
    tex: &g::TextureView,
    sampler: &g::Sampler,
    cam: &g::Buffer,
) -> g::BindGroup {
    d.create_bind_group(&g::BindGroupDescriptor {
        label: Some("original surface bindings"),
        layout,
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
                resource: g::BindingResource::Sampler(sampler),
            },
            g::BindGroupEntry {
                binding: 3,
                resource: cam.as_entire_binding(),
            },
        ],
    })
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneKey {
    HangarShip,
    FullShip,
    Experimentation,
    Gordion,
    March,
    Assurance,
    Offense,
    Vow,
    Adamance,
    Factory139,
    Flashlight,
    ProFlashlight,
    Apparatus,
    AuthoredArms,
}
impl SceneKey {
    fn path(self) -> &'static str {
        match self {
            Self::HangarShip => "assets/ship-static-fixture/manifest.json",
            Self::FullShip => "assets/ship-visible-interior-fixture/manifest.json",
            Self::Experimentation => "assets/experimentation-world-fixture/manifest.json",
            Self::March => "assets/march-world-fixture/manifest.json",
            Self::Assurance=>"assets/assurance-world-fixture/manifest.json",
            Self::Offense=>"assets/offense-world-fixture/manifest.json",
            Self::Vow=>"assets/vow-world-fixture/manifest.json",Self::Adamance=>"assets/adamance-world-fixture/manifest.json",
            Self::Gordion => "assets/gordion-world-fixture/manifest.json",
            Self::Factory139 => "dungeon-port/private/verified-full-physical-seed139.json",
            Self::Flashlight => "assets/flashlight-delivery-fixture/manifest.json",
            Self::ProFlashlight => "assets/pro-flashlight-fixture/manifest.json",
            Self::Apparatus => "assets/private-factory-fixtures/seed139-apparatus/world.json",
            Self::AuthoredArms => "assets/first-person-arms-fixture/manifest.json",
        }
    }
    fn scene(self) -> &'static str {
        match self {
            Self::HangarShip | Self::FullShip => "level3",
            Self::Experimentation => "level4",
            Self::March => "level9",
            Self::Assurance=>"level5",Self::Offense=>"level12", Self::Vow=>"level6",Self::Adamance=>"level15",
            Self::Gordion => "level7",
            Self::Factory139 => "Factory/map139",
            Self::Flashlight => "sharedassets1.assets:6302",
            Self::ProFlashlight => "sharedassets1.assets:4221",
            Self::Apparatus => "sharedassets1.assets:3391",
            Self::AuthoredArms => "sharedassets3.assets:965",
        }
    }
}
struct DynamicPart {
    transform: String,
    renderer: String,
    collider: Option<&'static str>,
    base: Mat4,
    source: Vec<obj::Vertex>,
    work: Vec<obj::Vertex>,
    start: usize,
    sections: Range<usize>,
    last: Option<[[f64; 4]; 4]>,
}
impl DynamicPart {
    fn load(rec: &Value, vertices: &[obj::Vertex], collider: Option<&'static str>) -> R<Self> {
        let (v, s) = span(rec)?;
        let source = vertices
            .get(v.clone())
            .ok_or("bad recorded original draw range")?
            .to_vec();
        let base = from_col_values(&rec["obj_world_matrix_column_major"])?.inverse();
        if source.is_empty() || !base.is_finite() {
            return Err("empty/noninvertible source dynamic mesh".into());
        }
        Ok(Self {
            transform: rec["transform_id"]
                .as_str()
                .ok_or("no dynamic Transform PPtr")?
                .into(),
            renderer: rec["renderer_id"]
                .as_str()
                .ok_or("no dynamic Renderer PPtr")?
                .into(),
            collider,
            base,
            source: source.clone(),
            work: source,
            start: v.start,
            sections: s,
            last: None,
        })
    }
}
struct BulbMaterial {
    buffer: g::Buffer,
    on: [f32; 24],
    off: [f32; 24],
    lit: bool,
}
impl BulbMaterial {
    fn set(&mut self, lit: bool, q: &g::Queue) {
        if self.lit != lit {
            self.lit = lit;
            q.write_buffer(
                &self.buffer,
                0,
                bytemuck::cast_slice(if lit { &self.on } else { &self.off }),
            );
        }
    }
}
struct World {
    source_sun:Option<super::source_sun_clock::Clock>,
    march_sky: Option<super::source_sky::Sky>,
    factory_cull:Option<factory_cull::Tiles>,
    jeb:Option<jeb_visual::Visual>,
    company: Option<company_desk_gpu::CompanyVisual>,
    orbit_section: Option<usize>,
    crt_sections: Option<(usize, Vec<(g::Buffer, g::TextureView)>)>,
    bulb: Option<BulbMaterial>,
    prefab_source: Option<Vec<obj::Vertex>>,
    supply_parts: Vec<DynamicPart>,
    leaves: Vec<DynamicPart>,
    draw_hidden: Vec<bool>,
    draw_owner: Vec<String>,
    vb: g::Buffer,
    ib: g::Buffer,
    groups: Vec<g::BindGroup>,
    groups_for: Vec<usize>,
    draws: Vec<(Range<u32>, u8, [Vec3; 2])>,
    triangles: usize,
    metrics: Value,
}
#[path="rock_source_surface.rs"] mod rock_source;
impl World {
    fn load(
        root: &Path,
        kind: SceneKey,
        d: &g::Device,
        q: &g::Queue,
        layout: &g::BindGroupLayout,
        sampler: &g::Sampler,
        cam_ub: &g::Buffer,
    ) -> R<Self> {
        Self::load_admitted(root,kind,d,q,layout,sampler,cam_ub,None)
    }
    fn load_admitted(root:&Path,kind:SceneKey,d:&g::Device,q:&g::Queue,layout:&g::BindGroupLayout,sampler:&g::Sampler,cam_ub:&g::Buffer,admitted:Option<scene::Fixture>) -> R<Self>{
        Self::load_inner(root,kind,d,q,layout,sampler,cam_ub,admitted,false)
    }
    // Called only by the dedicated asynchronous exterior admission worker.
    fn load_arrival(root:&Path,kind:SceneKey,d:&g::Device,q:&g::Queue,layout:&g::BindGroupLayout,sampler:&g::Sampler,cam_ub:&g::Buffer) -> R<Self>{
        Self::load_inner(root,kind,d,q,layout,sampler,cam_ub,None,true)
    }
    fn load_inner(root:&Path,kind:SceneKey,d:&g::Device,q:&g::Queue,layout:&g::BindGroupLayout,sampler:&g::Sampler,cam_ub:&g::Buffer,admitted:Option<scene::Fixture>,budgeted_worker:bool) -> R<Self>{
        let start = std::time::Instant::now();
        let mut uploads=texture_upload::Batch::new(budgeted_worker.then_some(texture_upload::ARRIVAL_BUDGET_BYTES))?;
        let mut f = if kind == SceneKey::Factory139 {
            admitted.ok_or("physical Factory admission required")?
        } else if admitted.is_some() {
            return Err("unrelated admission for scene".into());
        } else if kind == SceneKey::AuthoredArms {
            super::arm_fixture::fixture(root)?
        } else {
            scene::load_fixture(
                &root.join(kind.path()),
                Path::new(""),
                true,
                matches!(kind, SceneKey::HangarShip | SceneKey::FullShip),
            )?
        };
        let mut bare_rock=None;
        if matches!(kind,SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance){
            let (n,asset,project)=match kind{SceneKey::Assurance=>(138,"sharedassets3.assets:34521","Assets/Scenes/Level2Assurance.unity"),SceneKey::Offense=>(168,"sharedassets3.assets:34537","Assets/Scenes/Level7Offense.unity"),SceneKey::Vow=>(327,"sharedassets3.assets:34563","Assets/Scenes/Level3Vow.unity"),SceneKey::Adamance=>(421,"sharedassets3.assets:34519","Assets/Scenes/Level10Adamance.unity"),_=>unreachable!()};
            let raw=src_read(&root.join(kind.path()))?;
            if matches!(kind,SceneKey::Assurance|SceneKey::Offense){bare_rock=rock_source::Rock::admit(root.join(kind.path()).parent().ok_or("scene fixture parent")?,&raw,&mut f)?;}
            if raw["source_scene"]!=kind.scene() || raw["typed_selectable_level"]["source_id"]!=asset ||
               raw["typed_selectable_level"]["build_scene_path"]!=project || !raw["missing"].as_array().is_some_and(Vec::is_empty) ||
               f.records.len()!=n || !raw["instances"].as_array().is_some_and(|a|a.len()==n && a.iter().all(|r|r["initial_active_and_camera_mask_eligible"]==true)){
               return Err("unexpected source outdoor renderers or typed moon".into())}
        }
        let additional=if matches!(kind,SceneKey::Vow|SceneKey::Adamance){Some(additional_surface::append(root,kind,&mut f)?)}else{None};
        if kind == SceneKey::March {march_surface::append(root,&mut f)?;}
        if kind == SceneKey::Gordion {
            let raw=src_read(&root.join(kind.path()))?;
            let level=&raw["typed_selectable_level"];
            let nodes=raw["instances"].as_array().ok_or("missing Gordion source renderers")?;
            if level["source_id"]!="sharedassets3.assets:34522" || level["build_scene_index"]!=7 ||
                level["build_scene_path"]!="Assets/Scenes/CompanyBuilding.unity" || nodes.len()!=103 ||
                f.records.len()!=nodes.len() || nodes.iter().any(|r| r["initial_active_and_camera_mask_eligible"]!=true ||
                    !r["renderer_id"].as_str().is_some_and(|s|s.starts_with("level7:"))) {
                return Err("unbound source Gordion outdoor renderer collection".into());
            }
        }
        if f.source_scene != kind.scene() {
            return Err(format!(
                "wrong source scene {} requires {}",
                f.source_scene,
                kind.scene()
            ));
        }
        let n = f.records.len();
        let unique = f.unique_meshes;
        let file_reads = f.material_file_reads;
        let requests = f.material_requests;
        let (mut mesh, mut draws) = (f.mesh, f.draws);
        let mut draw_owner = vec![String::new(); draws.len()];
        for rec in &f.records {
            let (_, s) = span(rec)?;
            let owner = rec["renderer_id"]
                .as_str()
                .ok_or("original Renderer PPtr missing")?;
            for cell in draw_owner
                .get_mut(s)
                .ok_or("original renderer range out of bounds")?
            {
                if !cell.is_empty() {
                    return Err("duplicate render range owner".into());
                }
                *cell = owner.into();
            }
        }
        if draw_owner.iter().any(String::is_empty) {
            return Err("draw has no original owner".into());
        }
        let jeb=if kind==SceneKey::Gordion{Some(jeb_visual::Visual::attach(root,&mut mesh,&mut draws,&mut draw_owner)?)}else{None};
        let mut hidden=vec![false;draws.len()];if let Some(j)=&jeb{hidden[j.sections()].fill(true);}
        let company=if kind==SceneKey::Gordion{Some(company_desk_gpu::CompanyVisual::load(root,&f.records,&mesh.v)?)}else{None};
        let mut leaves = Vec::new();
        if matches!(kind, SceneKey::HangarShip | SceneKey::FullShip) {
            for (id, collider) in [
                ("level3:2341", "level3:4214"),
                ("level3:2424", "level3:4238"),
            ] {
                let v = f
                    .records
                    .iter()
                    .find(|r| r["transform_id"] == id)
                    .ok_or("physical hatch source mesh missing")?;
                leaves.push(DynamicPart::load(v, &mesh.v, Some(collider))?);
            }
        }
        let mut supply_parts = Vec::new();
        if kind == SceneKey::Experimentation {
            let motion = src_read(&root.join("assets/original-dropship-motion.json"))?;
            let bindings = motion["render_bindings"]
                .as_array()
                .ok_or("missing source ItemDropship bindings")?;
            if bindings.len() != 9 || motion["animation_root_transform_id"] != "level4:1466" {
                return Err("unexpected dropship source hierarchy".into());
            }
            for b in bindings {
                let rec = f
                    .records
                    .iter()
                    .find(|r| {
                        r["renderer_id"] == b["renderer_id"]
                            && r["transform_id"] == b["transform_id"]
                            && r["mesh_id"] == b["mesh_id"]
                            && r["instance_id"] == b["instance_id"]
                    })
                    .ok_or("missing authentic dropship GPU mesh range")?;
                if rec["mesh_baked_world"] != false {
                    return Err("animated authored supply mesh has world-baked vertices".into());
                }
                supply_parts.push(DynamicPart::load(rec, &mesh.v, None)?);
            }
        }
        let find_section = |renderer: &str, slot: u64, material: &str| -> R<usize> {
            let rec = f
                .records
                .iter()
                .find(|r| r["renderer_id"] == renderer)
                .ok_or("renderer missing")?;
            let pos = rec["submeshes"]
                .as_array()
                .ok_or("no original material slot list")?
                .iter()
                .position(|v| v["slot"] == slot && v["material"]["source_id"] == material)
                .ok_or("no exact original material slot")?;
            Ok(span(rec)?.1.start + pos)
        };
        let bulb_section = if matches!(kind,SceneKey::Flashlight|SceneKey::ProFlashlight) {
            Some(find_section(
                if kind==SceneKey::ProFlashlight{"sharedassets1.assets:13971"}else{"sharedassets1.assets:13926"},
                1,
                "sharedassets1.assets:125",
            )?)
        } else {
            None
        };
        let orbit_section=if kind==SceneKey::FullShip{Some(find_section("level3:3878",1,"sharedassets1.assets:142")?)}else{None};
        let mut crt_sections = if kind == SceneKey::FullShip {
            Some((
                find_section("level3:3832", 2, "sharedassets3.assets:152")?,
                Vec::new(),
            ))
        } else {
            None
        };
        let decode_ms = start.elapsed().as_secs_f64() * 1000.;
        let vb = buf(
            d,
            "original scene vertices",
            g::BufferUsages::VERTEX | g::BufferUsages::COPY_DST,
            bytemuck::cast_slice(&mesh.v),
        );
        let ib = buf(
            d,
            "original scene indices",
            g::BufferUsages::INDEX,
            bytemuck::cast_slice(&mesh.i),
        );
        let mut groups = Vec::new();
        let mut groups_for = Vec::new();
        let mut cache = BTreeMap::new();
        let mut group_key = BTreeMap::new();
        let mut bulb = None;
        let march_atlas=(kind==SceneKey::March).then(||march_surface::atlas_key(root));
        let mut march_params=None;
        let march_water_key=(kind==SceneKey::March).then(||march_water::key(root));
        let mut water_params=None;
        for (i, p) in draws.iter().enumerate() {
            if p.range.is_empty() || p.range.end > mesh.i.len() as u32 {
                return Err("draw range exceeds original indices".into());
            }
            let rock=bare_rock.as_ref().filter(|s|p.tex.as_ref()==Some(&s.key));
            let is_march_splat=march_atlas.as_ref().is_some_and(|k|p.tex.as_ref()==Some(k));
            let is_march_water=march_water_key.as_ref().is_some_and(|k|p.tex.as_ref()==Some(k));
            if is_march_water && !cache.contains_key(&p.tex){
                let (bytes,padded,writes)=texture_upload::rgba_aux(513,513)?;
                uploads.before_aux(d,q,padded)?;
                let w=march_water::profile(root,d,q)?;
                uploads.note_aux(bytes,padded,writes)?;
                water_params=Some((w.shallow,w.deep,w.depth));cache.insert(p.tex.clone(),(w.texture,[513,513]));
            }
            if !cache.contains_key(&p.tex) {
                let (w,h,bytes)=if let Some(rs)=rock{rs.surface()?}else if is_march_splat{
                    let (w,h,bytes,tile,tint)=march_surface::atlas_pbr(root)?;march_params=Some((tile,tint));(w,h,bytes)
                } else if kind==SceneKey::Gordion&&p.tex.as_deref()==Some(Path::new("local-jeb-texture")){jeb_visual::texture(root)?
                } else if let Some(path) = p.tex.as_deref() {
                    load_png(path)?
                } else {
                    (1, 1, vec![255; 4])
                };
                let tex=uploads.put_rgba(d,q,w,h,&bytes,false)?;
                cache.insert(p.tex.clone(), (tex.create_view(&Default::default()), [w,h]));
            }
            let (av, wh) = &cache[&p.tex];
            if p.wh.is_some_and(|s| &s != wh) {
                return Err("loaded texture differs from source dimensions".into());
            }
            let mut u = [0.; 24];
            u[0] = f32::from(p.tex.is_some() || p.flat_source);
            u[1] = f32::from(p.fx.emission_st.is_some());
            u[4..8].copy_from_slice(&p.tint);
            u[8..12].copy_from_slice(&p.st);
            u[12..15].copy_from_slice(&p.fx.emission);
            u[15] = p.fx.cutoff;
            u[16] = if p.fx.premul {
                2.
            } else if p.fx.additive {
                1.
            } else {
                0.
            };
            u[20..24].copy_from_slice(&p.fx.emission_st.unwrap_or([1., 1., 0., 0.]));
            if let Some(v)=rock{u[3]=4.;u[17..20].copy_from_slice(&v.values[..3]);u[20..23].copy_from_slice(&v.values[3..]);}
            if is_march_splat{let (tile,tint)=march_params.ok_or("missing original March terrain uniforms")?;u[3]=3.;u[17..20].copy_from_slice(&tile);u[20..23].copy_from_slice(&tint);}
            if let Some((path,tile,_size))=&additional{if p.tex.as_ref()==Some(path){u[3]=1.;u[17..20].copy_from_slice(tile);u[20..23].fill(1.);}}
            if is_march_water{let (shallow,deep,depth)=water_params.ok_or("MarchWater shader parameters missing")?;u[3]=2.;u[8..12].copy_from_slice(&shallow);u[20..24].copy_from_slice(&deep);u[17]=p.st[0];u[18]=depth;}
            let key = (p.tex.clone(), u.map(f32::to_bits), Some(i) == bulb_section);
            if let Some(&j) = group_key.get(&key) {
                groups_for.push(j);
                continue;
            }
            let j = groups.len();
            group_key.insert(key, j);
            groups_for.push(j);
            let ub = buf(
                d,
                "native material values",
                g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
                bytemuck::cast_slice(&u),
            );
            let bg = material_group(d, layout, &ub, av, sampler, cam_ub);
            if let Some((_, bind)) = &mut crt_sections {
                bind.push((ub.clone(), av.clone()));
            }
            if Some(i) == bulb_section {
                let receipt = src_read(&root.join("assets/flashlight-beam-fixture/manifest.json"))?;
                let dark = &receipt["native_bulb_materials"]["bulbDark"];
                if dark["source_id"] != "sharedassets1.assets:92"
                    || receipt["native_bulb_materials"]["bulbLight"]["source_id"]
                        != "sharedassets1.assets:125"
                {
                    return Err("wrong original lens material pair".into());
                }
                let colors = dark["fields"]["m_SavedProperties"]["m_Colors"]
                    .as_array()
                    .ok_or("missing dark lens material color")?;
                let mut off = u;
                for (key, start, count) in [("_BaseColor", 4, 4), ("_EmissiveColor", 12, 3)] {
                    let c = colors
                        .iter()
                        .find(|c| c[0] == key)
                        .ok_or("invalid original lens color record")?;
                    for (i, k) in ["r", "g", "b", "a"].iter().take(count).enumerate() {
                        off[start + i] =
                            c[1][k].as_f64().ok_or("original lens component missing")? as f32;
                    }
                }
                let mut lens = BulbMaterial {
                    buffer: ub,
                    on: u,
                    off,
                    lit: true,
                };
                lens.set(false, q);
                bulb = Some(lens);
            }
            groups.push(bg);
        }
        let triangles = mesh.i.len() / 3;
        let ranges:Vec<_> = draws
            .iter()
            .map(|dr| {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for &i in &mesh.i[dr.range.start as usize..dr.range.end as usize] {
                    let p = Vec3::from_array(mesh.v[i as usize].pos);
                    lo = lo.min(p);
                    hi = hi.max(p)
                }
                (
                    dr.range.clone(),
                    if dr.fx.premul {
                        2
                    } else if dr.fx.additive {
                        1
                    } else {
                        0
                    },
                    [lo, hi],
                )
            })
            .collect();
        let geometry_bytes =
            std::mem::size_of_val(mesh.v.as_slice()) + std::mem::size_of_val(mesh.i.as_slice());
        let texture_bytes: u64 = cache
            .values()
            .map(|(_, wh)| u64::from(wh[0]) * u64::from(wh[1]) * 4)
            .sum();
        let arm_record = if kind == SceneKey::AuthoredArms {
            f.records.first().cloned()
        } else {
            None
        };
        // World::load runs in the arrival worker; never decode or upload the HDR cube in present().
        let source_sun=if kind==SceneKey::March{Some(super::source_sun_clock::Clock::load(root,"level9")?)}else{None};
        let (sky_payload,sky_staging,sky_writes)=texture_upload::source_sky_bc6h()?;
        if matches!(kind,SceneKey::March|SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance){
            uploads.before_aux(d,q,sky_staging)?;
        }
        let (march_sky,sky_issue)=if kind==SceneKey::March {
            match super::source_sky::Sky::load_march(root,d,q){Ok(s)=>(Some(s),None),Err(e)=>(None,Some(e))}
        } else if matches!(kind,SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance) {
            match super::source_sky::Sky::load_mesh_moon(root,d,q,kind.scene()){Ok(s)=>(Some(s),None),Err(e)=>(None,Some(e))}
        } else {(None,None)};
        if march_sky.is_some(){uploads.note_aux(sky_payload,sky_staging,sky_writes)?;}
        uploads.flush(d,q)?; // a no-op for synchronous/non-worker world loads
        let metrics = json!({"stock_rock_normal_mask_sections":bare_rock.as_ref().map_or(0,|r|r.sections),"texture_upload":uploads.report(),"device_texture_compression_bc":d.features().contains(g::Features::TEXTURE_COMPRESSION_BC),"march_hdr_sky_issue":sky_issue,"authored_arm_record":arm_record,"scene":kind.scene(),"instances":n,"unique_meshes":unique,"triangles":triangles,"draw_sections":draws.len(),"material_bindings":groups.len(),"textures":cache.len(),"static_upload_geometry_bytes":geometry_bytes,"texture_rgba8_bytes":texture_bytes,"material_file_reads":file_reads,"material_reference_uses":requests,"parse_merge_ms":decode_ms,"elapsed_until_gpu_submission_ms":start.elapsed().as_secs_f64()*1000.});
        let factory_cull=if kind==SceneKey::Factory139{Some(factory_cull::Tiles::from_source(&f.records,&ranges)?)}else{None};
        Ok(Self {
            source_sun,
            march_sky,
            factory_cull,
            orbit_section,
            crt_sections,
            bulb,
            prefab_source: matches!(kind,SceneKey::Flashlight|SceneKey::ProFlashlight|SceneKey::Apparatus).then_some(mesh.v),
            company,
            supply_parts,
            jeb,draw_hidden:hidden,
            draw_owner,
            leaves,
            vb,
            ib,
            groups,
            groups_for,
            draws: ranges,
            triangles,
            metrics,
        })
    }
}
struct Slot {
    instance_id:u64,inside_factory:bool,rot:[f64;4],bounds:[Vec3;2],
    local_held:bool,outside_ship:bool,
    index: u8,
    source_slot: String,
    pos: Vec3,
    vb: g::Buffer,
}
struct CargoRig {
    world: World,
    slots: Vec<Slot>,
    upload_events: u64,
}
struct HandRig {
    driver: super::posed_arms::Driver,
    stream: super::posed_arms::RigStream,
    world: World,
    item: World,
    other_item:Option<World>,is_pro:bool,
    visible: bool,
    held_visible: bool,
    holder_pose:Option<([f32;3],[f32;4])>,
    outside: bool,
    trace: Vec<String>,
}
pub struct Gpu {
    weather_fx:weather_fx::Fx,
    terminal_monitor:terminal_monitor::Monitor,
    terminal_clean:Option<super::native_clear::Clean>,
    pub(crate) qa_hide_terminal_surface:bool,
    menu_view_range: u16,
    last_camera_far: f32,
    menu_ship_shadows: bool,
    ship: World,
    exterior: Option<World>,
    factory_world: Option<(World,Value)>,
    factory_active: bool,
    factory_draws: usize,
    factory_light_bg: Option<(g::Buffer,g::BindGroup)>,
    factory_start_lamp: Option<factory_client::StartLamp>,
    factory_shadow: Option<factory_client::FactoryShadow>,
    cargo: Option<CargoRig>,
    pro_cargo:Option<CargoRig>,
    apparatus: Option<CargoRig>,
    layout: g::BindGroupLayout,
    sampler: g::Sampler,
    cam: g::Buffer,
    exterior_cam: g::Buffer,
    crew_clip: Option<super::crew_curve::Clip>,
    pipe: g::RenderPipeline,
    additive: g::RenderPipeline,
    premul: g::RenderPipeline,
    pub d: g::Device,
    pub q: g::Queue,
    pub config: g::SurfaceConfiguration,
    surface: g::Surface<'static>,
    z: g::TextureView,
    source_rig: Option<(g::Buffer, g::BindGroup, super::source_lights::Rig)>,
    exterior_light_bg: Option<g::BindGroup>,
    exterior_light_buf:Option<g::Buffer>,
    exterior_flood_slots:Option<[usize;2]>,
    exterior_last_flood:Option<[f32;16]>,
    exterior_flood_binds:u64,
    exterior_flood_eye:Option<[f32;3]>,
    source_sun_clock_normalized:Option<f32>,
    used_source_sun:bool,
    pub rig_report: Value,
    pub shadow: Option<super::spot_shadow::Shadow>,
    display_exterior: bool,
    exterior_from_ship: Mat4,
    pub exterior_draws: usize,
    exterior_uploads: u32,
    return_basis: Option<super::departure_view::DepartureView>,
    absolute_return_up: [f32; 3],
    pub return_frame_receipt: Value,
    pub return_detach_receipt: Value,
    pub door_uploads: u32,
    pub door_evidence: Value,
    door_cursor: Option<(String, u64)>,
    pub supply_phase: Option<(&'static str, f32, usize)>,
    pub supply_copied: u64,
    cargo_draws: usize,
    hide_cargo: bool,
    pub hide_hand: bool,
    pub hide_item: bool,
    pub hand_evidence: Value,
    pub stance_eye:Option<[f32;3]>,
    hand: Option<HandRig>,
    remote_crew: Option<remote_body_gpu::RemoteCrew>,
    diagnostic_arms: Option<World>,
    display_diagnostic_arms: bool,
    pub visor: Option<super::visor_surface::Visor>,
    pub hud: Option<super::hud_gpu::Hud>,
    pub torch: Option<super::torch::Torch>,
    pub(super) clean: Option<super::native_clear::Clean>,
    screen: Option<super::player_screen::Screen>,
    pub sponge: Option<super::sponge::Sponge>,
    pub intro: Option<super::moon_intro::Intro>,
    pub sky: Option<super::source_sky::Sky>,
    pub(super) scaled_camera_ticks: u64,
    enhanced_march:bool,
    crt: Option<ship_crt::Crt>,
    mask_exterior: bool,
    keep_chosen_exterior_layer_policy: bool,
    source_camera_mask: Option<super::exterior_camera_mask::SourceVisibility>,
    masked_exterior_draws: usize,
    extraneous_unstock_draws: usize,
    pub overlay: super::client_ui::Overlay,
    pub info: String,
    pub frames: u64,
    pub last_draws: usize,
    pub readback_samples: Vec<[u8; 3]>,
    pub readback_varying: Option<u32>,
    pub readback_green: Option<usize>,
    pub save_next_png: Option<std::path::PathBuf>,
    pub source_instance_count: usize,
    pub total_triangles: usize,
}
pub(super) fn zbuf(d: &g::Device, w: u32, h: u32) -> g::TextureView {
    d.create_texture(&g::TextureDescriptor {
        label: Some("native ship scene depth"),
        size: g::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: g::TextureDimension::D2,
        format: g::TextureFormat::Depth32Float,
        usage: g::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
    .create_view(&Default::default())
}

impl Gpu {
    pub fn scanner_aspect(&self)->f32{
        let [w,h]=self.screen.as_ref().filter(|s|s.active).map_or([self.config.width,self.config.height],|s|s.size);
        w as f32/h.max(1) as f32
    }
    pub(super) fn observe_march_time(&mut self,n:Option<f32>){self.source_sun_clock_normalized=n;}
    fn bind_native_march_sun(&mut self,eye:Vec3)->R<()>{
        let Some(buffer)=self.exterior_light_buf.as_ref()else{return Ok(())};
        let roof=if self.display_exterior && !self.factory_active{
            self.source_rig.as_ref().zip(self.exterior_flood_slots).map(|((_,_,s),ix)|ix.map(|i|{
                let mut f=s.data[i];let pos=self.exterior_from_ship.transform_point3(Vec3::from_array([f.pos_range[0],f.pos_range[1],f.pos_range[2]]));
                let dir=self.exterior_from_ship.transform_vector3(Vec3::from_array([f.dir_outer[0],f.dir_outer[1],f.dir_outer[2]])).normalize_or_zero();
                f.pos_range=pos.extend(f.pos_range[3]).to_array();f.dir_outer=dir.extend(f.dir_outer[3]).to_array();f
            }))
        }else{None};let basis=roof.map(|_|self.exterior_from_ship.to_cols_array());
        let bind=|r:&mut super::source_lights::Rig|{r.data[2].pos_range=eye.extend(1.).to_array();if let Some(pair)=roof{r.count[3]=2;r.data[3]=pair[0];r.data[4]=pair[1];}};
        let c=self.exterior.as_mut().filter(|_|self.enhanced_march && self.display_exterior && !self.factory_active).and_then(|w|w.source_sun.as_mut());
        if let (Some(c),Some(t))=(c,self.source_sun_clock_normalized){
            let sample=c.sample(t)?;
            let mut rig:super::source_lights::Rig=bytemuck::Zeroable::zeroed();rig.count=[2,5,0,0];
            if sample.lamps.len()!=2{return Err("unexpected number of March solar sources".into())}
            for (i,l) in sample.lamps.iter().enumerate(){
                let rgb=super::source_lights::kelvin(l.kelvin as f32);
                let to=l.toward_in_obj();rig.data[i].dir_outer=[to[0],to[1],to[2],0.];rig.data[i].rgb_cd=[rgb[0],rgb[1],rgb[2],l.lux as f32];
            }
            rig.data[2].pos_range=eye.extend(1.).to_array();
            bind(&mut rig);self.exterior_last_flood=basis;self.exterior_flood_binds+=u64::from(roof.is_some());self.q.write_buffer(buffer,0,bytemuck::bytes_of(&rig));c.sent_to_gpu+=1;c.last_gpu_sample=Some(sample);self.used_source_sun=true;
        }else if self.used_source_sun || self.exterior_last_flood!=basis {
            let mut neutral:super::source_lights::Rig=bytemuck::Zeroable::zeroed();neutral.count=[0,1,0,0];bind(&mut neutral);self.exterior_last_flood=basis;self.exterior_flood_binds+=u64::from(roof.is_some());self.q.write_buffer(buffer,0,bytemuck::bytes_of(&neutral));self.used_source_sun=false;
        }else if roof.is_some()&&self.exterior_flood_eye!=Some(eye.to_array()){
            self.q.write_buffer(buffer,(16+2*std::mem::size_of::<super::source_lights::Light>())as u64,bytemuck::cast_slice(&eye.extend(1.).to_array()));
        }self.exterior_flood_eye=roof.map(|_|eye.to_array());
        Ok(())
    }
}
