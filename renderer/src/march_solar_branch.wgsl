 if rig.counts.y==5u && p.mode.w==3. {
  let ls=terrain;let T=normalize(vec3f(-1.,0.,0.)+n*n.x);let B=normalize(cross(n,T));let N=normalize(ls.tangent.x*T+ls.tangent.y*B+ls.tangent.z*n);
  let V=normalize(rig.lights[2].pos_range.xyz-i.world);
  let A=rig.lights[0];let S=rig.lights[1];
  let key=S.dir_outer.xyz;var vis=0.;if dot(N,key)>0.{vis=march_horizon(i.world,key);}
  let f0=march_rough_brdf(N,V,A.dir_outer.xyz,ls.albedo,ls.metal,ls.perceptual_smoothness);
  let f1=march_rough_brdf(N,V,key,ls.albedo,ls.metal,ls.perceptual_smoothness);
  return vec4f(f0*A.rgb_cd.rgb*A.rgb_cd.w+f1*S.rgb_cd.rgb*S.rgb_cd.w*vis+ls.albedo*ship_flood_lux(i.world,N)/3.14159265+march_torch_terrain,1.);
 }
 if rig.counts.y==5u && p.mode.w<1.5 {
  let direct=max(dot(n,rig.lights[0].dir_outer.xyz),0.)*rig.lights[0].rgb_cd.w*rig.lights[0].rgb_cd.rgb
   +max(dot(n,rig.lights[1].dir_outer.xyz),0.)*rig.lights[1].rgb_cd.w*rig.lights[1].rgb_cd.rgb;
  let lighting=rgb*((direct+ship_flood_lux(i.world,n)+march_torch_object)/3.14159265)+original_emission(i.raw_uv);
  return vec4<f32>(lighting*mix(1.,alpha,min(p.blend.x,1.)),select(1.,alpha,p.blend.x>1.5));
 }
