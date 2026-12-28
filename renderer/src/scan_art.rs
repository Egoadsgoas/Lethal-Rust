//! Native scan marker: exact exported scanner sprite shapes and sampled source color/rect/alpha clips.
use super::{Overlay,rect};
use crate::client_window::scanner::{Marker,ScanUi};
use serde_json::Value;
use std::path::Path;
type R<T>=Result<T,String>;
struct Sprite{w:u32,h:u32,rgba:Vec<u8>}
pub(super) struct ScanArt{data:Value,inner:Sprite,outer:Sprite}
fn number(v:&Value)->f32{v.as_f64().unwrap_or(0.)as f32}
fn color(d:&Value,p:&str,alpha:f32)->[u8;4]{
 let k=|n|((number(&d[format!("{p}.{n}")]).clamp(0.,1.))*255.).round()as u8;
 [k("r"),k("g"),k("b"),(alpha.clamp(0.,1.)*255.).round()as u8]
}
fn rgba(px:&mut[u8],w:usize,h:usize,x:i32,y:i32,c:[u8;4]){
 if x<0||y<0||x>=w as i32||y>=h as i32||c[3]==0{return}
 let k=(y as usize*w+x as usize)*4;let p=&mut px[k..k+4];let a=u32::from(c[3]);let ba=u32::from(p[3])*(255-a)/255;let oa=a+ba;
 for i in 0..3{p[i]=((u32::from(c[i])*a+u32::from(p[i])*ba)/oa)as u8;}
 p[3]=oa as u8;
}
struct Box2{x:f32,y:f32,w:f32,h:f32}
impl Sprite{
 fn paint(&self,px:&mut[u8],w:usize,h:usize,b:Box2,c:[u8;4],flipped:bool){
  if b.w<0.5||b.h<0.5||c[3]==0{return}
  let l=b.x-b.w*0.5;let t=b.y-b.h*0.5;
  for y in (t.floor()as i32).max(0)..((t+b.h).ceil()as i32).min(h as i32){
   let sy=(((y as f32-t)/b.h).clamp(0.,0.999999)*self.h as f32)as u32;
   for x in (l.floor()as i32).max(0)..((l+b.w).ceil()as i32).min(w as i32){
    let mut sx=(((x as f32-l)/b.w).clamp(0.,0.999999)*self.w as f32)as u32;
    if flipped{sx=self.w-1-sx}
    let k=(sy*self.w+sx)as usize*4;
    let v=std::array::from_fn(|i|((u16::from(self.rgba[k+i])*u16::from(c[i]))/255)as u8);
    rgba(px,w,h,x,y,v)
   }
  }
 }
}
impl ScanArt{
 pub fn load(root:&Path)->R<Option<Self>>{
  let p=root.join("assets/original-scan-hud");
  if !p.try_exists().map_err(|e|e.to_string())?{return Ok(None)}
  let data:Value=serde_json::from_slice(&std::fs::read(p.join("manifest.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
  if data["controller"]!="sharedassets3.assets:1884"||data["reference_canvas"]!=serde_json::json!([900,450])||data["canvas_scale_mode"]!="Expand"{
      return Err("unsupported exact scanner visual binding".into())
  }
  let load=|key:&str,id:&str,file:&str|->R<Sprite>{
   let s=&data["sprites"][key];if s["source"]!=id||s["file"]!=file{return Err("source scan sprite binding mismatch".into())}
   let (w,h,r)=crate::load_png(&p.join(file))?;
   if w as u64!=s["width"].as_u64().unwrap_or(0)||h as u64!=s["height"].as_u64().unwrap_or(0)||w>1024||h>1024{return Err("source scan sprite dimensions".into())}
   Ok(Sprite{w,h,rgba:r})
  };
  let inner=load("inner","sharedassets3.assets:2008","inner.png")?;
  let outer=load("outer","sharedassets3.assets:2034","outer.png")?;
  for (kind,id) in [("0",1386),("1",1389),("2",1388)]{if data["clips"][kind]["source"]!=id||data["clips"][kind]["samples"].as_array().is_none_or(|a|a.len()!=49){return Err("source scan color animation missing".into())}}
  Ok(Some(Self{data,inner,outer}))
 }
 fn pick<'a>(&'a self,m:&Marker)->&'a Value{&self.data["clips"][m.kind.to_string()]["samples"][m.age.min(48)as usize]}
 fn draw_shapes(&self,px:&mut[u8],w:usize,h:usize,m:&Marker)->(Vec<(usize,usize,u16,[u8;3],usize)>,f32){
  let s=(w as f32/900.).min(h as f32/450.);
  let x=w as f32*f32::from(m.x)/10000.;let y=h as f32*f32::from(m.y)/10000.;
  let d=self.pick(m);let v=|key:&str|number(&d[key]);
  let ca=v("circle.m_Alpha");let ta=v("text.m_Alpha");
  let r=&self.data["rects"];let read=|part:&str,field:&str,i:usize|number(&r[part][field][i]);
  for (label,sp) in [("outer",&self.outer),("inner",&self.inner)] {
   let ox=read("circle","pos",0)+read(label,"pos",0);
   let oy=read("circle","pos",1)+if label=="outer"&&d["outer.m_AnchoredPosition.y"].is_number(){v("outer.m_AnchoredPosition.y")}else{read(label,"pos",1)};
   let sx=v(&format!("{label}.scale.x"));let sy=v(&format!("{label}.scale.y"));
   let a=if d[format!("{label}.m_Color.a")].is_number(){v(&format!("{label}.m_Color.a"))}else{1.};
   let c=color(d,&format!("{label}.m_Color"),a*ca);
   sp.paint(px,w,h,Box2{x:x+s*ox,y:y-s*oy,w:s*read(label,"size",0)*sx.abs(),h:s*read(label,"size",1)*sy.abs()},c,sx<0.);
  }
  let mut text=Vec::new();
  for (boxname,label,fontsize) in [("header_box","header_text",12.),("sub_box","sub_text",8.5)]{
   let cx=v(&format!("{boxname}.m_AnchoredPosition.x"))+read("text","pos",0);
   let cy=read(boxname,"pos",1)+read("text","pos",1);
   let bw=v(&format!("{boxname}.m_SizeDelta.x"))*s;
   let bh=if d[format!("{boxname}.m_SizeDelta.y")].is_number(){v(&format!("{boxname}.m_SizeDelta.y"))}else{read(boxname,"size",1)}*s;
   let bx=x+s*cx;let by=y-s*cy;
   let left=(bx-bw*0.5).max(0.);let top=(by-bh*0.5).max(0.);
   let right=(bx+bw*0.5).min(w as f32);let bottom=(by+bh*0.5).min(h as f32);
   if right>left&&bottom>top{
     rect(px,w,h,left as usize,top as usize,right as usize,bottom as usize,color(d,&format!("{boxname}.m_Color"),ta*0.85));
     let c=color(d,&format!("{label}.m_fontColor"),1.);
     text.push((left as usize+(3.*s) as usize,top as usize+(3.*s) as usize,(fontsize*s).max(8.).round() as u16,[c[0],c[1],c[2]],right as usize));
   }
  }
  (text,ta)
 }
}
// Small ink shadows instead of filled panels keep the visor readable on bright and dark scenes.
const VISOR:[u8;3]=[218,173,110];
const MUTED:[u8;3]=[179,150,108];
#[derive(Clone,Copy)]struct LedgerLayout{font:u16,detail:u16,pocket_x:usize,pocket_y:usize,left:usize,right:usize,top:usize,line:usize}
impl LedgerLayout {
 fn new(w:usize,h:usize)->Self{
  let k=(w as f32/1280.).min(h as f32/720.);
  let font=(15.*k).round().clamp(10.,32.) as u16;
  let detail=(13.*k).round().clamp(9.,28.) as u16;
  let line=usize::from(font)+(3.*k).round().max(2.) as usize;
  let right=w.saturating_sub((24.*k).round().max(7.) as usize);
  Self{font,detail,pocket_x:(w/2).saturating_sub((218.*k).round() as usize),
       pocket_y:((h as f32*0.80) as usize).saturating_sub(line+(4.*k).round()as usize),
       left:right.saturating_sub((155.*k).round().max(100.)as usize),right,
       top:(18.*k).round().max(5.)as usize,line}
 }
}
impl Overlay{
 fn visor_label(&mut self,px:&mut[u8],w:usize,h:usize,x:usize,y:usize,label:&str,size:u16,color:[u8;3],right:usize){
  self.text(px,w,h,x+1,y+1,label,size,[33,24,16],right);
  self.text(px,w,h,x,y,label,size,color,right);
 }
 pub(super) fn draw_carried(&mut self,px:&mut[u8],w:usize,h:usize,v:crate::client_window::scanner::Carried,ru:bool){
  if v.amount==0 && v.delta==0 {return}
  let l=LedgerLayout::new(w,h);let name=if ru {"ПРИ СЕБЕ"}else{"CARRIED"};
  let label=format!("{name}  ${}",v.amount);
  let right=(w*7/10).max(l.pocket_x).min(w);
  self.visor_label(px,w,h,l.pocket_x,l.pocket_y,&label,l.font,VISOR,right);
  if v.delta!=0 && v.age<54{
   let sign=if v.delta>0{"+"}else{"-"};
   let amount=f32::from(v.age.saturating_sub(24))/30.;
   let start=if v.delta>0{[170.,193.,143.]}else{[198.,148.,107.]};
   let color=std::array::from_fn(|i|(start[i]*(1.-amount*0.58)).round()as u8);
   let x=l.pocket_x+((label.chars().count()+2) as f32*f32::from(l.font)*0.68).ceil()as usize;
   self.visor_label(px,w,h,x,l.pocket_y+usize::from(l.font-l.detail),&format!("{sign}${}",v.delta.unsigned_abs()),l.detail,color,right);
  }
 }
 pub(super) fn draw_scan_ui(&mut self,px:&mut[u8],w:usize,h:usize,data:&ScanUi,ru:bool){
  for m in &data.markers{
   let Some(a)=self.scan_art.as_ref()else{break};
   let (labels,alpha)=a.draw_shapes(px,w,h,m);
   if alpha>0.05{
    for (i,(x,y,s,c,right)) in labels.into_iter().enumerate(){
     self.text(px,w,h,x,y,if i==0{&m.header}else{&m.sub},s,c,right);
    }
   }
  }
  if let Some(info)=&data.summary{
   let l=LedgerLayout::new(w,h);let mut y=l.top;
   if info.active_ping {
    let name=if ru {"СКАН"}else{"SCAN"};
    self.visor_label(px,w,h,l.left,y,&format!("{name}  ${}",info.scanned),l.font,VISOR,l.right);y+=l.line;
   }
   if info.in_ship_room {
    let name=if ru {"НА БОРТУ"}else{"ABOARD"};
    self.visor_label(px,w,h,l.left,y,&format!("{name}  ${}",info.ship),l.font,VISOR,l.right);y+=l.line;
    if info.active_ping {if let Some((sold,target,days))=info.quota {
      let (name,day)=if ru {("КВОТА","д")}else{("QUOTA","d")};
      let c=if target>0 && sold>=target {[164,189,145]}else{MUTED};
      self.visor_label(px,w,h,l.left,y,&format!("{name} {sold}/{target} · {days}{day}"),l.detail,c,l.right);
    }}
   }
  }
 }
}
#[cfg(test)]mod ledger_tests{
 use super::*;
 #[test]fn compact_visor_scales_and_respects_inventory(){
  for (w,h) in [(640,360),(960,540),(1280,720),(1920,1080),(2560,1080),(800,1280)]{
   let p=LedgerLayout::new(w,h);assert!(p.pocket_x<w/2&&p.pocket_y+p.line<=h*8/10);
   assert!(p.left>w*3/4&&p.right<w&&p.top+3*p.line<h/4);
  }
 }
}
