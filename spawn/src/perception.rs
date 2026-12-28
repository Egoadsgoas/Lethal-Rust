//! Stock EnemyAI first-array-order visual query and distinct PlayerIsTargetable gate.
//! The world supplies genuine linecasts; do not infer occlusion from navmesh or render bounds.
pub const SOURCE_LINECAST_MASK:u32=1_107_298_561;
pub type Position=[f32;3];
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct PlayerCamera {pub id:u64,pub position:Position}
#[derive(Clone,Copy,Debug)]
pub struct Sight {
    pub eye:Position,pub forward:Position,pub degrees:f32,pub range:i32,
    pub proximity_awareness:i32,pub outside:bool,pub can_see_through_fog:bool,pub foggy:bool,
}
fn dot(a:Position,b:Position)->f32{a.into_iter().zip(b).map(|(x,y)|x*y).sum()}
fn len(a:Position)->f32{dot(a,a).sqrt()}
fn valid(a:Position)->bool{a.iter().all(|x|x.is_finite())}
fn angle(a:Position,b:Position)->f32{
    let denom=(dot(a,a)*dot(b,b)).sqrt();
    if denom<1e-15 {0.0}else{(dot(a,b)/denom).clamp(-1.0,1.0).acos().to_degrees()}
}
/// Mirrors CheckLineOfSightForPlayer rather than the separate closest-player routine.
/// Does not silently insert PlayerIsTargetable into the source method.
/// Closure returns genuine obstruction, both directions, with QueryTriggerInteraction.Ignore.
pub fn first_visible(s:Sight,ordered:&[PlayerCamera],
    mut blocked:impl FnMut(Position,Position,u32,bool)->Result<bool,&'static str>)
    ->Result<Option<PlayerCamera>,&'static str>{
    if !valid(s.eye)||!valid(s.forward)||!s.degrees.is_finite(){return Err("invalid source sight pose")}
    let range=if s.outside&&!s.can_see_through_fog&&s.foggy{s.range.clamp(0,30)}else{s.range};
    for p in ordered{
        if !valid(p.position){return Err("invalid source player camera")}
        let to=std::array::from_fn(|i|p.position[i]-s.eye[i]);
        let dist=len(to);
        if dist<range as f32 && (angle(s.forward,to)<s.degrees ||
                                 (s.proximity_awareness!=-1 && dist<s.proximity_awareness as f32)){
            if !blocked(s.eye,p.position,SOURCE_LINECAST_MASK,true)?
                && !blocked(p.position,s.eye,SOURCE_LINECAST_MASK,true)?{
                return Ok(Some(*p))
            }
        }
    }
    Ok(None)
}
#[derive(Clone,Copy,Debug)]
pub struct Targetable {
    pub cannot_be_in_ship:bool,pub in_hangar:bool,pub outside:bool,
    pub check_mineshaft_start_tile:bool,pub dungeon_type:i32,pub same_mineshaft_start_room:Option<bool>,
    pub controlled:bool,pub dead:bool,pub animation_with_enemy:bool,
    pub override_inside_factory_check:bool,pub inside_factory:bool,pub sinking:f32,
    pub hangar_doors_closed:bool,pub enemy_inside_ship:bool
}
impl Targetable{
    pub fn evaluate(self)->Result<bool,&'static str>{
        if self.cannot_be_in_ship&&self.in_hangar{return Ok(false)}
        if !self.outside&&self.check_mineshaft_start_tile&&self.dungeon_type==4
            && !self.same_mineshaft_start_room.ok_or("missing source mineshaft occupancy")?{return Ok(false)}
        if !self.sinking.is_finite(){return Err("invalid sinking observation")}
        if self.controlled&&!self.dead&&!self.animation_with_enemy&&
           (self.override_inside_factory_check||self.inside_factory!=self.outside)&&self.sinking<0.73{
            if self.outside&&self.hangar_doors_closed{return Ok(self.in_hangar==self.enemy_inside_ship)}
            return Ok(true)
        }
        Ok(false)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn sight()->Sight{Sight{eye:[0.,0.,0.],forward:[0.,0.,1.],degrees:55.,range:60,proximity_awareness:-1,outside:false,can_see_through_fog:false,foggy:false}}
    #[test]fn first_source_array_order_not_nearest(){
        let ps=[PlayerCamera{id:9,position:[0.,0.,20.]},PlayerCamera{id:1,position:[0.,0.,2.]}];
        let mut calls=vec![];
        let p=first_visible(sight(),&ps,|a,b,m,ignore|{calls.push((a,b,m,ignore));Ok(false)}).unwrap();
        assert_eq!(p,Some(ps[0]));assert_eq!(calls.len(),2);
        assert_eq!(calls[0],([0.;3],ps[0].position,SOURCE_LINECAST_MASK,true));
        assert_eq!(calls[1],(ps[0].position,[0.;3],SOURCE_LINECAST_MASK,true));
        // A blocked reverse cast excludes the first even if the forward cast was clear.
        assert_eq!(first_visible(sight(),&ps,|a,_,_,_|Ok(a==ps[0].position)).unwrap(),Some(ps[1]));
        assert!(first_visible(sight(),&ps,|_,_,_,_|Err("no actual world query")).is_err());
    }
    #[test]fn source_fog_range_and_proximity(){
        let mut s=sight();s.outside=true;s.foggy=true;
        let p=[PlayerCamera{id:1,position:[0.,0.,30.]}];
        assert_eq!(first_visible(s,&p,|_,_,_,_|panic!("out of range")).unwrap(),None);
        s.can_see_through_fog=true;
        assert_eq!(first_visible(s,&p,|_,_,_,_|Ok(false)).unwrap(),Some(p[0]));
        let p=[PlayerCamera{id:2,position:[0.,0.,-2.]}];
        assert_eq!(first_visible(s,&p,|_,_,_,_|panic!("behind cone")).unwrap(),None);
        s.proximity_awareness=3;
        assert_eq!(first_visible(s,&p,|_,_,_,_|Ok(false)).unwrap(),Some(p[0]));
    }
    #[test]fn distinct_targetability_gates(){
        let mut t=Targetable{cannot_be_in_ship:false,in_hangar:false,outside:false,check_mineshaft_start_tile:true,
            dungeon_type:0,same_mineshaft_start_room:None,controlled:true,dead:false,animation_with_enemy:false,
            override_inside_factory_check:false,inside_factory:true,sinking:0.72,hangar_doors_closed:false,enemy_inside_ship:false};
        assert!(t.evaluate().unwrap());t.sinking=0.73;assert!(!t.evaluate().unwrap());
        t.sinking=0.;t.dungeon_type=4;assert!(t.evaluate().is_err());t.same_mineshaft_start_room=Some(false);assert!(!t.evaluate().unwrap());
        t.same_mineshaft_start_room=Some(true);assert!(t.evaluate().unwrap());
        t.outside=true;t.inside_factory=false;t.hangar_doors_closed=true;t.in_hangar=true;assert!(!t.evaluate().unwrap());
        t.enemy_inside_ship=true;assert!(t.evaluate().unwrap());t.dead=true;assert!(!t.evaluate().unwrap());
    }
}