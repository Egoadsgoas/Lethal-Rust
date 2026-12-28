//! Private app-local transport verification. Neither Unity/Netcode wire compatibility nor co-op claims.
//! Both real TCP peers are independent state machines; only test scheduling happens in this process.
use lre_original_integration::{Game, Session};
use lre_original_replication::{Assets, Delivery, Effect, State, Terminal};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const SCHEMA: u8 = 1;
const MAX_FRAME: usize = 4096;
const MAX_COMMAND: usize = 60;
const WAIT: Duration = Duration::from_secs(8);
type F<T> = Result<T, String>;
fn fail<X: std::fmt::Display>(e: X) -> String {
    e.to_string()
}
fn path(s: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(s)
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    schema: u8,
    id: u8,
    line: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Reply {
    Quote { cost: i32 },
    ItemsQueued { count: i32 },
    RouteOffer { cost: i32 },
    TravelRequested { level_index: i32 },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Packet {
    Update {
        schema: u8,
        value: Delivery,
    },
    Reply {
        schema: u8,
        request: u8,
        result: Reply,
    },
}

fn send<T: Serialize>(s: &mut TcpStream, p: &T) -> io::Result<()> {
    let raw = serde_json::to_vec(p).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if !(1..=MAX_FRAME).contains(&raw.len()) {
        return Err(invalid("frame size outside fixed local budget"));
    }
    // Local frame: 2-byte big-endian size followed by this smoke test's own UTF-8 JSON.
    s.write_all(&(raw.len() as u16).to_be_bytes())?;
    s.write_all(&raw)
}
fn take<T: DeserializeOwned>(s: &mut TcpStream) -> io::Result<T> {
    let mut bytes = [0u8; 2];
    s.read_exact(&mut bytes)?;
    let len = u16::from_be_bytes(bytes) as usize;
    if !(1..=MAX_FRAME).contains(&len) {
        return Err(invalid("frame size outside fixed local budget"));
    }
    let mut bytes = [0u8; MAX_FRAME];
    s.read_exact(&mut bytes[..len])?;
    serde_json::from_slice(&bytes[..len]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
fn configure(stream: &TcpStream) -> io::Result<()> {
    if !stream.peer_addr()?.ip().is_loopback() || !stream.local_addr()?.ip().is_loopback() {
        return Err(invalid("only explicit localhost endpoints allowed"));
    }
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(WAIT))?;
    stream.set_write_timeout(Some(WAIT))?;
    stream.set_nodelay(true)
}
fn accept(listener: &TcpListener) -> io::Result<TcpStream> {
    let deadline = Instant::now() + WAIT;
    loop {
        match listener.accept() {
            Ok((s, _)) => {
                configure(&s)?;
                return Ok(s);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(4))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "local acceptance exceeded timeout",
                ))
            }
            Err(e) => return Err(e),
        }
    }
}
fn bootstrap(s: &Session) -> F<Delivery> {
    Ok(Delivery::InitialTerminal {
        credits: s.credits(),
        dropship_count: i32::try_from(s.ordered_count()).map_err(fail)?,
        warranty: false,
        scanned: None,
        logs: None,
    })
}
fn update(s: &mut TcpStream, value: Delivery) -> F<()> {
    send(
        s,
        &Packet::Update {
            schema: SCHEMA,
            value,
        },
    )
    .map_err(fail)
}
fn apply_command(s: &mut TcpStream, rules: (u8, &str), game: &mut Session) -> F<Reply> {
    let frame: Command = take(s).map_err(fail)?;
    if frame.schema != SCHEMA
        || frame.id != rules.0
        || frame.line != rules.1
        || !(1..=MAX_COMMAND).contains(&frame.line.len())
        || !frame.line.bytes().all(|b| (32..=126).contains(&b))
    {
        return Err("unsupported local command at this stage".into());
    }
    let out = game.dispatch(&frame.line)?;
    let e = &out["event"];
    let field = |k: &str| -> F<i32> {
        i32::try_from(
            e[k].as_i64()
                .ok_or_else(|| format!("missing authoritative {k}"))?,
        )
        .map_err(fail)
    };
    let result = match e["type"].as_str() {
        Some("quote") => Reply::Quote {
            cost: field("cost")?,
        },
        Some("itemsQueued") => Reply::ItemsQueued {
            count: field("count")?,
        },
        Some("routeOffer") => Reply::RouteOffer {
            cost: field("cost")?,
        },
        Some("travelRequest") => Reply::TravelRequested {
            level_index: field("level")?,
        },
        _ => return Err("unexpected authoritative terminal status".into()),
    };
    // Receipt describes the original result. It cannot change a receiver's state.
    // Only the separate typed update invokes the verified reducer.
    let envelope = Packet::Reply {
        schema: SCHEMA,
        request: frame.id,
        result,
    };
    send(s, &envelope).map_err(fail)?;
    match envelope {
        Packet::Reply { result, .. } => Ok(result),
        _ => unreachable!(),
    }
}

struct Client {
    socket: TcpStream,
    assets: Assets,
    state: State,
    next: u8,
    received: usize,
}
impl Client {
    fn connect(addr: SocketAddr, assets: &Assets) -> F<Self> {
        let socket = TcpStream::connect_timeout(&addr, WAIT).map_err(fail)?;
        configure(&socket).map_err(fail)?;
        let intro = assets.serialized_current_level.clone();
        let state = State {
            terminal: Terminal {
                synchronized: false,
                initial_credits: 0,
                credits: assets.serialized_group_credits,
                dropship_count: assets.serialized_dropship_count,
                warranty: false,
                vehicle_in_dropship: false,
                credit_cooldown: false,
                scanned_enemy_ids: vec![],
                unlocked_story_logs: vec![],
            },
            level: intro.clone(),
            level_index: assets.serialized_current_level_index,
            time_of_day_level: intro.clone(),
            round_level: intro,
            travelling: false,
            travel_handle_exists: false,
        };
        Ok(Self {
            socket,
            assets: assets.clone(),
            state,
            next: 1,
            received: 0,
        })
    }
    fn command(&mut self, line: &str) -> F<Reply> {
        let id = self.next;
        self.next = self
            .next
            .checked_add(1)
            .ok_or("local session command limit")?;
        send(
            &mut self.socket,
            &Command {
                schema: SCHEMA,
                id,
                line: line.into(),
            },
        )
        .map_err(fail)?;
        match take(&mut self.socket).map_err(fail)? {
            Packet::Reply {
                schema: SCHEMA,
                request,
                result,
            } if request == id => Ok(result),
            _ => Err("expected local command receipt".into()),
        }
    }
    fn receive(&mut self) -> F<Vec<Effect>> {
        let Packet::Update {
            schema: SCHEMA,
            value,
        } = take(&mut self.socket).map_err(fail)?
        else {
            return Err("expected typed local update".into());
        };
        let effects = self
            .state
            .apply(&self.assets, false, value)
            .map_err(|e| format!("{e:?}"))?;
        self.received += 1;
        Ok(effects)
    }
}

#[test]
fn localhost_two_clients_apply_actual_order_and_route_including_late_join() -> F<()> {
    let a = path("../assets/original-gameplay-serialized.json");
    let assets =
        Assets::load(&a, &path("../assets/original-spawn-serialized.json")).map_err(fail)?;
    let game = Game::load(&a)?;
    let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).map_err(fail)?;
    listener.set_nonblocking(true).map_err(fail)?;
    let local = listener.local_addr().map_err(fail)?;
    assert_eq!(local.ip(), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));
    assert_ne!(local.port(), 0);
    let host = thread::spawn(move || -> F<(i32, usize, i32)> {
        let mut authoritative = game.session(0);
        let mut one = accept(&listener).map_err(fail)?;
        update(&mut one, bootstrap(&authoritative)?)?;
        assert_eq!(
            apply_command(&mut one, (1, "buy flashlight 2"), &mut authoritative)?,
            Reply::Quote { cost: 30 }
        );
        assert_eq!(authoritative.credits(), 60);
        assert_eq!(
            apply_command(&mut one, (2, "confirm"), &mut authoritative)?,
            Reply::ItemsQueued { count: 2 }
        );
        let dropship_count = i32::try_from(authoritative.ordered_count()).map_err(fail)?;
        update(
            &mut one,
            Delivery::Credits {
                credits: authoritative.credits(),
                dropship_count,
            },
        )?;
        let mut two = accept(&listener).map_err(fail)?;
        update(&mut two, bootstrap(&authoritative)?)?;
        assert_eq!(
            apply_command(&mut two, (1, "route adamance"), &mut authoritative)?,
            Reply::RouteOffer { cost: 0 }
        );
        let route = apply_command(&mut two, (2, "confirm"), &mut authoritative)?;
        let Reply::TravelRequested {
            level_index: requested,
        } = route
        else {
            return Err("host did not produce original request".into());
        };
        let update_route = Delivery::ChangeLevel {
            level_index: requested,
            credits: authoritative.credits(),
        };
        update(&mut one, update_route.clone())?;
        update(&mut two, update_route)?;
        Ok((
            authoritative.credits(),
            authoritative.ordered_count(),
            requested,
        ))
    });
    let outcomes = (|| -> F<(usize, usize)> {
        let mut seen = Client::connect(local, &assets)?;
        assert!(seen.receive()?.is_empty());
        assert_eq!(seen.state.terminal.credits, 60);
        assert_eq!(seen.state.terminal.dropship_count, 0);
        assert_eq!(seen.command("buy flashlight 2")?, Reply::Quote { cost: 30 });
        assert_eq!(seen.command("confirm")?, Reply::ItemsQueued { count: 2 });
        assert!(seen.receive()?.is_empty());
        assert_eq!(seen.state.terminal.credits, 30);
        assert_eq!(seen.state.terminal.dropship_count, 2);
        // A genuinely new TCP peer has not seen the earlier purchase/payload; it starts at the host's current balance.
        let mut late = Client::connect(local, &assets)?;
        assert!(late.receive()?.is_empty());
        assert_eq!(late.state.terminal.credits, 30);
        assert_eq!(late.state.terminal.initial_credits, 30);
        assert_eq!(late.state.terminal.dropship_count, 2);
        assert_eq!(
            late.command("route adamance")?,
            Reply::RouteOffer { cost: 0 }
        );
        assert_eq!(
            late.command("confirm")?,
            Reply::TravelRequested { level_index: 5 }
        );
        for c in [&mut seen, &mut late] {
            assert_eq!(
                c.receive()?,
                [Effect::ResetSoundType, Effect::StartTravelCoroutine]
            );
            assert_eq!(c.state.terminal.credits, 30);
            assert_eq!(c.state.terminal.dropship_count, 2);
            assert_eq!(c.state.level_index, 5);
            assert_eq!(c.state.level, "sharedassets3.assets:34519");
            assert_eq!(c.state.level, c.state.time_of_day_level);
            assert_eq!(c.state.level, c.state.round_level);
            assert_eq!(c.assets.level_order[5].scene, "Level10Adamance");
            assert!(c.state.travelling);
        }
        assert_ne!(
            seen.socket.local_addr().map_err(fail)?,
            late.socket.local_addr().map_err(fail)?
        );
        Ok((seen.received, late.received))
    })();
    let host_result = host
        .join()
        .map_err(|_| "local authoritative thread panicked")?;
    let observed = outcomes.map_err(|e| format!("clients: {e}; host: {host_result:?}"))?;
    assert_eq!(observed, (3, 2));
    assert_eq!(host_result?, (30, 2, 5));
    println!("Loopback TCP: 2 real connected clients, 5 delivered updates, 4 original commands. Both: credits=30 queued_count=2 Adamance sharedassets3.assets:34519. Joined after purchase: credits=30 queue=2.");
    Ok(())
}
