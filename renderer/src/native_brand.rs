//! Owner-local logo #1623 supplies the distressed LETHAL/top and outer frame.
//! The lower four letters are newly drawn for this port. Never rewrite the source PNG.
use super::*;
pub(super) struct Brand(Vec<u8>);
fn polygon(x:f32,y:f32,points:&[(f32,f32)])->bool{let mut inside=false;let mut j=points.len()-1;for i in 0..points.len(){let (a,b)=points[i];let(c,d)=points[j];if (b>y)!=(d>y)&&x<(c-a)*(y-b)/(d-b)+a{inside=!inside}j=i;}inside}
fn glyph(i:usize,x:f32,y:f32)->bool{
 const R:&[(f32,f32)]=&[(0.,0.),(0.71,0.),(0.95,0.12),(0.95,0.42),(0.76,0.55),(1.,1.),(0.70,1.),(0.47,0.59),(0.29,0.59),(0.29,1.),(0.,1.)];
 const RH:&[(f32,f32)]=&[(0.29,0.19),(0.62,0.19),(0.69,0.24),(0.69,0.35),(0.60,0.41),(0.29,0.41)];
 const U:&[(f32,f32)]=&[(0.,0.),(0.29,0.),(0.29,0.72),(0.37,0.80),(0.62,0.80),(0.70,0.72),(0.70,0.),(1.,0.),(1.,0.80),(0.81,0.98),(0.66,1.),(0.33,1.),(0.18,0.98),(0.,0.80)];
 const S:&[(f32,f32)]=&[(0.15,0.),(0.85,0.),(1.,0.15),(0.86,0.27),(0.75,0.20),(0.34,0.20),(0.25,0.25),(0.25,0.33),(0.33,0.38),(0.80,0.45),(1.,0.60),(1.,0.84),(0.83,1.),(0.15,1.),(0.,0.86),(0.14,0.72),(0.26,0.80),(0.68,0.80),(0.75,0.75),(0.75,0.68),(0.68,0.62),(0.22,0.55),(0.,0.39),(0.,0.15)];
 match i{0=>polygon(x,y,R)&&!polygon(x,y,RH),1=>polygon(x,y,U),2=>polygon(x,y,S),3=>y<0.22||(x>0.35&&x<0.65),_=>false}}
impl Brand{
 pub fn load(root:&Path)->Option<Self>{let mut dec=png::Decoder::new(std::io::BufReader::new(fs::File::open(root.join("menu/private/home-sprites/level2-1623.png")).ok()?));dec.set_transformations(png::Transformations::normalize_to_color8());let mut r=dec.read_info().ok()?;if(r.info().width,r.info().height)!=(492,195){return None}let mut b=vec![0;r.output_buffer_size()?];let info=r.next_frame(&mut b).ok()?;if info.color_type!=png::ColorType::Rgba{return None}let mut out=b.clone();
 for y in 96..179 {for x in 21..470 {let k=(y*492+x)*4;out[k+3]=0;if !(101..168).contains(&y)||!(27..464).contains(&x){continue}let i=(x-27)/110;let u=(x-27)%110;if i>=4||u>=98{continue}let (fx,fy)=(u as f32/98.,(y-101)as f32/67.);if !glyph(i,fx,fy){continue}
 // Transfer small flecks from the solid bottom stroke of the original frame, no external artwork.
 let sx=19+(x+3*(y-101))%439;let sy=185+(y%5);let q=(sy*492+sx)*4;out[k..k+4].copy_from_slice(&b[q..q+4]);}}
 Some(Self(out))}
 pub fn draw(&self,px:&mut[u8],w:usize,h:usize){let width=((w as f32*0.57).min(h as f32*0.94))as usize;let height=width*195/492;if width==0||height==0{return}let x0=(w-width)/2;let y0=h*8/100;for y in 0..height{for x in 0..width{let s=((y*195/height)*492+x*492/width)*4;let a=self.0[s+3]as u32;if a==0{continue}let k=((y0+y)*w+x0+x)*4;for c in 0..3{px[k+c]=((self.0[s+c]as u32*a+px[k+c]as u32*(255-a))/255)as u8}}}}
}
