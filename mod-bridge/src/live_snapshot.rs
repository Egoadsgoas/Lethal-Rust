//! Native-owned immutable observation exposed only during the synchronous trusted
//! managed call. This is not a sandbox or an arbitrary DLL loader.
use std::ffi::c_void;
use crate::{STATUS_OK, STATUS_POINTER, STATUS_OPERATION, STATUS_ABI};
pub const PLAYER_SNAPSHOT_ABI:u32=2;
pub const VALID_POSITION:u32=1;
pub const VALID_YAW:u32=2;
pub const VALID_STAMINA:u32=4;
pub const VALID_CARRY:u32=8;
pub const VALID_GROUNDED:u32=16;
pub const VALID_MASK:u32=31;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerState {
    pub tick:u64,
    pub position:[f32;3],
    pub yaw_radians:f32,
    pub stamina:f32,
    pub carry_weight:f32,
    pub grounded:u32,
    pub available:u32,
    pub reserved:[u32;2],
}
const _: [();48]=[();std::mem::size_of::<PlayerState>()];
impl PlayerState {
    #[cfg(feature="live-observation")]
    pub fn from_live(ship:&lre_original_ship_walk::LiveShip,tick:u64)->Result<Self,String>{
        let (position,yaw_radians)=ship.player_body_pose();
        let s=Self{tick,position,yaw_radians,stamina:ship.gait_observation().3,
            carry_weight:ship.player_carry_weight(),grounded:u32::from(ship.on_ground()),available:VALID_MASK,reserved:[0;2]};
        if !s.valid(){return Err("non-finite live snapshot".into())} Ok(s)
    }
    fn valid(&self)->bool{
        self.position.iter().all(|v|v.is_finite()) && self.yaw_radians.is_finite()
            && (0.0..=1.0).contains(&self.stamina) && (1.0..=10.0).contains(&self.carry_weight)
            && self.grounded<=1 && self.available==VALID_MASK && self.reserved==[0;2]
    }
}
#[repr(C)]
pub struct EngineApi {
    pub size:u32,
    pub abi:u32,
    pub read_player:unsafe extern "C" fn(*const c_void,u32,*mut PlayerState,u32)->i32,
}
pub const ENGINE_API:EngineApi=EngineApi{size:std::mem::size_of::<EngineApi>() as u32,abi:PLAYER_SNAPSHOT_ABI,read_player};
/// Safety: only a pinned, trusted synchronous managed fixture may call. Context
/// points to a live immutable PlayerState and destination to a separate writable
/// allocation of at least size bytes. No retained raw pointers or mutable game state.
unsafe extern "C" fn read_player(ctx:*const c_void,index:u32,out:*mut PlayerState,size:u32)->i32{
    if size!=std::mem::size_of::<PlayerState>() as u32{return STATUS_ABI}
    if index!=0{return STATUS_OPERATION}
    if ctx.is_null()||out.is_null()
        ||(ctx as usize)%std::mem::align_of::<PlayerState>()!=0
        ||(out as usize)%std::mem::align_of::<PlayerState>()!=0
        ||(ctx as usize)==(out as usize){return STATUS_POINTER}
    // This is a validated pointer contract, not isolation from malicious DLL code.
    let value=unsafe{ctx.cast::<PlayerState>().read()};
    if !value.valid(){return crate::STATUS_BACKEND}
    unsafe{out.write(value)}
    STATUS_OK
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn contract_reports_only_known_fields(){
        let s=PlayerState{tick:7,position:[1.,2.,3.],stamina:0.5,carry_weight:1.,grounded:1,available:VALID_MASK,..Default::default()};
        let mut out=PlayerState::default();
        let p=(&s as *const PlayerState).cast();
        unsafe{
            assert_eq!((ENGINE_API.read_player)(p,0,&mut out,48),STATUS_OK);
            assert_eq!(out,s);
            assert_eq!((ENGINE_API.read_player)(p,1,&mut out,48),STATUS_OPERATION);
            assert_eq!((ENGINE_API.read_player)(p,0,&mut out,47),STATUS_ABI);
            assert_eq!((ENGINE_API.read_player)(p,0,std::ptr::null_mut(),48),STATUS_POINTER);
        }
        assert_eq!(s.available,31); // No health/spawn API is represented or claimed.
    }
}