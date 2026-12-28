struct Params { tint:vec4<f32>, st:vec4<f32>, knobs:vec4<f32>, eye_hdr:vec4<f32>, remap:vec4<f32> };
struct Light { pos_range:vec4<f32>, dir_outer:vec4<f32>, rgb_cd:vec4<f32>, inner_spot:vec4<f32> };
struct Rig { counts:vec4<u32>, lights:array<Light,24> };
struct Palette { bones:array<mat4x4<f32>,43> };
@group(0) @binding(0) var albedo:texture_2d<f32>;
@group(0) @binding(1) var normalmap:texture_2d<f32>;
@group(0) @binding(2) var maskmap:texture_2d<f32>;
@group(0) @binding(3) var smp:sampler;
@group(0) @binding(4) var<uniform> vp:mat4x4<f32>;
@group(0) @binding(5) var<uniform> params:Params;
@group(0) @binding(6) var<uniform> rig:Rig;
@group(1) @binding(0) var<uniform> pal:Palette;
struct Out { @builtin(position) clip:vec4<f32>,@location(0) world:vec3<f32>,@location(1) n:vec3<f32>,@location(2) tangent:vec4<f32>,@location(3) uv:vec2<f32> };
@vertex fn vs(@location(0) p:vec4<f32>,@location(1) n:vec4<f32>,@location(2) t:vec4<f32>,@location(3) uv:vec2<f32>,@location(4) joints:vec4<u32>,@location(5) weights:vec4<f32>)->Out {
 var pos=vec4<f32>(0.);var nor=vec4<f32>(0.);var tan=vec4<f32>(0.);
 for(var k=0u;k<4u;k++){let m=pal.bones[joints[k]];pos+=weights[k]*(m*p);nor+=weights[k]*(m*n);tan+=weights[k]*(m*vec4<f32>(t.xyz,0.));}
 let mirror=vec3<f32>(-1.,1.,1.);
 var o:Out;o.world=pos.xyz*mirror;o.clip=vp*vec4<f32>(o.world,1.);o.n=normalize(nor.xyz*mirror);
 o.tangent=vec4<f32>(normalize(tan.xyz*mirror),-t.w);let st=uv*params.st.xy+params.st.zw;o.uv=vec2<f32>(st.x,1.-st.y);return o;
}
@fragment fn fs(i:Out)->@location(0) vec4<f32>{
 let color=textureSample(albedo,smp,i.uv)*params.tint;
 let map=textureSample(normalmap,smp,i.uv);
 // Native DXT5/AG data: red lane is constant 1, alpha carries tangent X, green carries Y.
 let xy=(map.ag*2.-1.)*params.knobs.x;
 let tn=vec3<f32>(xy,sqrt(max(1.-dot(xy,xy),0.)));
 let no=normalize(i.n);let t=normalize(i.tangent.xyz-no*dot(no,i.tangent.xyz));let b=cross(no,t)*i.tangent.w;
 let n=normalize(t*tn.x+b*tn.y+no*tn.z);
 let masks=textureSample(maskmap,smp,i.uv);
 let metal=mix(params.remap.x,params.remap.y,masks.r);
 let ao=mix(params.knobs.y,params.knobs.z,masks.g);
 let smoothness=mix(params.remap.z,params.remap.w,masks.a);
 let view=normalize(params.eye_hdr.xyz-i.world);
 let diffuse=color.rgb*(1.-metal);let specular=mix(vec3<f32>(.04),color.rgb,metal);
 var direct=vec3<f32>(0.);var glossy=vec3<f32>(0.);
 if rig.counts.y==1u {
  let light=normalize(vec3<f32>(.35,.65,.67));let lam=.28+.72*abs(dot(n,light));
  direct=vec3<f32>(lam);glossy=vec3<f32>(pow(max(dot(n,normalize(view+light)),0.),4.+smoothness*64.)*.08);
 } else {
  for(var k=0u;k<min(rig.counts.x,24u);k++){
   let l=rig.lights[k];let ray=l.pos_range.xyz-i.world;let r2=dot(ray,ray);let frac=r2/(l.pos_range.w*l.pos_range.w);if frac>=1.{continue;}
   let light=ray*inverseSqrt(max(r2,.00001));let nd=max(dot(n,light),0.);if nd<=0.{continue;}
   var cone=1.;if l.inner_spot.y>.5{let axis=clamp(dot(-light,l.dir_outer.xyz)*l.inner_spot.z+l.inner_spot.w,0.,1.);cone=axis*axis;}
   let window=max(1.-frac*frac,0.);let energy=l.rgb_cd.rgb*(l.rgb_cd.w*cone*window*window/max(r2,.01))*(.32/3.14159265);
   direct+=energy*nd;glossy+=energy*pow(max(dot(n,normalize(view+light)),0.),4.+smoothness*64.)*.15;
  }
 }
 let radiance=diffuse*(direct+vec3<f32>(.035*ao))+specular*glossy;
 let mapped=select(radiance/(1.+radiance),radiance,params.eye_hdr.w>.5||rig.counts.y==1u);
 return vec4<f32>(mapped,1.);
}