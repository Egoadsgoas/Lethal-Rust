
// 2x2 atlas: original grass / rock / sand and native linear control (sRGB encoded).
// Pass unwrapped derivatives across texture-repeat boundaries to retain proper mip LOD.
fn march_layer(uv:vec2<f32>, dx:vec2<f32>, dy:vec2<f32>, q:vec2<f32>, repeats:f32)->vec3<f32>{
 let a=vec2<f32>(uv.x,1.-uv.y)*repeats;
 let inset=vec2<f32>(1./f32(textureDimensions(img,0).x));
 let l=clamp(fract(a),inset,vec2<f32>(1.)-inset);
 let flip=vec2<f32>(1.,-1.)*repeats*0.5;
 return textureSampleGrad(img,samp,(l+q)*0.5,dx*flip,dy*flip).rgb;
}
fn march_albedo(uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>)->vec4<f32>{
 let inset=1./f32(textureDimensions(img,0).x);
 let ctrl=clamp(vec2<f32>(uv.x,1.-uv.y),vec2<f32>(inset),vec2<f32>(1.-inset));
 let w=textureSampleGrad(img,samp,(ctrl+vec2<f32>(1.))*0.5,dx*vec2<f32>(0.5,-0.5),dy*vec2<f32>(0.5,-0.5)).rgb;
 let n=w/max(dot(w,vec3<f32>(1.)),0.001);
 return vec4<f32>(march_layer(uv,dx,dy,vec2<f32>(0.,0.),p.blend.y)*n.x*p.emission_st.x
 +march_layer(uv,dx,dy,vec2<f32>(1.,0.),p.blend.z)*n.y*p.emission_st.y
 +march_layer(uv,dx,dy,vec2<f32>(0.,1.),p.blend.w)*n.z*p.emission_st.z,1.);
}

// MarchWater receives the source shallow/deep RGBA and depth coefficient.
fn march_water(uv:vec2<f32>)->vec4<f32>{
 let xy=clamp(uv*vec2<f32>(512.),vec2<f32>(0.),vec2<f32>(512.));
 let ij=vec2<i32>(floor(xy));let uvf=fract(xy);let hi=vec2<i32>(512);
 let a=textureLoad(img,ij,0).rg;let b=textureLoad(img,min(ij+vec2<i32>(1,0),hi),0).rg;
 let c=textureLoad(img,min(ij+vec2<i32>(0,1),hi),0).rg;let d=textureLoad(img,min(ij+vec2<i32>(1,1),hi),0).rg;
 let h=dot(mix(mix(a,b,uvf.x),mix(c,d,uvf.x),uvf.y),vec2<f32>(65280.,255.))*(600./32766.);
 let depth=max(p.blend.y-h,0.);
 return mix(p.scale_offset,p.emission_st,clamp(1.-exp2(depth*p.blend.z),0.,1.));
}

// Source March TerrainLayers. Atlas rectangles use native resolutions, including linear AG normal maps.
fn rect_uv(raw:vec2f,dx:vec2f,dy:vec2f,ofs:vec2f,sz:f32,repeat:f32,wrap:bool)->vec3f{
 let f=vec2f(raw.x,1.-raw.y)*repeat;let inset=vec2f(0.5/sz);let uv=clamp(select(f,fract(f),wrap),inset,vec2f(1.)-inset);
 let grad=vec2f(1.,-1.)*repeat*(sz/2048.);
 return textureSampleGrad(img,samp,(ofs+uv*sz)/2048.,dx*grad,dy*grad).rgb;
}
struct TerrainLit { albedo:vec3f, tangent:vec3f, metal:f32, perceptual_smoothness:f32 }
fn terrain_n(v:vec2f,k:f32)->vec3f{let xy=v*2.-1.;return vec3f(xy*k,sqrt(max(0.,1.-dot(xy,xy))));}
fn march_terrain_lit(raw:vec2f,dx:vec2f,dy:vec2f)->TerrainLit{
 let w0=rect_uv(raw,dx,dy,vec2f(1024.,512.),512.,1.,false);let w=w0/max(dot(w0,vec3f(1.)),.00001);
 let a=rect_uv(raw,dx,dy,vec2f(0.,0.),1024.,p.blend.y,true)*p.emission_st.x;
 let b=rect_uv(raw,dx,dy,vec2f(1024.,0.),512.,p.blend.z,true)*p.emission_st.y;
 let c=rect_uv(raw,dx,dy,vec2f(1536.,0.),512.,p.blend.w,true)*p.emission_st.z;
 let x=terrain_n(rect_uv(raw,dx,dy,vec2f(1536.,512.),512.,p.blend.y,true).rg,1.52);
 let y=terrain_n(rect_uv(raw,dx,dy,vec2f(0.,1024.),512.,p.blend.z,true).rg,3.76);
 let z=terrain_n(rect_uv(raw,dx,dy,vec2f(512.,1024.),512.,p.blend.w,true).rg,2.);
 let sandAlpha=rect_uv(raw,dx,dy,vec2f(0.,1536.),512.,p.blend.w,true).r;
 return TerrainLit(w.x*a+w.y*b+w.z*c,normalize(x*w.x+y*w.y+z*w.z),w.y*.433,w.y*.613+w.z*sandAlpha*.78018844);
}
fn march_rough_brdf(n:vec3f,view:vec3f,l:vec3f,base:vec3f,metal:f32,sm:f32)->vec3f{
 let nl=max(dot(n,l),0.);let nv=max(dot(n,view),.0001);let h=normalize(view+l+vec3f(1e-7));let nh=clamp(dot(n,h),0.,1.);let lh=clamp(dot(l,h),0.,1.);
 let a=max(.002,(1.-sm)*(1.-sm));let aa=a*a;let v1=nl*sqrt(aa+(1.-aa)*nv*nv);let v2=nv*sqrt(aa+(1.-aa)*nl*nl);
 let q=(nh*nh*(aa-1.)+1.);let d=aa/max(3.14159265*q*q,1e-7);let f0=mix(vec3f(.04),base,metal);
 let fresnel=f0+(vec3f(1.)-f0)*pow(1.-lh,5.);let diffuse=(1.-metal)*base*(vec3f(1.)-fresnel)/3.14159265;
 return nl*(diffuse+fresnel*d*(.5/max(v1+v2,1e-5)));
}
fn march_horizon(pos:vec3f,to_light:vec3f)->f32{
 if to_light.y<=0.{return 0.;} if to_light.y>.999{return 1.;}
 let uvh=clamp(vec2f((-pos.x+268.65285)/950.,(pos.z+424.49782)/950.),vec2f(0.),vec2f(1.))*127.+.5;
 // Heightfield source X is mirrored into the native world; source Z is not.
 let angle=fract(atan2(to_light.z,-to_light.x)/6.28318530718+1.)*16.;
 let ia=u32(floor(angle))%16u;let ib=(ia+1u)%16u;
 let a=vec2f(1024.+128.*f32(ia%4u),1024.+128.*f32(ia/4u));
 let b=vec2f(1024.+128.*f32(ib%4u),1024.+128.*f32(ib/4u));
 let ha=textureSampleLevel(img,samp,(a+uvh)/2048.,0.).r;let hb=textureSampleLevel(img,samp,(b+uvh)/2048.,0.).r;
 let horizon=mix(ha,hb,fract(angle));return smoothstep(horizon-1./255.,horizon+1./255.,to_light.y);
}
