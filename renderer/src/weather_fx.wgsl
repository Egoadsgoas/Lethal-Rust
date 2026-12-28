struct Camera {vp:mat4x4<f32>};
@group(0) @binding(0) var<uniform> cam:Camera;
struct Out{@builtin(position) clip:vec4<f32>,@location(0) uv:vec2<f32>,@location(1) c:vec3<f32>,@location(2) kind:f32};
@vertex fn vs(@location(0) p:vec3<f32>,@location(1) uv:vec2<f32>,@location(2) c:vec3<f32>,@location(3) kind:f32)->Out{
 var o:Out;o.clip=cam.vp*vec4<f32>(p,1.);o.uv=uv;o.c=c;o.kind=kind;return o;
}
@fragment fn fs(i:Out)->@location(0) vec4<f32>{
 let d=select(abs(i.uv.x),length(i.uv),i.kind>0.5);
 let k=pow(1.-smoothstep(0.,1.,d),1.25);
 return vec4<f32>(i.c*k,0.);
}