var terrain:TerrainLit;
let d0=dpdx(i.world);let d1=dpdy(i.world);
let uv0=dpdx(i.uv)*vec2f(1.,-1.);let uv1=dpdy(i.uv)*vec2f(1.,-1.);
if p.mode.w>3.5{
 let packed=t;let xy=packed.rg*2.-1.;let tangent_normal=vec3f(xy*p.blend.y,sqrt(max(0.,1.-dot(xy,xy))));
 let det=uv0.x*uv1.y-uv0.y*uv1.x;
 if abs(det)>1e-12{
   let Traw=(d0*uv1.y-d1*uv0.y)/det;let Braw=(-d0*uv1.x+d1*uv0.x)/det;
   let ortho=Traw-n*dot(Traw,n);
   if dot(ortho,ortho)>1e-12{let T=normalize(ortho);let B0=cross(n,T);let B=select(-B0,B0,dot(B0,Braw)>=0.);
    n=normalize(T*tangent_normal.x+B*tangent_normal.y+n*tangent_normal.z);}
 }
 // Mask R/G and source alpha=1 remap, handled as material parameters (not albedo).
 terrain=TerrainLit(p.tint.rgb,n,mix(p.blend.z,p.blend.w,packed.b),p.emission_st.z);
 t=vec4f(1.);
}