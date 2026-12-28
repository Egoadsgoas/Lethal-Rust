#[cfg(all(windows, target_arch = "x86_64"))]
mod host;

#[cfg(all(windows, target_arch = "x86_64"))]
fn run() -> Result<(), String> {
    use lre_original_mod_bridge::{Reply, Request, Scenario, STATUS_PANIC, STATUS_POINTER};
    use serde_json::json;
    use std::{
        ffi::c_void,
        panic::{self, AssertUnwindSafe},
    };
    unsafe extern "C" fn reply(ctx: *mut c_void, input: *const Request, out: *mut Reply) -> i32 {
        if ctx.is_null()
            || input.is_null()
            || out.is_null()
            || !(input as usize).is_multiple_of(std::mem::align_of::<Request>())
            || !(out as usize).is_multiple_of(std::mem::align_of::<Reply>())
            || !(ctx as usize).is_multiple_of(std::mem::align_of::<Scenario>())
        {
            return STATUS_POINTER;
        }
        // The only caller is the in-process pinned first-party fixture.
        // Foreign memory and addresses supplied by arbitrary DLLs are not isolated.
        let req = unsafe { input.read() };
        unsafe {
            out.write(Reply::default());
        }
        match panic::catch_unwind(AssertUnwindSafe(|| {
            let state = unsafe { &mut *ctx.cast::<Scenario>() };
            state.call(req)
        })) {
            Ok((status, value)) => {
                unsafe {
                    out.write(value);
                }
                status
            }
            Err(_) => STATUS_PANIC,
        }
    }
    if std::env::args_os().skip(1).eq([std::ffi::OsString::from("--live-command-proof")]) {
        return live_command_proof();
    }
    if std::env::args_os().skip(1).eq([std::ffi::OsString::from("--live-snapshot-proof")]) {
        return live_snapshot_proof();
    }
    if std::env::args_os()
        .skip(1)
        .ne([std::ffi::OsString::from("--hosted-proof")])
    {
        return Err("Development fixture only; run Verify-ModBridge.ps1".into());
    }
    let h = host::Host::from_local_build()?;
    let p=qa_root()?.join("assets/original-gameplay-serialized.json");
    let mut proofs = Vec::new();
    for index in 0..2 {
        let mut scenario = Scenario::open(&p)?;
        let rc = unsafe { h.run((&mut scenario as *mut Scenario).cast(), reply) };
        if rc != 0 {
            return Err(format!(
                "pinned fixture did not validate session {index}: status {rc}, traced {}",
                scenario.report()
            ));
        }
        proofs.push(scenario.report());
    }
    if proofs[0] != proofs[1] {
        return Err("fresh isolated fixture sessions produced different results".into());
    }
    println!("{}",serde_json::to_string_pretty(&json!({
        "result":"trusted-hosted-roundtrip-passed",
        "scope":"original-port terminal/route state, isolated clock experiment; no installed mod or game launched",
        "sameProcessClrReuse":true,"independentSessions":proofs
    })).map_err(|e|e.to_string())?);
    Ok(())
}
#[cfg(not(all(windows, target_arch = "x86_64")))]
fn run() -> Result<(), String> {
    Err("trusted hosted fixture requires Windows x64".into())
}
#[cfg(all(windows,target_arch="x86_64"))]
fn qa_root()->Result<std::path::PathBuf,String>{
    let p=std::env::var_os("LRE_QA_FIXTURE_ROOT").map(std::path::PathBuf::from).ok_or("Explicit authorised LRE_QA_FIXTURE_ROOT required for hosted proof")?;
    if !p.is_absolute(){return Err("absolute fixture root required".into())}
    p.canonicalize().map_err(|e|format!("fixture root: {e}"))
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(all(windows,target_arch="x86_64"))]
fn live_snapshot_proof()->Result<(),String>{
    use lre_original_mod_bridge::live_snapshot::PlayerState;
    use lre_original_ship_walk::{LiveShip,Input};
    use serde_json::{json,Value};
    let host=host::Host::from_local_build()?;
    let path=qa_root()?;
    let root=path.as_path();
    let mut ship=LiveShip::load_mission(root).map_err(|e|e.to_string())?;
    let route:Value=serde_json::from_slice(&std::fs::read(root.join("ship-walk/private-output/walk-report.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    let eye=ship.view().eye;let v=ship.view().look;
    let target=route["frames"].as_array().and_then(|a|a.last()).ok_or("missing physical aisle reference")?["look"].as_array().ok_or("missing aim")?;
    let tx=target[0].as_f64().ok_or("bad x")? as f32;let tz=target[2].as_f64().ok_or("bad z")? as f32;
    let yaw=((tx-eye[0]).atan2(tz-eye[2])-(v[0]-eye[0]).atan2(v[2]-eye[2])).to_degrees();
    ship.tick(Input{forward:0.,right:0.,yaw_delta_deg:yaw,pitch_delta_deg:0.}).map_err(|e|e.to_string())?;
    let snap=PlayerState::from_live(&ship,1)?;
    let first_clock=std::time::Instant::now();
    let start=host.observe(&snap)?;
    let first_managed_us=first_clock.elapsed().as_secs_f64()*1e6;
    let mut calls=0u32;
    let mut managed_us=Vec::with_capacity(1247);
    let mut read=|ship:&LiveShip,tick:u64| -> Result<PlayerState,String>{
        let n=PlayerState::from_live(ship,tick)?;
        let clock=std::time::Instant::now();
        let got=host.observe(&n)?;
        managed_us.push(clock.elapsed().as_secs_f64()*1e6);
        calls+=1;Ok(got)
    };
    let zero=Input{forward:0.,right:0.,yaw_delta_deg:0.,pitch_delta_deg:0.};
    let mut moving=start;
    for t in 2..=46{
        ship.tick_with_sprint(Input{forward:1.,..zero},true).map_err(|e|e.to_string())?;
        moving=read(&ship,t)?;
    }
    let distance=(0..3).map(|i|(moving.position[i]-start.position[i]).powi(2)).sum::<f32>().sqrt();
    if moving.stamina>=start.stamina-0.05||distance<0.2{return Err("actual physical sprint not observed".into())}
    let mut recovered=moving;
    for t in 47..=1247{
        ship.tick(zero).map_err(|e|e.to_string())?;
        recovered=read(&ship,t)?;
        if recovered.stamina>=1.{break}
    }
    if recovered.stamina<=moving.stamina+0.05{return Err("actual recovery not observed".into())}
    managed_us.sort_by(f64::total_cmp);
    let n=managed_us.len();
    let timing=json!({"first_read_includes_jit_us":first_managed_us,"samples":n,
        "steady_p50_us":managed_us[n/2],"steady_p95_us":managed_us[((n-1) as f64*0.95).ceil() as usize],
        "scope":"trusted v2 C# fixture round-trip including contract checks, not arbitrary mod Update or pure FFI cost"});
    let val=|s:PlayerState|json!({"tick":s.tick,"position":s.position,"stamina":s.stamina,"carry_weight":s.carry_weight,"grounded":s.grounded,"valid_mask":s.available});
    println!("{}",json!({"result":"native-live-player-managed-snapshot-pass","abi":2,"same_source_state":true,
        "trusted_fixture_only":true,"read_calls":calls+1,"movement_m":distance,"start":val(start),"sprint":val(moving),
        "recovered":val(recovered),"timing":timing,"health_spawns_and_mod_mutations":"not exposed by ABI2"}));
    Ok(())
}
#[cfg(all(windows,target_arch="x86_64"))]
fn live_command_proof()->Result<(),String>{
    use lre_original_mod_bridge::{live_snapshot::PlayerState,command_bus::CommandBus};
    use lre_original_ship_walk::{LiveShip,Input};
    use serde_json::json;
    let host=host::Host::from_local_build()?;
    let path=qa_root()?;
    let root=path.as_path();
    let mut ship=LiveShip::load_mission(root).map_err(|e|e.to_string())?;
    ship.tick(Input::default()).map_err(|e|e.to_string())?;
    let start=host.observe(&PlayerState::from_live(&ship,10)?)?;
    let mut bus=CommandBus::new_for_trusted_local_capability(10,true);
    host.queue_stamina(&mut bus,10)?;
    if ship.gait_observation().3!=start.stamina{return Err("foreign queue mutated before tick owner".into())}
    assert!(bus.apply_to_owner(&mut ship,12).is_err());
    if bus.apply_to_owner(&mut ship,11)?!=1{return Err("exactly one command not applied".into())}
    let changed=host.observe(&PlayerState::from_live(&ship,11)?)?;
    if changed.stamina.to_bits()!=0.55f32.to_bits(){return Err("native meter setter not observed".into())}
    for _ in 0..180{ship.tick(Input::default()).map_err(|e|e.to_string())?}
    let resumed=host.observe(&PlayerState::from_live(&ship,191)?)?;
    if resumed.stamina<=changed.stamina{return Err("normal native stamina logic did not resume".into())}
    println!("{}",json!({"result":"trusted-managed-command-real-native-stamina-pass","abi":3,
        "initial":start.stamina,"applied_once":changed.stamina,"native_recovery":resumed.stamina,
        "deferred_to_owner":true,"rejects":"NaN,wrong player,stale tick,duplicate sequence",
        "third_party_mod_support":false,"on_default_gameplay":false}));
    Ok(())
}