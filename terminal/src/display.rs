//! Original logical screen; not a replacement frontend or a TMP font renderer.
use crate::{arr, flag, opt, ptr, text, Fall};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug)]
pub struct DisplayGraph {
    pub nodes: HashMap<String, DisplayNode>,
    pub special: Vec<String>,
    pub items: Vec<Article>,
    pub moons: Vec<String>,
    pub serialized_catalogue_weather: Vec<Weather>,
    pub vehicles: Vec<Article>,
    pub enemy_names: Vec<String>,
    pub story_names: Vec<String>,
    pub serialized_credits: i32,
    pub serialized_dropship: i32,
}
#[derive(Clone, Debug)]
pub struct DisplayNode {
    pub text: String,
    pub clear: bool,
    pub max: i32,
    pub planet: i32,
    pub synced: i32,
    pub local_clip: Option<String>,
    pub image: Option<String>,
    pub video: Option<String>,
    pub image_persistent: Option<bool>,
    pub image_slow: bool,
    pub event: String,
    pub accept_anything: bool,
    pub options: Vec<Option<String>>,
}
fn integer(v: &Value) -> Fall<i32> {
    v.as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or("missing/invalid i32".into())
}
impl DisplayGraph {
    pub fn load(j: &Value) -> Fall<Self> {
        let c = &j["classes"];
        let t = arr(&c["Terminal"])?;
        let nl = arr(&c["TerminalNodesList"])?;
        if t.len() != 1 || nl.len() != 1 {
            return Err("ambiguous terminal/catalogue".into());
        }
        let mut nodes = HashMap::new();
        for n in arr(&c["TerminalNode"])? {
            let f = &n["fields"];
            let id = text(&n["id"])?;
            nodes.insert(
                id.clone(),
                DisplayNode {
                    text: text(&f["displayText"])?,
                    clear: flag(&f["clearPreviousText"])?,
                    max: integer(&f["maxCharactersToType"])?,
                    planet: integer(&f["displayPlanetInfo"])?,
                    synced: integer(&f["playSyncedClip"])?,
                    local_clip: opt(&f["playClip"])?,
                    image: opt(&f["displayTexture"])?,
                    video: opt(&f["displayVideo"])?,
                    image_slow: flag(&f["loadImageSlowly"])?,
                    image_persistent: if f["persistentImage"].is_null() {
                        None
                    } else {
                        Some(flag(&f["persistentImage"])?)
                    },
                    event: text(&f["terminalEvent"])?,
                    accept_anything: flag(&f["acceptAnything"])?,
                    options: arr(&f["terminalOptions"])?
                        .iter()
                        .map(|l| opt(&l["result"]))
                        .collect::<Fall<_>>()?,
                },
            );
        }
        let f = &t[0]["fields"];
        let items = arr(&c["Item"])?;
        let items = arr(&f["buyableItemsList"])?
            .iter()
            .map(|x| {
                let id = ptr(x)?;
                let row = items
                    .iter()
                    .find(|r| r["id"] == id)
                    .ok_or_else(|| format!("unresolved stock ID {id}"))?;
                let ir = &row["fields"];
                Ok(Article {
                    name: text(&ir["itemName"])?,
                    worth: integer(&ir["creditsWorth"])?,
                })
            })
            .collect::<Fall<_>>()?;
        let special = arr(&nl[0]["fields"]["specialNodes"])?
            .iter()
            .map(ptr)
            .collect::<Fall<Vec<_>>>()?;
        if special.len() < 14 || special.iter().any(|id| !nodes.contains_key(id)) {
            return Err("unresolved special node".into());
        }
        let moons = arr(&f["moonsCatalogueList"])?
            .iter()
            .map(ptr)
            .collect::<Fall<Vec<_>>>()?;
        let levels = arr(&c["SelectableLevel"])?;
        let serialized_catalogue_weather = moons
            .iter()
            .map(|id| {
                let level = levels
                    .iter()
                    .find(|r| r["id"] == *id)
                    .ok_or_else(|| format!("missing weather level {id}"))?;
                let prop = &level["fields"];
                let val = integer(&prop["currentWeather"])?;
                let kind = match val {
                    -1 => "None",
                    0 => "DustClouds",
                    1 => "Rainy",
                    2 => "Stormy",
                    3 => "Foggy",
                    4 => "Flooded",
                    5 => "Eclipsed",
                    _ => {
                        return Ok(Weather {
                            kind: val.to_string(),
                            demo_locked: flag(&prop["lockedForDemo"])?,
                        })
                    }
                };
                Ok(Weather {
                    kind: kind.into(),
                    demo_locked: flag(&prop["lockedForDemo"])?,
                })
            })
            .collect::<Fall<_>>()?;
        let node_rows = arr(&c["TerminalNode"])?;
        let names = |v: &Value| {
            arr(v)?
                .iter()
                .map(|handle| {
                    let id = ptr(handle)?;
                    let node = node_rows
                        .iter()
                        .find(|r| r["id"] == id)
                        .ok_or_else(|| format!("missing file node {id}"))?;
                    text(&node["fields"]["creatureName"])
                })
                .collect::<Fall<Vec<_>>>()
        };
        let vehicles = arr(&f["buyableVehicles"])?
            .iter()
            .map(|v| {
                Ok(Article {
                    name: text(&v["vehicleDisplayName"])?,
                    worth: integer(&v["creditsWorth"])?,
                })
            })
            .collect::<Fall<_>>()?;
        Ok(Self {
            nodes,
            special,
            items,
            moons,
            serialized_catalogue_weather,
            vehicles,
            enemy_names: names(&f["enemyFiles"])?,
            story_names: names(&f["logEntryFiles"])?,
            serialized_credits: integer(&f["groupCredits"])?,
            serialized_dropship: integer(&f["numberOfItemsInDropship"])?,
        })
    }
    /// Pure selection branch of BeginUsingTerminal, only after caller reads the actual
    /// saved flag and tracks use within the current session.
    pub fn entrance(&self, has_used: bool, used_session: bool) -> &str {
        &self.special[if !has_used {
            0
        } else if !used_session {
            1
        } else {
            13
        }]
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Article {
    pub name: String,
    pub worth: i32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Stock {
    pub articles: Vec<Article>,
    pub sales: Vec<i32>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Weather {
    pub kind: String,
    pub demo_locked: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Seen {
    pub ids: Vec<usize>,
    pub names: Vec<String>,
    pub new_ids: Vec<usize>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Stored {
    pub name: String,
    pub stored: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Context {
    pub catalogue_weather: Option<Vec<Weather>>,
    pub level_weather: Option<Vec<String>>,
    pub demo_display: Option<bool>,
    pub warranty: Option<bool>,
    pub scan_enemies: Option<Seen>,
    pub story_logs: Option<Seen>,
    /// Callers may pass graph.items as stock; sales and mod substitutions belong to the caller.
    pub items: Option<Stock>,
    pub vehicles: Option<Stock>,
    pub decor: Option<Vec<Article>>,
    pub storage: Option<Vec<Stored>>,
    /// Require caller-observed counts/value; no guessing scene traversal.
    pub scrap: Option<ScrapTotal>,
    pub on_route: Option<i32>,
    pub day: Option<String>,
    pub amount: Option<i32>,
    pub credits: Option<i32>,
    pub cost: Option<i32>,
    pub buying_rate: Option<f32>,
    pub in_ship_phase: Option<bool>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ScrapTotal {
    pub count: i32,
    pub worth: i32,
    pub landed: bool,
}
#[derive(Default, Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Screen {
    pub text: String,
    pub current: Option<String>,
    pub added: i32,
    pub modifying: bool,
    pub interactable: bool,
    pub persistent_image: Option<String>,
    pub image: Option<String>,
    pub video: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Render {
    pub text: String,
    pub withheld: Vec<String>,
    pub rolled_back: bool,
    pub effect_event: Option<String>,
    pub synced_clip: Option<i32>,
    pub local_clip: Option<String>,
    pub slow_image: bool,
    pub max_characters: i32,
    pub has_markup: bool,
}
fn list(db: &Seen, none: &str) -> Result<String, ()> {
    if db.ids.is_empty() {
        return Ok(none.into());
    }
    let mut s = String::new();
    for i in &db.ids {
        s.push('\n');
        s.push_str(db.names.get(*i).ok_or(())?);
        if db.new_ids.contains(i) {
            s.push_str(" (NEW)")
        }
    }
    Ok(s)
}
fn stock(db: &Stock, vehicles: bool) -> Result<String, ()> {
    if db.articles.is_empty() {
        return Ok("[No items in stock!]".into());
    }
    let mut s = String::new();
    for (i, a) in db.articles.iter().enumerate() {
        let sales = *db.sales.get(i).ok_or(())?;
        let price = a.worth as f32 * (sales as f32 / 100f32);
        s.push_str(&format!("\n* {}  //  Price: $", a.name));
        if vehicles {
            s.push_str(&price.to_string())
        } else {
            s.push_str(&(price as i32).to_string())
        }
        if sales != 100 {
            s.push_str(&format!("   ({}% OFF!)", 100i32.wrapping_sub(sales)))
        }
    }
    Ok(s)
}
fn compose(previous: &str, n: &DisplayNode) -> Result<String, String> {
    if n.clear {
        return Ok(format!("\n\n\n{}", n.text));
    }
    let t = format!("\n\n{previous}\n\n{}", n.text);
    let u: Vec<u16> = t.encode_utf16().collect();
    if u.len() <= 250 {
        return Ok(t);
    }
    String::from_utf16(&u[u.len() - 250..]).map_err(|_| "history-splits-surrogate".into())
}
fn post(
    mut s: String,
    n: &DisplayNode,
    c: &Context,
    persistent: bool,
    wh: &mut Vec<String>,
) -> Result<String, ()> {
    // Per-token replacement order follows TextPostProcess; later tokens may be
    // introduced by earlier replacements if a local resource contains them.
    macro_rules! fallback {
        ($token:expr,$v:expr) => {
            if s.contains($token) {
                let value: Option<String> = $v;
                if let Some(v) = value {
                    s = s.replace($token, &v)
                } else {
                    wh.push($token.to_string())
                }
            }
        };
    }
    const P: &str = "[planetTime]";
    if s.contains(P) {
        match (&c.catalogue_weather, c.demo_display) {
            (Some(m), Some(d)) => {
                let count = s.matches(P).count();
                for w in m.iter().take(count) {
                    let weather = if d && w.demo_locked {
                        "(Locked)".into()
                    } else if w.kind == "None" {
                        String::new()
                    } else {
                        format!("({})", w.kind)
                    };
                    s = s.replacen(P, &weather, 1);
                }
            }
            _ => wh.push(P.into()),
        }
    }
    if n.planet != -1 && s.contains("[currentPlanetTime]") {
        match &c.level_weather {
            Some(m) => {
                if let Ok(i) = usize::try_from(n.planet) {
                    if let Some(w) = m.get(i) {
                        s = s.replace(
                            "[currentPlanetTime]",
                            &if w == "None" {
                                "mild weather".into()
                            } else {
                                w.to_lowercase()
                            },
                        );
                    }
                }
            }
            None => wh.push("[currentPlanetTime]".into()),
        }
    }
    fallback!(
        "[warranty]",
        c.warranty.map(|x| if x {
            "You have a free warranty!".to_owned()
        } else {
            String::new()
        })
    );
    if s.contains("[currentScannedEnemiesList]") {
        fallback!(
            "[currentScannedEnemiesList]",
            c.scan_enemies
                .as_ref()
                .map(|x| list(x, "No data collected on wildlife. Scans are required."))
                .transpose()?
        );
    }
    if s.contains("[buyableItemsList]") {
        fallback!(
            "[buyableItemsList]",
            c.items.as_ref().map(|x| stock(x, false)).transpose()?
        );
    }
    if s.contains("[buyableVehiclesList]") {
        fallback!(
            "[buyableVehiclesList]",
            c.vehicles.as_ref().map(|x| stock(x, true)).transpose()?
        );
    }
    if s.contains("[currentUnlockedLogsList]") {
        fallback!(
            "[currentUnlockedLogsList]",
            c.story_logs
                .as_ref()
                .map(|x| list(x, "[ALL DATA HAS BEEN CORRUPTED OR OVERWRITTEN]"))
                .transpose()?
        );
    }
    fallback!(
        "[unlockablesSelectionList]",
        c.decor.as_ref().map(|d| if d.is_empty() {
            "[No items available]".into()
        } else {
            d.iter()
                .map(|x| format!("\n{}  //  Price: ${}", x.name, x.worth))
                .collect()
        })
    );
    fallback!(
        "[storedUnlockablesList]",
        c.storage.as_ref().map(|d| {
            let p: String = d
                .iter()
                .filter(|x| x.stored)
                .map(|x| format!("\n{}", x.name))
                .collect();
            if p.is_empty() {
                "[No items stored. While moving an object with B, press X to store it.]".into()
            } else {
                p
            }
        })
    );
    fallback!(
        "[scanForItems]",
        c.scrap.as_ref().map(|x| if x.landed {
            format!(
                "There are {} objects outside the ship, totalling at an approximate value of ${}.",
                x.count, x.worth
            )
        } else {
            format!(
                "There are {} objects in the ship, totalling at ${}.",
                x.count, x.worth
            )
        })
    );
    fallback!(
        "[numberOfItemsOnRoute]",
        c.on_route.map(|x| if x > 0 {
            format!("{x} purchased items on route.")
        } else {
            String::new()
        })
    );
    fallback!("[currentDay]", c.day.clone());
    fallback!("[variableAmount]", c.amount.map(|x| x.to_string()));
    fallback!("[playerCredits]", c.credits.map(|x| format!("${x}")));
    fallback!("[totalCost]", c.cost.map(|x| format!("${x}")));
    fallback!(
        "[companyBuyingPercent]",
        c.buying_rate
            .map(|x| format!("{}%", (x * 100.0).round_ties_even() as i32))
    );
    if persistent {
        s = "\n".repeat(20) + &s;
    }
    Ok(s)
}
impl Screen {
    pub fn load(&mut self, db: &DisplayGraph, c: &Context, id: &str) -> Fall<Render> {
        let n = db.nodes.get(id).ok_or("unknown terminal node")?;
        self.load_node(n, c, id)
    }
    pub fn load_node(&mut self, n: &DisplayNode, c: &Context, id: &str) -> Fall<Render> {
        let base = compose(&self.text, n)?;
        let mut out = Render::default();
        out.text = match post(
            base.clone(),
            n,
            c,
            self.persistent_image.is_some(),
            &mut out.withheld,
        ) {
            Ok(s) => s,
            Err(_) => {
                out.rolled_back = true;
                out.withheld.clear();
                base
            }
        };
        out.max_characters = n.max;
        if !n.event.trim().is_empty() {
            out.effect_event = Some(n.event.clone())
        }
        if n.synced != -1 {
            out.synced_clip = Some(n.synced)
        } else {
            out.local_clip = n.local_clip.clone();
        }
        out.has_markup = out.text.contains('<');
        self.text = out.text.clone();
        self.modifying = true;
        self.added = 0;
        self.interactable = true;
        // LoadTerminalImage is after formatting; persistent state applies to the next load.
        if let Some(video) = &n.video {
            self.video = Some(video.clone());
            self.image = None;
            self.persistent_image = None;
            out.slow_image = n.image_slow;
        } else {
            self.video = None;
            if let Some(im) = &n.image {
                self.image = Some(im.clone());
                match n.image_persistent {
                    None => {
                        out.withheld.push("image-persistent-field".into());
                    }
                    Some(true) => match (
                        c.in_ship_phase,
                        self.persistent_image.as_deref() == Some(im),
                    ) {
                        (Some(true), _) | (_, true) => {
                            self.image = None;
                            self.persistent_image = None;
                        }
                        (Some(false), false) => self.persistent_image = Some(im.clone()),
                        (None, false) => out.withheld.push("ship-phase-for-image".into()),
                    },
                    Some(false) => {}
                }
                out.slow_image = n.image_slow && self.image.is_some();
            } else if self.persistent_image.is_none() {
                self.image = None;
            }
        }
        self.current = Some(id.into());
        Ok(out)
    }
}
