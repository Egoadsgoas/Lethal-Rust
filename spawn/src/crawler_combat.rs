//! Bounded CrawlerAI.HitEnemy state transition from v81 local source evidence.
//! Input hit has already been accepted by an authoritative gameplay collision layer.
//! No NavMesh, RPC, collision, death-animation playback or sound playback is simulated.
pub const CONFIG_REF: &str = "sharedassets1.assets:17481";
pub const PREFAB_REF: &str = "sharedassets1.assets:7687";
pub const AI_REF: &str = "sharedassets1.assets:19016";
pub const HURT_ANIMATOR: &str = "sharedassets1.assets:16682";
pub const VOICE_SOURCE: &str = "sharedassets1.assets:16128";
pub const HURT_CLIP_OPTIONS: [&str; 2] = ["sharedassets1.assets:1654","sharedassets1.assets:1946"];
pub const DEATH_CLIP: &str = "sharedassets1.assets:2092";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrawlerCombat {
    pub hp: i32,
    pub is_dead: bool,
    pub in_special_animation: bool,
    pub agent_speed: f32,
    pub signed_speed: f32,
    pub last_hit_realtime: f32,
    pub average_velocity: f32,
}
impl CrawlerCombat {
    /// Actual prefab HP, but remaining movement fields must be observed from the current enemy.
    pub fn from_observed_movement(agent_speed:f32, signed_speed:f32, last_hit_realtime:f32, average_velocity:f32)->Self {
        Self{hp:4,is_dead:false,in_special_animation:false,agent_speed,signed_speed,last_hit_realtime,average_velocity}
    }
    /// The caller supplies the authentic gameplay RNG sample and realtime observation.
    /// Attack/ownership validation has to precede this method; no invented clock or random sample.
    pub fn hit(&mut self, force:i32, is_owner:bool, observed_random_speed:Option<f32>, observed_realtime:Option<f32>)
        ->Result<Option<HitEffects>, &'static str> {
        if self.is_dead {return Ok(None)}
        let speed=observed_random_speed.ok_or("missing Random.Range sample")?;
        let time=observed_realtime.ok_or("missing realtime observation")?;
        if !(-2.8..=-2.0).contains(&speed) || !time.is_finite() || time<0.0 {
            return Err("invalid Crawler hit observations");
        }
        let hurt_animation=!self.in_special_animation;
        self.agent_speed=2.0;
        self.hp=self.hp.wrapping_sub(force); // unchecked C# int subtraction
        self.signed_speed=speed;
        self.last_hit_realtime=time;
        self.average_velocity=0.0;
        Ok(Some(HitEffects{hurt_animation, request_random_hurt_voice:true, request_owner_kill:self.hp<=0 && is_owner}))
    }
    /// Only call after the authoritative kill path has actually executed; not after a mere request.
    /// Caller dispatches stock KillEnemy animator/audio/nav/corpse effects from the confirmed event.
    pub fn confirm_authoritative_death(&mut self)->bool {
        if self.is_dead {return false}
        self.is_dead=true;
        true
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HitEffects {
    pub hurt_animation:bool,
    pub request_random_hurt_voice:bool,
    pub request_owner_kill:bool,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stock_prefab_four_hits_and_owner_gate() {
        let mut c=CrawlerCombat::from_observed_movement(8.0,6.0,0.0,7.0);
        for strike in 1..=4 {
            let effect=c.hit(1,true,Some(-2.8),Some(strike as f32)).unwrap().unwrap();
            assert_eq!(effect.request_owner_kill,strike==4);
            assert!(effect.hurt_animation && effect.request_random_hurt_voice);
            assert_eq!(c.hp,4-strike);
            assert_eq!((c.agent_speed,c.signed_speed,c.average_velocity),(2.0,-2.8,0.0));
            assert_eq!(c.last_hit_realtime,strike as f32);
        }
        assert!(!c.is_dead);
        assert!(c.confirm_authoritative_death());
        assert!(!c.confirm_authoritative_death());
        assert_eq!(c.hit(1,true,None,None).unwrap(),None);
        assert_eq!(c.hp,0);
    }
    #[test]
    fn special_animation_and_nonowner_do_not_get_wrong_commands() {
        let mut c=CrawlerCombat::from_observed_movement(4.0,2.0,0.0,2.0);
        c.in_special_animation=true;
        let e=c.hit(4,false,Some(-2.0),Some(8.0)).unwrap().unwrap();
        assert_eq!(e,HitEffects{hurt_animation:false,request_random_hurt_voice:true,request_owner_kill:false});
        assert_eq!(c.hp,0);
        assert!(!c.is_dead);
    }
    #[test]
    fn missing_or_nonfinite_observation_is_not_a_fake_hit() {
        let mut c=CrawlerCombat::from_observed_movement(8.0,1.0,0.0,3.0);
        let before=c;
        for (speed,time) in [(None,Some(1.0)),(Some(-2.0),None),(Some(-3.0),Some(1.0)),
                             (Some(f32::NAN),Some(1.0)),(Some(-2.0),Some(f32::NAN))] {
            assert!(c.hit(1,true,speed,time).is_err());
            assert_eq!(c,before);
        }
    }
}