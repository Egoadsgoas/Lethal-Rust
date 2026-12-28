//! Capability-scoped fixture adapter for the independent original-port state.
//! This is not a loader, game runtime, BepInEx implementation or sandbox.
pub mod profile;
pub mod live_snapshot;
pub mod command_bus;
#[cfg(feature = "terminal-host")]
pub mod terminal_host;

use lre_original_integration::{Game, Session};
use serde_json::{json, Value};
use std::path::Path;

pub const ABI: u32 = 1;
pub const STATUS_OK: i32 = 0;
pub const STATUS_ABI: i32 = -1;
pub const STATUS_OPERATION: i32 = -2;
pub const STATUS_SEQUENCE: i32 = -3;
pub const STATUS_STAGE: i32 = -4;
pub const STATUS_BACKEND: i32 = -5;
pub const STATUS_POINTER: i32 = -6;
pub const STATUS_PANIC: i32 = -7;
const MAX_CALLS: usize = 32;
const OBSERVE: u32 = 1;
const QUOTE_LIGHT: u32 = 2;
const CONFIRM_LIGHT: u32 = 3;
const QUOTE_ROUTE: u32 = 4;
const CONFIRM_ROUTE: u32 = 5;
const PROBE_CLOCK: u32 = 6;
const ADAMANCE: &str = "sharedassets3.assets:34519";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub size: u32,
    pub abi: u32,
    pub sequence: u32,
    pub operation: u32,
    pub reserved0: u32,
    pub reserved1: u32,
}
impl Request {
    pub fn new(sequence: u32, operation: u32) -> Self {
        Self {
            size: std::mem::size_of::<Self>() as u32,
            abi: ABI,
            sequence,
            operation,
            reserved0: 0,
            reserved1: 0,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub size: u32,
    pub abi: u32,
    pub sequence: u32,
    pub flags: u32,
    pub credits: i32,
    pub quota: i32,
    pub days: i32,
    pub queued: i32,
    pub current_level: i32,
    pub result: i32,
    pub value: i32,
    pub clock_days: i32,
    pub global_f32: u32,
    pub deadline_f32: u32,
    pub operation: u32,
    pub stage: u32,
}
const _: [(); 24] = [(); std::mem::size_of::<Request>()];
const _: [(); 64] = [(); std::mem::size_of::<Reply>()];
const _: [(); 4] = [(); std::mem::align_of::<Request>()];
const _: [(); 4] = [(); std::mem::align_of::<Reply>()];

fn int(v: &Value, key: &str) -> Result<i32, String> {
    v[key]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("bad state field {key}"))
}
fn float(v: &Value, key: &str) -> Result<f32, String> {
    let x = v[key]
        .as_f64()
        .ok_or_else(|| format!("bad numeric field {key}"))? as f32;
    if x.is_finite() {
        Ok(x)
    } else {
        Err(format!("nonfinite numeric field {key}"))
    }
}

pub struct Scenario {
    backend: Session,
    sources: Value,
    next: u32,
    stage: u32,
    poisoned: bool,
    calls: Vec<Value>,
}
impl Scenario {
    /// Fresh development-only session initialized from local original-port data.
    /// Never attaches to a live save, user control, a network session or shipping client.
    pub fn open(path: &Path) -> Result<Self, String> {
        let game = Game::load(path)?;
        let sources = game.source_ids();
        if sources["terminal"] != "level3:6904"
            || sources["timeOfDay"] != "level3:7069"
            || sources["resolvesStartOfRoundLevelOrder"] != true
        {
            return Err("unsupported serialized game snapshot".into());
        }
        Ok(Self {
            backend: game.session(0),
            sources,
            next: 1,
            stage: 0,
            poisoned: false,
            calls: vec![],
        })
    }
    pub fn call(&mut self, req: Request) -> (i32, Reply) {
        if self.calls.len() >= MAX_CALLS {
            return (STATUS_STAGE, Reply::default());
        }
        let (status, payload, details) = self.try_call(req);
        self.calls.push(
            json!({"request":{"abi":req.abi,"seq":req.sequence,"op":req.operation},"status":status,
            "result":payload.result,"credits":payload.credits,"details":details}),
        );
        (status, payload)
    }
    fn try_call(&mut self, req: Request) -> (i32, Reply, Value) {
        let reject = |status| (status, Reply::default(), Value::Null);
        if req.size != std::mem::size_of::<Request>() as u32
            || req.abi != ABI
            || req.reserved0 != 0
            || req.reserved1 != 0
        {
            return reject(STATUS_ABI);
        }
        if !matches!(
            req.operation,
            OBSERVE | QUOTE_LIGHT | CONFIRM_LIGHT | QUOTE_ROUTE | CONFIRM_ROUTE | PROBE_CLOCK
        ) {
            return reject(STATUS_OPERATION);
        }
        if req.sequence != self.next {
            return reject(STATUS_SEQUENCE);
        }
        if self.poisoned {
            return reject(STATUS_BACKEND);
        }
        let allowed = match req.operation {
            OBSERVE => true,
            QUOTE_LIGHT => self.stage == 0,
            CONFIRM_LIGHT => self.stage == 1,
            QUOTE_ROUTE => self.stage == 2,
            CONFIRM_ROUTE => self.stage == 3,
            PROBE_CLOCK => self.stage == 4,
            _ => false,
        };
        if !allowed {
            return reject(STATUS_STAGE);
        }
        match self.execute(req) {
            Ok((out, details)) => {
                self.next += 1;
                (STATUS_OK, out, details)
            }
            Err(reason) => {
                // Do not retry real state transactions if expected source behavior drifted.
                self.poisoned = true;
                (
                    STATUS_BACKEND,
                    Reply::default(),
                    json!({"backendError":reason}),
                )
            }
        }
    }

    fn execute(&mut self, req: Request) -> Result<(Reply, Value), String> {
        let (result, value, details, clock) = match req.operation {
            OBSERVE => (1, 0, Value::Null, Value::Null),
            QUOTE_LIGHT => {
                let d = self.backend.dispatch("buy flashlight 2")?;
                if d["event"]["type"] != "quote"
                    || d["source"]["item"] != "sharedassets1.assets:17510"
                    || d["node"] != "sharedassets3.assets:34815"
                {
                    return Err("the original flashlight quote changed".into());
                }
                self.stage = 1;
                (
                    2,
                    int(&d["event"], "cost")?,
                    json!({"originalNode":d["node"],"item":d["source"]["item"]}),
                    Value::Null,
                )
            }
            CONFIRM_LIGHT => {
                let d = self.backend.dispatch("confirm")?;
                if d["event"]["type"] != "itemsQueued" || d["node"] != "sharedassets3.assets:34816"
                {
                    return Err("the original order confirmation changed".into());
                }
                self.stage = 2;
                (
                    3,
                    int(&d["event"], "count")?,
                    json!({"originalNode":d["node"],"queue":d["after"]["orderedStoreSlots"]}),
                    Value::Null,
                )
            }
            QUOTE_ROUTE => {
                let d = self.backend.dispatch("route adamance")?;
                if d["event"]["type"] != "routeOffer" || d["node"] != "sharedassets3.assets:34736" {
                    return Err("the original route offer changed".into());
                }
                self.stage = 3;
                (
                    4,
                    int(&d["event"], "cost")?,
                    json!({"originalNode":d["node"]}),
                    Value::Null,
                )
            }
            CONFIRM_ROUTE => {
                let d = self.backend.dispatch("confirm")?;
                if d["event"]["type"] != "travelRequest"
                    || d["source"]["verifiedDestination"]["asset"] != ADAMANCE
                    || d["source"]["verifiedDestination"]["scene"] != "Level10Adamance"
                {
                    return Err("the original destination verification changed".into());
                }
                self.stage = 4;
                (
                    5,
                    int(&d["event"], "level")?,
                    json!({"originalNode":d["node"],"destination":d["source"]["verifiedDestination"]["asset"]}),
                    Value::Null,
                )
            }
            PROBE_CLOCK => {
                let c = self.backend.clock_probe(ADAMANCE, &[1.0; 30])?;
                (
                    6,
                    int(&c, "frames")?,
                    json!({"originalLevel":c["level"],"probeOnly":true}),
                    c,
                )
            }
            _ => return Err("unknown built-in fixture operation".into()),
        };
        let state = self.backend.snapshot();
        let reply = Reply {
            size: std::mem::size_of::<Reply>() as u32,
            abi: ABI,
            sequence: req.sequence,
            flags: u32::from(self.backend.travel_pending()) | if clock.is_null() { 0 } else { 2 },
            credits: self.backend.credits(),
            quota: int(&state, "quota")?,
            days: int(&state, "daysLeft")?,
            queued: i32::try_from(self.backend.ordered_count()).map_err(|_| "queue overflow")?,
            current_level: int(&state, "currentLevel")?,
            result,
            value,
            clock_days: if clock.is_null() {
                0
            } else {
                int(&clock, "daysLeft")?
            },
            global_f32: if clock.is_null() {
                0
            } else {
                float(&clock, "toGlobal")?.to_bits()
            },
            deadline_f32: if clock.is_null() {
                0
            } else {
                float(&clock, "toDeadline")?.to_bits()
            },
            operation: req.operation,
            stage: self.stage,
        };
        Ok((reply, details))
    }
    pub fn report(&self) -> Value {
        json!({"abi":ABI,"sources":self.sources,"state":self.backend.snapshot(),"purchaseAndRouteStage":self.stage,
               "calls":self.calls,"backendPoisoned":self.poisoned})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> Scenario {
        Scenario::open(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../assets/original-gameplay-serialized.json"),
        )
        .unwrap()
    }
    #[test]
    fn denied_requests_do_not_change_state_or_consume_the_expected_sequence() {
        let mut s = session();
        let before = s.backend.snapshot();
        let mut bad = Request::new(1, OBSERVE);
        bad.reserved1 = 1;
        assert_eq!(s.call(bad), (STATUS_ABI, Reply::default()));
        assert_eq!(
            s.call(Request::new(1, 88000)),
            (STATUS_OPERATION, Reply::default())
        );
        assert_eq!(
            s.call(Request::new(1, CONFIRM_LIGHT)),
            (STATUS_STAGE, Reply::default())
        );
        assert_eq!(
            s.call(Request::new(2, OBSERVE)),
            (STATUS_SEQUENCE, Reply::default())
        );
        assert_eq!(s.backend.snapshot(), before);
        let (status, snap) = s.call(Request::new(1, OBSERVE));
        assert_eq!(status, STATUS_OK);
        assert_eq!((snap.credits, snap.quota, snap.days), (60, 130, 3));
    }

    #[test]
    fn real_terminal_and_clock_roundtrip_without_managed_code() {
        let mut s = session();
        let ops = [
            OBSERVE,
            QUOTE_LIGHT,
            CONFIRM_LIGHT,
            QUOTE_ROUTE,
            CONFIRM_ROUTE,
            PROBE_CLOCK,
            OBSERVE,
        ];
        let replies: Vec<_> = ops
            .into_iter()
            .enumerate()
            .map(|(i, op)| {
                let (ok, r) = s.call(Request::new(i as u32 + 1, op));
                assert_eq!(ok, STATUS_OK);
                r
            })
            .collect();
        assert_eq!(
            (replies[1].value, replies[1].credits, replies[1].queued),
            (30, 60, 0)
        );
        assert_eq!(
            (replies[2].value, replies[2].credits, replies[2].queued),
            (2, 30, 2)
        );
        assert_eq!(
            (replies[4].value, replies[4].current_level, replies[4].flags),
            (5, 0, 1)
        );
        assert_eq!(
            (replies[5].value, replies[5].clock_days, replies[5].flags),
            (30, 2, 3)
        );
        assert_eq!(replies[5].global_f32, 141.99997_f32.to_bits());
        assert_eq!(replies[5].deadline_f32, 3198.003_f32.to_bits());
        assert_eq!(
            (replies[6].days, replies[6].flags, replies[6].current_level),
            (3, 1, 0)
        );
    }
}
