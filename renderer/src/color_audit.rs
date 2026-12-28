//! Same-camera numerical audit only. No recoloring of authored material inputs.
use serde_json::{json,Value};
use wgpu as g;
type R<T>=Result<T,String>;
pub(crate) struct Samples { pub opaque:Vec<[f32;3]>,pub post:Vec<[f32;3]>,pub output:Vec<[u8;3]> }
fn f16(v:&[u8])->f32{
 let x=u16::from_le_bytes([v[0],v[1]])as u32;
 let sign=(x&0x8000)<<16;let exponent=(x>>10)&31;let fraction=x&1023;
 if exponent==0 {
  let a=(fraction as f32)*5.960_464_5e-8; if sign!=0{-a}else{a}
 }else{
  let bits=if exponent==31{(255<<23)|(fraction<<13)}else{((exponent+112)<<23)|(fraction<<13)};
  f32::from_bits(sign|bits)
 }
}
pub(crate) fn read(d:&g::Device,q:&g::Queue,views:[&g::TextureView;3])->R<Samples>{
 let mut enc=d.create_command_encoder(&Default::default());
 let mut layers=Vec::new();
 for (i,v) in views.into_iter().enumerate(){
  let t=v.texture();let sz=t.size();let bytes=if i<2{8}else{4};
  let row=(sz.width*bytes).next_multiple_of(256);
  if sz.width==0||sz.height==0||sz.depth_or_array_layers!=1{return Err("invalid stage color buffers".into())}
  let buf=d.create_buffer(&g::BufferDescriptor{label:Some("isolated no-artifact color audit"),size:u64::from(row)*u64::from(sz.height),usage:g::BufferUsages::COPY_DST|g::BufferUsages::MAP_READ,mapped_at_creation:false});
  enc.copy_texture_to_buffer(t.as_image_copy(),g::TexelCopyBufferInfo{buffer:&buf,layout:g::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(row),rows_per_image:None}},sz);
  layers.push((buf,sz.width,row,matches!(t.format(),g::TextureFormat::Bgra8UnormSrgb|g::TextureFormat::Bgra8Unorm)));
 }
 q.submit(Some(enc.finish()));
 let use_buf=|i:usize|->R<(Vec<u8>,bool)>{
  let(buf,w,row,bgra)=&layers[i];
  let(tx,rx)=std::sync::mpsc::channel();
  buf.slice(..).map_async(g::MapMode::Read,move|r|{let _=tx.send(r);});
  d.poll(g::PollType::Wait).map_err(|e|e.to_string())?;
  rx.recv().map_err(|e|e.to_string())?.map_err(|e|e.to_string())?;
  let mapped=buf.slice(..).get_mapped_range();let bytes=if i<2{8}else{4};
  let out=mapped.chunks_exact(*row as usize).flat_map(|x|x[..(w*bytes)as usize].iter()).copied().collect();
  drop(mapped);buf.unmap();Ok((out,*bgra))
 };
 let hdr=|i:usize|->R<Vec<[f32;3]>>{
  let(raw,_)=use_buf(i)?;let p=raw.chunks_exact(8).map(|p|[f16(p),f16(&p[2..]),f16(&p[4..])]).collect::<Vec<_>>();
  if p.iter().flatten().any(|a|!a.is_finite()){return Err("nonfinite HDR stage".into())}Ok(p)
 };
 let opaque=hdr(0)?;let post=hdr(1)?;
 let(raw,bgra)=use_buf(2)?; let output=raw.chunks_exact(4).map(|p|if bgra{[p[2],p[1],p[0]]}else{[p[0],p[1],p[2]]}).collect::<Vec<_>>();
 if opaque.len()!=post.len()||post.len()!=output.len(){return Err("source stage pixels no longer align before HUD".into())}
 Ok(Samples{opaque,post,output})
}
fn encoded(x:f32)->u8{
 let a=x.max(0.);let c=a/(1.+a);
 let s=if c<=0.0031308{12.92*c}else{1.055*c.powf(1./2.4)-0.055};
 (255.*s.clamp(0.,1.)).round() as u8
}
fn distribution(r:impl Iterator<Item=[f32;3]>)->Value {
 let mut n=0;let mut sum=[0.0f64;3];let mut purple=0;let mut non_dark=0;
 for v in r{n+=1;for i in 0..3{sum[i]+=v[i]as f64;}
   if v.into_iter().fold(0.,f32::max)>0.03{non_dark+=1;if v[0]>v[1]*1.12 && v[2]>v[1]*1.12{purple+=1}}
 }
 json!({"samples":n,"non_dark":non_dark,"magenta_metric_purple":purple,"mean_rgb":sum.map(|x|if n>0{x/n as f64}else{0.})})
}
pub(crate) fn compare(frames:&[Samples])->R<Value>{
 if frames.len()!=6{return Err("incomplete controlled audit".into());}
 let n=frames[0].opaque.len();let chk=|a:usize,b:usize|frames[a].opaque.iter().zip(&frames[b].opaque).filter(|(p,q)|p!=q).count();
 let mask=frames[0].opaque.iter().zip(&frames[1].opaque).map(|(a,b)|a!=b).collect::<Vec<_>>();
 let mut stats=Vec::new();let mut max_eotf=0;let mut count_over_1=0u64;let mut eotf_samples=0u64;
 for f in frames {
  let mut min_eq=0usize;
  for (h,o) in f.post.iter().zip(&f.output){
   for i in 0..3 {let e=encoded(h[i]).abs_diff(o[i]);max_eotf=max_eotf.max(e);count_over_1+=u64::from(e>1);eotf_samples+=1;}
   if h.map(encoded)==*o{min_eq+=1}
  }
  let color=|k:bool, post:bool|distribution((if post{f.post.as_slice()}else{f.opaque.as_slice()}).iter().zip(&mask).filter(|(_,b)|**b==k).map(|(p,_)|*p));
  stats.push(json!({"linear_opaque_sky":color(true,false),"linear_opaque_not_sky":color(false,false),"linear_post_sky":color(true,true),"linear_post_not_sky":color(false,true),"matched_exact_resolve_pixels":min_eq}));
 }
 let sponge_delta=frames[1].post.iter().zip(&frames[2].post).zip(&mask).filter(|((a,b),m)|a!=b&& !**m).count();
 let sky_delta=mask.iter().filter(|x|**x).count();
 let final_restore=chk(1,5)==0&&frames[1].post==frames[5].post&&frames[1].output==frames[5].output;
 Ok(json!({"status":if chk(1,2)==0&&sky_delta>1000&&sponge_delta>1000&&final_restore&&max_eotf<=2 {"pass"} else {"fail"},"total_readback_pixels":n,"isolated_sky_mask":sky_delta,"source_Sponge_changes_on_non_sky":sponge_delta,"native_linear_post_to_encoded_check":{"max_LSB_against_local_exact_srgb":max_eotf,"encoded_components_more_than_1lsb":count_over_1,"encoded_components":eotf_samples},"all_frame_restore_exact":final_restore,"trials":["no sky, production exterior lighting","original sky and current exposure/lighting","same sky, bypass Sponge","same sky, exterior authored base color without diagnostic illumination","same sky, exterior albedo texture samples only","normal sky, exposure/lighting/post restored"],"diagnostic_stages":stats,"interpretation":"Color-space controls are changes to diagnostic shader inputs only; no texture asset edited, and no claim of stock Unity's photo exposure, weather or final tonemapping. Magenta metric thresholds measured in linear RGB, not a perceptual proof."}))
}
