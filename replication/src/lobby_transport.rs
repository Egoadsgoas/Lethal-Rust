//! Bounded, reliable framed messages. Relay, Steam and authentication are NOT implemented.
use super::lobby::{rejected, Action, Authority, Reply, Request, Snapshot};
use serde::{de::DeserializeOwned, Serialize};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::Duration;
pub const FRAME_LIMIT: usize = 4096;
fn invalid(s: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.to_string())
}
pub fn recv<R: Read, T: DeserializeOwned>(r: &mut R) -> io::Result<T> {
    let mut h = [0; 2];
    r.read_exact(&mut h)?;
    let n = u16::from_be_bytes(h) as usize;
    if n == 0 || n > FRAME_LIMIT {
        return Err(invalid("frame size"));
    }
    let mut b = [0; FRAME_LIMIT];
    r.read_exact(&mut b[..n])?;
    serde_json::from_slice(&b[..n]).map_err(invalid)
}
pub fn send<W: Write, T: Serialize>(w: &mut W, data: &T) -> io::Result<()> {
    let b = serde_json::to_vec(data).map_err(invalid)?;
    if b.is_empty() || b.len() > FRAME_LIMIT {
        return Err(invalid("frame size"));
    }
    w.write_all(&(b.len() as u16).to_be_bytes())?;
    w.write_all(&b)
}
/// Session state needs only reliable ordered messages. Discovery, an overlay invite or a lobby ID
/// is not a transport connection; every adapter must still perform the version/content handshake.
pub trait ReliableMessages {
    fn request(&mut self, req: &Request) -> io::Result<Reply>;
}
/// A connection is usable only while each framed reply matches the pending request.
/// On framing, I/O or protocol errors reconnect and join for a fresh snapshot.
pub struct LocalConnection {
    socket: Option<TcpStream>,
    joined: Option<ClientSession>,
}
struct ClientSession {
    peer: u64,
    last_seq: u64,
    snapshot: Snapshot,
}
impl LocalConnection {
    pub fn connect(addr: SocketAddr) -> io::Result<Self> {
        Self::connect_with_read_timeout(addr, None)
    }
    pub(crate) fn connect_worker(addr: SocketAddr) -> io::Result<Self> {
        Self::connect_with_read_timeout(addr, Some(Duration::from_secs(2)))
    }
    fn connect_with_read_timeout(addr: SocketAddr, shorter: Option<Duration>) -> io::Result<Self> {
        if !addr.ip().is_loopback() || addr.port() == 0 {
            return Err(invalid("only explicit loopback endpoint"));
        }
        let socket = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        setup(&socket)?;
        if let Some(timeout) = shorter {
            socket.set_read_timeout(Some(timeout))?;
        }
        Ok(Self {
            socket: Some(socket),
            joined: None,
        })
    }
}
impl ReliableMessages for LocalConnection {
    fn request(&mut self, req: &Request) -> io::Result<Reply> {
        // Partial writes, read timeouts and unexpected replies can leave the stream
        // out of sync. Restore the socket only after a complete, validated exchange.
        let mut socket = self.socket.take().ok_or(io::ErrorKind::NotConnected)?;
        send(&mut socket, req)?;
        let reply = recv(&mut socket)?;
        if let Reply::Joined { state, .. } | Reply::Result { state, .. } = &reply {
            if state.crew.keys().any(|id| !state.members.contains(id))
                || state.crew.values().any(|pose| {
                    pose.tick == 0
                        || pose.yaw_cdeg.unsigned_abs() > 18000
                        || pose.pitch_cdeg.unsigned_abs() > 9000
                })
            {
                return Err(invalid("crew snapshot ownership or range"));
            }
        }
        match (req, &reply) {
            (_, Reply::Rejected { .. }) => {} // A rejected sequence can be corrected.
            (
                Request::Join { hello },
                Reply::Joined {
                    peer,
                    hello: accepted,
                    state,
                },
            ) => {
                if self.joined.is_some() || hello != accepted || !state.members.contains(peer) {
                    return Err(invalid("invalid join reply"));
                }
                self.joined = Some(ClientSession {
                    peer: *peer,
                    last_seq: 0,
                    snapshot: state.clone(),
                });
            }
            (
                Request::Act { seq, op },
                Reply::Result {
                    seq: received,
                    code,
                    state,
                    ..
                },
            ) => {
                let session = self
                    .joined
                    .as_mut()
                    .ok_or_else(|| invalid("result before join"))?;
                if seq != received || *seq <= session.last_seq {
                    return Err(invalid("reply sequence"));
                }
                // Polls can repeat a snapshot. Other peers can advance it several
                // revisions between requests, but an existing revision is immutable.
                let prior = &session.snapshot;
                if state.rev < prior.rev || (state.rev == prior.rev && state != prior) {
                    return Err(invalid("stale or conflicting snapshot"));
                }
                let present = state.members.contains(&session.peer);
                if *op == Action::Leave {
                    if code != "left" || present {
                        return Err(invalid("invalid leave reply"));
                    }
                    return Ok(reply);
                }
                if code == "left" || !present {
                    return Err(invalid("unexpected departure"));
                }
                session.last_seq = *seq;
                if state.rev != prior.rev {
                    session.snapshot = state.clone();
                }
            }
            _ => return Err(invalid("unexpected reply type")),
        }
        self.socket = Some(socket);
        Ok(reply)
    }
}
fn setup(s: &TcpStream) -> io::Result<()> {
    if !s.local_addr()?.ip().is_loopback() || !s.peer_addr()?.ip().is_loopback() {
        return Err(invalid("nonlocal peer"));
    }
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    s.set_nodelay(true)
}
pub fn bind_local(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}
struct Joined {
    state: Arc<Mutex<Authority>>,
    id: u64,
}
impl Drop for Joined {
    fn drop(&mut self) {
        if let Ok(mut a) = self.state.lock() {
            a.disconnect(self.id)
        }
    }
}
fn serve(s: &mut TcpStream, state: Arc<Mutex<Authority>>) -> io::Result<()> {
    setup(s)?;
    let req = recv::<_, Request>(s)?;
    let Request::Join { hello } = req else {
        send(s, &rejected("join_required"))?;
        return Ok(());
    };
    let reply = state
        .lock()
        .map_err(|_| invalid("host stopped"))?
        .join(&hello);
    let id = match &reply {
        Reply::Joined { peer, .. } => *peer,
        _ => {
            send(s, &reply)?;
            return Ok(());
        }
    };
    let _scope = Joined {
        state: state.clone(),
        id,
    };
    send(s, &reply)?;
    loop {
        let req = recv::<_, Request>(s)?;
        let Request::Act { seq, op } = req else {
            send(s, &rejected("already_joined"))?;
            return Ok(());
        };
        let leaving = op == Action::Leave;
        let reply = state
            .lock()
            .map_err(|_| invalid("host stopped"))?
            .act(id, seq, op);
        let left = leaving && matches!(&reply,Reply::Result{code,..} if code=="left");
        send(s, &reply)?;
        if left {
            return Ok(());
        }
    }
}
pub fn run_host(server: TcpListener, world: Authority, stop: Arc<AtomicBool>) -> io::Result<()> {
    if !server.local_addr()?.ip().is_loopback() {
        return Err(invalid("refusing a non-loopback listener"));
    }
    server.set_nonblocking(true)?;
    let game = Arc::new(Mutex::new(world));
    let conns = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::Acquire) {
        match server.accept() {
            Ok((mut s, addr)) if addr.ip().is_loopback() && conns.load(Ordering::Acquire) < 8 => {
                let g = game.clone();
                let cn = conns.clone();
                cn.fetch_add(1, Ordering::AcqRel);
                std::thread::spawn(move || {
                    struct Active(Arc<AtomicUsize>);
                    impl Drop for Active {
                        fn drop(&mut self) {
                            self.0.fetch_sub(1, Ordering::AcqRel);
                        }
                    }
                    let _guard = Active(cn);
                    let _ = serve(&mut s, g);
                });
            }
            Ok((_s, _)) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(3))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}
