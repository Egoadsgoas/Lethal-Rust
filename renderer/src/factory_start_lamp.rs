//! The single deterministic StartRoom lamp. Unverified power histories do not illuminate it.
use super::{R,Value,Path,json};
use crate::source_lights::{Rig,Light,linear,kelvin,hd_spot_cone};
use bytemuck::Zeroable;
const ID:&str="sharedassets3.assets:32646";const PREFAB:&str="sharedassets3.assets:2840";
pub(in crate::client_graphics) struct StartLamp {pub(in crate::client_graphics) dark:Rig,pub(in crate::client_graphics) lit:Rig,pub(in crate::client_graphics) receipt:Value,pub(in crate::client_graphics) active:bool,pub(in crate::client_graphics) native_shadow_params:Value,pub(in crate::client_graphics) hd_shadow_params:Value}
fn number(x:&Value)->R<f32>{x.as_f64().filter(|x|x.is_finite()&&x.abs()<1e7).map(|x|x as f32).ok_or("invalid original Factory light value".into())}
fn mirrored(v:&Value)->R<[f32;3]>{if v.as_array().is_none_or(|a|a.len()!=3){return Err("invalid world transform".into())}Ok([-number(&v[0])?,number(&v[1])?,number(&v[2])?])}
impl StartLamp{
 pub(in crate::client_graphics) fn load(root:&Path)->R<Self>{
    let s=super::super::src_read(&root.join("assets/private-factory-fixtures/seed139-authored-lights.json"))?;
    let binding=super::super::src_read(&root.join("assets/private-factory-fixtures/seed139-startroom-light-and-camera-layers.json"))?;
    let b=&binding["startRoomLight"];
    if b["light"]!=ID||b["sourceSlot"]!=1||b["prefab"]!=PREFAB||b["animator"]!="sharedassets3.assets:32447"||b["controller"]!="sharedassets1.assets:2551"||b["defaultOn"]!=false||b["states"][0]["keys"]!=json!([[0.0,false]])||b["states"][1]["keys"]!=json!([[0.0,true]]){return Err("unsupported source light animator bindings".into())}
    if s["mapSeed"]!=139||s["dungeonSeed"]!=1293887254{return Err("wrong Factory source lamps".into())}
    let mut templates=s["templates"][PREFAB]["lights"].as_array().ok_or("StartRoom lamps missing")?.iter().filter(|v|v["id"]==ID);let l=templates.next().ok_or("missing source StartRoom lamp")?;if templates.next().is_some(){return Err("ambiguous source lamp".into())}
    let mut slots=s["instances"].as_array().ok_or("no Factory lamp locations")?.iter().filter(|v|v["sourceSlot"]==1&&v["prefab"]==PREFAB&&v["id"]==ID);
    let at=slots.next().ok_or("missing placed StartRoom light")?;if slots.next().is_some()||at["authoredActiveAndEnabled"]!=true{return Err("ambiguous/inactive StartRoom light".into())}
    let native=&l["native"];let hd=&l["hdAdditional"];
    if l["type"]!="spot"||l["enabled"]!=true||l["hdEnabled"]!=true||l["hdUnit"]!="lumen"||l["crossCheck"]["matchesSerializedNative"]!=true||hd["m_SpotLightShape"]!=0||hd["m_LightlayersMask"]!=1||hd["m_AffectDiffuse"]!=1||native["m_CullingMask"]["m_Bits"]!=u32::MAX||!native["m_Cookie"].is_null(){return Err("unsupported original Factory light configuration".into())}
    let p=mirrored(&at["positionUnity"])?;let d=mirrored(&at["forwardUnity"])?;if (glam::Vec3::from_array(d).length()-1.).abs()>0.0001{return Err("invalid placed spot orientation".into())}
    let range=number(&native["m_Range"])?;let cd=number(&native["m_Intensity"])?;let dim=number(&hd["m_LightDimmer"])?;let cone=hd_spot_cone(number(&native["m_SpotAngle"])?,number(&hd["m_InnerSpotPercent"])?)?;let k=number(&native["m_ColorTemperature"])?;
    if range<=0.||cd<=0.||dim<=0.||!(1000.0..20000.0).contains(&k){return Err("invalid lamp photometry".into())}let col=&native["m_Color"];let temp=if native["m_UseColorTemperature"]==true{kelvin(k)}else{[1.;3]};
    let rgb=[linear(number(&col["r"])?) * temp[0],linear(number(&col["g"])?) * temp[1],linear(number(&col["b"])?) * temp[2]];
    let mut dark=Rig::zeroed();dark.count=[0,0,1,0];let mut lit=dark;lit.count[0]=1;lit.data[0]=Light{pos_range:[p[0],p[1],p[2],range],dir_outer:[d[0],d[1],d[2],cone[0]],rgb_cd:[rgb[0],rgb[1],rgb[2],cd*dim],inner_spot:[cone[1],1.,cone[2],cone[3]]};
    Ok(Self{dark,lit,active:false,native_shadow_params:native.clone(),hd_shadow_params:hd.clone(),receipt:json!({"id":ID,"slot":1,"prefab":PREFAB,"position_unity":at["positionUnity"],"forward_unity":at["forwardUnity"],"native_cd":cd,"range_m":range,"default_lit":false,"requires":"Bound power coroutine events and actual Animator sample. Elapsed time alone is insufficient.","limits":"Single direct source spotlight. Consult separate start_room_shadow receipt for static occlusion. No GI or dynamic light parity."})})
 }
}
