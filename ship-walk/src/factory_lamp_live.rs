//! Clock for the verified local StartRoom lamp only. No assumed state for any unregistered lamp.
use lre_original_dungeon::{entry::second::continuation::branches::final_proxy::MatchedFinalProxies,
    placement::{FactoryEcs,entrance::EntranceScene,startroom_power::{StartRoomLightingSource,StartRoomPower,PowerFrame,LampInvalidation}}};
use serde_json::{json,Value};

pub(crate) struct Registration {
    pub layout: MatchedFinalProxies,
    pub lamp: StartRoomLightingSource,
}
pub(crate) struct LocalPower {
    machine: StartRoomPower,
    frame: u64,
    seconds: f64,
    first_on: Option<f64>,
    first_unknown: Option<f64>,
}
impl LocalPower {
    pub fn start(registration: Registration, world:&FactoryEcs, entrance:&EntranceScene) -> Result<Self,String> {
        let mut machine=StartRoomPower::on_original_start_boundary(&registration.lamp,&registration.layout,world,entrance,
            PowerFrame{frame:0,scaled_begin:0.,scaled_end:0.})?;
        machine.on_animator_sample(0)?;
        Ok(Self{machine,frame:0,seconds:0.,first_on:None,first_unknown:None})
    }
    pub fn advance(&mut self,dt:f32) -> Result<(),String> {
        if !dt.is_finite() || !(0. ..=0.1).contains(&dt) {
            self.machine.invalidate(LampInvalidation::ClockDiscontinuity);
            return Err("unobserved Factory update clock".into())
        }
        let end=self.seconds+f64::from(dt);
        let Some(n)=self.frame.checked_add(1) else {
            self.machine.invalidate(LampInvalidation::ClockDiscontinuity);return Err("Factory frame counter overflow".into())
        };
        self.frame=n;
        self.machine.advance_frame(PowerFrame{frame:n,scaled_begin:self.seconds,scaled_end:end})?;
        self.seconds=end;
        match self.machine.on_animator_sample(n)? {
            Some(true) => { self.first_on.get_or_insert(end); },
            None => { self.first_unknown.get_or_insert(end); },
            _=>(),
        }
        Ok(())
    }
    pub fn sample(&self)->Option<bool>{self.machine.sample()}
    pub fn receipt(&self)->Value {
        json!({"lifecycle":"verified physical + native renderer + spawned main entrance, registered local lamp only",
            "sample":self.sample(),"fixed_frames":self.frame,"seconds":self.seconds,
            "first_on_seconds":self.first_on,"first_unresolved_wave_seconds":self.first_unknown,
            "source_light":"sharedassets3.assets:32646",
            "scope":"Local native StartRoom power/Animator only. No full RefreshLightsList, remote authority or breaker/flicker simulation."})
    }
}