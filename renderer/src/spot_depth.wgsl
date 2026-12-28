struct Params{mode:vec4<f32>,tint:vec4<f32>,scale_offset:vec4<f32>,emission_cutoff:vec4<f32>,blend:vec4<f32>};
struct ShadowData{vp:mat4x4<f32>,config:vec4<f32>,bias:vec4<f32>};
@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var img:texture_2d<f32>;@group(0) @binding(2) var material_sampler:sampler;
@group(1) @binding(0) var<uniform> sh:ShadowData;
struct Out{@builtin(position) clip:vec4<f32>,@location(0) uv:vec2<f32>};
@vertex fn vs(@location(0) pos:vec3<f32>,@location(1) normal:vec3<f32>,@location(2) uv:vec2<f32>)->Out{var a:Out;a.clip=sh.vp*vec4<f32>(pos,1.);let st=uv*p.scale_offset.xy+p.scale_offset.zw;a.uv=vec2<f32>(st.x,1.-st.y);return a;}
@fragment fn fs(i:Out){let a=textureSample(img,material_sampler,i.uv).a*p.tint.a;if a<p.emission_cutoff.w{discard;}}
