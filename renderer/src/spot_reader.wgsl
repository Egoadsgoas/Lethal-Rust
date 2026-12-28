struct ShadowData { vp:mat4x4<f32>, config:vec4<f32>, bias:vec4<f32> };
@group(2) @binding(0) var<uniform> sh:ShadowData;
@group(2) @binding(1) var shadow_depth:texture_depth_2d;
@group(2) @binding(2) var shadow_sampler:sampler_comparison;
fn source_visibility(idx:u32, pos:vec3<f32>, n:vec3<f32>, lightward:vec3<f32>)->f32{
 // Never use another scene's shadow projection. Lane 0 = ship/equivalent
 // exterior bypass; lane 1 = independent native Factory StartRoom spotlight.
 if (rig.counts.z==1u)!=(sh.config.w>0.5) || sh.config.x<0.5 || idx!=u32(sh.config.y){return 1.;}
 let clip0=sh.vp*vec4<f32>(pos,1.);
 if clip0.w<=0.{return 1.;}
 // Authored HDRP normal bias in shadow texels; source depth slope bias is applied in the shadow pass.
 let offset=sh.bias.x*clip0.w*sh.bias.y*sqrt(max(0.,1.-pow(max(0.,dot(n,lightward)),2.)));
 let c=sh.vp*vec4<f32>(pos+n*offset,1.);if c.w<=0.{return 1.;}
 let ndc=c.xyz/c.w;let uv=vec2<f32>(ndc.x*0.5+0.5,-ndc.y*0.5+0.5);
 if ndc.z<0. || ndc.z>1. || any(uv<vec2<f32>(0.)) || any(uv>vec2<f32>(1.)){return 1.;}
 var lit=0.;
 if sh.config.w>.5{
  lit=textureSampleCompareLevel(shadow_depth,shadow_sampler,uv,ndc.z);
 }else{
  // A 3x3 separable [1,2,1] tent on the source 512-square ship spot.
  // Fractional shift expanded to four centers per axis; pair linear comparisons
  // so the entire bounded tent costs four comparison sampler lookups.
  let dim=vec2f(textureDimensions(shadow_depth));let xy=uv*dim-.5;
  let f=fract(xy);let base=floor(xy)+.5;
  let a=3.-2.*f;let b=1.+2.*f;
  let lo=(base-1.+(2.-f)/a)/dim;let hi=(base+1.+f/b)/dim;
  // Correct perspective receiver depth at each bilinear center. A single
  // depth for four displaced lookups produces moire on slanted walls.
  let alt=select(vec3f(0.,1.,0.),vec3f(1.,0.,0.),abs(n.y)>.85);
  let tng=normalize(cross(alt,n));let bit=cross(n,tng);
  let ct=sh.vp*vec4f(tng,0.);let cb=sh.vp*vec4f(bit,0.);
  let pl=cross(ct.xyz-ndc*ct.w,cb.xyz-ndc*cb.w);
  var dzduv=vec2f(0.);if abs(pl.z)>1e-8{dzduv=(-pl.xy/pl.z)*vec2f(2.,-2.);}
  // Safety is no more than the local texel footprint + D16 quantization.
  let zref=ndc.z-.5*dot(abs(dzduv),1./dim)-1./65535.;
  let p10=vec2f(hi.x,lo.y);let p01=vec2f(lo.x,hi.y);
  lit=(a.x*a.y*textureSampleCompareLevel(shadow_depth,shadow_sampler,lo,zref+dot(dzduv,lo-uv))
      +b.x*a.y*textureSampleCompareLevel(shadow_depth,shadow_sampler,p10,zref+dot(dzduv,p10-uv))
      +a.x*b.y*textureSampleCompareLevel(shadow_depth,shadow_sampler,p01,zref+dot(dzduv,p01-uv))
      +b.x*b.y*textureSampleCompareLevel(shadow_depth,shadow_sampler,hi,zref+dot(dzduv,hi-uv)))*.0625;
 }
 return 1.-sh.config.z*(1.-lit);
}
