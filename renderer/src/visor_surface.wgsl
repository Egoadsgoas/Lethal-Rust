struct Params{tint:vec4<f32>,uv0:vec4<f32>,uvn:vec4<f32>,uvm:vec4<f32>,surface:vec4<f32>,modes:vec4<f32>,remap:vec4<f32>};
struct Frame{vp:mat4x4<f32>,model:mat4x4<f32>,normal:mat4x4<f32>,eye:vec4<f32>};
struct Light{pos_range:vec4<f32>,dir_outer:vec4<f32>,rgb_cd:vec4<f32>,inner_spot:vec4<f32>};struct Rig{counts:vec4<u32>,lights:array<Light,24>};
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var base:texture_2d<f32>;@group(0) @binding(2) var normalmap:texture_2d<f32>;@group(0) @binding(3) var mask:texture_2d<f32>;@group(0) @binding(4) var smp:sampler;
@group(1) @binding(0) var<uniform> frame:Frame;@group(1) @binding(1) var<uniform> rig:Rig;
struct Out{@builtin(position) clip:vec4<f32>,@location(0) pos:vec3<f32>,@location(1) n:vec3<f32>,@location(2) uv:vec2<f32>};
@vertex fn vs(@location(0) at:vec3<f32>,@location(1) norm:vec3<f32>,@location(2) uv:vec2<f32>)->Out{var o:Out;o.pos=(frame.model*vec4<f32>(at,1.)).xyz;o.clip=frame.vp*vec4<f32>(o.pos,1.);o.n=(frame.normal*vec4<f32>(norm,0.)).xyz;o.uv=uv;return o;}
fn texuv(uv:vec2<f32>,st:vec4<f32>)->vec2<f32>{let p=uv*st.xy+st.zw;return vec2<f32>(p.x,1.-p.y);}
@fragment fn fs(i:Out)->@location(0) vec4<f32>{
 let uv=texuv(i.uv,p.uv0);let uvn=texuv(i.uv,p.uvn);let ab=textureSample(base,smp,uv)*p.tint;
 let nor=textureSample(normalmap,smp,uvn);let packed=textureSample(mask,smp,texuv(i.uv,p.uvm));
 let px=dpdx(i.pos);let py=dpdy(i.pos);let tx=dpdx(uvn);let ty=dpdy(uvn);
 if ab.a<p.surface.w{discard;} let raw=normalize(i.n);var n=raw;
 if p.modes.y>0.5 {
   let det=tx.x*ty.y-tx.y*ty.x;
   if abs(det)>1.e-10 { let tn=(px*ty.y-py*tx.y)/det;let bn=(py*tx.x-px*ty.x)/det;
     if dot(tn,tn)>1.e-10 && dot(bn,bn)>1.e-10 {
      let tang=normalize(tn-raw*dot(tn,raw));let bit=normalize(bn-raw*dot(bn,raw));let xy=(vec2<f32>(nor.r*nor.a,nor.g)*2.-1.)*p.surface.z;let nz=sqrt(max(1.-clamp(dot(xy,xy),0.,1.),0.));
      n=normalize(tang*xy.x+bit*xy.y+raw*nz+vec3<f32>(1e-8));}}
 }
 var metal=p.surface.x;var gloss=p.surface.y;
 if p.modes.z>0.5 {metal=mix(p.remap.x,p.remap.y,packed.r);gloss=mix(p.remap.z,p.remap.w,packed.a);}
 let rough=max(0.06,(1.-gloss)*(1.-gloss));let a2=rough*rough;let eye=normalize(frame.eye.xyz-i.pos);
 let f0=mix(vec3<f32>(0.04),ab.rgb,metal);var diffuse=ab.rgb*.035*(1.-metal);var spec=vec3<f32>(0.);
 for(var k=0u;k<min(rig.counts.x,24u);k++){let l=rig.lights[k];let ray=l.pos_range.xyz-i.pos;let rr=dot(ray,ray);let frac=rr/(l.pos_range.w*l.pos_range.w);if frac>=1.{continue;}
  let dir=normalize(ray);let lam=max(dot(n,dir),0.);if lam<=0.{continue;}var cone=1.;if l.inner_spot.y>.5{let axis=clamp(dot(-dir,l.dir_outer.xyz)*l.inner_spot.z+l.inner_spot.w,0.,1.);cone=axis*axis;}
  let radiance=l.rgb_cd.rgb*(l.rgb_cd.w*cone*pow(1.-frac*frac,2.)/max(rr,.01));let h=normalize(eye+dir);
  let nh=max(dot(n,h),0.);let nv=max(dot(n,eye),.002);let vh=max(dot(eye,h),0.);let denom=nh*nh*(a2-1.)+1.;
  let D=a2/(3.14159265*denom*denom);let vis=.5/max(.001,lam*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(lam*lam*(1.-a2)+a2));
  let fresnel=f0+(vec3<f32>(1.)-f0)*pow(1.-vh,5.);
  diffuse+=radiance*lam*.32*ab.rgb*(1.-metal)/3.14159265;spec+=radiance*lam*.32*fresnel*D*vis;
 }
 let color=diffuse+spec;let mapped=color/(vec3<f32>(1.)+color);
 if p.modes.x>.5{let q=diffuse*ab.a+spec*mix(ab.a,1.,p.modes.w);return vec4<f32>(q/(vec3<f32>(1.)+q),ab.a)*frame.eye.w;}
 return vec4<f32>(mapped*frame.eye.w,frame.eye.w);
}
