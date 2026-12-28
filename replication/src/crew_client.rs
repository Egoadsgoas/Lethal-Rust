//! Opt-in render-loop adapter. One command in flight, no network waits on the caller.
//! Only explicit loopback connections; all position data comes from validated host replies.
use crate::{
    crew_motion::{CrewInput, CrewPose},
    lobby::{Action, Hello, Reply, Request, Snapshot},
    lobby_transport::{LocalConnection, ReliableMessages},
};
use std::{
    net::SocketAddr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Ready,
    Closed(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Submit {
    Started,
    Busy,
    NotReady,
    Invalid,
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Applied {
    pub input: CrewInput,
    pub pose: CrewPose,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desk { Open, Quote { slot:i32, count:u8 }, Confirm, Close }
impl Desk {
    fn action(self)->Action{match self{
        Self::Open=>Action::OpenAtPanel, Self::Quote{slot,count}=>Action::QuoteStock{slot,count},
        Self::Confirm=>Action::Confirm, Self::Close=>Action::Close
    }}
}
#[derive(Clone, Copy, Debug)]
enum Intent { Pilot(CrewInput), Desk(Desk) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt { pub request:Desk, pub code:String, pub cost:Option<i32> }
#[derive(Clone, Debug)]
pub struct Update {
    pub link: Link,
    pub peer: Option<u64>,
    pub snapshot: Option<Arc<Snapshot>>,
    /// Delivered at most once and only after a host-confirmed pose; polling snapshots is not an input acknowledgment.
    pub applied: Option<Applied>,
    pub receipt: Option<Receipt>,
}
struct Shared {
    update: Update,
}
pub struct CrewClient {
    shared: Arc<Mutex<Shared>>,
    tx: SyncSender<Intent>,
    stop: Arc<AtomicBool>,
    worker: JoinHandle<()>,
    pending: bool,
}
impl CrewClient {
    pub fn start(endpoint: SocketAddr, hello: Hello) -> Result<Self, String> {
        if !endpoint.ip().is_loopback() || endpoint.port() == 0 {
            return Err("explicit loopback endpoint required".into());
        }
        let shared = Arc::new(Mutex::new(Shared {
            update: Update {
                link: Link::Connecting,
                peer: None,
                snapshot: None,
                applied: None, receipt: None,
            },
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = sync_channel(1);
        let s = shared.clone();
        let cancel = stop.clone();
        let worker = thread::Builder::new()
            .name("lre-crew-local".into())
            .spawn(move || {
                let result = run(endpoint, hello, &rx, &s, &cancel);
                if let Ok(mut st) = s.lock() {
                    st.update = Update {
                        link: Link::Closed(result.err().unwrap_or_else(|| "closed".into())),
                        peer: None,
                        snapshot: None,
                        applied: None, receipt: None,
                    };
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            shared,
            tx,
            stop,
            worker,
            pending: false,
        })
    }
    /// Never waits for the worker, network, or a receiver. Retain the last view when None.
    pub fn update(&mut self) -> Option<Update> {
        if self.worker.is_finished() && self.shared.is_poisoned() {
            self.pending = false;
            return Some(Update {
                link: Link::Closed("worker stopped".into()),
                peer: None,
                snapshot: None,
                applied: None, receipt: None,
            });
        }
        let mut s = self.shared.try_lock().ok()?;
        let applied = s.update.applied.take();
        let receipt = s.update.receipt.take();
        if applied.is_some() || receipt.is_some() || matches!(s.update.link, Link::Closed(_)) {
            self.pending = false;
        }
        Some(Update {
            link: s.update.link.clone(),
            peer: s.update.peer,
            snapshot: s.update.snapshot.clone(),
            applied, receipt,
        })
    }
    /// Exactly one successful submission can remain outstanding. Do not retry a Started command
    /// until update() yields its acknowledgment. Backpressure is reported, never silently queued.
    pub fn try_submit(&mut self, input: CrewInput) -> Submit {
        if !input.valid() {
            return Submit::Invalid;
        }
        self.try_intent(Intent::Pilot(input))
    }
    pub fn try_desk(&mut self, desk: Desk) -> Submit {
        self.try_intent(Intent::Desk(desk))
    }
    fn try_intent(&mut self, input:Intent)->Submit {
        if self.worker.is_finished() {
            return Submit::Closed;
        }
        if self.pending {
            return Submit::Busy;
        }
        match self.shared.try_lock() {
            Err(_) => return Submit::Busy,
            Ok(s) => match &s.update.link {
                Link::Connecting => return Submit::NotReady,
                Link::Closed(_) => return Submit::Closed,
                Link::Ready => {}
            },
        }
        match self.tx.try_send(input) {
            Ok(()) => {
                self.pending = true;
                Submit::Started
            }
            Err(TrySendError::Full(_)) => Submit::Busy,
            Err(TrySendError::Disconnected(_)) => Submit::Closed,
        }
    }
}
impl Drop for CrewClient {
    fn drop(&mut self) {
        // A GUI close must not wait on a stalled host. The worker owns the connection and uses finite timeouts.
        self.stop.store(true, Ordering::Release);
    }
}
fn run(
    endpoint: SocketAddr,
    hello: Hello,
    rx: &Receiver<Intent>,
    s: &Mutex<Shared>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut conn = LocalConnection::connect_worker(endpoint).map_err(|e| e.to_string())?;
    let j = conn
        .request(&Request::Join { hello })
        .map_err(|e| e.to_string())?;
    let Reply::Joined { peer, state, .. } = j else {
        return Err(format!("join refused: {j:?}"));
    };
    let mut own_tick = state.crew.get(&peer).map_or(0, |p| p.tick);
    {
        let mut st = s.lock().map_err(|_| "worker state")?;
        st.update = Update {
            link: Link::Ready,
            peer: Some(peer),
            snapshot: Some(Arc::new(state)),
            applied: None, receipt: None,
        };
    }
    let mut seq = 1u64;
    let mut retry = None;
    let mut deadline = Instant::now();
    while !stop.load(Ordering::Acquire) {
        let input = if let Some(cmd) = retry {
            thread::sleep(Duration::from_millis(17));
            Some(cmd)
        } else {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(cmd) => {
                    deadline = Instant::now() + Duration::from_secs(2);
                    Some(cmd)
                }
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        let r = conn
            .request(&Request::Act {
                seq,
                op: match input { None=>Action::Poll, Some(Intent::Pilot(input))=>Action::Pilot{input}, Some(Intent::Desk(d))=>d.action() },
            })
            .map_err(|e| e.to_string())?;
        seq = seq.checked_add(1).ok_or("client sequence exhausted")?;
        let Reply::Result { seq:reply_seq, code, cost, state } = r else {
            return Err(format!("command refused: {r:?}"));
        };
        if reply_seq != seq-1 {return Err("unexpected response sequence".into());}
        let mut receipt=None;
        let pose = state.crew.get(&peer).copied();
        let tick = pose.as_ref().map_or(0, |p| p.tick);
        let applied = match (input, code.as_str()) {
            (None, "snapshot") => {
                if tick != own_tick {
                    return Err("host changed own pose without acknowledgment".into());
                }
                None
            }
            (Some(Intent::Pilot(cmd)), "pose") => {
                if tick
                    != own_tick
                        .checked_add(cmd.ticks as u64)
                        .ok_or("crew tick exhausted")?
                {
                    return Err("host pose tick does not acknowledge this input".into());
                }
                own_tick = tick;
                retry = None;
                Some(Applied {
                    input: cmd,
                    pose: pose.ok_or("host omitted own pose")?,
                })
            }
            (Some(cmd @ Intent::Pilot(_)), "rate_limited") => {
                if tick != own_tick || Instant::now() >= deadline {
                    return Err("host pose changed or input budget did not recover".into());
                }
                retry = Some(cmd);
                None
            }
            (Some(Intent::Desk(request)), _) => {
                if tick != own_tick {return Err("terminal reply advanced pilot".into());}
                receipt=Some(Receipt{request,code:code.clone(),cost});
                None
            }
            _ => return Err(format!("crew action failed: {code}")),
        };
        let mut st = s.lock().map_err(|_| "worker state")?;
        st.update.snapshot = Some(Arc::new(state));
        if let Some(r)=receipt {
            if st.update.receipt.replace(r).is_some(){return Err("caller skipped a terminal receipt".into());}
        }
        if let Some(a) = applied {
            if st.update.applied.replace(a).is_some() {
                return Err("caller skipped a motion acknowledgment".into());
            }
        }
    }
    // Disconnect on drop; the host removes the peer through its connection guard.
    Ok(())
}
