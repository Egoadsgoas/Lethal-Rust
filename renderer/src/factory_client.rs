//! Native Factory buffers only exist after strict source/physical floor admission.
//! Activation is separate: callers must also accept the real EntranceScene/physics event.
use super::*;
#[path="factory_start_lamp.rs"] mod first_light;
pub(super) use first_light::StartLamp;
#[path = "factory_shadow.rs"] mod factory_shadow;
pub(super) use factory_shadow::FactoryShadow;
use std::sync::{Arc,atomic::{AtomicBool,Ordering},mpsc};
use std::time::{Duration,Instant};
use lre_original_ship_walk::{PreparedFactoryFloor,LiveShip};

struct PreparedFactoryGraphics {
    world:World,
    packet:Value,
    lamp:StartLamp,
    shadow:Option<FactoryShadow>,
}
pub(crate) struct FactoryPrepared{
    floor:PreparedFactoryFloor,
    graphics:PreparedFactoryGraphics,
    physics_ms:f64,
    render_ms:f64,
    worker_ms:f64,
}
/// At most one retained ticket in the App. Cancellation marks it stale but
/// does not start another worker until this bounded channel is drained.
pub(crate) struct FactoryLoad{
    seed:i32,
    generation:u64,
    rx:mpsc::Receiver<R<FactoryPrepared>>,
    cancelled:Arc<AtomicBool>,
    began:Instant,
    frames_at_start:u64,
}
impl FactoryLoad{
    pub(crate) fn current(&self,seed:i32,generation:u64)->bool{
        self.seed==seed && self.generation==generation && !self.cancelled.load(Ordering::Acquire)
    }
    pub(crate) fn cancel(&self){self.cancelled.store(true,Ordering::Release);}
    pub(crate) fn timed_out(&self)->bool{self.began.elapsed()>Duration::from_secs(120)}
    pub(crate) fn poll(&mut self)->Option<R<FactoryPrepared>>{
        match self.rx.try_recv(){
            Ok(r)=>Some(r),
            Err(mpsc::TryRecvError::Empty)=>None,
            Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Factory worker ended without a packet".into()))
        }
    }
}
fn load_factory_graphics(root:&Path,map_seed:i64,d:&g::Device,q:&g::Queue,
    layout:&g::BindGroupLayout,sampler:&g::Sampler,cam:&g::Buffer,reader_layout:Option<&g::BindGroupLayout>,
    budgeted_worker:bool,cancelled:Option<&AtomicBool>)->R<PreparedFactoryGraphics>{
    if map_seed!=139{return Err(format!("no verified factory GPU fixture for map seed {map_seed}"))}
    let ensure=||if cancelled.is_some_and(|c|c.load(Ordering::Acquire)){
        Err("stale Factory render load cancelled".to_string())
    }else{Ok(())};
    ensure()?;
    let admitted=super::super::factory_gpu::admit(root,map_seed)?;
    ensure()?;
    let w=if budgeted_worker {
        // This is the existing 64 MiB staging-budget path. Upload waits
        // happen here on the Factory worker, never the presentation thread.
        World::load_inner(root,SceneKey::Factory139,d,q,layout,sampler,cam,Some(admitted.fixture),true)?
    }else{
        World::load_admitted(root,SceneKey::Factory139,d,q,layout,sampler,cam,Some(admitted.fixture))?
    };
    ensure()?;
    let mut packet=admitted.report;
    if packet["visible_near_lod"]!=w.metrics["instances"]||packet["triangles"]!=w.metrics["triangles"]||
        packet["material_sections"]!=w.metrics["draw_sections"]||w.groups.is_empty()||
        w.metrics["textures"].as_u64().unwrap_or(0)==0 {
        return Err("mismatched uploaded original Factory world".into())
    }
    packet["native_gpu_upload"]=w.metrics.clone();
    packet["lighting"]=json!("Source materials, carried torch, and one registered StartRoom spotlight; unbound scene lights remain off");
    let lamp=StartLamp::load(root)?;
    packet["start_room_light"]=lamp.receipt.clone();
    let mut shadow_issue=None;
    let shadow=if let Some(reader)=reader_layout{
        match FactoryShadow::load(root,d,layout,reader,&lamp,&w){
            Ok(s)=>s,
            Err(reason)=>{shadow_issue=Some(reason);None}
        }
    }else{None};
    packet["start_room_shadow"]=shadow.as_ref().map(|s|s.receipt()).unwrap_or(Value::Null);
    packet["start_room_shadow_issue"]=json!(shadow_issue);
    ensure()?;
    Ok(PreparedFactoryGraphics{world:w,packet,lamp,shadow})
}
impl Gpu {
    fn install_factory_graphics(&mut self,prepared:PreparedFactoryGraphics){
        let PreparedFactoryGraphics{world,packet,lamp,shadow}=prepared;
        self.factory_shadow=shadow;
        if let Some((b,_))=&self.factory_light_bg{self.q.write_buffer(b,0,bytemuck::bytes_of(&lamp.dark));}
        self.factory_start_lamp=Some(lamp);
        self.factory_world=Some((world,packet));
    }
    pub fn prepare_factory(&mut self,root:&Path,map_seed:i64)->R<Value>{
        if let Some((_,p))=&self.factory_world{
            return if p["map_seed"]==map_seed{Ok(p.clone())}else{Err("different Factory geometry already prepared".into())}
        }
        let ready=load_factory_graphics(root,map_seed,&self.d,&self.q,&self.layout,&self.sampler,&self.cam,
            self.shadow.as_ref().map(|s|&s.reader_layout),false,None)?;
        let packet=ready.packet.clone();self.install_factory_graphics(ready);Ok(packet)
    }
    pub(crate) fn begin_factory_load(&self,root:&Path,seed:i32,generation:u64)->R<FactoryLoad>{
        if self.factory_world.is_some() || !self.display_exterior ||
            self.exterior.as_ref().is_none_or(|w|w.metrics["scene"]!="level4"){
            return Err("Factory worker requires actual landed level4 and no prepared floor".into())
        }
        let began=Instant::now();
        let root=root.to_path_buf();let d=self.d.clone();let q=self.q.clone();
        let layout=self.layout.clone();let sampler=self.sampler.clone();let cam=self.cam.clone();
        let reader=self.shadow.as_ref().map(|s|s.reader_layout.clone());
        let cancelled=Arc::new(AtomicBool::new(false));let worker_cancelled=cancelled.clone();
        let (tx,rx)=mpsc::sync_channel(1);
        std::thread::Builder::new().name("lre-factory-loader".into()).spawn(move||{
            let start=Instant::now();
            let result=(||->R<FactoryPrepared>{
                if worker_cancelled.load(Ordering::Acquire){return Err("stale Factory load cancelled".into())}
                let physics_at=Instant::now();
                let floor=PreparedFactoryFloor::build(&root,seed)?;
                let physics_ms=physics_at.elapsed().as_secs_f64()*1000.;
                if worker_cancelled.load(Ordering::Acquire){return Err("stale Factory load cancelled".into())}
                let render_at=Instant::now();
                let graphics=load_factory_graphics(&root,seed as i64,&d,&q,&layout,&sampler,&cam,reader.as_ref(),
                    true,Some(&worker_cancelled))?;
                let render_ms=render_at.elapsed().as_secs_f64()*1000.;
                Ok(FactoryPrepared{floor,graphics,physics_ms,render_ms,worker_ms:start.elapsed().as_secs_f64()*1000.})
            })();
            let _=tx.send(result);
        }).map_err(err)?;
        Ok(FactoryLoad{seed,generation,rx,cancelled,began,frames_at_start:self.frames})
    }
    pub(crate) fn commit_factory_load(&mut self,ship:&mut LiveShip,ticket:&FactoryLoad,mut ready:FactoryPrepared,
        seed:i32,generation:u64)->R<Value>{
        // The existing entrance remains unspawned until *both* completed
        // packets agree. Stale level/seed/generation never change live state.
        if !ticket.current(seed,generation) || ship.factory_scene_request()!=Some(seed) ||
            self.factory_world.is_some()||self.exterior.as_ref().is_none_or(|w|w.metrics["scene"]!="level4")||!self.display_exterior{
            return Err("stale Factory worker result".into())
        }
        let id=ready.floor.identity();
        let p=&ready.graphics.packet;
        if p["map_seed"]!=id.map_seed||p["dungeon_seed"]!=id.dungeon_seed||
            p["rooms"].as_u64()!=Some(id.original_rooms as u64)||
            p["matching_collider_inputs"].as_u64()!=Some(id.physical_shapes as u64){
            return Err("Factory GPU packet and physical floor do not identify the same original run".into())
        }
        let clone_sets=p["qa_original_door_meshes"]["renderer_instances"].as_u64();
        if (id.active_postgen_shapes,clone_sets)!=(None,None) && !((id.active_postgen_shapes,clone_sets)==(Some(1948),Some(168)) &&
            p["qa_postgen_destroyed_omitted"]==2238 && p["qa_postgen_inactive_omitted"]==79){
            return Err("Factory physics and visual post-generation cannot be applied separately".into())
        }
        let admit_at=Instant::now();
        let rooms=id.original_rooms;let shapes=id.physical_shapes;
        ship.admit_prepared_factory(ready.floor,seed,rooms,shapes).map_err(err)?;
        ready.graphics.packet["native_async_prepare"]=json!({"asynchronous":true,"generation":generation,
            "worker_ms":ready.worker_ms,"physics_ms":ready.physics_ms,"renderer_ms":ready.render_ms,
            "wall_ms":ticket.began.elapsed().as_secs_f64()*1000.,"main_admit_ms":null,
            "native_frames_while_pending":self.frames.saturating_sub(ticket.frames_at_start),
            "same_native_device":true,"atomic_floor_renderer_gate":true,"pending_entrance_unspawned":true,"staging_budget_bytes":super::texture_upload::ARRIVAL_BUDGET_BYTES});
        self.install_factory_graphics(ready.graphics);
        let (_,packet)=self.factory_world.as_mut().expect("native Factory installed after validated packet");
        packet["native_async_prepare"]["main_admit_ms"]=json!(admit_at.elapsed().as_secs_f64()*1000.);
        packet["native_async_prepare"]["wall_ms"]=json!(ticket.began.elapsed().as_secs_f64()*1000.);
        let result=packet.clone();
        Ok(result)
    }
    pub fn set_factory_active(&mut self,map_seed:i64,active:bool)->R<()>{
        if active {
            if !self.factory_world.as_ref().is_some_and(|(_,p)|p["map_seed"]==map_seed) {return Err("no matching prepared Factory GPU world".into())}
            if !self.display_exterior || !self.exterior.as_ref().is_some_and(|w|w.metrics["scene"]=="level4") {return Err("cannot activate without attached level4 exterior".into())}
        }
        self.factory_active=active;self.factory_draws=0;Ok(())
    }
    pub fn sync_factory_start_lamp(&mut self,sample:Option<bool>)->R<()>{
        let lamp=self.factory_start_lamp.as_mut().ok_or("no source StartRoom light")?;
        let rig=self.factory_light_bg.as_ref();
        let on=lamp_should_draw(sample,rig.is_some());
        if lamp.active!=on {
            if let Some((ub,_))=rig {
                self.q.write_buffer(ub,0,bytemuck::bytes_of(if on{&lamp.lit}else{&lamp.dark}));
            }
            lamp.active=on;
        }
        if let Some((_,packet))=&mut self.factory_world{
            packet["start_room_light"]["runtime_sample"]=json!(sample);
            packet["start_room_light"]["runtime_shader_on"]=json!(on);
        }
        Ok(())
    }
    #[cfg(feature="factory-source-qa")]
    pub(crate) fn apply_validated_start_lamp(&mut self,source:&lre_original_dungeon::placement::startroom_power::StartRoomPower)->R<()>{
        if !self.factory_active {return Err("no active admitted original Factory".into())}
        self.sync_factory_start_lamp(source.sample())
    }
    #[cfg(feature="factory-source-qa")]
    pub(crate) fn qa_factory_shadow(&self,on:bool)->R<Value>{
        let shadow=self.factory_shadow.as_ref().ok_or("missing actual Factory depth map")?;
        shadow.sample_enabled(&self.q,on);
        Ok(shadow.receipt())
    }
    pub fn factory_cull_proof(&self)->R<Value>{let(w,_)=self.factory_world.as_ref().ok_or("Factory not uploaded")?;w.factory_cull.as_ref().ok_or("Factory broad phase not available")?.qa(&w.draws)}
    pub fn factory_packet(&self)->Option<&Value>{self.factory_world.as_ref().map(|(_,x)|x)}
    pub fn factory_draw_count(&self)->usize{self.factory_draws}
    pub fn factory_active(&self)->bool{self.factory_active}
    pub fn detach_factory(&mut self){self.factory_active=false;self.factory_draws=0;self.factory_world=None;self.factory_start_lamp=None;self.factory_shadow=None;}
}

// A diagnostic build may omit the native source light bind group. Keep its
// active-bit receipt separate from actual uploaded illumination.
fn lamp_should_draw(sample:Option<bool>,rig_present:bool)->bool {
    rig_present && sample==Some(true)
}
#[cfg(test)]
mod lamp_gate_tests {
    use super::lamp_should_draw;
    #[test]
    fn no_rig_never_claims_source_light_or_requires_a_buffer(){
        for s in [None,Some(false),Some(true)] {
            assert!(!lamp_should_draw(s,false));
            assert_eq!(lamp_should_draw(s,true),s==Some(true));
        }
    }
}
#[cfg(test)]
mod worker_ticket_tests{
    use super::*;
    #[test] fn generation_and_cancellation_never_authorize_stale_packet(){
        let (tx,rx)=mpsc::sync_channel(1);
        let mut t=FactoryLoad{seed:139,generation:8,rx,cancelled:Arc::new(AtomicBool::new(false)),
            began:Instant::now(),frames_at_start:0};
        assert!(t.current(139,8));
        assert!(!t.current(138,8)&&!t.current(139,9));
        assert!(t.poll().is_none());
        t.cancel();assert!(!t.current(139,8));
        tx.send(Err("stale".into())).unwrap();
        assert!(matches!(t.poll(),Some(Err(_))));
    }
}
