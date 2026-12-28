struct Params { mode:vec4<f32>, tint:vec4<f32>, scale_offset:vec4<f32>, emission_cutoff:vec4<f32>, blend:vec4<f32>,emission_st:vec4<f32> };
struct SourceLight { pos_range:vec4<f32>, dir_outer:vec4<f32>, rgb_cd:vec4<f32>, inner_spot:vec4<f32> };
struct Rig { counts:vec4<u32>, lights:array<SourceLight,24> };
@group(1) @binding(0) var<uniform> rig:Rig;
@group(0) @binding(3) var<uniform> camera_vp:mat4x4<f32>;
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var img:texture_2d<f32>; @group(0) @binding(2) var samp:sampler;
struct VOut {@location(3) raw_uv:vec2<f32>,@builtin(position) clip:vec4<f32>, @location(0) normal:vec3<f32>, @location(1) uv:vec2<f32>, @location(2) world:vec3<f32>};
@vertex fn vs(@location(0) pos:vec3<f32>, @location(1) n:vec3<f32>, @location(2) uv:vec2<f32>)->VOut{
 var o:VOut; o.raw_uv=uv;o.clip=camera_vp*vec4<f32>(pos,1); o.normal=n; let st=uv*p.scale_offset.xy+p.scale_offset.zw; o.uv=vec2<f32>(st.x,1.-st.y); o.world=pos; return o;
}
fn source_visibility(idx:u32,pos:vec3<f32>,n:vec3<f32>,toward:vec3<f32>)->f32{return 1.;}
fn original_emission(raw:vec2<f32>)->vec3<f32>{let uv=raw*p.emission_st.xy+p.emission_st.zw;let sampled=textureSampleLevel(img,samp,vec2<f32>(uv.x,1.-uv.y),0.).rgb; return mix(vec3<f32>(1.),sampled,p.mode.y)*p.emission_cutoff.rgb;}
@fragment fn fs(i:VOut)->@location(0) vec4<f32>{
 let n=normalize(i.normal+vec3<f32>(0.000001));
 let raw_plane=cross(dpdx(i.world),dpdy(i.world));let geom=normalize(select(n,raw_plane,dot(raw_plane,raw_plane)>1e-16));let receiver=select(-geom,geom,dot(geom,n)>=0.);
 let t=textureSample(img,samp,i.uv);
 if p.mode.z>0.5{return vec4<f32>(t.rgb*p.tint.rgb+p.emission_cutoff.rgb,1.);}
 let rgb=mix(vec3<f32>(0.48),t.rgb,p.mode.x)*p.tint.rgb;
 let alpha=t.a*p.tint.a; if alpha<p.emission_cutoff.w{discard;}
 // QA-only scalar direct illumination lane for the real unshadowed source Indirect directional.
 // Color temperature is reported but never guessed. No stock HDRP specular, sky or ambient component.
 if rig.counts.y==4u {
  let slot=rig.lights[0];let illuminance=max(dot(n,slot.dir_outer.xyz),0.)*slot.rgb_cd.w;
  let c=rgb*(illuminance/3.141592653589793);
  return vec4<f32>(c*mix(1.,alpha,min(p.blend.x,1.)),select(1.,alpha,p.blend.x>1.5));
 }
 if rig.counts.y==1u { let l=0.28+0.72*abs(dot(n,normalize(vec3<f32>(0.35,0.65,0.67))));let c=rgb*l+original_emission(i.raw_uv);return vec4<f32>(c*mix(1.,alpha,min(p.blend.x,1.)),select(1.,alpha,p.blend.x>1.5)); }
 var lux=vec3<f32>(0.);
 for(var idx=0u;idx<min(rig.counts.x,24u);idx=idx+1u){
 let l=rig.lights[idx];let ray=l.pos_range.xyz-i.world;let r2=dot(ray,ray);let frac=r2/(l.pos_range.w*l.pos_range.w);
 if frac>=1.{continue;}
 let dir=ray*inverseSqrt(max(r2,0.00001));let nd=max(dot(n,dir),0.);if nd<=0.{continue;}
 var cone=1.;if l.inner_spot.y>0.5 {let axis=clamp(dot(-dir,l.dir_outer.xyz)*l.inner_spot.z+l.inner_spot.w,0.,1.);cone=axis*axis;}
 let window=max(1.-frac*frac,0.);lux+=l.rgb_cd.rgb*(l.rgb_cd.w*nd*cone*window*window*source_visibility(idx,i.world,select(receiver,n,rig.counts.z==1u),dir)/max(r2,0.01));
 }
 // Explicit local-viewer approximations: no world GI, specular pass, full shadow atlas or HDRP exposure.
 let radiance=rgb*(0.035+lux*(0.32/3.14159265))+original_emission(i.raw_uv);
 let mapped=radiance/(1.+radiance); return vec4<f32>(mapped*mix(1.,alpha,min(p.blend.x,1.)),select(1.,alpha,p.blend.x>1.5));
}
