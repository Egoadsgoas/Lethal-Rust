//! Stock desk post-wake patience/attack decision. Caller owns the authentic
//! local authoritative desk, animation state, timers, event delivery and RNG.
//! A requested attack is not a killed player or executed animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub desires_silence: bool,
    pub must_wake: bool,
    pub irritability: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeskState {
    pub patience: f32,
    pub door_open: bool,
    pub attacking: bool,
    pub grabbing: bool,
    pub selling: bool,
    pub items_on_counter: usize,
    pub since_lowering_patience: f32,
    pub since_warning_noise: f32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    None,
    RequestWarningNoise,
    RequestCloseDoor,
    RequestAttackPlayers,
}
impl DeskState {
    /// Input distance and loudness must come from the verified INoiseListener sphere
    /// and correct source Collider transform. Wake noise is deliberately a separate producer.
    pub fn post_wake_noise_change(&self, mood:Mood, noise_id:i32, distance:f32,loudness:f32)->Result<Option<f32>, &'static str> {
        if !(distance.is_finite() && loudness.is_finite() && distance>=0.0 && loudness>=0.0
            && mood.irritability.is_finite() && mood.irritability>=0.0) {
            return Err("invalid source noise/mood observations");
        }
        if noise_id==941 || noise_id==2692 || distance>9.0 || loudness<=0.4 {return Ok(None)}
        if mood.must_wake && !self.door_open {
            return Err("requires original pre-wake noise producer");
        }
        if mood.desires_silence && self.since_lowering_patience>1.0 {
            Ok(Some(-1.0 * (mood.irritability / 2.0) * loudness))
        }else{Ok(None)}
    }
    /// Exact decision inside SetPatienceServerRpc after true authorized delivery.
    /// Draw is only invoked on the source threshold branch; no RNG is consumed
    /// by warning/no-op/grabbing/selling branches. Caller dispatches actual effects.
    pub fn apply_authoritative_change(&mut self, value_change:f32, mut observed_roll:impl FnMut()->Option<u32>)->Result<Effect,&'static str>{
        if !self.patience.is_finite() || !value_change.is_finite() {
            return Err("invalid patience input");
        }
        if self.selling {return Ok(Effect::None)}
        let next=self.patience+value_change;
        if !next.is_finite(){return Err("nonfinite patience sum")}
        if next<=0.0 {
            if self.attacking || self.grabbing {
                self.patience=next;
                return Ok(Effect::None)
            }
            let roll=observed_roll().filter(|n|*n<100).ok_or("missing genuine Random.Range(0,100) sample")?;
            self.patience=next;
            if roll<50 {
                self.attacking=true;
                return Ok(Effect::RequestAttackPlayers)
            }
            self.patience+=3.0;
            if self.items_on_counter==0 && self.since_lowering_patience>2.0 {
                return Ok(Effect::RequestCloseDoor)
            }
        } else {
            self.patience=next;
            if value_change<0.0 && self.patience<1.0 && self.since_warning_noise>1.0{
                return Ok(Effect::RequestWarningNoise)
            }
        }
        Ok(Effect::None)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn s()->DeskState{DeskState{patience:3.0,door_open:true,attacking:false,grabbing:false,selling:false,items_on_counter:0,since_lowering_patience:2.6,since_warning_noise:2.0}}
    fn mood()->Mood{Mood{desires_silence:true,must_wake:true,irritability:0.4}}
    #[test] fn exact_noise_filters_and_first_mood_bell(){
        let mut d=s();
        assert_eq!(d.post_wake_noise_change(mood(),400,9.0,1.25).unwrap(),Some(-0.25));
        assert_eq!(d.post_wake_noise_change(mood(),941,9.0,1.25).unwrap(),None);
        assert_eq!(d.post_wake_noise_change(mood(),2692,9.0,1.25).unwrap(),None);
        assert_eq!(d.post_wake_noise_change(mood(),400,9.001,1.25).unwrap(),None);
        assert_eq!(d.post_wake_noise_change(mood(),400,9.0,0.4).unwrap(),None);
        d.since_lowering_patience=1.0;
        assert_eq!(d.post_wake_noise_change(mood(),400,9.0,1.25).unwrap(),None);
        d.door_open=false;
        assert!(d.post_wake_noise_change(mood(),400,9.0,1.25).is_err());
    }
    #[test] fn threshold_roll_and_warning_boundaries(){
        for n in 0..100 {
            let mut d=s();d.patience=0.25;
            let e=d.apply_authoritative_change(-0.25,||Some(n)).unwrap();
            assert_eq!(e,if n<50{Effect::RequestAttackPlayers}else{Effect::RequestCloseDoor});
            assert_eq!(d.attacking,n<50);
            assert_eq!(d.patience,if n<50{0.0}else{3.0});
        }
        let mut d=s();d.patience=1.25;
        assert_eq!(d.apply_authoritative_change(-0.25,||panic!("no draw")).unwrap(),Effect::None);
        assert_eq!(d.apply_authoritative_change(-0.25,||panic!("no draw")).unwrap(),Effect::RequestWarningNoise);
        d.since_warning_noise=1.0;
        assert_eq!(d.apply_authoritative_change(-0.25,||panic!("no draw")).unwrap(),Effect::None);
    }
    #[test] fn selling_grab_and_missing_rng_are_distinct(){
        let mut d=s();d.patience=0.25;d.selling=true;
        assert_eq!(d.apply_authoritative_change(-0.25,||panic!("no draw")).unwrap(),Effect::None);
        assert_eq!(d.patience,0.25);
        d.selling=false;d.grabbing=true;
        assert_eq!(d.apply_authoritative_change(-0.25,||panic!("no draw")).unwrap(),Effect::None);
        assert_eq!(d.patience,0.0);
        d.grabbing=false;
        let before=d;
        assert!(d.apply_authoritative_change(-0.25,||None).is_err());
        assert_eq!(d,before);
        d.items_on_counter=1;
        assert_eq!(d.apply_authoritative_change(-0.25,||Some(50)).unwrap(),Effect::None);
    }
}