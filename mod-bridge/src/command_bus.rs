//! First-party explicit capability for one simulation-owned mutation. No arbitrary
//! third-party code execution, spawn capability, memory patch or cross-thread raw pointers.
use crate::{STATUS_OK,STATUS_ABI,STATUS_SEQUENCE,STATUS_OPERATION,STATUS_POINTER,STATUS_STAGE};
use std::ffi::c_void;
const ABI:u32=3;
const CAPACITY:usize=16;
#[repr(C)]
#[derive(Clone,Copy,Debug,Default)]
pub struct SetStamina {
    pub size:u32,
    pub abi:u32,
    pub snapshot_tick:u64,
    pub sequence:u64,
    pub player_index:u32,
    pub meter:f32,
}
const _:[();32]=[();std::mem::size_of::<SetStamina>()];
pub struct CommandBus {
    enabled:bool,
    tick:u64,
    next:u64,
    length:usize,
    pending:[SetStamina;CAPACITY],
}
impl CommandBus {
    pub fn new_for_trusted_local_capability(tick:u64,enabled:bool)->Self{
        Self{enabled,tick,next:1,length:0,pending:[SetStamina::default();CAPACITY]}
    }
    pub fn enqueue(&mut self,cmd:SetStamina)->i32{
        if cmd.size!=32 || cmd.abi!=ABI{return STATUS_ABI}
        if !self.enabled || self.length>=CAPACITY || self.next==u64::MAX{return STATUS_STAGE}
        if cmd.snapshot_tick!=self.tick || cmd.sequence!=self.next{return STATUS_SEQUENCE}
        if cmd.player_index!=0 || !(0.0..=1.0).contains(&cmd.meter){return STATUS_OPERATION}
        self.pending[self.length]=cmd;self.length+=1;self.next+=1;STATUS_OK
    }
    pub fn pending(&self)->usize{self.length}
    /// The native simulation owner applies commands before its next fixed tick.
    /// Refuse stale batches instead of applying to a different player/session.
    #[cfg(feature="live-observation")]
    pub fn apply_to_owner(&mut self,ship:&mut lre_original_ship_walk::LiveShip,tick:u64)->Result<usize,String>{
        if !self.enabled||tick!=self.tick.checked_add(1).ok_or("tick overflow")?{return Err("stale or disabled command batch".into())}
        let n=self.length;
        for cmd in &self.pending[..n]{ship.apply_authorized_mod_stamina(cmd.meter)?;}
        self.length=0;self.tick=tick;
        Ok(n)
    }
}
#[repr(C)]
pub struct CommandApi{
    pub size:u32,
    pub abi:u32,
    pub set_stamina:unsafe extern "C" fn(*mut c_void,*const SetStamina)->i32,
}
pub const COMMAND_API:CommandApi=CommandApi{size:std::mem::size_of::<CommandApi>() as u32,abi:ABI,set_stamina:enqueue};
/// Trusted synchronous call only. Untrusted DLLs cannot be sandboxed by this ABI.
unsafe extern "C" fn enqueue(ctx:*mut c_void,c:*const SetStamina)->i32{
    if ctx.is_null()||c.is_null()||(ctx as usize)%std::mem::align_of::<CommandBus>()!=0
        ||(c as usize)%std::mem::align_of::<SetStamina>()!=0{return STATUS_POINTER}
    unsafe{(&mut *ctx.cast::<CommandBus>()).enqueue(c.read())}
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn bounded_ordered_and_finite(){
        let mut q=CommandBus::new_for_trusted_local_capability(19,true);
        let mut c=SetStamina{size:32,abi:3,snapshot_tick:19,sequence:1,player_index:0,meter:f32::NAN};
        assert_eq!(q.enqueue(c),STATUS_OPERATION);assert_eq!(q.pending(),0);
        c.meter=0.5;c.snapshot_tick=18;assert_eq!(q.enqueue(c),STATUS_SEQUENCE);
        c.snapshot_tick=19;
        for i in 1..=16{c.sequence=i;assert_eq!(q.enqueue(c),STATUS_OK);}
        c.sequence=17;assert_eq!(q.enqueue(c),STATUS_STAGE);assert_eq!(q.pending(),16);
        assert_eq!(CommandBus::new_for_trusted_local_capability(19,false).enqueue(c),STATUS_STAGE);
    }
}