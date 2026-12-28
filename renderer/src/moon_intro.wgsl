
struct Params {edges:array<vec4<f32>,4>, face:vec4<f32>, underlay:vec4<f32>, threshold_and_offset:vec4<f32>, opts:vec4<f32>};
@group(0) @binding(0) var tex:texture_2d<f32>; @group(0) @binding(1) var sam:sampler;
@group(0) @binding(2) var<uniform> p:Params;
struct O{@builtin(position) pos:vec4<f32>, @location(0) uv:vec2<f32>, @location(1) a:f32};
@vertex fn vs(@location(0)c:vec3<f32>,@location(1)uv:vec2<f32>,@location(2)a:f32)->O{
 var o:O; o.pos=vec4<f32>(c.xy,0.,c.z); o.uv=vec2(uv.x,1.-uv.y); o.a=a; return o;
}
@fragment fn fs(i:O)->@location(0) vec4<f32>{
 let rgba=textureSample(tex,sam,i.uv);
 if p.opts.x==1.{let a=rgba.a*i.a*p.face.a;return vec4(rgba.rgb*p.face.rgb*a,a);}
 let s=rgba.a;
 let subj=textureSample(tex,sam,i.uv+p.threshold_and_offset.zw).a;
 let ds=max(0.00001,fwidth(s)*.5);
 let du=max(0.00001,fwidth(subj)*.5);
 let fg=smoothstep(p.threshold_and_offset.x-ds,p.threshold_and_offset.x+ds,s)*p.face.a*i.a;
 let a2=smoothstep(p.threshold_and_offset.y-du,p.threshold_and_offset.y+du,subj)*p.underlay.a*i.a*(1.-fg);
 for (var k=0u;k<4u;k++) { if dot(vec3<f32>(i.pos.xy,1.),p.edges[k].xyz)<0. {discard;} }
 return vec4<f32>(p.face.rgb*fg + p.underlay.rgb*a2,fg+a2);
}