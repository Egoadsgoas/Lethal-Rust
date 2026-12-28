
struct Push { inv_vp:mat4x4<f32>, eye:vec4<f32>, sky:vec4<f32>, motion:vec4<f32> };
@group(0) @binding(0) var original:texture_cube<f32>;
@group(0) @binding(1) var samp:sampler;
@group(0) @binding(2) var<uniform> p:Push;
struct O { @builtin(position) pos:vec4<f32>, @location(0) xy:vec2<f32> };
@vertex fn vs(@builtin(vertex_index) n:u32)->O {
 var o:O; let pts=array<vec2<f32>,3>(vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
 o.xy=pts[n];o.pos=vec4(o.xy,0.5,1.);return o;
}
@fragment fn fs(i:O)->@location(0) vec4<f32>{
 let h=p.inv_vp*vec4(i.xy,0.5,1.);
 let r=normalize((h.xyz/h.w-p.eye.xyz)*vec3(-1.,1.,1.));
 let q=vec3(p.sky.x*r.x-p.sky.y*r.z,r.y,p.sky.y*r.x+p.sky.x*r.z);
 var c=vec3<f32>(0.);
 if r.y>=0.0 {
   let a=fract(p.motion.x)-0.5;
   let b=fract(p.motion.x+0.5)-0.5;
   let drift=sin(r.y*1.5707963267948966)*vec3(p.motion.y,0.,p.motion.z);
   let first=textureSampleLevel(original,samp,q+a*drift,0.).rgb;
   let second=textureSampleLevel(original,samp,q+b*drift,0.).rgb;
   c=mix(first,second,abs(a*2.0));
 }else{c=textureSampleLevel(original,samp,q,0.).rgb;}
 return vec4(min(c*(p.sky.z*p.sky.w),vec3(65504.)),1.);
}