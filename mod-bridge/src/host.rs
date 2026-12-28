//! Existing trusted transaction, snapshot and stamina proof runner.
#[path = "pinned_runtime.rs"]
mod pinned_runtime;
use lre_original_mod_bridge::{Reply, Request};
use pinned_runtime::Runtime;
use std::ffi::c_void;

pub type Callback = unsafe extern "C" fn(*mut c_void, *const Request, *mut Reply) -> i32;
type FixtureRun = unsafe extern "C" fn(*mut c_void, *const c_void) -> i32;

pub struct Host {
    run: FixtureRun,
    run_snapshot: unsafe extern "C" fn(
        *const c_void,
        *const lre_original_mod_bridge::live_snapshot::EngineApi,
        *mut lre_original_mod_bridge::live_snapshot::PlayerState,
    ) -> i32,
    run_command: unsafe extern "C" fn(
        *mut c_void,
        *const lre_original_mod_bridge::command_bus::CommandApi,
        u64,
    ) -> i32,
    _runtime: Runtime,
}
impl Host {
    pub fn from_local_build() -> Result<Self, String> {
        let runtime = Runtime::open(pinned_runtime::build!(
            "Release",
            "Lre.Original.TrustedFixture"
        ))?;
        // These UCO exports and Cdecl signatures are fixed in managed/Entry.cs.
        unsafe {
            Ok(Self {
                run: std::mem::transmute::<*mut c_void, FixtureRun>(runtime.method("Run")?),
                run_snapshot: std::mem::transmute(runtime.method("RunLiveSnapshot")?),
                run_command: std::mem::transmute(runtime.method("RunStaminaCommand")?),
                _runtime: runtime,
            })
        }
    }
    /// The caller ensures context remains valid for the duration of synchronous trusted calls.
    pub unsafe fn run(&self, ctx: *mut c_void, callback: Callback) -> i32 {
        unsafe { (self.run)(ctx, callback as *const c_void) }
    }
    /// Managed reader observes only a native-owned copy and never retains the pointer.
    pub fn observe(
        &self,
        state: &lre_original_mod_bridge::live_snapshot::PlayerState,
    ) -> Result<lre_original_mod_bridge::live_snapshot::PlayerState, String> {
        use lre_original_mod_bridge::live_snapshot::{PlayerState, ENGINE_API};
        let mut out = PlayerState::default();
        let rc = unsafe {
            (self.run_snapshot)((state as *const PlayerState).cast(), &ENGINE_API, &mut out)
        };
        if rc != 0 || out != *state {
            return Err(format!("managed snapshot mismatch status {rc}"));
        }
        Ok(out)
    }
    pub fn queue_stamina(
        &self,
        bus: &mut lre_original_mod_bridge::command_bus::CommandBus,
        tick: u64,
    ) -> Result<(), String> {
        use lre_original_mod_bridge::command_bus::{CommandBus, COMMAND_API};
        let rc = unsafe { (self.run_command)((bus as *mut CommandBus).cast(), &COMMAND_API, tick) };
        if rc != 0 || bus.pending() != 1 {
            return Err(format!("trusted stamina command queue status {rc}"));
        }
        Ok(())
    }
}
