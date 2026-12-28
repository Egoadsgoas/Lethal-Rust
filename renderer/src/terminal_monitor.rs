//! The desk is the ship Terminal's authored world-space Canvas, not a HUD window.
//! Render and hit testing use the same physical rectangle and view-projection.
use super::*;
use glam::{Vec2, Vec4};

pub(crate) const SIZE: [u32;2] = [1440,1240];
pub(crate) struct Monitor {
    center:Vec3, x:Vec3, y:Vec3,
    pipe:g::RenderPipeline, layout:g::BindGroupLayout, sampler:g::Sampler,
    verts:g::Buffer, sample:Option<(g::Texture,g::BindGroup)>,
    pub(crate) projected:Option<[Vec2;4]>,
    opened:Option<std::time::Instant>,
}
fn xyz(v:&Value)->R<Vec3>{ Ok(Vec3::new(number(&v["x"])?,number(&v["y"])?,number(&v["z"])?)) }
fn num(v:&Value)->R<f32>{v.as_f64().filter(|v|v.is_finite()).map(|v|v as f32).ok_or("invalid terminal Canvas number".into())}
use self::num as number;
fn authored_canvas(root:&Path)->R<(Vec3,Vec3,Vec3)> {
    let bytes=lre_original_ship_walk::prepared_input::read_prepared(root,Path::new("renderer/terminal-canvas.json"),1048576)?;
    let v:Value=serde_json::from_slice(&bytes).map_err(err)?;
    let c=&v["links"]["terminalUIScreen"];
    if c["id"]!="level3:5527"||c["m_RenderMode"]!=2 {return Err("not a world-space terminal Canvas".into())}
    let chain=c["hierarchy"].as_array().ok_or("terminal canvas chain")?;
    let t=&chain[0];
    if t["id"]!="level3:5917"||t["m_Father"]["ref"]!="level3:3251"||t["m_SizeDelta"]["x"]!=640.0||t["m_SizeDelta"]["y"]!=480.0||t["m_Pivot"]["x"]!=0.5||t["m_Pivot"]["y"]!=0.5 {return Err("terminal RectTransform fixture mismatch".into())}
    let mut m=Mat4::IDENTITY;
    for (i,t) in chain.iter().enumerate(){
        let mut p=xyz(&t["m_LocalPosition"])?;let r=&t["m_LocalRotation"];
        if i==0 {p.x=num(&t["m_AnchoredPosition"]["x"])?;p.y=num(&t["m_AnchoredPosition"]["y"])?}
        m=Mat4::from_scale_rotation_translation(xyz(&t["m_LocalScale"])?,Quat::from_xyzw(num(&r["x"])?,num(&r["y"])?,num(&r["z"])?,num(&r["w"])?).normalize(),p)*m;
    }
    let m=mirrored()*m;
    // The full parent Canvas extends under the casing. Only the authored scrolling viewport is glass-safe.
    let scroll=&v["scroll"];let container=&v["container"];
    if scroll["id"]!="level3:6050" || container["id"]!="level3:5663"{return Err("terminal scroll viewport source".into())}
    let pos=|n:&Value,k:&str|num(&n["m_AnchoredPosition"][k]);
    let center=Vec3::new(pos(scroll,"x")?+pos(container,"x")?,pos(scroll,"y")?+pos(container,"y")?,0.);
    Ok((m.transform_point3(center),m.transform_vector3(Vec3::X*num(&scroll["m_SizeDelta"]["x"])?*0.5),m.transform_vector3(Vec3::Y*num(&scroll["m_SizeDelta"]["y"])?*0.5)))
}
const SHADER:&str=r#"
struct VsOut { @builtin(position) clip:vec4f, @location(0) uv:vec2f };
@group(0) @binding(0) var<uniform> camera:mat4x4f;
@group(0) @binding(1) var panel:texture_2d<f32>; @group(0) @binding(2) var filt:sampler;
@vertex fn vs(@location(0) p:vec3f,@location(1) uv:vec2f)->VsOut{
    var o:VsOut; o.clip=camera*vec4f(p,1);o.uv=uv;return o;
}
@fragment fn fs(i:VsOut)->@location(0) vec4f{
    let t=textureSample(panel,filt,i.uv);
    return vec4f(mix(vec3f(0.002,0.008,0.006),t.rgb,t.a),1);
}"#;
impl Monitor {
    pub fn new(root:&Path,d:&g::Device,format:g::TextureFormat,reversed:bool)->R<Self>{
        let (center,x,y)=authored_canvas(root)?;
        let mut v=vec![];
        for [u,w] in [[0.,0.],[0.,1.],[1.,0.],[1.,0.],[0.,1.],[1.,1.]] {v.extend((center+x*(2.*u-1.)+y*(1.-2.*w)).to_array());v.extend([u,w]);}
        let verts=buf(d,"Terminal :5917 Canvas",g::BufferUsages::VERTEX,bytemuck::cast_slice(&v));
        let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("diegetic CRT"),source:g::ShaderSource::Wgsl(SHADER.into())});
        let pipe=d.create_render_pipeline(&g::RenderPipelineDescriptor{label:Some("world-space Terminal UI"),layout:None,vertex:g::VertexState{module:&shader,entry_point:Some("vs"),compilation_options:Default::default(),buffers:&[g::VertexBufferLayout{array_stride:20,step_mode:g::VertexStepMode::Vertex,attributes:&g::vertex_attr_array![0=>Float32x3,1=>Float32x2]}]},fragment:Some(g::FragmentState{module:&shader,entry_point:Some("fs"),compilation_options:Default::default(),targets:&[Some(format.into())]}),primitive:g::PrimitiveState{cull_mode:None,..Default::default()},depth_stencil:Some(g::DepthStencilState{format:g::TextureFormat::Depth32Float,depth_write_enabled:false,depth_compare:if reversed{g::CompareFunction::GreaterEqual}else{g::CompareFunction::LessEqual},stencil:Default::default(),bias:Default::default()}),multisample:Default::default(),multiview:None,cache:None});
        let layout=pipe.get_bind_group_layout(0);
        let sampler=d.create_sampler(&g::SamplerDescriptor{mag_filter:g::FilterMode::Linear,min_filter:g::FilterMode::Linear,..Default::default()});
        Ok(Self{center,x,y,pipe,layout,sampler,verts,sample:None,projected:None,opened:None})
    }
    pub fn focus(&mut self,active:bool,e:Vec3,t:Vec3,up:Vec3,fov:f32,aspect:f32)->(Vec3,Vec3,Vec3){
        if !active {self.opened=None; self.projected=None; return (e,t,up)}
        let since=self.opened.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f32();
        let k=(since/0.22).clamp(0.,1.);let k=k*k*(3.-2.*k);
        let normal=self.x.cross(self.y).normalize();
        let tan=(fov.to_radians()*0.5).tan().max(0.05);
        // Keep the bezel and keyboard in view; adapt framing even for narrow windows.
        let dist=(self.y.length()/(tan*0.76)).max(self.x.length()/(tan*aspect*0.9)).max(0.32);
        let goal=self.center+normal*dist+self.y.normalize()*dist*0.075+self.x.normalize()*dist*0.035;
        let eye=e.lerp(goal,k);
        // Interpolate look points using a comparable distance instead of teleporting the actor.
        let look=(e+(t-e).normalize_or_zero()*(self.center-e).length()).lerp(self.center,k);
        (eye,look,up.lerp(self.y.normalize(),k).normalize_or_zero())
    }
    pub fn prepare(&mut self,d:&g::Device,cam:&g::Buffer,tex:&g::Texture,vp:Mat4,w:u32,h:u32){
        self.projected=Some([[0.,0.],[1.,0.],[0.,1.],[1.,1.]].map(|[u,v]|{
            let p=vp*Vec4::from((self.center+self.x*(2.*u-1.)+self.y*(1.-v*2.),1.));
            if p.w<=0.0001{return Vec2::NAN}
            Vec2::new((1.+p.x/p.w)*0.5*w as f32,(1.-p.y/p.w)*0.5*h as f32)
        }));
        if self.sample.as_ref().is_some_and(|(t,_)|t==tex){return}
        let view=tex.create_view(&Default::default());
        let bg=d.create_bind_group(&g::BindGroupDescriptor{label:Some("live world-space terminal"),layout:&self.layout,entries:&[g::BindGroupEntry{binding:0,resource:cam.as_entire_binding()},g::BindGroupEntry{binding:1,resource:g::BindingResource::TextureView(&view)},g::BindGroupEntry{binding:2,resource:g::BindingResource::Sampler(&self.sampler)}]});
        self.sample=Some((tex.clone(),bg));
    }
    pub fn composite(&mut self,rect:[f32;4],w:f32,h:f32){if let Some(corners)=&mut self.projected {for p in corners {p.x=((2.*p.x/w-1.)*rect[2]+rect[0]+1.)*0.5*w;p.y=(1.-(1.-2.*p.y/h)*rect[3]-rect[1])*0.5*h;}}}
    pub fn draw(&self,p:&mut g::RenderPass<'_>){
        if let Some((_,bg))=&self.sample{p.set_pipeline(&self.pipe);p.set_bind_group(0,bg,&[]);p.set_vertex_buffer(0,self.verts.slice(..));p.draw(0..6,0..1);}
    }
}
// The canvas is planar. Solve its projective map (rather than using its axis-aligned bounds).
fn homography(a:[Vec2;4])->Option<glam::Mat3>{
    if a.iter().any(|p|!p.is_finite()){return None}
    let [p,b,c,d]=a;let i=b-d;let j=c-d;let l=p-b-c+d;let det=i.perp_dot(j);
    if det.abs()<1e-5{return None}
    let g=l.perp_dot(j)/det;let h=i.perp_dot(l)/det;
    let m=glam::Mat3::from_cols((b*(1.+g)-p).extend(g),(c*(1.+h)-p).extend(h),p.extend(1.));
    (m.determinant().abs()>1e-5).then_some(m)
}
impl Gpu {
    pub fn terminal_texel(&self,p:(f64,f64))->Option<(usize,usize)>{
        let m=homography(self.terminal_monitor.projected?)?.inverse();let q=m*Vec3::new(p.0 as f32,p.1 as f32,1.);if q.z.abs()<1e-6{return None}let v=q.truncate()/q.z;
        (v.is_finite()&&v.min_element()>=0.&&v.max_element()<1.).then_some(((v.x*SIZE[0] as f32)as usize,(v.y*SIZE[1]as f32)as usize))
    }
    pub fn terminal_pixel(&self,p:(usize,usize))->Option<(f64,f64)>{
        let m=homography(self.terminal_monitor.projected?)?;let q=m*Vec3::new((p.0 as f32+0.5)/SIZE[0] as f32,(p.1 as f32+0.5)/SIZE[1]as f32,1.);(q.z>1e-6).then_some(((q.x/q.z)as f64,(q.y/q.z)as f64))
    }
}
