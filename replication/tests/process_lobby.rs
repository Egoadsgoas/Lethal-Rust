//! Independent, persistent OS processes: a real TCP host with two simultaneous clients;
//! no fake credits, synthetic purchase result, Steam login or nonlocal socket.
use lre_original_replication::{
    lobby::{Action, Hello, Reply, Request, BUILD, PROFILE},
    lobby_transport::{recv, LocalConnection, ReliableMessages, FRAME_LIMIT},
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
struct Proc {
    child: Child,
    input: ChildStdin,
    lines: Receiver<String>,
}
impl Proc {
    fn start(args: &[&str]) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lre_lobby"));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            input,
            lines,
        }
    }
    fn next(&self) -> Value {
        serde_json::from_str(
            &self
                .lines
                .recv_timeout(Duration::from_secs(8))
                .expect("process reply"),
        )
        .unwrap()
    }
    fn action(&mut self, a: Value) -> Value {
        writeln!(self.input, "{a}").unwrap();
        self.input.flush().unwrap();
        self.next()
    }
    fn quit(&mut self) {
        writeln!(self.input, "quit").unwrap();
        self.input.flush().unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn act(a: &str) -> Value {
    json!({"action":a})
}
#[test]
fn separate_processes_join_order_lease_disconnect_and_late_join() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let mut host = Proc::start(&["host", root.to_str().unwrap(), "139", "0"]);
    let boot = host.next();
    let addr = boot["ready"].as_str().unwrap();
    assert!(addr.starts_with("127.0.0.1:"));
    for (args, reason) in [
        (vec!["client", addr, "138"], "seed"),
        (vec!["client", addr, "139", "mismatched"], "profile"),
        (vec!["client", addr, "139", PROFILE, "other"], "build"),
        (vec!["client", addr, "139", PROFILE, BUILD, "0"], "wire"),
    ] {
        let mut wrong = Proc::start(&args);
        assert_eq!(wrong.next(), json!({"type":"rejected","reason":reason}));
        assert!(!wrong.child.wait().unwrap().success())
    }
    let mut alice = Proc::start(&["client", addr, "139"]);
    let first = alice.next();
    assert_eq!(first["state"]["credits"], 60);
    assert_eq!(first["state"]["queued_slots"], json!([]));
    assert_eq!(first["state"]["members"], json!([1]));
    assert_eq!(alice.action(act("open"))["code"], "opened");
    let mut bob = Proc::start(&["client", addr, "139"]);
    let bj = bob.next();
    assert_eq!(bj["state"]["members"], json!([1, 2]));
    assert_eq!(bob.action(act("open"))["code"], "busy");
    assert_eq!(bob.action(act("confirm"))["code"], "not_holder");
    assert_eq!(alice.action(act("confirm"))["code"], "no_quote");
    assert_eq!(
        alice.action(json!({"action":"quote_flashlight","count":13}))["code"],
        "quantity"
    );
    let quote = alice.action(json!({"action":"quote_flashlight","count":2}));
    assert_eq!(quote["cost"], 30);
    assert_eq!(quote["state"]["credits"], 60);
    assert_eq!(bob.action(act("confirm"))["code"], "not_holder");
    let paid = alice.action(act("confirm"));
    assert_eq!(paid["code"], "items_queued");
    assert_eq!(paid["state"]["credits"], 30);
    let slots = paid["state"]["queued_slots"].as_array().unwrap();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0], slots[1]);
    assert!(slots[0].is_number());
    let seen = bob.action(act("poll"));
    assert_eq!(seen["state"], paid["state"]);
    assert_eq!(alice.action(act("confirm"))["code"], "no_quote");
    let mut late = Proc::start(&["client", addr, "139"]);
    let late_j = late.next();
    assert_eq!(late_j["state"]["credits"], 30);
    assert_eq!(
        late_j["state"]["queued_slots"],
        paid["state"]["queued_slots"]
    );
    assert_eq!(late_j["state"]["members"], json!([1, 2, 3]));
    // The fourth connection is an independent typed client on a fourth socket. Rejected sequence
    // never consumes the expected ID or mutates economy; capacity rejection cannot evict anyone.
    let mut d = LocalConnection::connect(addr.parse().unwrap()).unwrap();
    assert!(matches!(
        d.request(&Request::Join {
            hello: Hello::stock(139)
        })
        .unwrap(),
        Reply::Joined { peer: 4, .. }
    ));
    let full = Proc::start(&["client", addr, "139"]);
    assert_eq!(full.next()["reason"], "full");
    let poll = |seq| Request::Act {
        seq,
        op: Action::Poll,
    };
    assert_eq!(
        d.request(&poll(3)).unwrap(),
        Reply::Rejected {
            reason: "sequence".into()
        }
    );
    assert!(matches!(
        d.request(&poll(1)).unwrap(),
        Reply::Result { seq: 1, .. }
    ));
    assert_eq!(
        d.request(&poll(1)).unwrap(),
        Reply::Rejected {
            reason: "sequence".into()
        }
    );
    drop(d);
    let quote2 = alice.action(json!({"action":"quote_flashlight","count":1}));
    assert_eq!(quote2["cost"], 15);
    let pids = [
        host.child.id(),
        alice.child.id(),
        bob.child.id(),
        late.child.id(),
    ];
    assert_eq!(
        pids.into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    drop(alice);
    let mut cleaned = Value::Null;
    for _ in 0..50 {
        cleaned = bob.action(act("poll"));
        if cleaned["state"]["members"] == json!([2, 3]) {
            break;
        }
        std::thread::sleep(Duration::from_millis(6))
    }
    assert_eq!(cleaned["state"]["members"], json!([2, 3]));
    assert_eq!(cleaned["state"]["terminal_holder"], Value::Null);
    assert_eq!(bob.action(act("open"))["code"], "opened");
    assert_eq!(bob.action(act("confirm"))["code"], "no_quote");
    assert_eq!(
        bob.action(json!({"action":"quote_flashlight","count":1}))["cost"],
        15
    );
    let next = bob.action(act("confirm"));
    assert_eq!(next["state"]["credits"], 15);
    assert_eq!(next["state"]["queued_slots"].as_array().unwrap().len(), 3);
    assert_eq!(late.action(act("poll"))["state"], next["state"]);
    assert_eq!(late.action(act("leave"))["code"], "left");
    assert_eq!(bob.action(act("leave"))["state"]["members"], json!([]));
    host.quit();
    let receipt = json!({"status":"passed","pids_host_two_clients_late":pids,"address":addr,"fresh":first,"first_quote":quote,"purchase":paid,"observer":seen,
"late_join":late_j,"disconnect_and_lease_reset":cleaned,"second_purchase":next,"negative_checks":["wire","build","profile","seed","room_capacity","sequence_gap","replay","confirm_without_lease","confirm_without_offer","quantity","uncommitted_offer_not_reused"],"no_external_listener":true,"gameplay_players_synced":false,"steam_invite_run":false});
    if let Some(path) = std::env::var_os("LRE_LOBBY_PROOF") {
        let f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap();
        serde_json::to_writer_pretty(f, &receipt).unwrap();
    }
    println!("{}", receipt);
}

#[test]
fn ship_inputs_cross_real_processes_and_late_join() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let mut host = Proc::start(&["host", root.to_str().unwrap(), "139", "0"]);
    let boot = host.next();
    let addr = boot["ready"].as_str().unwrap();
    assert!(addr.starts_with("127.0.0.1:"));
    assert_eq!(boot["scope"], "loopback_terminal_and_ship_inputs");
    let mut old = Proc::start(&["client", addr, "139", PROFILE, BUILD, "1"]);
    assert_eq!(old.next()["reason"], "wire");
    assert!(!old.child.wait().unwrap().success());
    let mut a = Proc::start(&["client", addr, "139"]);
    let a_join = a.next();
    assert_eq!(a_join["hello"]["wire"], 2);
    let mut b = Proc::start(&["client", addr, "139"]);
    let b_join = b.next();
    assert_eq!(b_join["state"]["crew"], json!({}));
    let a_id = a_join["peer"].to_string();
    let b_id = b_join["peer"].to_string();
    let pilot = |f: i32, t: i32, j: bool| json!({"action":"pilot","input":{"forward":f,"right":0,"ticks":t,"yaw_cdeg":0,"pitch_cdeg":0,"jump":j}});
    let before = a.action(act("poll"));
    let bad = a.action(pilot(101, 1, false));
    assert_eq!(bad["code"], "input_range");
    assert_eq!(bad["state"], before["state"]);
    assert_eq!(a.action(pilot(0, 7, false))["code"], "input_range");
    let accepted = |p: &mut Proc, cmd: Value| {
        for _ in 0..20 {
            let r = p.action(cmd.clone());
            if r["code"] == "pose" {
                return r;
            }
            assert_eq!(r["code"], "rate_limited", "{r}");
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("host never accepted a valid input")
    };
    let origin = accepted(&mut a, pilot(0, 6, false));
    let ap0 = origin["state"]["crew"][&a_id].clone();
    assert_eq!(ap0["tick"], 6);
    assert_eq!(ap0["grounded"], true);
    let mut walk = Value::Null;
    for _ in 0..4 {
        walk = accepted(&mut a, pilot(100, 6, false));
    }
    let ap1 = walk["state"]["crew"][&a_id].clone();
    let hp = |p: &Value| {
        let r = &p["root_mm"];
        [r[0].as_i64().unwrap(), r[2].as_i64().unwrap()]
    };
    let [x, z] = hp(&ap0);
    let [xx, zz] = hp(&ap1);
    assert!(
        (x - xx).abs() + (z - zz).abs() > 50,
        "no accepted motion: {ap0} {ap1}"
    );
    assert_eq!(ap1["tick"], 30);
    assert_eq!(b.action(act("poll"))["state"], walk["state"]);
    let jumped = accepted(&mut b, pilot(0, 6, false));
    let bp0 = jumped["state"]["crew"][&b_id].clone();
    assert_eq!(bp0["root_mm"], ap0["root_mm"]);
    let windup = accepted(&mut b, pilot(0, 6, true));
    let prep = &windup["state"]["crew"][&b_id];
    assert_eq!(prep["jumping"], true);
    assert_eq!(prep["root_mm"], bp0["root_mm"]); // Source movement applies the impulse at jump frame 9, not on key-down.
    let j = accepted(&mut b, pilot(0, 6, false));
    let air = j["state"]["crew"][&b_id].clone();
    assert!(air["root_mm"][1].as_i64().unwrap() > bp0["root_mm"][1].as_i64().unwrap() + 10);
    assert_eq!(air["grounded"], false);
    assert_eq!(j["state"]["crew"][&a_id], ap1);
    let mut late = Proc::start(&["client", addr, "139"]);
    let late_join = late.next();
    assert_eq!(late_join["state"]["crew"], j["state"]["crew"]);
    let mut land = Value::Null;
    for _ in 0..30 {
        land = accepted(&mut b, pilot(0, 6, false));
        if land["state"]["crew"][&b_id]["grounded"] == true {
            break;
        }
    }
    let bp1 = &land["state"]["crew"][&b_id];
    assert_eq!(bp1["grounded"], true);
    assert!(
        (bp1["root_mm"][1].as_i64().unwrap() - bp0["root_mm"][1].as_i64().unwrap()).abs() <= 5,
        "{bp1} / {bp0}"
    );
    assert_eq!(a.action(act("open"))["code"], "opened");
    let blocked = a.action(pilot(100, 6, false));
    assert_eq!(blocked["code"], "at_terminal");
    assert_eq!(blocked["state"]["crew"][&a_id], ap1);
    assert_eq!(a.action(act("close"))["code"], "closed");
    let pids = [host.child.id(), a.child.id(), b.child.id(), late.child.id()];
    assert_eq!(
        pids.into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        4
    );
    drop(a);
    let mut gone = Value::Null;
    for _ in 0..100 {
        gone = late.action(act("poll"));
        if gone["state"]["crew"].get(&a_id).is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(gone["state"]["crew"].get(&a_id).is_none());
    assert_eq!(&gone["state"]["crew"][&b_id], bp1);
    assert_eq!(b.action(act("leave"))["code"], "left");
    assert_eq!(late.action(act("leave"))["code"], "left");
    host.quit();
    let receipt = json!({"scope":"native_loopback_static_ship","wire":2,"build":BUILD,"profile":PROFILE,"host_and_three_client_pids":pids,"endpoint":addr,"spawn":ap0,"walk":ap1,"jump":air,"land":bp1,"late_join":late_join,"after_disconnect":gone["state"],"legacy_wire_rejected":true,"graphical_client_tested":false,"shared_dynamic_world":false});
    if let Some(path) = std::env::var_os("LRE_CREW_PROOF") {
        let f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap();
        serde_json::to_writer_pretty(f, &receipt).unwrap();
    }
    println!("{receipt}");
}

#[test]
fn bounded_worker_delivers_each_confirmed_step_once_and_observes_idle_peers() {
    use lre_original_replication::{
        crew_client::{CrewClient, Link, Submit},
        crew_motion::CrewInput,
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let mut host = Proc::start(&["host", root.to_str().unwrap(), "139", "0"]);
    let boot = host.next();
    let addr = boot["ready"].as_str().unwrap();
    let mut remote = Proc::start(&["client", addr, "139"]);
    let j = remote.next();
    let remote_id = j["peer"].as_u64().unwrap();
    let mut a = CrewClient::start(addr.parse().unwrap(), Hello::stock(139)).unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let ready = loop {
        if let Some(u) = a.update() {
            if u.link == Link::Ready {
                break u;
            }
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    };
    let id = ready.peer.unwrap();
    let input = CrewInput {
        ticks: 6,
        forward: 0,
        right: 0,
        yaw_cdeg: 0,
        pitch_cdeg: 0,
        sprint: false,
        jump: false,
    };
    loop {
        if a.try_submit(input) == Submit::Started {
            break;
        }
        std::thread::yield_now()
    }
    for _ in 0..200 {
        assert_eq!(a.try_submit(input), Submit::Busy)
    }
    let accepted = loop {
        if let Some(u) = a.update() {
            if let Some(f) = u.applied {
                break f;
            }
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    };
    assert_eq!(accepted.pose.tick, 6);
    let r=remote.action(json!({"action":"pilot","input":{"forward":0,"right":100,"ticks":6,"yaw_cdeg":0,"pitch_cdeg":0}}));
    assert_eq!(r["code"], "pose");
    let expected = r["state"]["crew"][remote_id.to_string()].clone();
    loop {
        if let Some(u) = a.update() {
            assert!(u.applied.is_none());
            if let Some(state) = u.snapshot {
                if let Some(remote_pose) = state.crew.get(&remote_id) {
                    assert_eq!(serde_json::to_value(remote_pose).unwrap(), expected);
                    assert_eq!(state.crew[&id], accepted.pose);
                    break;
                }
            }
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    drop(a);
    loop {
        let s = remote.action(act("poll"));
        if !s["state"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == id)
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    remote.action(act("leave"));
    host.quit();
}
#[test]
fn worker_keeps_caller_nonblocking_under_a_stalled_loopback_host() {
    use lre_original_replication::{
        crew_client::{CrewClient, Link},
        lobby_transport::{bind_local, recv, send},
    };
    let listener = bind_local(0).unwrap();
    let addr = listener.local_addr().unwrap();
    let (got_tx, got_rx) = std::sync::mpsc::channel();
    let (unlock_tx, unlock_rx) = std::sync::mpsc::channel();
    let host = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let _: Request = recv(&mut socket).unwrap();
        got_tx.send(()).unwrap();
        // Never reply to handshake until after the main thread has returned from its polls and Drop.
        unlock_rx.recv_timeout(Duration::from_secs(4)).unwrap();
        let _ = send(
            &mut socket,
            &Reply::Rejected {
                reason: "stopped".into(),
            },
        );
    });
    let mut a = CrewClient::start(addr, Hello::stock(139)).unwrap();
    got_rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let t = std::time::Instant::now();
    for _ in 0..2000 {
        if let Some(u) = a.update() {
            assert_eq!(u.link, Link::Connecting)
        }
    }
    drop(a);
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "UI thread waited for stalled socket"
    );
    unlock_tx.send(()).unwrap();
    host.join().unwrap();
}

#[test]
fn stock_ids_quote_on_host_without_trusting_price_and_replicate_to_late_crew() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let mut host=Proc::start(&["host",dir.to_str().unwrap(),"139","0"]);
    let ad=host.next(); let addr=ad["ready"].as_str().unwrap();
    let mut owner=Proc::start(&["client",addr,"139"]); let _=owner.next();
    let mut observer=Proc::start(&["client",addr,"139"]);let _=observer.next();
    let open=owner.action(act("open_at_panel"));
    assert_eq!(open["code"],"out_of_reach"); assert!(open["state"]["terminal_holder"].is_null());
    // Existing CLI administrator controls remain usable for receipt-level tests.
    assert_eq!(owner.action(act("open"))["code"],"opened");
    let quote=|slot:i32,count:u8| json!({"action":"quote_stock","slot":slot,"count":count});
    assert_eq!(observer.action(quote(0,1))["code"],"not_holder");
    assert_eq!(owner.action(quote(-1,1))["code"],"unknown_stock");
    assert_eq!(owner.action(quote(0,0))["code"],"quantity");
    let walkie=owner.action(quote(0,2)); assert_eq!(walkie["code"],"quoted");
    assert_eq!(walkie["cost"],20);assert_eq!(walkie["state"]["credits"],60);
    assert_eq!(owner.action(quote(2,1))["code"],"pending_confirmation");
    let paid=owner.action(act("confirm")); assert_eq!(paid["state"]["queued_slots"],json!([0,0]));
    assert_eq!(paid["state"]["credits"],40);assert_eq!(observer.action(act("poll"))["state"],paid["state"]);
    assert_eq!(owner.action(act("confirm"))["code"],"no_quote");
    let shovel=owner.action(quote(2,1)); assert_eq!(shovel["cost"],30);
    let shovel=owner.action(act("confirm"));assert_eq!(shovel["state"]["credits"],10);
    let mut late=Proc::start(&["client",addr,"139"]);let snapshot=late.next();
    assert_eq!(snapshot["state"]["queued_slots"],json!([0,0,2]));assert_eq!(snapshot["state"]["credits"],10);
    assert_eq!(owner.action(act("close"))["code"],"closed");host.quit();
}
#[test]
fn graphical_adapter_delivers_panel_receipts_without_simulating_while_parked() {
    use lre_original_replication::crew_client::{CrewClient,Desk,Link,Submit,Update};
    use lre_original_replication::crew_motion::{CrewInput,CrewPose};
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut host=Proc::start(&["host",root.join("assets").to_str().unwrap(),"139","0"]);
    let boot=host.next();let addr=boot["ready"].as_str().unwrap();
    let mut peer=CrewClient::start(addr.parse().unwrap(),Hello::stock(139)).unwrap();
    let wait=|p:&mut CrewClient,valid:&dyn Fn(&Update)->bool|{
        let end=std::time::Instant::now()+Duration::from_secs(8);
        loop {
            if let Some(u)=p.update(){
                assert!(!matches!(u.link,Link::Closed(_)),"closed: {:?}",u.link);
                if valid(&u){break u}
            }
            assert!(std::time::Instant::now()<end,"no graphical-adapter receipt");
            std::thread::sleep(Duration::from_millis(4));
        }
    };
    let join=wait(&mut peer,&|u|u.peer.is_some());let id=join.peer.unwrap();
    let mut observer=Proc::start(&["client",addr,"139"]);let _=observer.next();
    let motion=|p:&mut CrewClient,forward:i8,y:f32,pi:f32|->CrewPose{
        let inp=CrewInput{forward,right:0,ticks:2,yaw_cdeg:(y*100.).round() as i16,
            pitch_cdeg:(pi*100.).round() as i16,sprint:false,jump:false};
        let until=std::time::Instant::now()+Duration::from_secs(2);
        while p.try_submit(inp)==Submit::Busy{
            assert!(std::time::Instant::now()<until);std::thread::sleep(Duration::from_millis(1));
        }
        wait(p,&|u|u.applied.is_some()).applied.unwrap().pose
    };
    let desk=|p:&mut CrewClient,d:Desk|{
        let end=std::time::Instant::now()+Duration::from_secs(2);
        loop { match p.try_desk(d){Submit::Started=>break,Submit::Busy=>{},e=>panic!("cannot send desk: {e:?}")}
            assert!(std::time::Instant::now()<end);std::thread::sleep(Duration::from_millis(1));
        }
        wait(p,&|u|u.receipt.is_some())
    };
    let mut pose=motion(&mut peer,0,0.,0.);
    assert_eq!(desk(&mut peer,Desk::Open).receipt.unwrap().code,"out_of_reach");
    let body:Value=serde_json::from_slice(&std::fs::read(root.join("ship-walk/private-output/walk-report.json")).unwrap()).unwrap();
    let frames=body["frames"].as_array().unwrap();let target=&frames.last().unwrap()["look"];
    let eye=(frames[0]["eye"][1].as_f64().unwrap()-frames[0]["origin"][1].as_f64().unwrap()) as f32;
    let mut opened=false;
    for _ in 0..95{
        let [x,y,z]:[f32;3]=std::array::from_fn(|i|target[i].as_f64().unwrap() as f32-pose.root_mm[i] as f32/1000.);
        let yaw=x.atan2(z).to_degrees();let pitch=(y-eye).atan2(x.hypot(z)).to_degrees();
        pose=motion(&mut peer,100,(yaw-f32::from(pose.yaw_cdeg)*0.01+180.).rem_euclid(360.)-180.,pitch-f32::from(pose.pitch_cdeg)*0.01);
        let snap=desk(&mut peer,Desk::Open);let note=snap.receipt.unwrap();if note.code=="opened"{
            assert_eq!(snap.snapshot.unwrap().terminal_holder,Some(id));opened=true;break
        }
        assert_eq!(note.code,"out_of_reach");
    }
    assert!(opened);let tick=pose.tick;
    let q=desk(&mut peer,Desk::Quote{slot:1,count:2});assert_eq!(q.receipt.unwrap().cost,Some(30));
    let paid=desk(&mut peer,Desk::Confirm);assert_eq!(paid.receipt.unwrap().code,"items_queued");
    let state=paid.snapshot.unwrap();assert_eq!(state.crew[&id].tick,tick);assert_eq!(state.credits,30);assert_eq!(state.queued_slots,[1,1]);
    let remote=observer.action(act("poll"));assert_eq!(remote["state"]["credits"],30);
    assert_eq!(desk(&mut peer,Desk::Close).receipt.unwrap().code,"closed");
    assert_eq!(motion(&mut peer,0,0.,0.).tick,tick+2);drop(peer);host.quit();
}
#[test]
fn bounded_frames_and_endpoint_fail_closed() {
    assert!(LocalConnection::connect("0.0.0.0:1234".parse().unwrap()).is_err());
    for len in [0, FRAME_LIMIT + 1] {
        let b = (len as u16).to_be_bytes();
        assert!(recv::<_, Request>(&mut b.as_slice()).is_err());
    }
    assert!(serde_json::from_value::<Request>(
        json!({"type":"act","seq":1,"credits":999,"op":{"action":"poll"}})
    )
    .is_err());
}
