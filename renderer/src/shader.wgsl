struct Params {mode:vec4<f32>, tint:vec4<f32>, scale_offset:vec4<f32>, emission_cutoff:vec4<f32>, blend:vec4<f32>,emission_st:vec4<f32>};
@group(0) @binding(3) var<uniform> camera_vp:mat4x4<f32>;
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var img:texture_2d<f32>; @group(0) @binding(2) var samp:sampler;
struct VOut {@location(3) raw_uv:vec2<f32>,@builtin(position) clip:vec4<f32>, @location(0) normal:vec3<f32>, @location(1) uv:vec2<f32>};
@vertex fn vs(@location(0) pos:vec3<f32>, @location(1) n:vec3<f32>, @location(2) uv:vec2<f32>)->VOut{
 var o:VOut; o.raw_uv=uv;o.clip=camera_vp*vec4<f32>(pos,1); o.normal=n; let st=uv*p.scale_offset.xy+p.scale_offset.zw; o.uv=vec2<f32>(st.x,1.-st.y); return o;
}
fn original_emission(raw:vec2<f32>)->vec3<f32>{let uv=raw*p.emission_st.xy+p.emission_st.zw;let sampled=textureSampleLevel(img,samp,vec2<f32>(uv.x,1.-uv.y),0.).rgb; return mix(vec3<f32>(1.),sampled,p.mode.y)*p.emission_cutoff.rgb;}
@fragment fn fs(i:VOut)->@location(0) vec4<f32>{
 let n=normalize(i.normal+vec3<f32>(0.000001));
 let lit=0.28+0.72*abs(dot(n,normalize(vec3<f32>(0.35,0.65,0.67))));
 let t=textureSample(img,samp,i.uv);
 let rgb=mix(vec3<f32>(0.48),t.rgb,p.mode.x)*p.tint.rgb;
 let alpha=t.a*p.tint.a; if alpha<p.emission_cutoff.w{discard;} let shaded=rgb*lit+original_emission(i.raw_uv);
 return vec4<f32>(shaded*mix(1.,alpha,min(p.blend.x,1.)),select(1.,alpha,p.blend.x>1.5));
}
