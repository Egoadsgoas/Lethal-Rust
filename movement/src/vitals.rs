//! Bounded original PlayerControllerB DamagePlayer / AllowPlayerDeath transition.
//! Physical hits, owner assignment, animation, audio and actual KillPlayer are separate.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct DeathGate {
    pub owner: bool,
    pub allow_local_player_death:bool,
    pub test_room:bool,
    pub time_since_round_started:f32,
    pub ship_doors_enabled:bool,
}
impl DeathGate {
    pub fn allows(&self)->bool {
        self.owner && self.allow_local_player_death && self.time_since_round_started.is_finite()
            && (self.test_room || (self.time_since_round_started>=2.0 && self.ship_doors_enabled))
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum DamageSound { None, Damage, FallAndLegs }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Damage {
    pub amount:i32,
    pub has_damage_sfx:bool,
    pub call_rpc:bool,
    pub fall_damage:bool,
    pub death_animation:i32,
    pub in_special_interact_animation:bool,
    pub two_handed_animation:bool,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Outcome {
    pub health:i32,
    pub request_kill:bool,
    pub request_body:bool,
    pub became_critical:bool,
    pub request_normal_damage_rpc:bool,
    pub damage_sound:DamageSound,
    pub request_damage_trigger:bool,
    pub quick_special_animation_seconds:f32,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct PlayerVitals {
    pub health:i32,
    pub sprint_meter:f32,
    pub critically_injured:bool,
    pub bleeding_heavily:bool,
    pub is_dead:bool,
}
impl PlayerVitals{
    /// Verified level3:6903 serialized health and injury fields; the current sprint
    /// value must be supplied by the actual movement system.
    pub fn fresh(observed_sprint_meter:f32)->Result<Self,&'static str>{
        if !observed_sprint_meter.is_finite() || !(0.0..=1.0).contains(&observed_sprint_meter){
            return Err("unobserved or invalid player sprint value")
        }
        Ok(Self{health:100,sprint_meter:observed_sprint_meter,critically_injured:false,bleeding_heavily:false,is_dead:false})
    }
    pub fn damage(&mut self,gate:DeathGate,damage:Damage)->Result<Option<Outcome>,&'static str>{
        if !gate.allows() || self.is_dead{return Ok(None)}
        if !(0..=100).contains(&self.health) || !self.sprint_meter.is_finite() || !(0.0..=1.0).contains(&self.sprint_meter){
            return Err("invalid current player vital state")
        }
        // Authority/cause/collision proof precedes this call. Restrict to actual nonnegative damage.
        if damage.amount<0{return Err("negative unverified damage")}
        let next=self.health.wrapping_sub(damage.amount);
        self.health=if next<=0 && !self.critically_injured && damage.amount<50 {5}else{next.clamp(0,100)};
        let kill=self.health<=0;
        let mut critical=false;
        let mut normal_rpc=false;
        let mut sound=DamageSound::None;
        if !kill {
            if self.health<10 && !self.critically_injured {
                self.critically_injured=true;
                self.bleeding_heavily=true;
                critical=true;
            }else{
                if damage.amount>=10{
                    self.sprint_meter=(self.sprint_meter+damage.amount as f32/125.0).clamp(0.0,1.0);
                }
                normal_rpc=damage.call_rpc;
            }
            sound=if damage.fall_damage{DamageSound::FallAndLegs}else if damage.has_damage_sfx{DamageSound::Damage}else{DamageSound::None};
        }
        Ok(Some(Outcome{health:self.health,request_kill:kill,request_body:kill && damage.death_animation!=-1,
            became_critical:critical,request_normal_damage_rpc:normal_rpc,damage_sound:sound,
            request_damage_trigger:!damage.in_special_interact_animation&&!damage.two_handed_animation,
            quick_special_animation_seconds:0.7}))
    }
    /// Confirm only after the actual source-authoritative KillPlayer lifecycle runs.
    pub fn confirm_death(&mut self)->bool{
        if self.is_dead{return false}
        self.is_dead=true;
        true
    }
}
// Source PlayerHitGroundEffects. Note that the last branch uses capped fallValue,
// while the first three use uncapped. Ordinary falls omit fallDamage:true.
pub fn ordinary_landing_damage(fall_value:f32,fall_value_uncapped:f32,taking_fall_damage:bool,is_speed_cheating:bool)
    ->Result<Option<i32>,&'static str>{
    if !fall_value.is_finite() || !fall_value_uncapped.is_finite(){return Err("invalid ground-impact observation")}
    if !taking_fall_damage || is_speed_cheating{return Ok(None)}
    Ok(if fall_value_uncapped< -48.5{Some(100)}
        else if fall_value_uncapped< -45.0{Some(80)}
        else if fall_value_uncapped< -40.0{Some(50)}
        else if fall_value< -38.0{Some(30)}
        else{None})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn gate()->DeathGate{DeathGate{owner:true,allow_local_player_death:true,test_room:false,time_since_round_started:2.,ship_doors_enabled:true}}
    fn hit(amount:i32)->Damage{Damage{amount,has_damage_sfx:true,call_rpc:true,fall_damage:false,death_animation:0,in_special_interact_animation:false,two_handed_animation:false}}
    #[test]fn stock_landing_damage_strict_thresholds_and_caps(){
        for (capped,uncapped,expected) in [(-38.0,-39.0,None),(-38.01,-39.0,Some(30)),
             (-38.0,-40.0,None),(-38.0,-40.01,Some(50)),(-38.0,-45.0,Some(50)),
             (-38.0,-45.01,Some(80)),(-38.0,-48.5,Some(80)),(-38.0,-48.51,Some(100))] {
            assert_eq!(ordinary_landing_damage(capped,uncapped,true,false).unwrap(),expected);
        }
        assert_eq!(ordinary_landing_damage(-50.,-50.,false,false).unwrap(),None);
        assert_eq!(ordinary_landing_damage(-50.,-50.,true,true).unwrap(),None);
        assert!(ordinary_landing_damage(f32::NAN,-50.,true,false).is_err());
    }    #[test]fn four_stock_crawler_contacts_not_three(){
        let mut v=PlayerVitals::fresh(0.0).unwrap();
        for (i,hp) in [60,20,5,0].into_iter().enumerate(){
            let out=v.damage(gate(),hit(40)).unwrap().unwrap();
            assert_eq!(out.health,hp);
            assert_eq!(out.became_critical,i==2);
            assert_eq!(out.request_kill,i==3);
            assert_eq!(out.request_normal_damage_rpc,i<2);
            assert_eq!(out.request_body,i==3);
            assert_eq!(v.critically_injured,i>=2);
        }
        assert!(!v.is_dead);
        assert!(v.confirm_death());
        assert_eq!(v.damage(gate(),hit(40)).unwrap(),None);
    }
    #[test]fn source_gate_and_large_hit_boundaries(){
        let mut v=PlayerVitals::fresh(0.5).unwrap();v.health=50;
        let mut g=gate();g.time_since_round_started=1.999;
        assert_eq!(v.damage(g,hit(50)).unwrap(),None);
        g.time_since_round_started=2.0;g.ship_doors_enabled=false;
        assert_eq!(v.damage(g,hit(50)).unwrap(),None);
        g.test_room=true;
        let mut h=hit(50);h.death_animation=-1;
        let out=v.damage(g,h).unwrap().unwrap();
        assert!(out.request_kill);assert!(!out.request_body);assert!(!out.became_critical);
    }
    #[test]fn sprint_gain_and_audio_animation_flags(){
        let mut v=PlayerVitals::fresh(0.3).unwrap();let mut h=hit(20);
        h.fall_damage=true;h.two_handed_animation=true;
        let out=v.damage(gate(),h).unwrap().unwrap();
        assert_eq!(out.damage_sound,DamageSound::FallAndLegs);
        assert_eq!(v.sprint_meter,0.3+20.0/125.0);
        assert!(!out.request_damage_trigger);
        assert_eq!(out.quick_special_animation_seconds,0.7);
        let before=v;
        assert!(v.damage(gate(),hit(-1)).is_err());assert_eq!(v,before);
    }
}