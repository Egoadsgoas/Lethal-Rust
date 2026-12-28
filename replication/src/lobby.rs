//! Native port lobby authority. No socket/Steam/Unity API or ambient account privileges.
use crate::crew_motion::{CrewInput, CrewPose, Pilot};
use lre_original_integration::{Game, Session};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
pub const WIRE: u16 = 2;
// Wire envelopes are unchanged, but pre-store executables do not understand panel/store actions.
pub const BUILD: &str = "original-port-v81-ship-store-3";
pub const PROFILE: &str = "vanilla-v81-no-mods-ship-v2";
pub const CAP: usize = 4;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hello {
    pub wire: u16,
    pub build: String,
    pub profile: String,
    pub seed: i32,
}
impl Hello {
    pub fn stock(seed: i32) -> Self {
        Self {
            wire: WIRE,
            build: BUILD.into(),
            profile: PROFILE.into(),
            seed,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, tag = "action", rename_all = "snake_case")]
pub enum Action {
    Poll,
    Pilot { input: CrewInput },
    Open,
    /// Native player opens the panel only through their authoritative ship ray.
    OpenAtPanel,
    /// The client sends an ID and quantity, never a price, balance or queue.
    QuoteStock { slot: i32, count: u8 },
    QuoteFlashlight { count: u8 },
    Confirm,
    Close,
    Leave,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, tag = "type", rename_all = "snake_case")]
pub enum Request {
    Join { hello: Hello },
    Act { seq: u64, op: Action },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub rev: u64,
    pub members: Vec<u64>,
    #[serde(deserialize_with = "deserialize_crew")]
    pub crew: BTreeMap<u64, CrewPose>,
    pub terminal_holder: Option<u64>,
    pub credits: i32,
    pub queued_slots: Vec<i32>,
    pub current_level: i32,
    pub quota: i32,
    pub days_left: i32,
}
// JSON object keys are strings, including when a tagged Reply buffers its payload.
// Parse canonical decimal peer IDs explicitly rather than relying on map-key coercion.
fn deserialize_crew<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<u64, CrewPose>, D::Error> {
    struct CrewMap;
    impl<'de> serde::de::Visitor<'de> for CrewMap {
        type Value = BTreeMap<u64, CrewPose>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("crew poses keyed by canonical peer IDs")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            use serde::de::Error;
            let mut out = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                let id = key.parse::<u64>().map_err(M::Error::custom)?;
                if id == 0 || id.to_string() != key || out.len() >= CAP || out.contains_key(&id) {
                    return Err(M::Error::custom("invalid crew peer key"));
                }
                out.insert(id, map.next_value()?);
            }
            Ok(out)
        }
    }
    d.deserialize_map(CrewMap)
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Joined {
        peer: u64,
        hello: Hello,
        state: Snapshot,
    },
    Result {
        seq: u64,
        code: String,
        cost: Option<i32>,
        state: Snapshot,
    },
    Rejected {
        reason: String,
    },
}
pub fn rejected(s: &str) -> Reply {
    Reply::Rejected {
        reason: s.to_owned(),
    }
}
struct Peer {
    next: u64,
    pilot: Option<Pilot>,
    pose: Option<CrewPose>,
}
pub struct Authority {
    hello: Hello,
    session: Session,
    open_node: String,
    project_root: PathBuf,
    peers: BTreeMap<u64, Peer>,
    issuer: u64,
    rev: u64,
    holder: Option<u64>,
    quoted: bool,
}
impl Authority {
    pub fn load(asset_dir: &Path, seed: i32) -> Result<Self, String> {
        let path = asset_dir.join("original-gameplay-serialized.json");
        let g = Game::load(&path)?;
        let a = crate::Assets::load(&path, &asset_dir.join("original-spawn-serialized.json"))
            .map_err(|e| e.to_string())?;
        let j: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let sequences = j["classes"]["TerminalNodesList"]
            .as_array()
            .ok_or("no original terminal")?;
        if sequences.len() != 1 {
            return Err("ambiguous terminal".into());
        }
        let open = sequences[0]["fields"]["specialNodes"][1]["ref"]
            .as_str()
            .ok_or("no genuine terminal welcome node")?
            .to_owned();
        let mut session = g.session(a.serialized_current_level_index);
        session.present_node(&open)?;
        Ok(Self {
            hello: Hello::stock(seed),
            session,
            open_node: open,
            project_root: asset_dir
                .canonicalize()
                .map_err(|e| e.to_string())?
                .parent()
                .ok_or("missing project parent")?
                .to_owned(),
            peers: BTreeMap::new(),
            issuer: 1,
            rev: 0,
            holder: None,
            quoted: false,
        })
    }
    pub fn snapshot(&self) -> Snapshot {
        let j = self.session.snapshot();
        Snapshot {
            rev: self.rev,
            members: self.peers.keys().copied().collect(),
            crew: self
                .peers
                .iter()
                .filter_map(|(&id, peer)| peer.pose.map(|pose| (id, pose)))
                .collect(),
            terminal_holder: self.holder,
            credits: self.session.credits(),
            queued_slots: serde_json::from_value(j["orderedStoreSlots"].clone())
                .expect("Session slots"),
            current_level: self.session.ship.current_level,
            quota: j["quota"].as_i64().expect("Session quota") as i32,
            days_left: j["daysLeft"].as_i64().expect("Session days") as i32,
        }
    }
    pub fn join(&mut self, h: &Hello) -> Reply {
        for (ok, reason) in [
            (h.wire == self.hello.wire, "wire"),
            (h.build == self.hello.build, "build"),
            (h.profile == self.hello.profile, "profile"),
            (h.seed == self.hello.seed, "seed"),
            (self.peers.len() < CAP, "full"),
        ] {
            if !ok {
                return rejected(reason);
            }
        }
        let id = self.issuer;
        self.issuer += 1;
        self.peers.insert(
            id,
            Peer {
                next: 1,
                pilot: None,
                pose: None,
            },
        );
        self.rev += 1;
        Reply::Joined {
            peer: id,
            hello: self.hello.clone(),
            state: self.snapshot(),
        }
    }
    pub fn disconnect(&mut self, id: u64) {
        if self.peers.remove(&id).is_some() {
            if self.holder == Some(id) {
                self.holder = None;
                self.quoted = false;
            }
            self.rev += 1;
        }
    }
    pub fn act(&mut self, id: u64, seq: u64, op: Action) -> Reply {
        let Some(peer) = self.peers.get_mut(&id) else {
            return rejected("not_joined");
        };
        if seq != peer.next || seq == u64::MAX {
            return rejected("sequence");
        }
        peer.next += 1;
        let mut cost = None;
        let code = match op {
            Action::Poll => "snapshot",
            Action::Pilot { input } if !input.valid() => "input_range",
            Action::Pilot { .. } if self.holder == Some(id) => "at_terminal",
            Action::Pilot { input } => {
                if peer.pilot.is_none() {
                    match Pilot::load(&self.project_root) {
                        Ok(pilot) => peer.pilot = Some(pilot),
                        Err(e) => {
                            eprintln!("ship motion unavailable: {e}");
                            return Reply::Result {
                                seq,
                                code: "pilot_unavailable".into(),
                                cost: None,
                                state: self.snapshot(),
                            };
                        }
                    }
                }
                match peer
                    .pilot
                    .as_mut()
                    .expect("pilot loaded")
                    .advance(input, Instant::now())
                {
                    Ok(Some(pose)) => {
                        peer.pose = Some(pose);
                        self.rev += 1;
                        "pose"
                    }
                    Ok(None) => "rate_limited",
                    Err(e) => {
                        eprintln!("ship motion stopped: {e}");
                        peer.pilot = None;
                        if peer.pose.take().is_some() {
                            self.rev += 1;
                        }
                        "pilot_unavailable"
                    }
                }
            }
            Action::Leave => {
                self.disconnect(id);
                "left"
            }
            Action::Open | Action::OpenAtPanel if self.holder.is_some() => {
                if self.holder == Some(id) {
                    "already_open"
                } else {
                    "busy"
                }
            }
            Action::Open | Action::OpenAtPanel => {
                if matches!(op, Action::OpenAtPanel)
                    && !peer.pilot.as_mut().is_some_and(|p| p.use_terminal().unwrap_or(false)) {
                    return Reply::Result { seq, code: "out_of_reach".into(), cost: None, state: self.snapshot() };
                }
                if self.session.present_node(&self.open_node).is_err() {
                    return rejected("source_node");
                }
                self.holder = Some(id);
                self.quoted = false;
                self.rev += 1;
                "opened"
            }
            _ if self.holder != Some(id) => "not_holder",
            Action::Close => {
                if let Some(pilot)=peer.pilot.as_mut(){pilot.close_terminal();}
                self.holder = None;
                self.quoted = false;
                self.rev += 1;
                "closed"
            }
            Action::QuoteFlashlight { count } | Action::QuoteStock { count, .. } if !(1..=12).contains(&count) => "quantity",
            Action::QuoteFlashlight { .. } | Action::QuoteStock { .. } if self.quoted => "pending_confirmation",
            Action::QuoteFlashlight { count } | Action::QuoteStock { count, .. } => {
                let verb = if let Action::QuoteStock{slot,..} = op {
                    match self.session.item_command(slot) {
                        Ok(verb)=>verb,
                        Err(_)=>return Reply::Result{seq,code:"unknown_stock".into(),cost:None,state:self.snapshot()},
                    }
                } else { "buy flashlight" };
                let cmd = format!("{verb} {count}");
                let out = match self.session.dispatch(&cmd) {
                    Ok(x) => x,
                    Err(_) => return rejected("source_dispatch"),
                };
                self.rev += 1;
                if out["event"]["type"] == "quote" {
                    self.quoted = true;
                    cost = out["event"]["cost"]
                        .as_i64()
                        .and_then(|i| i32::try_from(i).ok());
                    "quoted"
                } else {
                    "source_refused"
                }
            }
            Action::Confirm if !self.quoted => "no_quote",
            Action::Confirm => {
                let out = match self.session.dispatch("confirm") {
                    Ok(x) => x,
                    Err(_) => return rejected("source_dispatch"),
                };
                self.quoted = false;
                self.rev += 1;
                if out["event"]["type"] == "itemsQueued" {
                    "items_queued"
                } else {
                    "source_refused"
                }
            }
        };
        Reply::Result {
            seq,
            code: code.into(),
            cost,
            state: self.snapshot(),
        }
    }
}
