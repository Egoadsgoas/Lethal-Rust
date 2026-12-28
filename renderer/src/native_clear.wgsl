@group(0) @binding(2) var<uniform> c0:NativeTone;
struct Settings { image: vec4f, viewport: vec4f }
@group(0) @binding(0) var world:texture_2d<f32>;
@group(0) @binding(1) var<uniform> config:Settings;
@group(0) @binding(3) var linear_filter:sampler;

fn grade(linear:vec3f)->vec3f{
    let v=linear*config.image.y;
    var rgb=vec3f(native_tone(v.r,c0),native_tone(v.g,c0),native_tone(v.b,c0));
    // Preserve the previous transfer exactly at neutral settings. The swapchain encodes sRGB.
    if config.image.w!=1.0 { rgb=max((rgb-0.18)*config.image.w+0.18,vec3f(0.)); }
    if config.image.z!=1.0 { rgb=pow(max(rgb,vec3f(0.)),vec3f(config.image.z)); }
    return rgb;
}
@vertex fn vs(@builtin(vertex_index)i:u32)->@builtin(position) vec4f{let uv=vec2f(f32((i<<1u)&2u),f32(i&2u));return vec4f(uv*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);}
fn sample_linear(uv:vec2f)->vec3f{
    return max(vec3f(0.), textureSampleLevel(world,linear_filter,uv,0.).rgb);
}
fn color(p:vec2f)->vec3f{
    let size=vec2i(textureDimensions(world));
    if all(size==vec2i(config.viewport.xy)){
        return max(vec3f(0.),textureLoad(world,clamp(vec2i(p),vec2i(0),size-1),0).rgb);
    }
    let uv=p/config.viewport.xy;
    if size.x>i32(config.viewport.x) {
        // Four sub-pixel positions cover the output pixel when supersampling.
        let d=vec2f(0.25)/config.viewport.xy;
        let diag=vec2f(d.x,-d.y);
        return (sample_linear(uv-d)+sample_linear(uv+d)+sample_linear(uv-diag)+sample_linear(uv+diag))*0.25;
    }
    return sample_linear(uv);
}
fn lum(c:vec3f)->f32{let y=dot(c,vec3f(.2126,.7152,.0722));return sqrt(y/(1.+y));}
@fragment fn fs(@builtin(position) pix:vec4f)->@location(0) vec4f {
 let p=pix.xy;let c=color(p); if config.image.x==0.0 {return vec4f(grade(c),1.);}
 let n=color(p+vec2f(0,-1));let s=color(p+vec2f(0,1));let w=color(p+vec2f(-1,0));let e=color(p+vec2f(1,0));
 let l=lum(c);let ln=lum(n);let ls=lum(s);let lw=lum(w);let le=lum(e);
 let lo=min(l,min(min(ln,ls),min(lw,le)));let hi=max(l,max(max(ln,ls),max(lw,le)));let delta=hi-lo;
 if delta < max(.035,hi*.10){return vec4f(grade(c),1.);}
 let gx=abs(le-lw);let gy=abs(ls-ln);
 // Do not blur axis-aligned silhouettes; only smooth diagonal stair steps/subpixel corners.
 let angle=min(gx,gy)/max(max(gx,gy),.0001);
 let coverage=clamp(abs((ln+ls+le+lw)*.25-l)/max(delta,.0001),0.,1.);
 let filtered=mix(c,(n+s+w+e)*.25,clamp(2.*coverage*angle,0.,.60));
 return vec4f(grade(filtered),1.);
}
