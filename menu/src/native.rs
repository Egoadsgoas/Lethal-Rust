//! Native personal settings; files are intentionally separate from Unity/Steam settings.
use crate::{Layer, UiAssets};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::Arc,
};
pub const PRESETS: [&str; 9] = [
    "Картофель",
    "Очень низкие",
    "Низкие",
    "Баланс",
    "Высокие",
    "Ультра",
    "Оригинальный стиль",
    "Улучшенная графика",
    "Свой",
];
const PRESETS_EN: [&str; PRESETS.len()] = [
    "Potato", "Very low", "Low", "Balanced", "High", "Ultra", "Classic", "Enhanced", "Custom",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum UiLanguage {
    En,
    Ru,
}

impl UiLanguage {
    fn system() -> Self {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // The low ten bits of a Windows LANGID identify its primary language.
            if unsafe { GetUserDefaultUILanguage() } & 0x03ff == 0x19 {
                return Self::Ru;
            }
        }
        Self::En
    }

    // Read the optional QA override on startup only. The draft stays editable.
    fn startup(self) -> Self {
        match std::env::var("LRE_LANGUAGE").as_deref() {
            Ok(s) if s.eq_ignore_ascii_case("ru") => Self::Ru,
            Ok(s) if s.eq_ignore_ascii_case("en") => Self::En,
            _ => self,
        }
    }

    fn toggle(self) -> Self {
        match self {
            Self::Ru => Self::En,
            Self::En => Self::Ru,
        }
    }

    fn label(self, ru: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Ru => ru,
            Self::En => en,
        }
    }
}

/// 0 leaves the authored camera clipping distance unchanged.
pub const VIEW_RANGES: [u16; 7] = [0, 80, 150, 250, 400, 750, 1000];
pub fn world_camera_far(near: f32, source_far: f32, choice: u16) -> f32 {
    if choice == 0 || !VIEW_RANGES.contains(&choice) || (choice as f32) <= near { source_far } else { choice as f32 }
}
pub const FPS_LIMITS: [u16; 10] = [30, 45, 60, 75, 90, 120, 144, 165, 240, 0];
pub const CONFIRM_SECONDS: u8 = 15;
// Stable indices in native-menu-v2. Append new physical keys, never reorder.
pub const PHYSICAL_KEYS: [&str; 42] = [
    "W", "A", "S", "D", "L Shift", "R Shift", "L Ctrl", "R Ctrl", "Space", "E", "F", "G", "Tab",
    "B", "C", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "T", "U", "V", "X", "Y", "Z",
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9",
];
pub const BIND_LABELS: [&str; 13] = [
    "Вперёд",
    "Влево",
    "Назад",
    "Вправо",
    "Бег",
    "Бег (доп.)",
    "Присесть",
    "Присесть (доп.)",
    "Прыжок",
    "Действие",
    "Действие (доп.)",
    "Выбросить",
    "Доп. слот",
];
const BIND_LABELS_EN: [&str; BIND_LABELS.len()] = [
    "Forward", "Left", "Back", "Right", "Sprint", "Sprint (alt)", "Crouch",
    "Crouch (alt)", "Jump", "Interact", "Interact (alt)", "Drop", "Extra slot",
];
fn default_keys() -> [u8; 13] {
    std::array::from_fn(|i| i as u8)
}
const CUSTOM: u8 = 8;
fn custom() -> u8 {
    CUSTOM
}
fn enabled() -> bool {
    true
}
fn hundred() -> u16 {
    100
}
fn visor_full() -> u8 { 100 }
fn sixty() -> u16 {
    60
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    clear: bool,
    aa: bool,
    scale: u16,
    exposure: i8,
    gamma: u16,
    contrast: u16,
    #[serde(default)]
    view_range: u16,
    #[serde(default = "enabled")]
    ship_shadows: bool,
    #[serde(default)]
    march_pbr: bool,
}
impl Picture {
    fn valid(self) -> bool {
        (50..=150).contains(&self.scale)
            && (-20..=20).contains(&self.exposure)
            && (70..=140).contains(&self.gamma)
            && (70..=140).contains(&self.contrast)
            && VIEW_RANGES.contains(&self.view_range)
    }
    fn named(index: u8) -> Option<Self> {
        let (scale, aa) = match index {
            0 => (50, false),
            1 => (60, false),
            2 => (75, false),
            3 => (85, true),
            4 => (100, true),
            5 => (150, true),
            6 => (100, false),
            7 => (125, true),
            _ => return None,
        };
        Some(Self {
            clear: index != 6,
            aa,
            scale,
            exposure: 0,
            gamma: 100,
            contrast: if index == 7 { 105 } else { 100 },
            view_range: match index { 0 => 80, 1 => 150, 2 => 250, 5 => 1000, 7 => 750, _ => 0 },
            ship_shadows: index > 1,
            march_pbr: index == 7,
        })
    }
}
pub const SIZES: [[u32; 2]; 6] = [
    [960, 540],
    [1280, 720],
    [1600, 900],
    [1920, 1080],
    [2560, 1440],
    [3840, 2160],
];
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub version: u8,
    pub window: [u32; 2],
    pub borderless: bool,
    pub clear: bool,
    pub aa: bool,
    pub fov_offset: i8,
    pub volume: u8,
    #[serde(default = "enabled")]
    pub intro_announcer: bool,
    pub sensitivity: u16,
    pub invert_y: bool,
    #[serde(default = "default_keys")]
    pub keys: [u8; 13],
    #[serde(default = "custom")]
    pub preset: u8,
    #[serde(default)]
    custom_picture: Option<Picture>,
    #[serde(default = "hundred")]
    pub scale: u16,
    #[serde(default)]
    pub exposure: i8,
    #[serde(default = "hundred")]
    pub gamma: u16,
    #[serde(default = "hundred")]
    pub contrast: u16,
    #[serde(default)]
    pub view_range: u16,
    #[serde(default = "enabled")]
    pub ship_shadows: bool,
    #[serde(default)]
    pub march_pbr: bool,
    #[serde(default = "enabled")]
    pub vsync: bool,
    #[serde(default = "sixty")]
    pub fps_limit: u16,
    // Personal view preference; graphics presets never change it.
    #[serde(default = "visor_full")]
    pub visor_opacity: u8,
    #[serde(default = "UiLanguage::system")]
    language: UiLanguage,
}
impl Profile {
    pub fn is_russian(&self) -> bool {
        self.language == UiLanguage::Ru
    }
    pub fn preset_label(&self) -> &'static str {
        let index = self.preset as usize;
        self.language.label(PRESETS[index], PRESETS_EN[index])
    }
    pub fn initial(size: [u32; 2]) -> Self {
        Self {
            version: 2,
            window: size,
            borderless: false,
            clear: true,
            aa: true,
            fov_offset: 0,
            volume: 100,
            intro_announcer: true,
            sensitivity: 100,
            invert_y: false,
            keys: default_keys(),
            preset: 4,
            custom_picture: None,
            scale: 100,
            exposure: 0,
            gamma: 100,
            contrast: 100,
            vsync: true,
            fps_limit: 60,
            visor_opacity: 100,
            language: UiLanguage::system().startup(),
            view_range: 0,
            ship_shadows: true,
            march_pbr: false,
        }
    }
    fn picture(&self) -> Picture {
        Picture {
            clear: self.clear,
            aa: self.aa,
            scale: self.scale,
            exposure: self.exposure,
            gamma: self.gamma,
            contrast: self.contrast,
            view_range: self.view_range,
            ship_shadows: self.ship_shadows,
            march_pbr: self.march_pbr,
        }
    }
    fn cycle_preset(&mut self, dir: i32) {
        if self.preset == CUSTOM {
            self.custom_picture = Some(self.picture());
        }
        self.preset = (self.preset as i32 + dir).rem_euclid(PRESETS.len() as i32) as u8;
        let pic = Picture::named(self.preset)
            .or(self.custom_picture)
            .unwrap_or_else(|| self.picture());
        self.clear = pic.clear;
        self.aa = pic.aa;
        self.scale = pic.scale;
        self.exposure = pic.exposure;
        self.gamma = pic.gamma;
        self.contrast = pic.contrast;
        self.view_range = pic.view_range;
        self.ship_shadows = pic.ship_shadows;
        self.march_pbr = pic.march_pbr;
    }
    pub fn frame_interval(&self) -> std::time::Duration {
        if self.fps_limit == 0 {
            std::time::Duration::ZERO
        } else {
            std::time::Duration::from_secs_f64(1. / f64::from(self.fps_limit))
        }
    }
    fn valid(&self) -> bool {
        self.version == 2
            && self.preset <= CUSTOM
            && self.picture().valid()
            && self.custom_picture.is_none_or(Picture::valid)
            && FPS_LIMITS.contains(&self.fps_limit)
            && self
                .keys
                .iter()
                .enumerate()
                .all(|(i, &k)| (k as usize) < PHYSICAL_KEYS.len() && !self.keys[..i].contains(&k))
            && (320..=3840).contains(&self.window[0])
            && (240..=2160).contains(&self.window[1])
            && (-20..=30).contains(&self.fov_offset)
            && self.volume <= 100
            && self.visor_opacity <= 100
            && (25..=250).contains(&self.sensitivity)
    }
    pub fn load(path: &Path, default: Self) -> Result<Self, String> {
        let b = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self { language: default.language.startup(), ..default });
            }
            Err(e) => return Err(e.to_string()),
        };
        if b.len() > 4096 {
            return Err("Settings file too large".into());
        }
        let mut p: Self = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
        p.language = p.language.startup();
        if p.version == 1 {
            p.version = 2;
        }
        if let Some(named) = Picture::named(p.preset) {
            if p.picture() != named {
                p.preset = CUSTOM;
            }
        }
        if p.valid() {
            Ok(p)
        } else {
            Err("Unsupported or damaged settings".into())
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if !self.valid() {
            return Err("Invalid native settings".into());
        }
        let dir = path.parent().ok_or("Missing settings directory")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!(
            ".menu-{}-{}.tmp",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let out = (|| {
            f.write_all(&serde_json::to_vec_pretty(self)?)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, path)
        })();
        if out.is_err() {
            let _ = fs::remove_file(tmp);
        }
        out.map_err(|e| e.to_string())
    }
    pub fn look(&self, x: f64, y: f64) -> [f32; 2] {
        let f = self.sensitivity as f64 * 0.001;
        [
            (x * f) as f32,
            (y * f * if self.invert_y { 1. } else { -1. }) as f32,
        ]
    }
    pub fn fov(&self, source: f32) -> f32 {
        (source + self.fov_offset as f32).clamp(35., 132.)
    }
    pub fn volume_linear(&self) -> f32 {
        self.volume as f32 / 100.
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Campaign,
    Settings,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Bindings,
    Bind(usize),
    ResetKeys,
    DoneKeys,
    Play,
    CampaignChoice { slot: u8, resume: bool },
    CampaignUnavailable,
    Settings,
    Quit,
    GraphicsTab,
    AudioTab,
    ControlsTab,
    Preset,
    Scale,
    Exposure,
    Gamma,
    Contrast,
    Vsync,
    Fps,
    ViewRange,
    ShipShadows,
    MarchPbr,
    VisorOpacity,
    Keep,
    Restore,
    Window,
    Size,
    Mode,
    AA,
    Fov,
    Volume,
    Mouse,
    Invert,
    Apply,
    Back,
    IntroAnnouncer,
    Language,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Play,
    CampaignChoice { slot:u8, resume:bool },
    Quit,
    Apply,
    Keep,
    Restore,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: Action,
    pub label: String,
    pub r: [u16; 4],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub page: Page,
    pub rows: Vec<Row>,
    pub focus: usize,
    pub in_game: bool,
    pub status: String,
    pub section: u8,
    pub preview: Profile,
    pub dirty: bool,
    pub confirm_seconds: Option<u8>,
    pub binding_page: bool,
    pub capturing: Option<usize>,
}
pub struct Front {
    assets: Arc<UiAssets>,
    pub profile: Profile,
    pub draft: Profile,
    pub view: View,
    size: [u32; 2],
    drag: Option<Action>,
    deadline: Option<std::time::Instant>,
    campaigns: Vec<(String,Option<bool>)>,
}
fn norm(x: f64, len: u32) -> u16 {
    (x / len as f64 * 10000.).round().clamp(0., 10000.) as u16
}
impl Front {
    pub fn load(root: &Path, size: [u32; 2], profile: Profile) -> Result<Self, String> {
        let assets = UiAssets::load(&root.join("menu"))?;
        let mut s = Self {
            assets,
            draft: profile.clone(),
            profile: profile.clone(),
            drag: None,
            deadline: None,
            campaigns:vec![],
            view: View {
                page: Page::Home,
                rows: vec![],
                focus: 0,
                in_game: false,
                status: String::new(),
                section: 0,
                preview: profile,
                dirty: false,
                confirm_seconds: None,
                binding_page: false,
                capturing: None,
            },
            size,
        };
        s.layout()?;
        Ok(s)
    }
    pub fn resize(&mut self, sz: [u32; 2]) -> Result<(), String> {
        if sz[0] > 0 && sz[1] > 0 && sz != self.size {
            self.size = sz;
            self.layout()?
        }
        Ok(())
    }
    pub fn campaigns(&mut self, entries:Vec<(String,Option<bool>)>)->Result<(),String>{
        if self.view.in_game || entries.len()!=3{return Err("invalid campaign menu".into());}
        self.campaigns=entries;self.view.page=Page::Campaign;self.view.focus=0;self.view.status.clear();
        self.layout()
    }
    pub fn home(&mut self, in_game: bool) -> Result<(), String> {
        self.view.binding_page = false;
        self.view.capturing = None;
        self.view.in_game = in_game;
        self.drag = None;
        self.view.page = Page::Home;
        self.view.focus = 0;
        self.view.status.clear();
        self.layout()
    }
    pub fn options(&mut self) -> Result<(), String> {
        self.view.binding_page = false;
        self.view.capturing = None;
        self.draft = self.profile.clone();
        self.drag = None;
        self.view.section = 0;
        self.view.page = Page::Settings;
        self.view.focus = 0;
        self.view.status.clear();
        self.layout()
    }
    pub fn needs_confirmation(&self) -> bool {
        self.profile.window != self.draft.window || self.profile.borderless != self.draft.borderless
    }
    pub fn begin_preview(&mut self, now: std::time::Instant) -> Result<(), String> {
        self.deadline = Some(now + std::time::Duration::from_secs(CONFIRM_SECONDS.into()));
        self.view.confirm_seconds = Some(CONFIRM_SECONDS);
        self.view.focus = 1; // default to the safe choice
        self.drag = None;
        self.layout()
    }
    pub fn preview_expired(&mut self, now: std::time::Instant) -> bool {
        let Some(end) = self.deadline else {
            return false;
        };
        let ms = end.saturating_duration_since(now).as_millis();
        self.view.confirm_seconds = Some(ms.div_ceil(1000) as u8);
        now >= end
    }
    pub fn end_preview(&mut self, keep: bool) -> Result<(), String> {
        if self.deadline.take().is_none() {
            return Err("No display preview".into());
        }
        self.view.confirm_seconds = None;
        if !keep {
            self.draft = self.profile.clone();
        }
        self.layout()?;
        self.view.focus = self
            .view
            .rows
            .iter()
            .position(|r| r.id == Action::Apply)
            .unwrap_or(0);
        Ok(())
    }
    pub fn capture_key(&mut self, key: Option<u8>) -> Result<(), String> {
        let Some(slot) = self.view.capturing.take() else {
            return Ok(());
        };
        if let Some(k) = key {
            if k as usize >= PHYSICAL_KEYS.len() || slot >= self.draft.keys.len() {
                return Err("Unsupported physical key or action".into());
            }
            if let Some(other) = self.draft.keys.iter().position(|&v| v == k) {
                self.draft.keys.swap(other, slot);
            } else {
                self.draft.keys[slot] = k;
            }
        }
        self.view.focus = slot;
        self.layout()
    }
    pub fn close_bindings(&mut self) -> Result<(), String> {
        self.view.binding_page = false;
        self.view.capturing = None;
        self.layout()?;
        self.view.focus = self
            .view
            .rows
            .iter()
            .position(|r| r.id == Action::Bindings)
            .unwrap_or(0);
        Ok(())
    }
    fn layout(&mut self) -> Result<(), String> {
        use Action::*;
        self.view.rows.clear();
        if self.view.page == Page::Home {
            self.view.preview = self.profile.clone();
            self.view.dirty = false;
            let tr = |ru, en| self.profile.language.label(ru, en);
            let home = self
                .assets
                .menu(Layer::Main)
                .project_original_home(self.size)?;
            for (key, id, label) in [
                (
                    "level2:1611",
                    Play,
                    if self.view.in_game { tr("Продолжить", "Resume") } else { tr("Играть", "Play") },
                ),
                ("level2:1693", Settings, tr("Настройки", "Settings")),
                ("level2:1630", Quit, tr("Выход", "Quit")),
            ] {
                let b = home
                    .elements
                    .iter()
                    .find(|r| r.button.as_deref() == Some(key))
                    .ok_or("Missing original MainButtons RectTransform")?
                    .bounds;
                self.view.rows.push(Row {
                    id,
                    label: label.into(),
                    r: [
                        norm(b.min[0], self.size[0]),
                        norm(b.min[1], self.size[1]),
                        norm(b.max[0], self.size[0]),
                        norm(b.max[1], self.size[1]),
                    ],
                });
            }
        } else if self.view.page==Page::Campaign{
            self.view.preview=self.profile.clone();self.view.dirty=false;
            for (i,(label,state)) in self.campaigns.iter().enumerate(){
                let action=state.map_or(CampaignUnavailable,|resume|CampaignChoice{slot:i as u8+1,resume});
                let y=2450+ i as u16*950;
                self.view.rows.push(Row{id:action,label:label.clone(),r:[1200,y,8800,y+700]});
            }
            self.view.rows.push(Row{id:Back,label:self.profile.language.label("Назад","Back").into(),r:[1200,5700,8800,6400]});
        } else {
            self.view.preview = self.draft.clone();
            self.view.dirty = self.draft != self.profile;
            let tr = |ru, en| self.draft.language.label(ru, en);
            let unit = |v: u16, n: f32| (v as f32 * 10000. / n).round() as u16;
            let mut add = |id, label: &str, [x, y, r, b]: [u16; 4]| {
                self.view.rows.push(Row {
                    id,
                    label: label.into(),
                    r: [unit(x, 1280.), unit(y, 720.), unit(r, 1280.), unit(b, 720.)],
                })
            };
            if self.view.confirm_seconds.is_some() {
                add(Keep, tr("Сохранить", "Keep"), [355, 387, 624, 441]);
                add(Restore, tr("Вернуть", "Revert"), [655, 387, 924, 441]);
                self.view.focus = self.view.focus.min(1);
                return Ok(());
            }
            if self.view.binding_page {
                for (i, label) in BIND_LABELS.iter().enumerate() {
                    let x = 82 + 575 * (i / 7) as u16;
                    let y = 126 + 57 * (i % 7) as u16;
                    add(Bind(i), tr(label, BIND_LABELS_EN[i]), [x, y, x + 535, y + 48]);
                }
                add(ResetKeys, tr("Сбросить клавиши", "Reset keys"), [657, 468, 1192, 516]);
                add(DoneKeys, tr("> К настройкам", "> Back to settings"), [82, 595, 617, 650]);
                self.view.focus = self.view.focus.min(self.view.rows.len() - 1);
                return Ok(());
            }
            // Authored SettingsPanel spatial hierarchy: graphics :433, display :370, controls :307, audio :385, footer :303/:243.
            add(Mode, tr("Режим изображения", "Image mode"), [652, 124, 906, 191]);
            add(Window, tr("Режим окна", "Window mode"), [951, 124, 1220, 191]);
            add(Size, tr("Разрешение", "Resolution"), [951, 211, 1220, 280]);
            add(AA, tr("Сглаживание", "Anti-aliasing"), [652, 201, 906, 248]);
            add(Fov, tr("Поле зрения", "Field of view"), [652, 254, 906, 324]);
            add(Preset, tr("Качество графики", "Graphics quality"), [45, 239, 617, 303]);
            add(Scale, tr("Масштаб", "Scale"), [652, 341, 906, 389]);
            add(Vsync, "VSync", [951, 286, 1220, 329]);
            add(Fps, tr("Лимит FPS", "FPS limit"), [951, 341, 1220, 389]);
            add(Exposure, tr("Экспозиция", "Exposure"), [641, 419, 837, 478]);
            add(Gamma, tr("Гамма", "Gamma"), [841, 419, 1030, 478]);
            add(Contrast, tr("Контраст", "Contrast"), [1034, 419, 1231, 478]);
            add(ViewRange, tr("Дальность", "Distance"), [649, 483, 861, 527]);
            add(ShipShadows, tr("Тени корабля", "Ship shadows"), [875, 483, 1057, 527]);
            add(MarchPbr, tr("Свет March", "March light"), [1070, 483, 1229, 527]);
            add(Volume, tr("Общая громкость", "Master volume"), [173, 113, 601, 161]);
            add(Mouse, tr("Чувствительность", "Sensitivity"), [52, 371, 308, 444]);
            add(Invert, tr("Инверсия мыши Y", "Invert mouse Y"), [52, 464, 308, 514]);
            add(Bindings, tr("> Клавиши", "> Key bindings"), [52, 518, 308, 564]);
            add(VisorOpacity, tr("Видимость визора", "Visor opacity"), [328, 511, 615, 575]);
            add(Apply, tr("> Применить изменения", "> Apply changes"), [77, 584, 478, 627]);
            add(Back, tr("> Назад", "> Back"), [77, 635, 478, 678]);
            add(GraphicsTab, tr("ГРАФИКА", "GRAPHICS"), [649, 76, 904, 115]);
            add(AudioTab, tr("ЗВУК", "AUDIO"), [53, 78, 600, 110]);
            add(ControlsTab, tr("УПРАВЛЕНИЕ", "CONTROLS"), [50, 326, 306, 363]);
            // Append to preserve existing tab indices. Up from the first control reaches language.
            add(IntroAnnouncer, tr("Диктор в начале смены", "Intro announcement"), [173, 164, 601, 205]);
            add(Language, "Язык / Language", [390, 12, 730, 56]);
        }
        self.view.focus = self.view.focus.min(self.view.rows.len() - 1);
        Ok(())
    }
    pub fn focus_step(&mut self, n: i32) {
        self.view.focus =
            (self.view.focus as i32 + n).rem_euclid(self.view.rows.len() as i32) as usize
    }
    pub fn hover(&mut self, x: f64, y: f64) -> bool {
        let v = [
            x * 10000. / self.size[0] as f64,
            y * 10000. / self.size[1] as f64,
        ];
        if let Some(i) = self.view.rows.iter().position(|a| {
            v[0] >= a.r[0] as f64
                && v[1] >= a.r[1] as f64
                && v[0] < a.r[2] as f64
                && v[1] < a.r[3] as f64
        }) {
            self.view.focus = i;
            true
        } else {
            false
        }
    }
    pub fn applied(&mut self) -> Result<(), String> {
        self.profile = self.draft.clone();
        self.layout()
    }
    pub fn end_drag(&mut self) {
        self.drag = None;
    }
    fn rel_x(&self, id: Action, x: f64) -> f64 {
        let r = self.view.rows.iter().find(|r| r.id == id).unwrap().r;
        (x * 10000. / self.size[0] as f64 - r[0] as f64) / (r[2] - r[0]) as f64
    }
    pub fn drag_to(&mut self, x: f64) -> Result<bool, String> {
        let Some(id) = self.drag else {
            return Ok(false);
        };
        let v = ((self.rel_x(id, x) - 0.145) / 0.70).clamp(0., 1.);
        match id {
            Action::Volume => self.draft.volume = ((v * 20.).round() * 5.) as u8,
            Action::VisorOpacity => self.draft.visor_opacity = (v * 100.).round() as u8,
            Action::Fov => self.draft.fov_offset = ((v * 10.).round() * 5. - 20.) as i8,
            Action::Mouse => self.draft.sensitivity = ((v * 45.).round() * 5. + 25.) as u16,
            _ => return Ok(false),
        }
        self.view.status.clear();
        self.layout()?;
        Ok(true)
    }
    pub fn click(&mut self, x: f64, y: f64, d: i32) -> Result<Outcome, String> {
        self.drag = None;
        if !self.hover(x, y) {
            return Ok(Outcome::None);
        }
        let id = self.view.rows[self.view.focus].id;
        let u = self.rel_x(id, x);
        if self.view.page == Page::Settings && d > 0 {
            if matches!(id, Action::Volume | Action::Fov | Action::Mouse | Action::VisorOpacity) {
                if (0.12..0.88).contains(&u) {
                    self.drag = Some(id);
                    self.drag_to(x)?;
                    return Ok(Outcome::None);
                }
                if u < 0.12 {
                    return self.activate(-1);
                }
            }
            if matches!(
                id,
                Action::Size
                    | Action::Scale
                    | Action::Exposure
                    | Action::Gamma
                    | Action::Contrast
                    | Action::Preset
                    | Action::Fps
                    | Action::ViewRange
            ) && u < match id {
                Action::Preset => 0.68,
                Action::Scale | Action::Fps | Action::ViewRange => 0.70,
                _ => 0.50,
            } {
                return self.activate(-1);
            }
        }
        self.activate(d)
    }
    pub fn activate(&mut self, dir: i32) -> Result<Outcome, String> {
        use Action::*;
        let p = &mut self.draft;
        let d = dir.signum();
        let id = self.view.rows[self.view.focus].id;
        let old = p.picture();
        match id {
            Bindings => {
                self.view.binding_page = true;
                self.view.focus = 0;
                self.drag = None;
            }
            Bind(i) => self.view.capturing = Some(i),
            ResetKeys => p.keys = default_keys(),
            DoneKeys => {
                self.close_bindings()?;
                return Ok(Outcome::None);
            }
            Keep => return Ok(Outcome::Keep),
            Restore => return Ok(Outcome::Restore),
            Preset => p.cycle_preset(d),
            Vsync => p.vsync = !p.vsync,
            ShipShadows => p.ship_shadows = !p.ship_shadows,
            IntroAnnouncer => p.intro_announcer = !p.intro_announcer,
            MarchPbr => p.march_pbr = !p.march_pbr,
            ViewRange => {
                let i = VIEW_RANGES.iter().position(|&n| n==p.view_range).unwrap_or(0) as i32;
                p.view_range = VIEW_RANGES[(i+d).rem_euclid(VIEW_RANGES.len() as i32) as usize];
            }
            Fps => {
                let i = FPS_LIMITS
                    .iter()
                    .position(|&n| n == p.fps_limit)
                    .unwrap_or(2) as i32;
                p.fps_limit = FPS_LIMITS[(i + d).rem_euclid(FPS_LIMITS.len() as i32) as usize];
            }
            Scale if p.clear => p.scale = (p.scale as i32 + 5 * d).clamp(50, 150) as u16,
            Gamma if p.clear => p.gamma = (p.gamma as i32 + 5 * d).clamp(70, 140) as u16,
            Contrast if p.clear => p.contrast = (p.contrast as i32 + 5 * d).clamp(70, 140) as u16,
            Exposure if p.clear => p.exposure = (p.exposure as i32 + d).clamp(-20, 20) as i8,
            CampaignChoice{slot,resume}=>return Ok(Outcome::CampaignChoice{slot,resume}),
            CampaignUnavailable=>return Ok(Outcome::None),
            Play => return Ok(Outcome::Play),
            Quit => return Ok(Outcome::Quit),
            Settings => {
                self.options()?;
                return Ok(Outcome::None);
            }
            Back => {
                self.home(self.view.in_game)?;
                return Ok(Outcome::None);
            }
            Apply => return Ok(Outcome::Apply),
            GraphicsTab | AudioTab | ControlsTab => {
                self.drag = None;
                self.view.section = match id {
                    GraphicsTab => 0,
                    AudioTab => 1,
                    _ => 2,
                };
                let first = match id {
                    GraphicsTab => Mode,
                    AudioTab => Volume,
                    _ => Mouse,
                };
                self.view.focus = self
                    .view
                    .rows
                    .iter()
                    .position(|r| r.id == first)
                    .unwrap_or(0);
            }
            Window => p.borderless = !p.borderless,
            Size if !p.borderless => {
                let i = SIZES.iter().position(|s| *s == p.window).unwrap_or(1) as i32;
                p.window = SIZES[(i + d).rem_euclid(SIZES.len() as i32) as usize]
            }
            Mode => p.clear = !p.clear,
            AA if p.clear => p.aa = !p.aa,
            Fov => p.fov_offset = (p.fov_offset as i32 + d * 5).clamp(-20, 30) as i8,
            Volume => p.volume = (p.volume as i32 + d * 5).clamp(0, 100) as u8,
            VisorOpacity => p.visor_opacity = (p.visor_opacity as i32 + d * 5).clamp(0, 100) as u8,
            Mouse => p.sensitivity = (p.sensitivity as i32 + d * 5).clamp(25, 250) as u16,
            Invert => p.invert_y = !p.invert_y,
            Language => p.language = p.language.toggle(),
            _ => {}
        }
        if id != Preset && old != p.picture() {
            p.preset = CUSTOM;
        }
        self.view.status.clear();
        self.layout()?;
        Ok(Outcome::None)
    }
}

#[test]
fn visor_profile_defaults_and_keeps_personal_opacity_across_presets() {
    // A real pre-extension v2 payload lacks the new key.
    let mut old=serde_json::to_value(Profile::initial([1280,720])).unwrap();
    old.as_object_mut().unwrap().remove("visor_opacity");
    let p:Profile=serde_json::from_value(old).unwrap();
    assert_eq!(p.visor_opacity,100);
    let mut p=p;
    for percent in [0u8,1,50,99,100] {
        p.visor_opacity=percent;
        p.cycle_preset(1);
        assert!(p.valid());
        assert_eq!(p.visor_opacity,percent);
        assert_eq!(serde_json::from_value::<Profile>(serde_json::to_value(&p).unwrap()).unwrap().visor_opacity,percent);
    }
    p.visor_opacity=101;
    assert!(!p.valid());
}
