//! Terminal command decoding; no original asset contents are compiled into this crate.
pub mod display;
pub mod localized;
pub mod edit;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Key {
    pub id: String,
    pub word: String,
    pub verb: bool,
    pub access: bool,
    pub special: Option<String>,
    pub default: Option<String>,
    pub nouns: Vec<(String, String)>,
}
#[derive(Debug)]
pub struct Node {
    pub overrides: bool,
    pub options: Vec<(String, String)>,
}
#[derive(Debug)]
pub struct Catalogue {
    pub ordered: Vec<Key>,
    pub active_len: usize,
    pub keys: HashMap<String, usize>,
    pub nodes: HashMap<String, Node>,
    pub special: Vec<String>,
}
type Fall<T> = Result<T, String>;
fn text(x: &Value) -> Fall<String> {
    x.as_str().map(str::to_owned).ok_or("missing string".into())
}
fn arr(x: &Value) -> Fall<&Vec<Value>> {
    x.as_array().ok_or("missing array".into())
}
fn ptr(x: &Value) -> Fall<String> {
    text(&x["ref"])
}
fn opt(x: &Value) -> Fall<Option<String>> {
    if x.is_null() {
        Ok(None)
    } else {
        ptr(x).map(Some)
    }
}
fn flag(x: &Value) -> Fall<bool> {
    match x.as_i64() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => x.as_bool().ok_or("missing/invalid boolean".into()),
    }
}
fn links(x: &Value) -> Fall<Vec<(String, String)>> {
    arr(x)?
        .iter()
        .map(|r| Ok((ptr(&r["noun"])?, ptr(&r["result"])?)))
        .collect()
}
impl Catalogue {
    pub fn load(j: &Value) -> Fall<Self> {
        let c = &j["classes"];
        let lists = arr(&c["TerminalNodesList"])?;
        if lists.len() != 1 {
            return Err("ambiguous original TerminalNodesList".into());
        }
        let mut nodes = HashMap::new();
        for n in arr(&c["TerminalNode"])? {
            let f = &n["fields"];
            nodes.insert(
                text(&n["id"])?,
                Node {
                    overrides: flag(&f["overrideOptions"])?,
                    options: if flag(&f["overrideOptions"])? {
                        links(&f["terminalOptions"])?
                    } else {
                        Vec::new()
                    },
                },
            );
        }
        let raw = arr(&c["TerminalKeyword"])?;
        let mut ordered = Vec::new();
        let mut keys = HashMap::new();
        let list = &lists[0]["fields"];
        let mut ids = arr(&list["allKeywords"])?
            .iter()
            .map(ptr)
            .collect::<Fall<Vec<_>>>()?;
        let active_len = ids.len();
        for k in raw {
            let id = text(&k["id"])?;
            if !ids.contains(&id) {
                ids.push(id)
            }
        }
        for id in ids {
            let k = raw
                .iter()
                .find(|k| k["id"] == id)
                .ok_or_else(|| format!("missing {id}"))?;
            let f = &k["fields"];
            keys.insert(id.clone(), ordered.len());
            ordered.push(Key {
                id,
                word: text(&f["word"])?,
                verb: flag(&f["isVerb"])?,
                access: flag(&f["accessTerminalObjects"])?,
                special: opt(&f["specialKeywordResult"])?,
                default: opt(&f["defaultVerb"])?,
                nouns: links(&f["compatibleNouns"])?,
            });
        }
        let special = arr(&list["specialNodes"])?
            .iter()
            .map(ptr)
            .collect::<Fall<Vec<_>>>()?;
        if special.len() < 24 || special.iter().any(|id| !nodes.contains_key(id)) {
            return Err("missing original special node".into());
        }
        for k in &ordered {
            if k.special.as_ref().is_some_and(|id| !nodes.contains_key(id))
                || k.default.as_ref().is_some_and(|id| !keys.contains_key(id))
            {
                return Err(format!("unresolved {}", k.id));
            }
        }
        for (k, r) in ordered
            .iter()
            .flat_map(|x| &x.nouns)
            .chain(nodes.values().flat_map(|x| &x.options))
        {
            if !keys.contains_key(k) || !nodes.contains_key(r) {
                return Err(format!("unresolved link {k} -> {r}"));
            }
        }
        Ok(Self {
            ordered,
            active_len,
            keys,
            nodes,
            special,
        })
    }
}
#[derive(Clone, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Case {
    pub input: String,
    pub current: Option<String>,
    pub amount: i32,
    pub names: Vec<String>,
    pub non_players: Vec<usize>,
    pub selected: usize,
    pub translator: bool,
    pub elapsed: f32,
    pub server: bool,
}
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Response {
    pub node: Option<String>,
    pub amount: i32,
    pub broadcast: bool,
    pub effects: Vec<String>,
    pub error: Option<String>,
}
fn punctuation(b: u8) -> bool {
    matches!(
        b,
        b'!' | b'"'
            | b'#'
            | b'%'
            | b'&'
            | b'\''
            | b'('
            | b')'
            | b'*'
            | b','
            | b'-'
            | b'.'
            | b'/'
            | b':'
            | b';'
            | b'?'
            | b'@'
            | b'['
            | b'\\'
            | b']'
            | b'_'
            | b'{'
            | b'}'
    )
}
fn supported(c: char) -> bool {
    matches!(c,'\t'|'\r'|'\n'|' '..='~'|'А'..='я'|'Ё'|'ё'|'«'|'»'|'—'|'–'|'…'|'№')
}
fn strip(c: char) -> bool {
    (c.is_ascii() && punctuation(c as u8)) || matches!(c, '«' | '»' | '—' | '–' | '…')
}
fn prefix(s: &str, n: usize) -> &str {
    &s[..s.char_indices().nth(n).map_or(s.len(), |(i, _)| i)]
}
fn word<'a>(all: &'a [Key], t: &str, have_verb: bool) -> Option<&'a Key> {
    let n = t.chars().count();
    if n < 2 {
        return None;
    }
    let three = prefix(t, 3);
    let mut candidate = None;
    for k in all.iter().filter(|k| !k.verb || !have_verb) {
        if k.word == t {
            return Some(k);
        }
        if candidate.is_none() && n > 2 && k.word.starts_with(three) {
            candidate = Some(k)
        }
    }
    candidate
}
fn radar(t: &str, names: &[String]) -> Option<usize> {
    if t.chars().count() < 3 {
        return None;
    }
    let three = prefix(t, 3);
    names
        .iter()
        .position(|x| x.to_lowercase() == t)
        .or_else(|| {
            names
                .iter()
                .position(|x| x.to_lowercase().starts_with(three))
        })
}
impl Catalogue {
    /// Plugin fallback is reserved for a completely unknown command. A recognized
    /// verb can also yield ParserError1 when its noun is missing or misspelled.
    pub fn unknown_command(&self, case: &Case) -> bool {
        if case.current.as_ref().is_some_and(|id| {
            self.nodes.get(id).is_none_or(|node| node.overrides)
        }) {
            return false;
        }
        let response = self.parse(case);
        if response.error.is_some() || response.broadcast || !response.effects.is_empty()
            || response.node.as_ref() != self.special.get(10)
        {
            return false;
        }
        let normalized: String = case.input.chars().filter(|c| !strip(*c))
            .flat_map(char::to_lowercase).collect();
        let all = &self.ordered[..self.active_len];
        normalized.chars().any(char::is_alphabetic)
            && normalized.split_whitespace().all(|token| word(all, token, false).is_none())
    }

    pub fn parse(&self, c: &Case) -> Response {
        let mut out = Response {
            node: None,
            amount: c.amount,
            broadcast: false,
            effects: Vec::new(),
            error: None,
        };
        let special = |out: &mut Response, i: usize| out.node = Some(self.special[i].clone());
        // Explicitly supported alphabet and Russian punctuation. Other scripts/combining sequences require a separately verified CLR culture layer.
        if !c
            .input
            .chars()
            .chain(c.names.iter().flat_map(|s| s.chars()))
            .all(supported)
        {
            out.error = Some("unsupported-culture".into());
            return out;
        }
        let s: String = c
            .input
            .chars()
            .filter(|c| !strip(*c))
            .flat_map(char::to_lowercase)
            .collect();
        let words: Vec<&str> = s.split(' ').filter(|x| !x.is_empty()).collect();
        if let Some(id) = &c.current {
            let Some(n) = self.nodes.get(id) else {
                out.error = Some("unknown-node".into());
                return out;
            };
            if n.overrides {
                for w in &words {
                    for (k, dest) in &n.options {
                        if self.ordered[self.keys[k]].word.starts_with(prefix(w, 1)) {
                            out.node = Some(dest.clone());
                            return out;
                        }
                    }
                }
                return out;
            }
        }
        if words.len() > 1 {
            let t = words[0];
            if matches!(t, "switch" | "flash" | "ping") {
                let mut idx = radar(words[1], &c.names);
                if t == "flash" && idx.is_none() {
                    if c.selected >= c.names.len() {
                        out.error = Some("range".into());
                        return out;
                    }
                    if c.non_players.contains(&c.selected) {
                        idx = Some(c.selected)
                    }
                }
                if let Some(i) = idx {
                    out.effects.push(format!("{t}:{i}"));
                    special(
                        &mut out,
                        match t {
                            "switch" => 20,
                            "flash" => 23,
                            _ => 21,
                        },
                    );
                    return out;
                }
            } else if t == "transmit" && c.translator && c.elapsed > 8.0 {
                let tail = &s[8..];
                if !tail.is_empty() {
                    if !c.server {
                        out.effects.push("translator-clock".into())
                    }
                    out.effects.push(format!("transmit:{}", prefix(tail, 10)));
                    special(&mut out, 22);
                    return out;
                }
            }
        }
        if let Some(k) = self.ordered[..self.active_len].iter().find(|k| k.word == s) {
            if k.access {
                out.effects
                    .extend([format!("code:{}", k.word), "broadcast-fx".into()]);
                return out;
            }
            if k.special.is_some() {
                out.node = k.special.clone();
                return out;
            }
        }
        if let Some(start) = s.bytes().position(|x| x.is_ascii_digit()) {
            let digits = &s[start..];
            let len = digits.bytes().take_while(|x| x.is_ascii_digit()).count();
            match digits[..len].parse::<i32>() {
                Ok(v) => out.amount = v.clamp(0, 10),
                Err(_) => {
                    out.error = Some("overflow".into());
                    return out;
                }
            }
        } else {
            out.amount = 1
        }
        if words.len() > 5 {
            return out;
        }
        let (mut verb, mut noun) = (None, None);
        for t in words {
            if let Some(k) = word(&self.ordered[..self.active_len], t, verb.is_some()) {
                if k.verb {
                    verb = Some(k)
                } else if noun.is_none() {
                    noun = Some(k);
                    if k.access {
                        out.broadcast = true;
                        out.effects.push(format!("code:{}", k.word));
                    }
                } else {
                    continue;
                }
                if !out.broadcast && noun.is_some() && verb.is_some() {
                    break;
                }
            }
        }
        if out.broadcast {
            out.effects.push("broadcast-fx".into());
            special(&mut out, 19);
            return out;
        }
        let Some(n) = noun else {
            special(&mut out, 10);
            return out;
        };
        let Some(v) = verb.or_else(|| n.default.as_ref().map(|id| &self.ordered[self.keys[id]]))
        else {
            special(&mut out, 11);
            return out;
        };
        if let Some((_, r)) = v.nouns.iter().find(|(k, _)| *k == n.id) {
            out.node = Some(r.clone())
        } else {
            special(&mut out, 12)
        }
        out
    }
}
