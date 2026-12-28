//! Opt-in, bounded CPU-wall-time sampling for the real native client.
//! All storage and clocks are inactive when LRE_PROFILE_CPU is unset.
//! GPU completion and CLR execution are NOT inferred from render submit time.
use serde_json::{json, Value};
use std::{fs, path::{Path,PathBuf}, time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
const WINDOW:usize=2048;
const ARRIVAL_LIMIT:usize=24;

#[derive(Clone,Copy)]
#[repr(usize)]
pub(super) enum Lane {
    InitTotal, MenuInit, ShipPhysicsInit, RendererInit,
    FixedAccepted, MovementAccepted, NetworkNoAdvance, MissionSimulation,
    SceneSync, ArrivalCommit, FactoryPhysicalPrepare, FactoryRenderPrepare,
    PresentationSync, RustModSnapshot, AudioTick,
    MenuRenderPrep, LoadingRenderPrep, WorldRenderPrep,
    MenuDrawSubmit, LoadingDrawSubmit, WorldDrawSubmit, QaProbeDraw, DrawNoPresent,
}
const LABELS:[&str;23]=[
    "init_total", "main_menu_init", "ship_physics_init", "renderer_window_device_init",
    "fixed_accepted_cpu","movement_accepted_cpu","network_no_advance_cpu","mission_simulation_cpu",
    "scene_sync_cpu","arrival_commit_cpu","factory_physical_prepare_cpu","factory_render_prepare_cpu",
    "presentation_sync_cpu","rust_mod_snapshot_cpu","audio_tick_cpu",
    "menu_render_prep_cpu","loading_render_prep_cpu","world_render_prep_cpu",
    "menu_draw_submit_cpu","loading_draw_submit_cpu","world_draw_submit_cpu","qa_probe_draw_readback_cpu",
    "draw_no_present_cpu",
];
#[derive(Default)]
struct Stats {
    count:u64,total_ns:u128,min_ns:u64,max_ns:u64,recent:Vec<u64>,cursor:usize,
}
impl Stats {
    fn new()->Self {Self {recent:Vec::with_capacity(WINDOW),..Default::default()}}
    fn push(&mut self,elapsed:Duration){
        let n=elapsed.as_nanos().min(u128::from(u64::MAX)) as u64;
        if self.count==0{self.min_ns=n;self.max_ns=n;}
        self.min_ns=self.min_ns.min(n);self.max_ns=self.max_ns.max(n);
        self.count=self.count.saturating_add(1);self.total_ns=self.total_ns.saturating_add(u128::from(n));
        if self.recent.len()<WINDOW{self.recent.push(n)}else{
            self.recent[self.cursor]=n;self.cursor=(self.cursor+1)%WINDOW;
        }
    }
    fn report(&self)->Value{
        if self.count==0{return json!({"samples":0,"recent_window_samples":0})}
        let mut v=self.recent.clone();v.sort_unstable();
        let quantile=|num:usize,den:usize| v[((v.len()-1)*num+den-1)/den] as f64/1e6;
        json!({"samples":self.count,"recent_window_samples":v.len(),
            "mean_ms":self.total_ns as f64/(self.count as f64*1e6),
            "min_ms":self.min_ns as f64/1e6,"max_ms":self.max_ns as f64/1e6,
            "recent_p50_ms":quantile(50,100),"recent_p95_ms":quantile(95,100),"recent_p99_ms":quantile(99,100)})
    }
}
pub(super) struct Profile {
    began:Instant,
    rows:Vec<Stats>,
    arrivals:Vec<Value>,
    factory_workers:Vec<Value>,
    omitted_factories:u64,
    omitted_arrivals:u64,
    ordinary_qa:bool,
}
pub(super) type Probe=Option<Box<Profile>>;
impl Profile {
    pub(super) fn from_environment(hidden:bool)->Probe{
        if std::env::var_os("LRE_PROFILE_CPU").as_deref()!=Some(std::ffi::OsStr::new("1")){return None}
        Some(Box::new(Self{
            began:Instant::now(),rows:(0..LABELS.len()).map(|_|Stats::new()).collect(),
            arrivals:Vec::with_capacity(ARRIVAL_LIMIT),factory_workers:Vec::with_capacity(ARRIVAL_LIMIT),omitted_factories:0,omitted_arrivals:0,
            ordinary_qa:hidden&&std::env::var_os("LRE_QA_PROFILE_ORDINARY_DRAWS").as_deref()==Some(std::ffi::OsStr::new("1")),
        }))
    }
    pub(super) fn qa_ordinary(probe:&Probe)->bool{probe.as_ref().is_some_and(|p|p.ordinary_qa)}
    #[inline]
    pub(super) fn mark(probe:&Probe)->Option<Instant>{
        if probe.is_some(){Some(Instant::now())}else{None}
    }
    #[inline]
    pub(super) fn record(probe:&mut Probe,lane:Lane,start:Option<Instant>){
        if let (Some(profile),Some(begin))=(probe.as_deref_mut(),start){profile.rows[lane as usize].push(begin.elapsed())}
    }
    pub(super) fn arrival(&mut self,scene_metrics:&Value){
        if self.arrivals.len()==ARRIVAL_LIMIT{self.omitted_arrivals=self.omitted_arrivals.saturating_add(1);return}
        let moon=&scene_metrics["moon"];let a=&moon["arrival_worker"];
        self.arrivals.push(json!({"scene":moon["scene"],"mesh_instances":moon["instances"],"triangles":moon["triangles"],
            "async_worker":a["asynchronous"],"wall_ms":a["wall_ms"],"worker_ms":a["worker_ms"],
            "collision_import_ms":a["physics_ms"],"native_frames_while_pending":a["native_frames_while_pending"],
            "parse_merge_ms":moon["parse_merge_ms"],"elapsed_until_gpu_submission_ms":moon["elapsed_until_gpu_submission_ms"]}));
    }
    pub(super) fn factory_worker(&mut self,packet:&Value){
        if self.factory_workers.len()==ARRIVAL_LIMIT{self.omitted_factories=self.omitted_factories.saturating_add(1);return}
        self.factory_workers.push(json!({"map_seed":packet["map_seed"],"dungeon_seed":packet["dungeon_seed"],
            "rooms":packet["rooms"],"matching_collider_inputs":packet["matching_collider_inputs"],
            "async_prepare":packet["native_async_prepare"],"gpu_instances":packet["native_gpu_upload"]["instances"],
            "gpu_triangles":packet["native_gpu_upload"]["triangles"],"gpu_draw_sections":packet["native_gpu_upload"]["draw_sections"],
            "gpu_parse_merge_ms":packet["native_gpu_upload"]["parse_merge_ms"],
            "gpu_prepare_submit_ms":packet["native_gpu_upload"]["elapsed_until_gpu_submission_ms"],
            "gpu_texture_upload_budget":packet["native_gpu_upload"]["texture_upload_budget"]}));
    }
    fn document(&self,hidden:bool,exit_ok:bool,error:Option<&str>)->Value{
        let rows:serde_json::Map<String,Value>=LABELS.iter().zip(&self.rows)
            .map(|(label,s)|((*label).to_owned(),s.report())).collect();
        json!({"schema":1,"opt_in":true,"window_hidden":hidden,"exit_ok":exit_ok,"error":error,
            "profile_wall_ms":self.began.elapsed().as_secs_f64()*1000.,
            "timing":"std::time::Instant CPU-thread wall durations; nested stages are not additive. Blocking I/O, queue/acquire and waits are included when present.",
            "sample_capacity_per_lane":WINDOW,"arrival_capacity":ARRIVAL_LIMIT,"arrival_omitted":self.omitted_arrivals,
            "simulation":{"accepted_fixed_step_hz":60,"accepted_ticks":self.rows[Lane::FixedAccepted as usize].count,
                "note":"accepted native local or authoritative remote advance; network frames without authority separately counted"},
            "draw":{"ordinary_submission_only":true,"probe_lane_includes_synchronous_readback":true,
                "ordinary_menu_presented":self.rows[Lane::MenuDrawSubmit as usize].count,
                "ordinary_loading_presented":self.rows[Lane::LoadingDrawSubmit as usize].count,
                "ordinary_world_presented":self.rows[Lane::WorldDrawSubmit as usize].count,
                "gpu_timestamp_queries":false,"gpu_execution_ms":null,"fps":null,
                "note":"CPU call latency, not GPU execution or FPS; hidden smoke and manually driven fixed steps are not a wall-clock gameplay benchmark"},
            "interop":{"rust_snapshot_samples":self.rows[Lane::RustModSnapshot as usize].count,
                "clr_calls_in_client":0,"clr_bridge_ms":null,
                "note":"Only PlayerState::from_live Rust snapshot production is measured; this shipping native client does not execute CLR callbacks. Standalone CLR bridge benchmark is a separate measurement."},
            "stages":rows,"arrivals":self.arrivals,"factory_worker_omitted":self.omitted_factories,"factory_workers":self.factory_workers})
    }
    pub(super) fn write(&self,root:&Path,hidden:bool,exit_ok:bool,error:Option<&str>)->Result<PathBuf,String>{
        let now=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_millis();
        let dir=root.join("renderer/private-output");
        fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
        let path=dir.join(format!("native-cpu-profile-{now}-{}.json",std::process::id()));
        let file=std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e|e.to_string())?;
        serde_json::to_writer_pretty(file,&self.document(hidden,exit_ok,error)).map_err(|e|e.to_string())?;
        Ok(path)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn disabled_marks_no_clock_and_no_record(){
        let mut p=None;let stamp=Profile::mark(&p);assert!(stamp.is_none());
        Profile::record(&mut p,Lane::FixedAccepted,stamp);assert!(p.is_none())
    }
    #[test] fn bounded_recent_window_preserves_total_counts(){
        let mut s=Stats::new();
        for i in 1..=(WINDOW*3){s.push(Duration::from_micros(i as u64));}
        assert_eq!(s.recent.len(),WINDOW);assert_eq!(s.count,(WINDOW*3)as u64);
        assert_eq!(s.min_ns,1000);assert_eq!(s.max_ns,(WINDOW*3*1000)as u64);
        let r=s.report();assert!(r["recent_p50_ms"].as_f64().unwrap()>4.0);
        assert_eq!(r["recent_window_samples"],WINDOW);
    }
}