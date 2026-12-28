//! Bounded stock CrawlerAI perception/chase decisions and contact damage request.
//! Actual LOS, ownership, NavMesh search, collision and animation are upstream observations.
//! Do not turn missing LOS or missing navigation into a synthetic player or a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerObservation {pub id:u64,pub position:[f32;3]}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vision { NotObserved, NoPlayer, Player(PlayerObservation) }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {Searching,Chasing}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    RequestBeginChase(u64),
    RequestOwnership(u64),
    RequestReturnToSearch,
    RequestScreech,
    MoveTowardsTarget(u64),
    StartSearchHere([f32;3]),
    StartLostSearch([f32;3],f32),
    StopSearch,
    SetMoving(bool),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Brain {
    pub mode:Mode,
    pub target:Option<u64>,
    pub lost:bool,
    pub interval:f32,
    pub notice:f32,
    pub begin_pending:bool,
    pub last_seen:Option<[f32;3]>,
}
impl Default for Brain {
    fn default()->Self {Self{mode:Mode::Searching,target:None,lost:false,interval:0.0,notice:0.0,begin_pending:false,last_seen:None}}
}
impl Brain {
    /// Accepted local client acknowledgement of BeginChasingPlayer, not merely a request.
    pub fn confirm_begin_chase(&mut self, player:u64)->Vec<Event>{
        self.mode=Mode::Chasing;
        self.target=Some(player);
        self.lost=false;
        self.interval=0.0;
        self.notice=0.0;
        self.begin_pending=false;
        vec![Event::RequestScreech,Event::MoveTowardsTarget(player)]
    }
    /// Accepted return-to-roam; behavior-entry side effects (agent speed, doors etc.) remain external.
    pub fn confirm_searching(&mut self) {
        self.mode=Mode::Searching;
        self.lost=false;
        self.interval=0.0;
        self.notice=0.0;
        self.begin_pending=false;
    }
    pub fn vision_due(&self,is_owner:bool,stun_normalized:f32)->bool{
        match self.mode{
            Mode::Searching=>self.interval>0.05,
            Mode::Chasing=>is_owner && stun_normalized<=0.0 && self.interval>0.075,
        }
    }
    /// One source Update slice, after the base update. Supply actual LOS only at due
    /// observations (55 degrees searching/lost, 65 degrees/80m tracking).
    /// Special body-eating/other animation logic is handled by the actual game state owner.
    pub fn tick_notice(&mut self,dt:f32,local_player:u64,is_owner:bool,stun_normalized:f32,
                       special_animation:bool,stunned_by:Option<PlayerObservation>,vision:Vision)
                       ->Result<Vec<Event>, &'static str> {
        if !dt.is_finite() || dt<0.0 || !stun_normalized.is_finite(){return Err("invalid Crawler tick observation")}
        let valid=|p:PlayerObservation|p.position.iter().all(|v|v.is_finite());
        if let Vision::Player(p)=vision {if !valid(p){return Err("invalid visible player position")}}
        if stunned_by.is_some_and(|p|!valid(p)){return Err("invalid stunned-by observation")}
        if self.mode==Mode::Chasing && (!is_owner || stun_normalized>0.0){return Ok(vec![])}
        let threshold=if self.mode==Mode::Searching{0.05}else{0.075};
        if self.interval<=threshold {
            self.interval+=dt;
            return Ok(vec![])
        }
        // Chase may evaluate corpse handling before LOS; require caller to pass true
        // while in special animation. No movement/vision request during that animation.
        if self.mode==Mode::Chasing && special_animation {
            self.interval=0.0;
            return Ok(vec![])
        }
        let visible=match (self.mode,stunned_by,vision) {
            (Mode::Searching,Some(p),_)=>Some(p),
            (_,_,Vision::Player(p))=>Some(p),
            (_,_,Vision::NoPlayer)=>None,
            (_,_,Vision::NotObserved)=>return Err("missing actual due LOS query"),
        };
        self.interval=0.0;
        let mut events=vec![];
        match self.mode {
            Mode::Searching=>{
                if stunned_by.is_some(){self.notice=1.0;}
                if visible.is_some_and(|p|p.id==local_player) {
                    self.notice=(self.notice+0.05).clamp(0.0,10.0);
                    if self.notice>0.2 && !self.begin_pending{
                        self.begin_pending=true;
                        events.push(Event::RequestBeginChase(local_player));
                        events.push(Event::RequestOwnership(local_player));
                    }
                }else{self.notice-=dt;}
            }
            Mode::Chasing if self.lost=>{
                if let Some(p)=visible {
                    self.notice=0.0;
                    self.lost=false;
                    events.push(Event::RequestScreech);
                    if self.target!=Some(p.id){
                        self.target=Some(p.id);
                        events.push(Event::MoveTowardsTarget(p.id));
                        events.push(Event::RequestOwnership(p.id));
                    }
                }else{
                    self.notice-=0.075;
                    if self.notice< -15.0 {events.push(Event::RequestReturnToSearch)}
                }
            }
            Mode::Chasing=>{
                if let Some(p)=visible {
                    self.notice=0.0;
                    self.last_seen=Some(p.position);
                    if self.target!=Some(p.id){
                        self.target=Some(p.id);
                        events.push(Event::RequestOwnership(p.id));
                    }
                }else{
                    self.notice+=0.075;
                    if self.notice>1.8 {self.lost=true;}
                }
            }
        }
        Ok(events)
    }
    /// Source DoAIInterval dispatch after base interval and very-close-player
    /// observation. Search is a request to the actual verified NavMesh owner.
    pub fn search_requests(&self,living_players:usize,is_dead:bool,search_in_progress:bool,
                           actor_position:[f32;3])->Result<Vec<Event>,&'static str>{
        if living_players==0 || is_dead{return Ok(vec![])}
        if !actor_position.iter().all(|v|v.is_finite()){return Err("invalid actor position")}
        match self.mode{
            Mode::Searching if !search_in_progress=>Ok(vec![Event::StartSearchHere(actor_position)]),
            Mode::Chasing if self.lost && !search_in_progress=>{
                let pos=self.last_seen.ok_or("lost chase needs actual last seen position")?;
                Ok(vec![Event::SetMoving(false),Event::StartLostSearch(pos,30.0)])
            }
            Mode::Chasing if self.lost=>Ok(vec![Event::SetMoving(false)]),
            Mode::Chasing if search_in_progress=>Ok(vec![Event::StopSearch,Event::SetMoving(true)]),
            _=>Ok(vec![])
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactDamage {pub player_id:u64,pub damage:i32,pub fear:f32,pub new_agent_speed:f32}
/// Caller provides the actual standard-player-collision result from the source
/// eligibility checks. No damage without genuine contact and 0.65 s cooldown.
pub fn accepted_contact(since_hit:&mut f32,validated_player:Option<u64>)->Option<ContactDamage>{
    if !since_hit.is_finite() || *since_hit<0.65{return None}
    let id=validated_player?;
    *since_hit=0.0;
    Some(ContactDamage{player_id:id,damage:40,fear:1.0,new_agent_speed:0.0})
}
#[cfg(test)]
mod tests{
    use super::*;
    fn p(id:u64)->PlayerObservation{PlayerObservation{id,position:[1.0,2.0,3.0]}}
    #[test]fn notice_interval_and_confirmed_not_invented_chase(){
        let mut d=Brain::default();
        for _ in 0..4 {
            d.interval=0.06;
            assert!(d.tick_notice(0.016,7,true,-1.0,false,None,Vision::Player(p(7))).unwrap().is_empty());
        }
        d.interval=0.051;
        let events=d.tick_notice(0.016,7,true,-1.0,false,None,Vision::Player(p(7))).unwrap();
        assert_eq!(events,vec![Event::RequestBeginChase(7),Event::RequestOwnership(7)]);
        assert_eq!(d.mode,Mode::Searching);
        d.interval=0.051;
        assert!(d.tick_notice(0.016,7,true,-1.0,false,None,Vision::Player(p(7))).unwrap().is_empty());
        assert_eq!(d.confirm_begin_chase(7),vec![Event::RequestScreech,Event::MoveTowardsTarget(7)]);
        assert_eq!(d.mode,Mode::Chasing);
    }
    #[test]fn lost_and_reacquisition_depend_on_observed_los_and_owner(){
        let mut d=Brain::default();d.confirm_begin_chase(7);
        d.interval=0.08;
        d.tick_notice(0.016,7,true,-1.0,false,None,Vision::Player(p(7))).unwrap();
        for _ in 0..30{
            d.interval=0.08;
            if d.lost{break}
            d.tick_notice(0.016,7,true,-1.0,false,None,Vision::NoPlayer).unwrap();
        }
        assert!(d.lost);
        assert_eq!(d.search_requests(1,false,false,[0.0;3]).unwrap(),vec![Event::SetMoving(false),Event::StartLostSearch([1.0,2.0,3.0],30.0)]);
        d.interval=0.08;
        let before=d.clone();
        assert_eq!(d.tick_notice(0.016,7,false,-1.0,false,None,Vision::Player(p(8))).unwrap(),vec![]);
        assert_eq!(d,before);
        assert_eq!(d.tick_notice(0.016,7,true,-1.0,false,None,Vision::Player(p(8))).unwrap(),vec![Event::RequestScreech,Event::MoveTowardsTarget(8),Event::RequestOwnership(8)]);
        assert!(!d.lost);
    }
    #[test]fn missing_vision_and_real_contact_cooldown(){
        let mut d=Brain::default();d.interval=0.05;
        assert_eq!(d.tick_notice(0.01,0,true,-1.0,false,None,Vision::NotObserved).unwrap(),vec![]);
        let before=d.clone();
        assert!(d.tick_notice(0.01,0,true,-1.0,false,None,Vision::NotObserved).is_err());
        assert_eq!(d,before);
        let mut t=0.6499; assert!(accepted_contact(&mut t,Some(7)).is_none());
        t=0.65; assert!(accepted_contact(&mut t,None).is_none());
        let e=accepted_contact(&mut t,Some(7)).unwrap(); assert_eq!((e.player_id,e.damage,e.fear,t),(7,40,1.0,0.0));
        assert!(accepted_contact(&mut t,Some(7)).is_none());
    }
}