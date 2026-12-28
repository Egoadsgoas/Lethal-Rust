//! Source-bound body/ownership adapter for ordinary generated scrap. No active
//! world registration occurs until the entire native round and its geometry pass.
//! The existing certified apparatus has a different special lifecycle.
#![allow(dead_code)]
use super::{check,source::json_file,Path,F,Vec3,add,sub,unit};
use crate::flashlight_drop::{DropRules,Fall,rotate,item_rest_rotation};
use lre_factory_scrap_handoff::{BoundGeometry,Catalog,native_round::NativeRound};
use lre_original_dungeon::placement::{FactoryEcs,prop_visibility::FloorActivity};
use lre_original_scrap_port::{Source as ScrapSource,Placed,stock_catalog::StockCatalog};
use serde_json::Value as J;
use std::{collections::BTreeMap,sync::Arc};
const FIXTURE:&str="assets/gordion-sale-items-fixture/manifest.json";
const EXTRA_FIXTURE:&str="assets/native-scrap-fixture/manifest.json";
const LEVEL:&str="sharedassets3.assets:34528";
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Kind{LargeAxle,MetalSheet,Engine,Gift,SteeringWheel,DustPan,Bottles}
impl Kind{
    const ALL:[Self;7]=[Self::LargeAxle,Self::MetalSheet,Self::Engine,Self::Gift,Self::SteeringWheel,Self::DustPan,Self::Bottles];
    // Config, prefab, physical Box, primary Mesh, ScanNode, source vertex/triangle count,
    // two-hand, two-handed animation, source sprite and original GrabbableObject component.
    fn refs(self)->(&'static str,&'static str,&'static str,&'static str,&'static str,u64,u64,u8,u8,&'static str,&'static str){match self{
        Self::LargeAxle=>("sharedassets1.assets:17533","sharedassets1.assets:3267","sharedassets1.assets:15444","sharedassets1.assets:1018","sharedassets1.assets:18539",1400,1188,1,1,"sharedassets1.assets:2661","sharedassets1.assets:17784"),
        Self::MetalSheet=>("sharedassets1.assets:17553","sharedassets1.assets:7470","sharedassets1.assets:15381","sharedassets1.assets:834","sharedassets1.assets:17904",272,204,0,0,"sharedassets1.assets:2661","sharedassets1.assets:18952"),
        Self::Engine=>("sharedassets1.assets:17540","sharedassets1.assets:6407","sharedassets1.assets:16072","sharedassets1.assets:1057","sharedassets1.assets:17929",4972,4507,1,1,"sharedassets1.assets:2661","sharedassets1.assets:18643"),
        Self::Gift=>("sharedassets1.assets:17548","sharedassets1.assets:7438","sharedassets1.assets:15365","sharedassets1.assets:935","sharedassets1.assets:18085",510,388,0,0,"sharedassets1.assets:2635","sharedassets1.assets:17785"),
        Self::SteeringWheel=>("sharedassets1.assets:17579","sharedassets1.assets:5694","sharedassets1.assets:15522","sharedassets1.assets:862","sharedassets1.assets:17951",462,332,0,0,"sharedassets1.assets:2661","sharedassets1.assets:18146"),
        Self::DustPan=>("sharedassets1.assets:17537","sharedassets1.assets:7150","sharedassets1.assets:15473","sharedassets1.assets:1082","sharedassets1.assets:18265",105,76,0,0,"sharedassets1.assets:2661","sharedassets1.assets:18046"),
        Self::Bottles=>("sharedassets1.assets:17525","sharedassets1.assets:5686","sharedassets1.assets:15496","sharedassets1.assets:889","sharedassets1.assets:18094",1497,1238,1,0,"sharedassets1.assets:2661","sharedassets1.assets:18088"),
    }}
    fn from_ref(id:&str)->Option<Self>{Self::ALL.into_iter().find(|k|k.refs().0==id)}
    fn extra(self)->bool{!matches!(self,Self::LargeAxle|Self::MetalSheet)}
    fn behavior(self)->&'static str{if self==Self::Gift{"GiftBoxItem"}else{"PhysicsProp"}}
    fn renderer(self)->&'static str{match self{
        Self::LargeAxle=>"sharedassets1.assets:13093",Self::MetalSheet=>"sharedassets1.assets:13917",Self::Engine=>"sharedassets1.assets:13705",Self::Gift=>"sharedassets1.assets:13149",
        Self::SteeringWheel=>"sharedassets1.assets:13141",Self::DustPan=>"sharedassets1.assets:13166",Self::Bottles=>"sharedassets1.assets:13619",
    }}
    fn materials(self)->&'static [u32]{match self{
        Self::LargeAxle=>&[74,76],Self::MetalSheet=>&[207,184],Self::Engine=>&[209,64,184,208,370,380,78],Self::Gift=>&[282],
        Self::SteeringWheel=>&[61],Self::DustPan=>&[92,63],Self::Bottles=>&[112,210],
    }}
}
fn xyz(j:&J)->F<Vec3>{let mut a=[0.;3];for(i,k)in ["x","y","z"].iter().enumerate(){a[i]=j[*k].as_f64().ok_or("missing source vector")? as f32;check(a[i].is_finite(),"invalid source vector")?}Ok(a)}
fn bounded_path(base:&Path,j:&J)->F<std::path::PathBuf>{let p=Path::new(j.as_str().ok_or("missing authored asset path")?);
    check(p.components().all(|c|matches!(c,std::path::Component::Normal(_))),"invalid scrap asset path")?;
    let path=base.join(p);check(std::fs::metadata(&path)?.is_file(),"missing authored scrap asset")?;Ok(path)
}
fn check_material_slots(base:&Path,j:&J,want:&[u32],extra:bool)->F<()>{
    let slots=j.as_array().ok_or("missing authored stock materials")?;
    check(slots.len()==want.len(),"wrong stock material section count")?;
    for (m,id) in slots.iter().zip(want){
        let ref_id=format!("sharedassets1.assets:{id}");
        let file=bounded_path(base,&m["material"])?;let mat=json_file(&file)?;
        check(m["material_id"]==ref_id&&mat["source_id"]==ref_id,"stock submesh uses wrong material")?;
        if !m["texture"].is_null(){bounded_path(base,&m["texture"])?;}
        if extra{
            check(mat["source_shader"]=="globalgamemanagers.assets:156"&&m["source_shader"]==mat["source_shader"],"wrong native source shader binding")?;
            let tex=m["native_texture_slots"].as_array().ok_or("missing source texture property bindings")?;
            check(m["native_texture_slots"]==mat["native_texture_slots"],"source texture slots disagree with material receipt")?;
            for t in tex{
                bounded_path(base,&t["path"])?;
                check(t["source_texture_id"].as_str().is_some_and(|s|s.starts_with("sharedassets1.assets:")),"foreign texture source")?;
            }
        }
    }
    Ok(())
}
fn check_obj_submeshes(base:&Path,row:&J,expected_v:u64,expected_tri:u64)->F<()>{
    let path=bounded_path(base,&row["mesh"])?;
    check(std::fs::metadata(&path)?.len()<16*1024*1024,"oversized authored mesh")?;
    let source=std::fs::read_to_string(path)?;
    let mut total=[0u64;3];let mut actual=vec![];
    for line in source.lines(){
        let mut words=line.split_ascii_whitespace();let Some(k)=words.next()else{continue};
        match k{
            "v"|"vt"|"vn"=>{
                let i=match k{"v"=>0,"vt"=>1,_=>2};
                let p:Result<Vec<f32>,_>=words.map(str::parse::<f32>).collect();let p=p?;
                check(p.len()==if k=="vt"{2}else{3},"invalid OBJ coordinate count")?;
                check(p.into_iter().all(f32::is_finite),"nonfinite authored geometry")?;total[i]+=1;
            }
            "g"=>{
                let name=words.next().ok_or("missing source submesh id")?;
                check(name==format!("submesh_{}",actual.len()),"wrong source submesh ordering")?;
                actual.push(0u64);
            }
            "f"=>{
                let ids:Vec<_>=words.collect();check(ids.len()==3,"nontriangle source mesh")?;
                for v in ids{
                    let idx:Result<Vec<u64>,_>=v.split('/').map(str::parse::<u64>).collect();let idx=idx?;
                    check(idx.len()==3&&idx.iter().zip(total).all(|(&x,n)|x>0&&x<=n),"stock OBJ index outside authored streams")?;
                }
                *actual.last_mut().ok_or("faces without source section")?+=1;
            }
            _=>return Err("unexpected authored mesh syntax".into())
        }
    }
    let source=row["native_submeshes"].as_array().ok_or("missing source submesh records")?;
    check(total==[expected_v;3]&&actual.iter().sum::<u64>()==expected_tri&&actual.len()==source.len(),"stock mesh source counts mismatch")?;
    for (actual,sub) in actual.into_iter().zip(source){
        check(sub["topology"]==0&&sub["baseVertex"]==0&&sub["indexCount"].as_u64()==Some(actual*3),"wrong authored submesh range")?;
    }
    Ok(())
}
fn check_png_header(base:&Path,j:&J)->F<()>{
    use std::io::Read;let path=bounded_path(base,&j["path"])?;
    let mut data=[0u8;24];std::fs::File::open(path)?.read_exact(&mut data)?;
    let w=u32::from_be_bytes(data[16..20].try_into().unwrap());let h=u32::from_be_bytes(data[20..24].try_into().unwrap());
    check(&data[..8]==b"\x89PNG\r\n\x1a\n"&&&data[12..16]==b"IHDR"&&w>0&&h>0&&w<=4096&&h<=4096&&j["width"]==w&&j["height"]==h,
        "stock source icon PNG dimensions mismatch")
}
fn unity_euler(deg:Vec3)->[f32;4]{
    let [x,y,z]=deg.map(f32::to_radians);
    use rapier3d::na::{UnitQuaternion as Q,Vector3 as V};
    let q=Q::from_axis_angle(&V::y_axis(),y)*Q::from_axis_angle(&V::x_axis(),x)*Q::from_axis_angle(&V::z_axis(),z);
    let q=q.quaternion();[q.i,q.j,q.k,q.w]
}
pub(crate) struct Spec{
    pub kind:Kind,pub source_item:&'static str,pub prefab:&'static str,pub collider:&'static str,pub mesh:&'static str,pub icon:&'static str,
    pub scan_ref:&'static str,pub grabbable:&'static str,pub scan_min:f32,pub scan_max:f32,pub scan_offset:Vec3,pub source_scan_initial_value:i32,
    pub two_handed:bool,pub two_handed_animation:bool,pub weight:f32,pub conductive:bool,pub base_min:i32,pub base_max_exclusive:i32,
    pub scale:Vec3,center:Vec3,half:Vec3,pub drop:DropRules,
    pub held_offset:Vec3,pub held_euler_offset:Vec3,pub native_lods:usize,pub negative_winding:bool,pub behavior_admitted:bool,pub presentation_admitted:bool,
}
impl Spec{
    pub fn load(root:&Path,kind:Kind,cat:&StockCatalog)->F<Self>{
        let extra=kind.extra();
        let path=root.join(if extra{EXTRA_FIXTURE}else{FIXTURE});check(std::fs::metadata(&path)?.len()<512*1024,"oversized scrap fixture")?;
        let j=json_file(&path)?;let (id,prefab,collider,mesh,scan,vertices,tris,two,anim,icon,grabbable)=kind.refs();
        let row=&j["items"][id];let f=&row["native_item_fields"];let b=&row["original_collider_fields"];let a=&row["ancestry"][0];
        let raw=cat.get(id).ok_or("unknown typed stock Item")?;
        let conductive=raw.conductive.ok_or("no verified conductivity flag")?;
        check(j["schema"]==1&&j["source_spawning_level"]==LEVEL&&row["source_item_id"]==id&&row["source_prefab_id"]==prefab&&row["source_prefab_layer"]==6
            &&row["source_prefab_tag"]==20000&&row["shape_source_id"]==collider&&b["m_GameObject"]["ref"]==prefab
            &&b["m_Enabled"]==true&&b["m_IsTrigger"]==false&&a["active"]==true&&a["object_id"]==prefab
            &&row["pickup_component_id"]==grabbable&&row["pickup_component_script"]["class"]==kind.behavior()
            &&row["renderer_ref"]==kind.renderer()&&row["native_pickup_fields"]["grabbable"]==1&&row["native_pickup_fields"]["itemProperties"]["ref"]==id
            &&f["spawnPrefab"]["ref"]==prefab&&f["itemId"]==raw.serialized_item_id&&f["isScrap"]==1&&f["twoHanded"]==two&&f["twoHandedAnimation"]==anim
            &&f["requiresBattery"]==0&&f["isConductiveMetal"]==u8::from(conductive)&&f["itemSpawnsOnGround"]==1
            &&f["itemIcon"]["ref"]==icon&&raw.sprite.as_deref().is_none_or(|s|s==icon)
            &&raw.prefab.as_deref()==Some(prefab)&&raw.name==f["itemName"].as_str().ok_or("missing source name")?
            &&raw.is_scrap&&raw.two_handed==(two==1)&&f["minValue"]==raw.base_min&&f["maxValue"]==raw.base_max_exclusive
            &&f["weight"].as_f64().map(|n|n as f32)==Some(raw.carry_weight),"typed scrap fixture/catalog identity mismatch")?;
        check(row["mesh_geometry"]["source_id"]==mesh&&row["mesh_geometry"]["vertices"]==vertices&&row["mesh_geometry"]["triangles"]==tris&&row["mesh_geometry"]["uv0"]==true&&row["mesh_geometry"]["normals"]==true,"wrong stock scrap mesh")?;
        let base=path.parent().unwrap();let mesh_path=bounded_path(base,&row["mesh_geometry"]["mesh"])?;
        check(std::fs::metadata(mesh_path)?.len()<16*1024*1024,"oversized stock mesh")?;
        check_material_slots(base,&row["source_material_slots"],kind.materials(),extra)?;
        let scale=xyz(&a["localScale"])?;let center=xyz(&b["m_Center"])?;let size=xyz(&b["m_Size"])?;
        check(scale.into_iter().all(|n|n.abs()>1e-8)&&size.into_iter().all(|n|n>0.),"zero prefab/collider extent")?;
        let mut native_lods=0;let negative_winding=scale.into_iter().product::<f32>()<0.;
        let scaled_center:Vec3=std::array::from_fn(|i|center[i]*scale[i]);
        let scaled_half:Vec3=std::array::from_fn(|i|size[i]*scale[i].abs()*0.5);
        if extra{
            check(row["native_render_admitted"]==false&&row["native_item_fields"]["meshVariants"].as_array().is_some_and(Vec::is_empty)
                &&row["native_item_fields"]["materialVariants"].as_array().is_some_and(Vec::is_empty),
                "fixture may not grant actual native visual admission")?;
            for i in 0..3{
                check(row["physical_scaled_center_m"][i].as_f64().is_some_and(|x|(x-scaled_center[i] as f64).abs()<0.00001)
                    &&row["physical_scaled_half_extents_m"][i].as_f64().is_some_and(|x|(x-scaled_half[i] as f64).abs()<0.00001),
                    "signed source collider scaling mismatch")?;
            }
            let visuals=row["native_visual_instances"].as_array().ok_or("missing genuine source visual list")?;
            let lods=row["native_lod_groups"].as_array().ok_or("missing exact LOD data")?;
            native_lods=lods.len();
            check(visuals.len()==if kind==Kind::Bottles{2}else{1},"wrong source renderer count")?;
            check(native_lods==usize::from(kind==Kind::Bottles),"missing source LOD or unexpected extra renderer")?;
            for v in visuals{
                let primary=v["renderer_id"]==kind.renderer();
                let (asset,verts,tri)=if primary{(mesh,vertices,tris)}else{
                    check(kind==Kind::Bottles&&v["renderer_id"]=="sharedassets1.assets:13551","unexpected non-root visible mesh")?;
                    ("sharedassets1.assets:1003",334,144)
                };
                check(v["mesh_id"]==asset&&v["geometry"]["vertices"]==verts&&v["geometry"]["triangles"]==tri&&
                    v["geometry"]["uv0"]==true&&v["geometry"]["normals"]==true&&v["negative_transform_parity"]==negative_winding,
                    "source visual identity or signed parity mismatch")?;
                check_obj_submeshes(base,v,verts,tri)?;
                check_material_slots(base,&v["materials_by_submesh"],kind.materials(),true)?;
            }
            if kind==Kind::Bottles{
                let l=&lods[0]["fields"];let levels=l["m_LODs"].as_array().ok_or("missing native LOD thresholds")?;
                check(lods[0]["source_id"]=="sharedassets1.assets:17371"&&l["m_Enabled"]==true&&l["m_FadeMode"]==1&&l["m_AnimateCrossFading"]==true
                    &&levels.len()==2&&levels[0]["renderers"][0]["renderer"]["ref"]==kind.renderer()
                    &&levels[1]["renderers"][0]["renderer"]["ref"]=="sharedassets1.assets:13551"
                    &&levels[0]["screenRelativeHeight"].as_f64().is_some_and(|x|(x-0.28193345665).abs()<0.000001)
                    &&levels[1]["screenRelativeHeight"].as_f64().is_some_and(|x|(x-0.02560831979).abs()<0.000001),
                    "authored Bottle LOD/cross-fade mismatch")?;
            }
            let image=&row["original_item_sprite"];
            check(image["source_sprite_id"]==icon,"wrong stock HUD source icon")?;
            check_png_header(base,image)?;
        }
        let scan_row=&row["source_scan_node"];let sf=&scan_row["original_scan_fields"];
        check(scan_row["source_id"]==scan&&scan_row["source_scan_layer"]==22&&sf["requiresLineOfSight"]==1&&sf["nodeType"]==2&&sf["scrapValue"]==(if kind==Kind::Gift{60}else{0}),"invalid source scanner binding")?;
        let si=xyz(&scan_row["original_local_fields"]["m_LocalPosition"])?;
        // Serialized scan value is not the generated synchronized price.
        let source_scan_initial_value=sf["scrapValue"].as_i64().ok_or("missing source scan placeholder value")? as i32;
        let scan_min=sf["minRange"].as_f64().ok_or("no scan range")? as f32;let scan_max=sf["maxRange"].as_f64().ok_or("no scan range")? as f32;
        check(scan_min>=0.&&scan_max>scan_min,"invalid source scanner range")?;
        let drop=DropRules::load(&root.join("assets"))?.ok_or("missing shared GrabbableObject curves")?.for_item(f)?;
        Ok(Self{kind,source_item:id,prefab,collider,mesh,icon,scan_ref:scan,grabbable,scan_min,scan_max,source_scan_initial_value,
            scan_offset:std::array::from_fn(|i|si[i]*scale[i]),two_handed:raw.two_handed,two_handed_animation:anim==1,weight:raw.carry_weight,conductive,
            base_min:raw.base_min,base_max_exclusive:raw.base_max_exclusive,scale,
            held_offset:xyz(&f["positionOffset"])?,held_euler_offset:xyz(&f["rotationOffset"])?,
            native_lods,negative_winding,behavior_admitted:kind.behavior()=="PhysicsProp",presentation_admitted:false,
            center:scaled_center,half:scaled_half,drop})
    }
    fn checked_placed(&self,source:&ScrapSource,level:&str,p:&Placed)->F<()>{
        let d=source.bind_drop(level,p)?;
        check(d.config_ref==self.source_item&&d.prefab==self.prefab&&d.grabbable_component==self.grabbable&&d.grabbable_class==self.kind.behavior()&&p.synchronized_scrap_value>=0&&p.world.into_iter().all(f32::is_finite),
            "scrap plan actor must bind exact source Item and original value")?;Ok(())
    }
    fn origin_rotation(&self)->[f32;4]{
        // Authored Z-X-Y Euler order on initial native generation, not player's discard yaw.
        unity_euler(self.drop.rest)
    }
    pub fn held_pose(&self,holder:Pose)->Option<Pose>{
        if !holder.position.into_iter().chain(holder.rotation).all(f32::is_finite) ||
            (holder.rotation.into_iter().map(|n|n*n).sum::<f32>()-1.).abs()>0.002{return None}
        let [x,y,z,w]=holder.rotation;let [a,b,c,d]=unity_euler(self.held_euler_offset);
        let q=[w*a+x*d+y*c-z*b,w*b-x*c+y*d+z*a,w*c+x*b-y*a+z*d,w*d-x*a-y*b-z*c];
        Some(Pose{position:add(holder.position,rotate(holder.rotation,self.held_offset)),rotation:q})
    }
    fn ray(&self,pose:Pose,eye:Vec3,dir:Vec3,max:f32,blocker:Option<f32>)->Option<f32>{
        let d=unit(dir).ok()?;let cap=max.min(blocker.unwrap_or(max));if !cap.is_finite()||cap<=0.{return None}
        let [x,y,z,w]=pose.rotation;let inv=[-x,-y,-z,w];let ray=rotate(inv,d);let eye=sub(rotate(inv,sub(eye,pose.position)),self.center);
        let(mut lo,mut hi)=(0f32,cap);let mut outside=false;
        for i in 0..3{outside|=eye[i].abs()>self.half[i];if ray[i].abs()<1e-7{if eye[i].abs()>self.half[i]{return None}}
            else{let a=(-self.half[i]-eye[i])/ray[i];let b=(self.half[i]-eye[i])/ray[i];lo=lo.max(a.min(b));hi=hi.min(a.max(b));if hi<lo{return None}}}
        outside.then_some(lo)
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Pose{pub position:Vec3,pub rotation:[f32;4]}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum Side{Factory,Moon,Ship}
#[derive(Clone,Copy)]
enum Ownership{
    World{side:Side,pose:Pose,fall:Option<Fall>},
    Local{slot:u8}, Enemy{entity:u64}, Company{visit:u64,pose:Pose},
}
pub(crate) struct Actor{
    pub instance_id:u64,pub spec:Arc<Spec>,pub value:i32,pub source_marker:String,
    owner:Ownership,known:bool,touched:bool,
}
impl Actor{
    fn new(id:u64,spec:Arc<Spec>,p:&Placed)->F<Self>{
        check(id!=0&&p.item==spec.source_item&&p.prefab==spec.prefab&&p.world.into_iter().all(f32::is_finite)&&p.synchronized_scrap_value>=0,"wrong generated scrap actor")?;
        let pose=Pose{position:p.world,rotation:spec.origin_rotation()};
        Ok(Self{instance_id:id,spec,value:p.synchronized_scrap_value,source_marker:p.marker.clone(),owner:Ownership::World{side:Side::Factory,pose,fall:None},known:false,touched:false})
    }
    pub fn pose(&self,side:Side)->Option<Pose>{match self.owner{
        Ownership::World{side:s,pose,..} if s==side||(s==Side::Ship&&side==Side::Moon)||(s==Side::Moon&&side==Side::Ship)=>Some(pose),
        Ownership::Company{pose,..} if side!=Side::Factory=>Some(pose),_=>None,
    }}
    pub fn aim(&self,side:Side,eye:Vec3,d:Vec3,max:f32,blocker:Option<f32>)->Option<f32>{
        if !matches!(self.owner,Ownership::World{..}){return None}self.spec.ray(self.pose(side)?,eye,d,max,blocker)
    }
    /// Caller supplies actual obstacle distance and atomically reserves the genuine
    /// inventory slot. A blocked ray or rejected reservation cannot change ownership.
    pub fn take_local(&mut self,side:Side,eye:Vec3,direction:Vec3,max:f32,blocker:Option<f32>,slot:u8,
        reserve:impl FnOnce(u64,u8,bool)->bool)->bool{
        if slot>=4||self.aim(side,eye,direction,max,blocker).is_none()||!reserve(self.instance_id,slot,self.spec.two_handed){return false}
        self.owner=Ownership::Local{slot};self.known=true;self.touched=true;true
    }
    pub fn take_enemy(&mut self,entity:u64,accept:impl FnOnce(u64,u64)->bool)->bool{
        if entity==0||!matches!(self.owner,Ownership::World{..})||!accept(entity,self.instance_id){return false}
        self.owner=Ownership::Enemy{entity};true
    }
    pub fn local_slot(&self)->Option<u8>{if let Ownership::Local{slot}=self.owner{Some(slot)}else{None}}
    pub fn enemy_owner(&self)->Option<u64>{if let Ownership::Enemy{entity}=self.owner{Some(entity)}else{None}}
    pub fn drop_from_local(&mut self,side:Side,start:Pose,supported_target:Vec3,yaw:f32,
        release:impl FnOnce(u64,u8)->bool)->bool{
        let Some(slot)=self.local_slot() else{return false};
        let Some(f)=Fall::new(&self.spec.drop,start.position,start.rotation,supported_target,yaw)else{return false};
        if !release(self.instance_id,slot){return false}
        self.owner=Ownership::World{side,pose:start,fall:Some(f)};true
    }
    pub fn put_on_counter(&mut self,visit:u64,position:Vec3,yaw:f32,
        confirm_transfer:impl FnOnce(u64,u8)->bool)->bool{
        let Some(slot)=self.local_slot() else{return false};let Some(rotation)=item_rest_rotation(&self.spec.drop,yaw)else{return false};
        if visit==0||!position.into_iter().all(f32::is_finite)||!confirm_transfer(self.instance_id,slot){return false}
        self.owner=Ownership::Company{visit,pose:Pose{position,rotation}};true
    }
    pub fn tick(&mut self,dt:f32){
        if let Ownership::World{pose,fall,..}=&mut self.owner{if let Some(f)=fall{
            let (position,rotation,done)=f.step(dt,&self.spec.drop);*pose=Pose{position,rotation};if done{*fall=None;}
        }}
    }
    pub fn in_ship(&self,local_in_ship:bool,bounds:[[f32;3];2])->bool{
        match self.owner{Ownership::Local{..}=>local_in_ship,Ownership::World{side:Side::Ship|Side::Moon,pose,..}=> (0..3).all(|i|bounds[0][i]<=pose.position[i]&&pose.position[i]<=bounds[1][i]),_=>false}
    }
}
pub(crate) struct PreparedNativeLoot<'world>{world:&'world FactoryEcs,pub source:ScrapSource,pub round:NativeRound,pub catalogue:StockCatalog}
impl<'world> PreparedNativeLoot<'world>{
    pub fn prepare(root:&Path,world:&'world FactoryEcs)->F<Self>{
        let source_path=root.join("scrap-port/original-scrap-sources.json");let source=ScrapSource::load(&source_path)?;
        let marker=Catalog::load(&source_path)?;let geom=BoundGeometry::bind(&marker,world)?;
        let doc=json_file(&root.join("assets/private-factory-fixtures/seed139-active-prop-state.json"))?;
        let activity=FloorActivity::from_source_replay(&doc,world)?;
        let round=NativeRound::from_generated_floor(&geom,&activity,&source,LEVEL)?;
        let mut catalogue=StockCatalog::load(&root.join("assets/original-gameplay-serialized.json"),&source)?;
        catalogue.bind_verified_conductivity(&root.join("ship-walk/weather-data/stock-weather-v81.json"))?;
        Ok(Self{world,source,round,catalogue})
    }
    /// Fails before allocating even one actor if ANY navigation/model/input is unresolved.
    /// No world side effects, no replacement of unsupported types, no invented coordinates.
    pub fn try_admit_all_direct(&self,root:&Path,world:&FactoryEcs,first_id:u64)->F<BTreeMap<u64,Actor>>{
        check(std::ptr::eq(world,self.world)&&world.certified_map_seed()==Some(self.round.map_seed())&&first_id>0,"incorrect generated floor identity")?;
        let placements=self.round.direct_placements_if_complete(&self.source)?;
        let mut staged=vec![];
        for p in placements{
            let kind=Kind::from_ref(&p.item).ok_or_else(||format!("{} has no admitted physical world/held presentation",p.item))?;
            let spec=Arc::new(Spec::load(root,kind,&self.catalogue)?);spec.checked_placed(&self.source,self.round.level_id(),&p)?;
            check(spec.behavior_admitted&&spec.presentation_admitted,"required special behavior or native world/held presentation has not been admitted")?;
            let p_up=add(p.world,[0.,0.25,0.]);
            let support=world.raycast_with_triggers(p_up,[0.,-1.,0.],4.,u32::MAX,None,false)?;
            check(support.is_some_and(|h|h.normal[1]>0.5),"no real upward-facing placement support")?;
            staged.push((spec,p));
        }
        check(first_id.checked_add(staged.len() as u64).is_some(),"stock authority id overflow")?;
        let mut actors=BTreeMap::new();
        for (i,(spec,p)) in staged.into_iter().enumerate(){let id=first_id+i as u64;actors.insert(id,Actor::new(id,spec,&p)?);}
        Ok(actors)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn real_floor_plan_and_exact_stock_specs_without_invented_spawns()->F<()>{
        use crate::factory_floor::CertifiedFloor;
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let floor=CertifiedFloor::from_source_override(root,139)?;
        let stage=PreparedNativeLoot::prepare(root,&floor.geometry)?;
        let stage2=PreparedNativeLoot::prepare(root,&floor.geometry)?;
        assert_eq!((stage.round.direct_inputs(),stage.round.nav_inputs()),(8,30));
        assert_eq!(serde_json::to_value(stage.round.prepared())?,serde_json::to_value(stage2.round.prepared())?);
        assert!(stage.round.pending_nav()>0);
        assert!(stage.try_admit_all_direct(root,&floor.geometry,100).is_err());
        for kind in [Kind::LargeAxle,Kind::MetalSheet]{
            let sp=Spec::load(root,kind,&stage.catalogue)?;
            let pose=Pose{position:[0.;3],rotation:sp.origin_rotation()};
            let c=rotate(pose.rotation,sp.center);let from=add(c,[0.,3.,0.]);
            let d=sp.ray(pose,from,[0.,-1.,0.],6.,None).ok_or("source collider miss")?;
            assert!(d>0.);assert_eq!(sp.ray(pose,from,[0.,-1.,0.],6.,Some(d*0.5)),None);
            assert_eq!(sp.icon,"sharedassets1.assets:2661");assert!(sp.conductive);
            println!("{:?}: source {} {}, weight {:.3}kg, collider {:?}, ray {:.3}m",kind,sp.source_item,sp.prefab,(sp.weight-1.)*105.*0.45359237,sp.half,d);
        }
        println!("native independent plan: {} marker inputs ({} direct, {} nav); {} planned; {} pending real nav queries; 0 actors admitted",stage.round.markers().len(),stage.round.direct_inputs(),stage.round.nav_inputs(),stage.round.prepared().spawned.len(),stage.round.pending_nav());
        println!("planned source identities: {:?}",stage.round.prepared().spawned.iter().map(|p|(&p.item,p.direct_only().is_some())).collect::<Vec<_>>());
        Ok(())
    }
    #[cfg(feature="native-loot-fit-qa")]
    #[test]
    #[ignore="explicit local active Recast bake and new source fixture audit"]
    fn all_eleven_placements_use_exact_oriented_source_boxes()->F<()>{
        use crate::factory_floor::CertifiedFloor;
        use lre_factory_scrap_handoff::native_nav::NativeApprox;
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let floor=CertifiedFloor::from_source_override(root,139)?;let w=&*floor.geometry;
        let prepared=PreparedNativeLoot::prepare(root,w)?;
        let marker=Catalog::load(&root.join("scrap-port/original-scrap-sources.json"))?;
        let geom=BoundGeometry::bind(&marker,w)?;
        let doc=json_file(&root.join("assets/private-factory-fixtures/seed139-active-prop-state.json"))?;
        let activity=FloorActivity::from_source_replay(&doc,w)?;
        let input=root.join("target/qa-crawler-world-20261228/seed139-active-nav-input.json");
        let bake=root.join("target/qa-native-scrap-nav-20261228/fresh-active-reference.json");
        let nav=NativeApprox::bind(&root.join("assets"),&geom,&activity,&input,&bake)?;
        let complete=nav.resolve_complete(&prepared.source,&prepared.round)?;
        assert_eq!(complete.placements.len(),11);
        assert_eq!(complete.witnesses.len(),11);
        let mut rows=vec![];let mut boxes=vec![];
        for (p,witness) in complete.placements.iter().zip(&complete.witnesses){
            check(p.item==witness.item&&p.marker==witness.marker&&p.world==witness.final_position,"placement/witness mismatch")?;
            let k=Kind::from_ref(&p.item).ok_or("missing source body for planned type")?;
            let sp=Spec::load(root,k,&prepared.catalogue)?;
            sp.checked_placed(&prepared.source,prepared.round.level_id(),p)?;
            let q=sp.origin_rotation();let center=add(p.world,rotate(q,sp.center));
            let hit=w.overlaps_scrap_cuboid(center,q,sp.half,u32::MAX)?;
            let rows_hit:Vec<_>=hit.iter().filter_map(|ent|w.collider_components.get(ent).map(|c|serde_json::json!({"source":c.source,"slot":w.source_slot(c.owner),"layer":c.layer}))).collect();
            let dy=(0..3).map(|i|{let mut a=[0.;3];a[i]=1.;rotate(q,a)[1].abs()*sp.half[i]}).sum::<f32>();
            let bottom=center[1]-dy;let relative_support=bottom-witness.support[1];
            let message=serde_json::json!({"item":p.item,"marker":p.marker,"prefab":sp.prefab,"collider":sp.collider,"root":p.world,"orientation":q,"center_world":center,"half_extents":sp.half,
                "support":witness.support,"support_source":witness.support_collider,"bottom_minus_support_m":relative_support,
                "exact_obb_overlaps":rows_hit,"clear":hit.is_empty(),"behavior_admitted":sp.behavior_admitted,"presentation_admitted":sp.presentation_admitted});
            println!("extent {} {} relative bottom {:.4}m, exact overlaps {:?}, native held/world admitted false",p.item,p.marker,relative_support,rows_hit);
            rows.push(message);
            let [x,y,z,s]=q;let orient=rapier3d::na::UnitQuaternion::new_normalize(rapier3d::na::Quaternion::new(s,x,y,z));
            let iso=rapier3d::na::Isometry3::from_parts(rapier3d::na::Translation3::from(rapier3d::na::Vector3::from(center)),orient);
            let shape=rapier3d::parry::shape::Cuboid::new(rapier3d::na::Vector3::from(sp.half));boxes.push((iso,shape));
        }
        let mut pairs=vec![];
        for i in 0..boxes.len(){for j in i+1..boxes.len(){
            let (a,sa)=&boxes[i];let (b,sb)=&boxes[j];
            if rapier3d::parry::query::intersection_test(a,sa,b,sb).map_err(|_|"unsupported native scrap-box intersection pair")?{
                pairs.push([i,j]);
            }
        }}
        let clear=rows.iter().filter(|r|r["clear"]==true).count();
        let receipt=serde_json::json!({"schema":1,"mapSeed":139,"actual_unity_nav":false,"no_spawn":true,"checked_source_boxes":rows.len(),"no_relocated_positions":true,"clear_of_enabled_nontrigger_world":clear,
            "object_pair_overlaps":pairs,"rows":rows,"scope":"Read-only conservative exact source OBB against all admitted nontrigger collision layers at native supported positions; contact included. Does not grant runtime admission, correct placement or parity."});
        std::fs::write(root.join("target/qa-native-scrap-nav-20261228/native-item-extent-fit.json"),serde_json::to_vec_pretty(&receipt)?)?;
        println!("{} clear of world / 11; {} object pairs overlap; 0 admitted actors",clear,pairs.len());
        Ok(())
    }
    #[test]fn five_new_intact_source_fixtures_keep_signed_shapes_lod_and_held_offsets()->F<()>{
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let source=ScrapSource::load(&root.join("scrap-port/original-scrap-sources.json"))?;
        let mut cat=StockCatalog::load(&root.join("assets/original-gameplay-serialized.json"),&source)?;
        cat.bind_verified_conductivity(&root.join("ship-walk/weather-data/stock-weather-v81.json"))?;
        for kind in [Kind::Engine,Kind::Gift,Kind::SteeringWheel,Kind::DustPan,Kind::Bottles]{
            let s=Spec::load(root,kind,&cat)?;
            assert!(!s.presentation_admitted);assert_eq!(s.behavior_admitted,kind!=Kind::Gift);
            assert_eq!(s.native_lods,usize::from(kind==Kind::Bottles));assert_eq!(s.negative_winding,kind==Kind::Engine);
            assert_eq!(s.icon,if kind==Kind::Gift{"sharedassets1.assets:2635"}else{"sharedassets1.assets:2661"});
            if kind==Kind::Engine{assert!(s.scale.into_iter().all(|n|n<0.));assert!(s.center[0]>0.&&s.center[1]<0.);}
            assert!(s.half.into_iter().all(|n|n>0.));
            if kind==Kind::Bottles{assert!(s.two_handed&&!s.two_handed_animation);}
            if kind==Kind::DustPan{assert_eq!(s.weight,1.);}
            let pose=Pose{position:[0.;3],rotation:s.origin_rotation()};
            let c=rotate(pose.rotation,s.center);let from=add(c,[0.,3.,0.]);let ray=s.ray(pose,from,[0.,-1.,0.],6.,None).ok_or("source body test ray missed")?;
            assert!(ray>0.&&s.ray(pose,from,[0.,-1.,0.],6.,Some(ray*0.5)).is_none());
            let holder=Pose{position:[4.,3.,2.],rotation:[0.,0.70710677,0.,0.70710677]};let h=s.held_pose(holder).unwrap();
            let want=add(holder.position,rotate(holder.rotation,s.held_offset));
            assert!(h.position.into_iter().zip(want).all(|(a,b)|(a-b).abs()<0.00001));
            assert!((h.rotation.into_iter().map(|n|n*n).sum::<f32>()-1.).abs()<0.0001);
            assert!(h.rotation!=holder.rotation&&s.held_pose(Pose{position:[0.;3],rotation:[0.;4]}).is_none());
            println!("{:?}: {} | mesh {} | center {:?}, half {:?}, hold {:?}; LODs {}; behavior/presentation {}/{}",kind,s.source_item,s.mesh,s.center,s.half,s.held_offset,s.native_lods,s.behavior_admitted,s.presentation_admitted);
        }
        Ok(())
    }
    #[test]fn isolated_stock_body_transfer_has_exclusive_ownership_and_no_value_change()->F<()>{
        use lre_original_scrap_port::PlacementSource;
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let source=ScrapSource::load(&root.join("scrap-port/original-scrap-sources.json"))?;
        let level=source.levels.iter().find(|l|l.id==LEVEL).unwrap();
        let mut catalog=StockCatalog::load(&root.join("assets/original-gameplay-serialized.json"),&source)?;
        catalog.bind_verified_conductivity(&root.join("ship-walk/weather-data/stock-weather-v81.json"))?;
        for kind in [Kind::LargeAxle,Kind::MetalSheet]{
            let spec=Arc::new(Spec::load(root,kind,&catalog)?);
            // Explicit isolated transition fixture, NOT a level's authoritative roll or a nav witness.
            let value=catalog.get(spec.source_item).unwrap().nominal_roll_range(source.multiplier.scrap_value)?.0;
            let index=level.roster.iter().position(|r|r.item.as_deref()==Some(spec.source_item)).unwrap();
            let p=Placed{roster_index:index,item:spec.source_item.into(),prefab:spec.prefab.into(),marker:"isolated-unit-pose".into(),world:[0.,1.5,0.],
                source:PlacementSource::Marker,individual_initial_scrap_value:value,synchronized_scrap_value:value};
            spec.checked_placed(&source,LEVEL,&p)?;
            let mut actor=Actor::new(47,spec.clone(),&p)?;
            let pose=actor.pose(Side::Factory).unwrap();let center=add(pose.position,rotate(pose.rotation,spec.center));let eye=add(center,[0.,3.,0.]);let d=[0.,-1.,0.];
            let hit=actor.aim(Side::Factory,eye,d,5.,None).unwrap();
            assert!(!actor.take_local(Side::Factory,eye,d,5.,Some(hit*0.5),0,|_,_,_|panic!("blocked ray reserved a slot")));
            assert!(!actor.take_local(Side::Factory,eye,d,5.,None,50,|_,_,_|panic!("scrap entered utility")));
            assert!(!actor.take_local(Side::Factory,eye,d,5.,None,2,|_,_,_|false));
            assert!(actor.take_local(Side::Factory,eye,d,5.,None,2,|id,slot,two|id==47&&slot==2&&two==spec.two_handed));
            assert!(actor.pose(Side::Factory).is_none()&&actor.local_slot()==Some(2));
            assert!(!actor.take_enemy(12,|_,_|panic!("enemy stole a local item")));
            let start=Pose{position:[4.,2.,4.],rotation:pose.rotation};let target=[4.,0.4,4.];
            assert!(!actor.drop_from_local(Side::Ship,start,target,30.,|_,_|false));assert_eq!(actor.local_slot(),Some(2));
            assert!(actor.drop_from_local(Side::Ship,start,target,30.,|id,s|id==47&&s==2));for _ in 0..180{actor.tick(crate::DT)}
            assert_eq!(actor.local_slot(),None);assert_eq!(actor.pose(Side::Ship).unwrap().position,target);
            assert!(actor.in_ship(false,[[2.,0.,2.],[6.,3.,6.]]));assert_eq!(actor.value,value);
            assert!(actor.take_enemy(12,|owner,id|owner==12&&id==47));assert_eq!(actor.enemy_owner(),Some(12));
            assert!(actor.pose(Side::Ship).is_none());assert!(!actor.in_ship(true,[[2.,0.,2.],[6.,3.,6.]]));
            assert_eq!(actor.instance_id,47);assert_eq!(actor.value,value);
        }
        Ok(())
    }
}

