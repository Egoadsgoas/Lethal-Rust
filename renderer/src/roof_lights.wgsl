// Statically admitted native roof emitters, positions and axes are transformed from ship to moon.
fn rock_flood_spec(pos:vec3f,n:vec3f,t:TerrainLit)->vec3f{
 if rig.counts.w!=2u{return vec3f(0.);}var sum=vec3f(0.);let V=normalize(rig.lights[2].pos_range.xyz-pos);
 for(var si=3u;si<5u;si++){let s=rig.lights[si];let ray=s.pos_range.xyz-pos;let r2=dot(ray,ray);let frac=r2/(s.pos_range.w*s.pos_range.w);if frac>=1.{continue;}
  let dir=ray*inverseSqrt(max(r2,.00001));let cone=clamp(dot(-dir,s.dir_outer.xyz)*s.inner_spot.z+s.inner_spot.w,0.,1.);
  let win=max(1.-frac*frac,0.);sum+=s.rgb_cd.rgb*(s.rgb_cd.w*cone*cone*win*win/max(r2,.01))*march_rough_brdf(n,V,dir,t.albedo,t.metal,t.perceptual_smoothness);}
 return sum;
}
fn ship_flood_lux(pos:vec3f,n:vec3f)->vec3f{
 if rig.counts.w!=2u{return vec3f(0.);}
 var sum=vec3f(0.);
 for(var si=3u;si<5u;si++){let l=rig.lights[si];let ray=l.pos_range.xyz-pos;let r2=dot(ray,ray);
  let frac=r2/(l.pos_range.w*l.pos_range.w);if frac>=1.{continue;}
  let dir=ray*inverseSqrt(max(r2,.00001));let nd=max(dot(n,dir),0.);if nd<=0.{continue;}
  let cone=clamp(dot(-dir,l.dir_outer.xyz)*l.inner_spot.z+l.inner_spot.w,0.,1.);
  let win=max(1.-frac*frac,0.);sum+=l.rgb_cd.rgb*(l.rgb_cd.w*nd*cone*cone*win*win/max(r2,.01));}
 return sum;
}
