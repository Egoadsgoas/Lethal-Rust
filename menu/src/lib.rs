pub mod draw;
pub mod native;
pub mod hud_sprite;
pub mod hud_tmp;
pub mod visor_hud;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
type F<T> = Result<T, String>;
fn fail<X: std::fmt::Display>(e: X) -> String {
    e.to_string()
}
fn read(path: &Path) -> F<Value> {
    serde_json::from_slice(&std::fs::read(path).map_err(fail)?).map_err(fail)
}
fn string<'a>(x: &'a Value, k: &str) -> F<&'a str> {
    x[k].as_str()
        .ok_or_else(|| format!("missing text field {k}"))
}
fn vec<'a>(x: &'a Value, k: &str) -> F<&'a Vec<Value>> {
    x[k].as_array().ok_or_else(|| format!("missing array {k}"))
}
fn indexed(x: &Value, k: &str) -> F<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    for row in vec(x, k)? {
        let id = string(row, "id")?;
        if m.insert(id.into(), row.clone()).is_some() {
            return Err(format!("duplicate UI binding {id}"));
        }
    }
    Ok(m)
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layer {
    Main,
    Pause,
}
impl Layer {
    fn key(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Pause => "pause",
        }
    }
    fn file(self) -> &'static str {
        match self {
            Self::Main => "level2",
            Self::Pause => "level3",
        }
    }
}
struct Scene {
    objects: BTreeMap<String, Value>,
    components: BTreeMap<String, Value>,
    transforms: BTreeMap<String, Value>,
    parents: BTreeMap<String, String>,
    pose: BTreeMap<String, String>,
}
impl Scene {
    fn load(raw: &Value) -> F<Self> {
        let objects = indexed(raw, "game_objects")?;
        let components = indexed(raw, "components")?;
        let transforms = indexed(raw, "transforms")?;
        let mut parents = BTreeMap::new();
        let mut pose = BTreeMap::new();
        for (id, m) in &transforms {
            let obj = string(&m["m_GameObject"], "ref")?;
            if !objects.contains_key(obj) {
                return Err("UI transform has no source owner".into());
            }
            pose.insert(obj.into(), id.clone());
            if let Some(p) = m["m_Father"]["ref"].as_str() {
                let parent = transforms.get(p).ok_or("UI parent transform is missing")?;
                parents.insert(
                    obj.into(),
                    string(&parent["m_GameObject"], "ref")?.to_owned(),
                );
            }
        }
        for r in components.values() {
            if !objects.contains_key(string(r, "game_object")?) {
                return Err("UI component has no source owner".into());
            }
        }
        Ok(Self {
            objects,
            components,
            transforms,
            parents,
            pose,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub look_sensitivity: i32,
    pub gamma_setting: f32,
    pub master_volume: f32,
    pub framerate_cap_index: i32,
    pub full_screen_type: i32,
    pub invert_y_axis: bool,
    pub spider_safe_mode: bool,
    pub terrain_grass_distance: i32,
    pub advanced_light_mode: bool,
    pub motion_blur: i32,
    pub pixel_res: i32,
    pub toggle_sprint: bool,
    pub head_bobbing: bool,
}
pub struct UiAssets {
    main: Scene,
    ship: Scene,
    contract: Value,
    clean: Settings,
    reset: Settings,
}
impl UiAssets {
    pub fn load(menu: &Path) -> F<Arc<Self>> {
        let data = read(&menu.join("private/original-ui.json"))?;
        let rules = read(&menu.join("private/renderer-contract.json"))?;
        if data["schema"] != 1 || rules["schema"] != 1 {
            return Err("unsupported private UI contract".into());
        }
        let main = Scene::load(&data["scenes"]["level2"])?;
        let ship = Scene::load(&data["scenes"]["level3"])?;
        let clean = serde_json::from_value(rules["settings"]["clean"].clone()).map_err(fail)?;
        let reset = serde_json::from_value(rules["settings"]["reset"].clone()).map_err(fail)?;
        let this = Arc::new(Self {
            main,
            ship,
            contract: rules,
            clean,
            reset,
        });
        for layer in [Layer::Main, Layer::Pause] {
            let sc = this.scene(layer);
            let scope = &this.contract["ui"][layer.key()];
            for v in scope["panels"]
                .as_object()
                .ok_or("missing source panels")?
                .values()
            {
                if !v.as_str().is_some_and(|id| sc.objects.contains_key(id)) {
                    return Err("unbound original panel".into());
                }
            }
            for v in scope["buttons"]
                .as_object()
                .ok_or("missing source buttons")?
                .values()
            {
                if !v
                    .as_str()
                    .and_then(|id| sc.components.get(id))
                    .is_some_and(|r| r["type"] == "Button")
                {
                    return Err("unbound original physical button".into());
                }
            }
        }
        Ok(this)
    }
    fn scene(&self, l: Layer) -> &Scene {
        match l {
            Layer::Main => &self.main,
            Layer::Pause => &self.ship,
        }
    }
    pub fn contract(&self) -> &Value {
        &self.contract
    }
    pub fn component(&self, l: Layer, id: &str) -> Option<&Value> {
        self.scene(l).components.get(id)
    }
    pub fn object(&self, l: Layer, id: &str) -> Option<&Value> {
        self.scene(l).objects.get(id)
    }
    pub fn text(&self, l: Layer, id: &str) -> Option<&str> {
        self.component(l, id)
            .filter(|x| x["type"] == "TextMeshProUGUI")?["fields"]["m_text"]
            .as_str()
    }
    pub fn authored_rect(&self, l: Layer, id: &str) -> Option<&Value> {
        let sc = self.scene(l);
        sc.transforms
            .get(sc.pose.get(id)?)
            .filter(|r| r["type"] == "RectTransform")
    }
    pub fn menu(self: &Arc<Self>, layer: Layer) -> Menu {
        Menu {
            a: self.clone(),
            layer,
            applied: self.clean,
            draft: self.clean,
            dirty: false,
            active: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Unity profile/game-setting synchronization boundary; Rust UI state has already updated.
    PreviewPending,
    PersistSettings,
    ReapplyCommittedSettings,
    OpenSourceHostDialog,
    HostNameRequired,
    LocalHostRequest {
        name: String,
    },
    OpenControls,
    CancelRebindSession,
    ReturnToMainMenu,
    QuitRequested,
    CursorReleased,
    CursorLocked,
}
pub struct Menu {
    a: Arc<UiAssets>,
    pub layer: Layer,
    pub applied: Settings,
    pub draft: Settings,
    pub dirty: bool,
    active: BTreeMap<String, bool>,
}
impl Menu {
    fn p(&self, key: &str) -> F<String> {
        Ok(string(&self.a.contract["ui"][self.layer.key()]["panels"], key)?.into())
    }
    fn show(&mut self, key: &str, on: bool) -> F<()> {
        let id = self.p(key)?;
        self.active.insert(id, on);
        Ok(())
    }
    fn authored_or_override(&self, id: &str) -> F<bool> {
        if let Some(&v) = self.active.get(id) {
            return Ok(v);
        }
        self.a
            .object(self.layer, id)
            .and_then(|r| r["active"].as_bool())
            .ok_or_else(|| format!("unresolved source UI owner {id}"))
    }
    pub fn active_self(&self, id: &str) -> F<bool> {
        self.authored_or_override(id)
    }
    pub fn active(&self, id: &str) -> F<bool> {
        let mut node = Some(id);
        let parents = &self.a.scene(self.layer).parents;
        for _ in 0..64 {
            let Some(x) = node else { return Ok(true) };
            if !self.authored_or_override(x)? {
                return Ok(false);
            }
            node = parents.get(x).map(String::as_str);
        }
        Err("invalid original UI ancestry depth".into())
    }
    pub fn back_caption(&self) -> &'static str {
        if self.dirty {
            "DISCARD"
        } else {
            "BACK"
        }
    }
    fn discard(&mut self) {
        self.draft = self.applied;
        self.dirty = false;
    }
    fn apply(&mut self) {
        self.applied = self.draft;
        self.dirty = false;
    }
    fn reset(&mut self) {
        self.applied = self.a.reset;
        self.draft = self.a.reset;
        self.dirty = false;
    }
    pub fn open_pause(&mut self) -> F<Vec<Effect>> {
        if self.layer != Layer::Pause {
            return Err("quick menu only belongs to the source gameplay canvas".into());
        }
        self.show("root", true)?;
        Ok(vec![Effect::CursorReleased])
    }
    pub fn close_pause(&mut self) -> F<Vec<Effect>> {
        if self.layer != Layer::Pause {
            return Err("quick menu only belongs to the source gameplay canvas".into());
        }
        let reapply = self.authored_or_override(&self.p("settings")?)?;
        let mut events = Vec::new();
        if reapply {
            self.discard();
            events.push(Effect::ReapplyCommittedSettings);
        }
        self.show("leaveConfirm", false)?;
        self.show("settings", false)?;
        self.show("home", true)?;
        self.show("root", false)?;
        events.push(Effect::CursorLocked);
        Ok(events)
    }
    pub fn confirm_changes_dialog(&mut self, visible: bool) -> F<()> {
        self.show("confirm", visible)?;
        self.show("keybinds", !visible)
    }
    pub fn press(&mut self, id: &str, host_name: Option<&str>) -> F<Vec<Effect>> {
        let comp = self
            .a
            .component(self.layer, id)
            .ok_or("unresolved original button")?;
        if comp["type"] != "Button" || !self.active(string(comp, "game_object")?)? {
            return Err("original button view is not active".into());
        }
        let scope = &self.a.contract["ui"][self.layer.key()]["buttons"];
        let action = scope
            .as_object()
            .and_then(|x| x.iter().find(|(_, v)| v.as_str() == Some(id)))
            .map(|(k, _)| k.clone())
            .ok_or("original button is not implemented by this slice")?;
        let mut out = Vec::new();
        match action.as_str() {
            "settings" => {
                self.show("settings", true)?;
                self.show("home", false)?;
            }
            "settingsBack" => {
                self.discard();
                self.show("settings", false)?;
                self.show("home", true)?;
                out.push(Effect::ReapplyCommittedSettings);
            }
            "settingsSave" => {
                self.apply();
                out.extend([Effect::PersistSettings, Effect::ReapplyCommittedSettings]);
            }
            "settingsReset" => {
                self.reset();
                out.extend([Effect::PersistSettings, Effect::ReapplyCommittedSettings]);
            }
            "keybinds" => {
                self.show("keybinds", true)?;
                out.push(Effect::OpenControls);
            }
            "keybindsBack" => {
                self.show("keybinds", false)?;
                out.push(Effect::CancelRebindSession);
            }
            "confirmDiscard" => {
                self.discard();
                self.show("confirm", false)?;
                out.push(Effect::ReapplyCommittedSettings);
            }
            "confirmSave" => {
                self.apply();
                self.show("confirm", false)?;
                out.extend([Effect::PersistSettings, Effect::ReapplyCommittedSettings]);
            }
            "credits" => {
                self.show("credits", true)?;
                self.show("home", false)?;
            }
            "creditsBack" => {
                self.show("credits", false)?;
                self.show("home", true)?;
            }
            "host" => {
                self.show("host", true)?;
                out.push(Effect::OpenSourceHostDialog);
            }
            "hostBack" => {
                self.show("host", false)?;
                self.show("home", true)?;
            }
            "hostConfirm" => {
                let text = host_name.unwrap_or_default();
                if text.is_empty() {
                    out.push(Effect::HostNameRequired);
                } else {
                    self.show("host", false)?;
                    // Unity string limit is 40 UTF-16 code units; the Rust client emits a valid Unicode
                    // boundary instead of creating orphan surrogates.
                    let mut units = 0;
                    let name = text
                        .chars()
                        .take_while(|c| {
                            units += c.len_utf16();
                            units <= 40
                        })
                        .collect();
                    out.push(Effect::LocalHostRequest { name });
                }
            }
            "exit" => out.push(Effect::QuitRequested),
            "resume" => return self.close_pause(),
            _ => return Err("unhandled source button binding".into()),
        }
        Ok(out)
    }
    /// The original marks the pending change even if the new supported value equals the existing one.
    /// Native Unity resources are not touched: renderer adapters can consume preview requests.
    pub fn set(&mut self, id: &str, value: i32) -> F<Vec<Effect>> {
        let rows = vec(&self.a.contract["settings"], "controls")?;
        let c = rows
            .iter()
            .find(|r| r["scene"] == self.layer.file() && r["id"] == id)
            .ok_or("unknown source setting control")?;
        let owner = string(
            self.a
                .component(self.layer, id)
                .ok_or("unresolved setting component")?,
            "game_object",
        )?;
        if !self.active(owner)? {
            return Err("source setting view is not active".into());
        }
        match c["kind"].as_str() {
            Some("Slider") => {
                let limits = &c["values"];
                if (value as f64) < limits["min"].as_f64().ok_or("source slider min")?
                    || (value as f64) > limits["max"].as_f64().ok_or("source slider max")?
                {
                    return Err("outside original slider bounds".into());
                }
            }
            Some("TMP_Dropdown") => {
                if value < 0 || value as usize >= vec(&c["values"], "options")?.len() {
                    return Err("outside original choice list".into());
                }
            }
            Some("Button") => {}
            _ => return Err("unknown original control type".into()),
        }
        match c["setting"].as_str() {
            Some("LookSens") => self.draft.look_sensitivity = value,
            Some("Gamma") => self.draft.gamma_setting = (value as f32 * 0.05).clamp(-0.85, 2.0),
            Some("MasterVolume") => self.draft.master_volume = value as f32 / 100.,
            Some("FramerateCap") => self.draft.framerate_cap_index = value,
            Some("FullscreenType") => self.draft.full_screen_type = value,
            Some("InvertYAxis") => self.draft.invert_y_axis = !self.draft.invert_y_axis,
            Some("SpiderSafeMode") => self.draft.spider_safe_mode = !self.draft.spider_safe_mode,
            Some("TerrainGrass") => self.draft.terrain_grass_distance = value,
            Some("AdvancedLighting") => {
                self.draft.advanced_light_mode = !self.draft.advanced_light_mode
            }
            Some("MotionBlur") => self.draft.motion_blur = value,
            Some("PixelRes") => self.draft.pixel_res = value,
            Some("ToggleSprint") => self.draft.toggle_sprint = !self.draft.toggle_sprint,
            Some("HeadBobbing") => self.draft.head_bobbing = !self.draft.head_bobbing,
            _ => return Err("unsupported native setting side effect".into()),
        }
        self.dirty = true;
        Ok(vec![Effect::PreviewPending])
    }
    /// Render-facing state and source IDs. UI uses authored rects/fonts via UiAssets.
    pub fn state(&self) -> F<Value> {
        let sc = &self.a.contract["ui"][self.layer.key()];
        let mut panels = serde_json::Map::new();
        for (k, v) in sc["panels"].as_object().ok_or("source panels")? {
            let id = v.as_str().ok_or("source id expected")?;
            panels.insert(
                k.clone(),
                json!({"source":id,"activeSelf":self.active_self(id)?,"visible":self.active(id)?}),
            );
        }
        Ok(
            json!({"layer":self.layer.key(),"panels":panels,"buttonIds":sc["buttons"],"textIds":sc["texts"],"backCaption":self.back_caption(),"dirty":self.dirty}),
        )
    }
}
pub fn weight_label(carry_weight: f32) -> F<String> {
    if !carry_weight.is_finite() {
        return Err("nonfinite original HUD weight".into());
    }
    let pounds = ((carry_weight - 1.).clamp(0., 100.) * 105.).round_ties_even() as i32;
    Ok(format!("{pounds} lb"))
}
pub fn clock_label(time: f32, hours: f32, newline: bool) -> F<String> {
    if !time.is_finite()
        || !(0.0..=1.0).contains(&time)
        || !hours.is_finite()
        || hours <= 0.
        || hours > 24.
    {
        return Err("outside original normalized clock domain".into());
    }
    let minutes = (time * (60. * hours)) as i32 + 360;
    let absolute = minutes / 60;
    let sep = if newline { "\n" } else { " " };
    if absolute >= 24 {
        return Ok(format!("12:00 {sep} AM"));
    }
    let display = if absolute > 12 {
        absolute % 12
    } else {
        absolute
    };
    Ok(format!(
        "{}:{:02}{sep}{}",
        display,
        minutes % 60,
        if absolute < 12 { "AM" } else { "PM" }
    ))
}
pub fn quota_labels(
    numerator: i32,
    denominator: i32,
    previous_denominator: &str,
) -> (String, String) {
    (
        numerator.to_string(),
        if denominator == -1 {
            previous_denominator.to_owned()
        } else {
            denominator.to_string()
        },
    )
}
