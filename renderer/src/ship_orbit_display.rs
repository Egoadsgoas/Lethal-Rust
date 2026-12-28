//! v81 :3878 slot 1. Construct the orbit page from a live route + the original TMP atlas.
//! Not a screenshot/reel/radar imitation. The unimplemented landed map has no text or stand-in.
use super::*;
use lre_original_menu::{hud_tmp::SourceTmp,visor_hud::HudQuad};
const EXT:[u32;2]=[455,315];
const RT_MAP:&str="sharedassets1.assets:2486";
const LABEL:&str="level3:6733";
const FONT:&str="sharedassets0.assets:60";
const MATERIAL:&str="sharedassets0.assets:2";
pub(crate) struct OrbitDisplay {
    pub(crate) binding:g::BindGroup, pub(crate) section:usize,
    tex:g::Texture, tmp:SourceTmp, quad:HudQuad, moons:Value, pixels:Vec<u8>, bg:[u8;4], atlas:Vec<u8>,
    pub(crate) last:Option<String>,pub(crate) glyphs:usize,pub(crate) changes:u64,
}
fn pair(v:&Value)->R<[f64;2]>{Ok([number(&v[0])? as f64,number(&v[1])? as f64])}
fn linear(c:f32)->f32{if c<=0.04045 {c/12.92} else {((c+0.055)/1.055).powf(2.4)}}
impl OrbitDisplay {
    pub(crate) fn load(root:&Path,source:&Value,world:&World,d:&g::Device,layout:&g::BindGroupLayout,cam:&g::Buffer)->R<Self>{
        let st=read(&root.join("assets/original-orbit-display.json"))?;
        let rt=&source["authored_runtime_texture_descriptors"][RT_MAP];
        let b=source["native_scene_monitor_material_bindings"].as_array().and_then(|a|a.iter().find(|x|x["source_renderer_id"]=="level3:3878" && x["source_mesh_material_slot"]==1)).ok_or("no v81 slot 1 binding")?;
        let camera=source["native_camera_producers"].as_array().and_then(|a|a.iter().find(|x|x["source_camera_id"]=="level3:3640")).ok_or("missing source map camera")?;
        if st["schema"]!=1 || st["target"]!=RT_MAP || st["label_component"]!=LABEL || st["canvas"]!="level3:5524" || st["camera"]!="level3:3640" || camera["source_rt"]!=RT_MAP || rt["m_Width"]!=455 || rt["m_Height"]!=315 || rt["m_ColorFormat"]!=8 || rt["m_SRGB"]!=false || rt["m_TextureSettings"]["m_FilterMode"]!=0 || rt["m_TextureSettings"]["m_WrapU"]!=1 || rt["m_TextureSettings"]["m_WrapV"]!=1 || b["source_material_id"]!="sharedassets1.assets:142" || b["native_texture_bindings"]["_UnlitColorMap"]["m_Texture"]["ref"]!=RT_MAP || st["label"]["font"]!=FONT || st["label"]["material"]!=MATERIAL {return Err("orbital display source mismatch".into())}
        let mut bg=[0;4]; for (i,k) in ["r","g","b","a"].iter().enumerate(){bg[i]=(255.*number(&camera["source_hd_fields"]["backgroundColorHDR"][*k])?).round() as u8}
        let dir=root.join("menu/private/hud-tmp"); let mut tmp=SourceTmp::load(&dir)?;
        tmp.bind_orbit_label(st["label"].clone())?;
        let page=&read(&dir.join("metadata.json"))?["fonts"][FONT]["pages"][0];
        if page["source"]!="sharedassets0.assets:4" || page["file"]!="atlases/sharedassets0_assets_4.png" {return Err("unexpected orbit glyph atlas".into())}
        let (aw,ah,atlas)=crate::load_png(&dir.join("atlases/sharedassets0_assets_4.png"))?;
        if (aw,ah,atlas.len())!=(1024,1024,1024*1024*4) {return Err("invalid orbit glyph atlas dimensions".into())}
        let [w,h]=pair(&st["label"]["size"])?;let [px,py]=pair(&st["label"]["pivot"])?;
        let [ax,ay]=pair(&st["anchor"])?;let [x,y]=pair(&st["position"])?;
        let x=455.*ax+x-px*w;let y=315.*ay+y-py*h;
        let quad=HudQuad{role:"orbit description".into(),component:LABEL.into(),sprite:None,pixels:[[x,y],[x+w,y],[x+w,y+h],[x,y+h]],camera_depths_m:[1.;4],initial_visible:true,inherited_alpha:1.,fields:json!({"m_fontAsset":{"ref":FONT},"m_sharedMaterial":{"ref":MATERIAL}})};
        let tex=d.create_texture(&g::TextureDescriptor{label:Some("v81 orbital map 455x315"),size:g::Extent3d{width:EXT[0],height:EXT[1],depth_or_array_layers:1},mip_level_count:1,sample_count:1,dimension:g::TextureDimension::D2,format:g::TextureFormat::Rgba8Unorm,usage:g::TextureUsages::TEXTURE_BINDING|g::TextureUsages::COPY_DST,view_formats:&[]});
        let view=tex.create_view(&Default::default());let sm=d.create_sampler(&g::SamplerDescriptor{mag_filter:g::FilterMode::Nearest,min_filter:g::FilterMode::Nearest,..Default::default()});
        let map=&b["native_texture_bindings"]["_UnlitColorMap"];let mut u=[0f32;24];u[0]=1.;u[2]=1.;u[15]=-1.;u[20]=1.;u[21]=1.;
        for(i,k)in ["r","g","b","a"].iter().enumerate(){u[4+i]=number(&b["native_material_colors"]["_UnlitColor"][*k])?;if i<3 {u[12+i]=number(&b["native_material_colors"]["_EmissiveColor"][*k])?;}}
        for(i,k)in ["x","y"].iter().enumerate(){u[8+i]=number(&map["m_Scale"][*k])?;u[10+i]=number(&map["m_Offset"][*k])?;}
        let ub=d.create_buffer_init(&g::util::BufferInitDescriptor{label:Some(":142 orbital surface"),contents:bytemuck::cast_slice(&u),usage:g::BufferUsages::UNIFORM});
        Ok(Self{binding:bind(d,layout,&ub,&view,&sm,cam),section:world.orbit_section.ok_or("no source radar mesh slot")?,tex,tmp,quad,moons:st["moons"].clone(),pixels:vec![0;455*315*4],bg,atlas,last:None,glyphs:0,changes:0})
    }
    pub(crate) fn update(&mut self, q:&g::Queue, show:bool, dest:Option<(&str,&str)>)->R<()> {
        // Do not guess missing modded moons/weather and do not break unrelated rendering.
        let dest=dest.filter(|(id,name)|self.moons[*id]["planet"]==*name && self.moons[*id]["weather"]== -1);
        let key=if show {dest.map_or("",|x|x.0)} else {""};
        if self.last.as_deref()==Some(key) {return Ok(())}
        for v in self.pixels.chunks_exact_mut(4){v.copy_from_slice(&self.bg)}
        self.glyphs=0;
        if let Some((id,name))=dest.filter(|_|show){
            let m=&self.moons[id];if m["planet"]!=name{return Err("live route does not match v81 SelectableLevel".into())}
            // Dynamic weather generation isn't ported. Only publish the documented clear state for
            // supported source destinations; don't guess a day/weather or parse a decorative label.
            if m["weather"]!=-1{return Err("unsupported non-clear orbital weather state".into())}
            let text=format!("Orbiting: {}\n{}\n",name,m["description"].as_str().ok_or("missing source LevelDescription")?);
            let run=self.tmp.run_for_quad(&self.quad,EXT,Some(&text))?;
            if !run.substitutions.is_empty() || run.glyph_count==0{return Err("missing original orbit glyph".into())}
            for b in &run.batches{
                if b.font!=FONT || b.atlas.source!="sharedassets0.assets:4" || b.sdf.underlay_on || b.sdf.outline_width!=0. {return Err("unsupported original orbital font pass".into())}
                let color:[f32;3]=std::array::from_fn(|i|linear(f32::from(run.color[i])/255.*b.sdf.face[i]));
                let threshold=0.5-(b.sdf.face_dilate+0.25*b.sdf.weight_normal)*b.sdf.ratios[0]*0.5;
                for g in b.vertices.chunks_exact(4){
                    let xy=|i:usize| [(1.+g[i].clip_xyw[0])*227.5,(1.-g[i].clip_xyw[1])*157.5];
                    let [left,top]=xy(1);let [right,bottom]=xy(3);
                    if right<=left || bottom<=top {continue}
                    let du=(g[3].uv[0]-g[1].uv[0])/(right-left);let dv=(g[1].uv[1]-g[3].uv[1])/(bottom-top);
                    for y in (top.floor() as i32).max(0)..(bottom.ceil() as i32).min(315) {for x in (left.floor() as i32).max(0)..(right.ceil() as i32).min(455){
                        let px=x as f32+0.5;let py=y as f32+0.5;if px<left||px>=right||py<top||py>=bottom{continue}
                        let u=g[1].uv[0]+(px-left)*du;let v=1.-g[1].uv[1]+(py-top)*dv;let s=sample(&self.atlas,u,v);
                        let d=(0.5*((sample(&self.atlas,u+du,v)-s).abs()+(sample(&self.atlas,u,v+dv)-s).abs())).max(0.00001);
                        let t=((s-(threshold-d))/(2.*d)).clamp(0.,1.);let a=t*t*(3.-2.*t)*b.sdf.face[3]*f32::from(run.color[3])/255.;
                        let i=4*(y as usize*455+x as usize);for j in 0..3{self.pixels[i+j]=(color[j]*255.*a+f32::from(self.pixels[i+j])*(1.-a)).round() as u8} self.pixels[i+3]=(a*255.+f32::from(self.pixels[i+3])*(1.-a)).round() as u8;
                    }}
                }
            }
            self.glyphs=run.glyph_count;
        }
        q.write_texture(self.tex.as_image_copy(),&self.pixels,g::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(455*4),rows_per_image:None},self.tex.size());
        self.last=Some(key.to_owned());self.changes+=1;Ok(())
    }
    pub(crate) fn receipt(&self)->Value {json!({"source_surface":"level3:3878 slot1","source_rt":RT_MAP,"source_label":LABEL,"level_ref":self.last,"glyphs":self.glyphs,"writes":self.changes,"lit_texels":self.pixels.chunks_exact(4).filter(|p|p[..3]!=self.bg[..3]).count(),"scope":"Source orbit summary only; no source moon movie or landed radar yet"})}
}
fn sample(a:&[u8],u:f32,v:f32)->f32{
 let x=(u*1024.-0.5).clamp(0.,1023.);let y=(v*1024.-0.5).clamp(0.,1023.);let i=x.floor() as usize;let j=y.floor() as usize;
 let at=|i:usize,j:usize| f32::from(a[(j*1024+i)*4+3])/255.;let dx=x-i as f32;let dy=y-j as f32;
 (at(i,j)*(1.-dx)+at((i+1).min(1023),j)*dx)*(1.-dy)+(at(i,(j+1).min(1023))*(1.-dx)+at((i+1).min(1023),(j+1).min(1023))*dx)*dy
}