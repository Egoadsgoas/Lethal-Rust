//! Single Terminal.TextChanged notification, and extraction of the last textAdded UTF-16 code units.
use crate::{Case, Catalogue, Response};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Editor {
    pub current: String,
    pub added: i32,
    pub modifying: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditEvent {
    pub input: String,
    pub max: Option<i32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditCase {
    pub start: Editor,
    pub events: Vec<EditEvent>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub screen: String,
    pub state: Editor,
    pub suffix: Option<String>,
    pub error: Option<String>,
}
pub fn input_suffix(screen: &str, added: i32) -> Result<String, &'static str> {
    let units: Vec<u16> = screen.encode_utf16().collect();
    let n = usize::try_from(added).map_err(|_| "range")?;
    let from = units.len().checked_sub(n).ok_or("range")?;
    String::from_utf16(&units[from..]).map_err(|_| "split-surrogate")
}
impl Editor {
    /// Caller already received newText from the UI; a second UI notification (if any) is a new event.
    pub fn changed(&mut self, new_text: &str, max: Option<i32>) -> String {
        if let Some(max) = max {
            if self.modifying {
                self.modifying = false;
            } else {
                self.added = self.added.wrapping_add(
                    (new_text.encode_utf16().count() as i32)
                        .wrapping_sub(self.current.encode_utf16().count() as i32),
                );
                if self.added < 0 {
                    self.added = 0;
                    return self.current.clone();
                }
                if self.added > max {
                    self.added = max;
                    return self.current.clone();
                }
                self.current = new_text.to_owned();
            }
        }
        new_text.to_owned()
    }
}
impl EditCase {
    pub fn replay(&self) -> Vec<Frame> {
        let mut state = self.start.clone();
        self.events
            .iter()
            .map(|e| {
                let screen = state.changed(&e.input, e.max);
                let parsed = input_suffix(&screen, state.added);
                Frame {
                    screen,
                    state: state.clone(),
                    suffix: parsed.clone().ok(),
                    error: parsed.err().map(str::to_owned),
                }
            })
            .collect()
    }
}
impl Catalogue {
    pub fn parse_screen(
        &self,
        c: &Case,
        screen: &str,
        added: i32,
    ) -> Result<Response, &'static str> {
        let mut c = c.clone();
        c.input = input_suffix(screen, added)?;
        Ok(self.parse(&c))
    }
}
