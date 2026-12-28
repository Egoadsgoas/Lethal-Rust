//! Hybrid input only while the player's physical terminal owns the keyboard.
//! Navigation can't confirm an existing CLI purchase. Prices are snapshots and
//! the simulation checks all rows again at commit.
use super::{App, Arc, KeyCode, LiveShip, Path};
use crate::terminal_index::Index;
#[cfg(feature = "terminal-host")]
use lre_original_mod_bridge::terminal_host::{Kind, TerminalHost};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Moons,
    Store,
    Radar,
    Files,
    Console,
    Items,
}
impl Tab {
    pub const ALL: [Self; 6] = [
        Self::Moons,
        Self::Store,
        Self::Radar,
        Self::Files,
        Self::Console,
        Self::Items,
    ];
    fn next(self, delta: i32) -> Self {
        Self::ALL[(self as i32 + delta).rem_euclid(Self::ALL.len() as i32) as usize]
    }
    pub fn title(self, ru: bool) -> &'static str {
        if ru {
            [
                "ЛУНЫ",
                "МАГАЗИН",
                "РАДАР",
                "БЕСТИАРИЙ",
                "КОНСОЛЬ",
                "ПРЕДМЕТЫ",
            ][self as usize]
        } else {
            ["MOONS", "STORE", "RADAR", "BESTIARY", "CONSOLE", "ITEMS"][self as usize]
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Item(i32),
    Moon(i32),
    Extension {
        slug: String,
        verb: String,
        moon: bool,
    },
    Code(String),
    Manifest(String),
    Info,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub key: Key,
    pub name: String,
    pub right: String,
    pub detail: String,
    pub price: Option<i32>,
    pub available: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub price: i32,
    pub qty: u32,
    pub name: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Basket {
    pub marked: BTreeMap<Key, Line>,
    pub qty: BTreeMap<Key, u32>,
}
impl Basket {
    pub fn units(&self) -> u32 {
        self.marked.values().map(|l| l.qty).sum()
    }
    pub fn total(&self) -> i64 {
        self.marked
            .values()
            .map(|l| i64::from(l.qty) * i64::from(l.price))
            .sum()
    }
    pub fn quantity(&self, k: &Key) -> u32 {
        self.qty.get(k).copied().unwrap_or(1)
    }
    fn change(&mut self, k: &Key, delta: i32) {
        let next = (self.quantity(k) as i32 + delta).clamp(1, 12) as u32;
        self.qty.insert(k.clone(), next);
        if let Some(row) = self.marked.get_mut(k) {
            row.qty = next;
        }
    }
    fn toggle(&mut self, r: &Row) {
        if let Some(price) = r.price.filter(|p| *p >= 0) {
            if self.marked.remove(&r.key).is_none() {
                self.marked.insert(
                    r.key.clone(),
                    Line {
                        price,
                        name: r.name.clone(),
                        qty: self.quantity(&r.key),
                    },
                );
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub tab: Tab,
    pub rows: Arc<Vec<Row>>,
    pub selected: usize,
    pub cart: Basket,
    pub focus: bool,
    pub ru: bool,
    pub ready: bool,
    pub pending: bool,
    pub reply: Option<Arc<str>>,
    pub queued: usize,
    pub bridge: bool,
    pub preview_ref: Option<String>,
}
impl Page {
    pub fn visible_start(&self, n: usize) -> usize {
        self.selected
            .saturating_sub(n / 2)
            .min(self.rows.len().saturating_sub(n))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Switch(Tab),
    Move(i32),
    Select(usize),
    Change(i32),
    Activate,
    Pay,
    Focus,
    Send,
    Close,
    Clear,
    Language,
}
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub x: usize,
    pub end: usize,
    pub y: usize,
    pub bottom: usize,
    pub step: usize,
    pub first: usize,
    pub body: usize,
    pub count: usize,
    pub split: usize,
    pub input: usize,
    pub size: u16,
}
impl Layout {
    pub fn new(w: usize, h: usize) -> Self {
        let terminal=[w as u32,h as u32]==crate::client_graphics::TERMINAL_CANVAS_SIZE;
        let x = if terminal {w/35} else if w < 900 { w / 32 } else { w / 14 };
        let y = if terminal {h/36}else{h/15};
        let end = w - x;
        let bottom = h - y;
        let size = if terminal {((h/32).min(w/40)).clamp(10,46) as u16}else{(w / 72).min(h / 36).clamp(10, 38) as u16};
        let step = (size as usize * 7 / 4).max(15);
        let first = y + step * 2 + step / 3;
        let body = first + step;
        let input = bottom.saturating_sub(2 * step);
        let count = (input.saturating_sub(body + step * 2) / step).max(1);
        Self {
            x,
            end,
            y,
            bottom,
            step,
            first,
            body,
            count,
            split: x + (end - x) * if terminal {60}else{65} / 100,
            input,
            size,
        }
    }
    pub fn hit(&self, p: &Page, x: usize, y: usize) -> Option<Action> {
        let Self {
            x: l,
            end,
            y: t,
            bottom,
            step,
            first,
            body,
            count,
            split,
            input,
            ..
        } = *self;
        if x < l || x >= end || y < t || y >= bottom || !p.ready {
            return None;
        }
        if y < t + step && x + step * 3 >= end {
            return Some(Action::Language);
        }
        if y >= t + step && y < first {
            return Tab::ALL
                .get((x - l) * 6 / (end - l).max(1))
                .copied()
                .map(Action::Switch);
        }
        if y >= input && y < input + step {
            return Some(if x + step * 5 >= end {
                Action::Send
            } else {
                Action::Focus
            });
        }
        if p.tab == Tab::Console {
            return None;
        }
        if p.tab == Tab::Store
            && x >= split
            && y >= input.saturating_sub(step * 2)
            && y < input.saturating_sub(step)
        {
            return Some(Action::Pay);
        }
        if x < split && y >= body && y < body + count * step {
            let n = p.visible_start(count) + (y - body) / step;
            if n < p.rows.len() {
                return Some(Action::Select(n));
            }
        }
        if x >= split && y >= body + step * 2 && y < body + step * 3 {
            if p.tab == Tab::Store {
                let edge = (end - split) / 4;
                if x < split + edge {
                    return Some(Action::Change(-1));
                }
                if x >= end - edge {
                    return Some(Action::Change(1));
                }
            }
            return Some(Action::Activate);
        }
        None
    }
}

#[derive(Default)]
pub(crate) struct Desk {
    tab: Tab,
    selected: [usize; 6],
    pages: [Arc<Vec<Row>>; 6],
    ready: bool,
    focus: bool,
    pub(super) cart: Basket,
    last: Basket,
    ru: bool,
    loaded: bool,
    wheel_credit: f32,
    history: VecDeque<String>,
    cursor: Option<usize>,
    draft: String,
    pub(super) reply: Option<Arc<str>>,
    idx: Option<Index>,
    pub(super) problem: String,
    pending: bool,
    #[cfg(feature = "terminal-host")]
    host: Option<TerminalHost>,
}
pub(crate) fn system_ru() -> bool {
    if let Ok(lang) = std::env::var("LRE_LANGUAGE") {
        return lang.to_ascii_lowercase().starts_with("ru");
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        // No buffers, handles, or OS settings are changed.
        return unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x19;
    }
    #[cfg(not(windows))]
    {
        std::env::var("LANG").is_ok_and(|l| l.starts_with("ru"))
    }
}
fn pick(ru: bool, r: &'static str, e: &'static str) -> &'static str {
    if ru { r } else { e }
}
pub(crate) fn translate(ru: bool, source: &str) -> String {
    if !ru {
        return source.into();
    }
    let name = source
        .split_once(' ')
        .filter(|(pre, _)| pre.bytes().all(|b| b.is_ascii_digit()))
        .map_or(source, |(_, s)| s);
    let x = match name.to_ascii_lowercase().as_str() {
        "flashlight" => "Фонарик",
        "pro-flashlight" => "Про-фонарик",
        "walkie-talkie" => "Рация",
        "shovel" => "Лопата",
        "lockpicker" => "Отмычка",
        "stun grenade" => "Светошумовая граната",
        "boombox" => "Бумбокс",
        "tzp-inhalant" => "Ингалятор ТЗП",
        "zap gun" => "Электрошокер",
        "jetpack" => "Джетпак",
        "extension ladder" => "Раздвижная лестница",
        "radar-booster" => "Радар-бустер",
        "spray paint" => "Баллончик с краской",
        "weed killer" => "Гербицид",
        "belt bag" => "Поясная сумка",
        "cruiser" => "Крейсер",
        "shotgun" => "Двустволка",
        "apparatus" => "Аппарат",
        "kitchen knife" => "Кухонный нож",
        "key" => "Ключ",
        "ammo" => "Патроны",
        "loud horn" => "Корабельный гудок",
        "signal translator" => "Транслятор сигналов",
        "teleporter" => "Телепорт",
        "inverse teleporter" => "Обратный телепорт",
        "experimentation" => "Экспериментейшн",
        "assurance" => "Ашуранс",
        "vow" => "Воу",
        "offense" => "Оффенс",
        "march" => "Марч",
        "adamance" => "Адаманс",
        "gordion" => "Гордион",
        "rend" => "Ренд",
        "dine" => "Дайн",
        "titan" => "Титан",
        "artifice" => "Артифис",
        "liquidation" => "Ликвидейшн",
        "embrion" => "Эмбрион",
        _ => return source.into(),
    };
    format!("{}{x}", &source[..source.len() - name.len()])
}
impl Desk {
    pub(super) fn language(&mut self, s: &LiveShip, ru: bool) {
        if self.ru != ru {
            self.ru = ru;
            self.rebuild(s)
        }
    }
    fn connected(&self) -> bool {
        #[cfg(feature = "terminal-host")]
        {
            self.host.is_some()
        }
        #[cfg(not(feature = "terminal-host"))]
        {
            false
        }
    }
    fn dispatch(&mut self, text: &str) -> Result<Option<String>, String> {
        #[cfg(feature = "terminal-host")]
        if let Some(host) = self.host.as_mut() {
            return host.dispatch(text);
        }
        let _ = text;
        Ok(None)
    }
    pub(super) fn open(&mut self, s: &LiveShip, root: &Path) {
        if !self.loaded {
            self.loaded = true;
            self.ru = system_ru();
            match Index::load(root) {
                Ok(i) => self.idx = Some(i),
                Err(e) => self.problem = format!("Index / {e}"),
            }
            if std::env::var("LRE_TERMINAL_HOST").as_deref() == Ok("1") {
                #[cfg(feature = "terminal-host")]
                match TerminalHost::open() {
                    Ok(h) => self.host = Some(h),
                    Err(e) => self.problem = format!("CoreCLR / {e}"),
                }
                #[cfg(not(feature = "terminal-host"))]
                {
                    self.problem = "CoreCLR / terminal-host feature disabled".into()
                }
            }
        }
        self.reply = None;
        self.cursor = None;
        self.wheel_credit = 0.;
        self.rebuild(s);
        self.tab = if self.ready && !s.smart_pending() {
            Tab::Moons
        } else {
            Tab::Console
        };
        self.focus = !self.ready;
    }
    fn rebuild(&mut self, s: &LiveShip) {
        self.ready = s.smart_ready();
        self.pending = s.smart_pending();
        if !self.ready {
            return;
        }
        let mut lists: [Vec<Row>; 6] = Default::default();
        for (is_item, rows) in [(false, s.smart_moons()), (true, s.smart_items())] {
            for r in rows {
                let key = if is_item {
                    Key::Item(r.id)
                } else {
                    Key::Moon(r.id)
                };
                let mass = if is_item {
                    self.idx
                        .as_ref()
                        .map(|i| i.weight_label(r.id, self.ru))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let detail = if is_item {
                    format!(
                        "{mass}  {}",
                        if r.available {
                            pick(self.ru, "Доступно", "Available")
                        } else {
                            pick(self.ru, "Нет выдачи", "No delivery")
                        }
                    )
                } else {
                    r.detail
                };
                lists[is_item as usize].push(Row {
                    key,
                    name: translate(self.ru, &r.name),
                    detail,
                    price: (r.price >= 0).then_some(r.price),
                    right: String::new(),
                    available: r.available,
                });
            }
        }
        #[cfg(feature = "terminal-host")]
        if let Some(host) = &self.host {
            for entry in host.entries() {
                let moon = matches!(entry.kind, Kind::Moon);
                lists[if moon { 0 } else { 1 }].push(Row {
                    key: Key::Extension {
                        slug: entry.id.clone(),
                        verb: entry.command.clone(),
                        moon,
                    },
                    name: format!("+ {}", entry.name),
                    price: Some(entry.price),
                    right: "MOD".into(),
                    detail: entry.description.clone(),
                    available: false,
                });
            }
        }
        if let Some(i) = &self.idx {
            for code in &i.codes {
                lists[2].push(Row {
                    key: Key::Code(code.clone()),
                    name: code.to_ascii_uppercase(),
                    price: None,
                    right: pick(self.ru, "НЕТ ЦЕЛИ", "NO LINK").into(),
                    detail: pick(self.ru, "Адрес из словаря", "Address book").into(),
                    available: false,
                })
            }
            for (n, name) in &i.enemies {
                lists[3].push(Row {
                    key: Key::Info,
                    name: translate(self.ru, name),
                    price: None,
                    right: format!("#{n:02}"),
                    detail: name.clone(),
                    available: true,
                })
            }
            for rec in &i.records {
                let id = rec.order.map(|x| format!("#{x:02}")).unwrap_or_default();
                let class = match (rec.class, self.ru) {
                    ("STORE", true) => "ТОВАР",
                    ("SCRAP", true) => "ЛОМ",
                    ("VEHICLE", true) => "ТРАНСПОРТ",
                    ("UPGRADE", true) => "УЛУЧШЕНИЕ",
                    ("ITEM", true) => "ПРЕДМЕТ",
                    _ => rec.class,
                };
                lists[5].push(Row {
                    key: Key::Manifest(rec.id.clone()),
                    name: translate(self.ru, &rec.name),
                    detail: format!(
                        "{class} {id} {}",
                        if rec.two {
                            pick(self.ru, "/ ДВЕ РУКИ", "/ 2 HANDS")
                        } else {
                            ""
                        }
                    ),
                    right: rec.mass(self.ru),
                    price: rec.price,
                    available: true,
                });
            }
        }
        for (n, list) in lists.into_iter().enumerate() {
            self.selected[n] = self.selected[n].min(list.len().saturating_sub(1));
            self.pages[n] = Arc::new(list);
        }
    }
    pub(super) fn view(&self, s: &LiveShip) -> Page {
        let n = self.tab as usize;
        Page {
            tab: self.tab,
            selected: self.selected[n],
            rows: self.pages[n].clone(),
            cart: self.cart.clone(),
            ready: self.ready,
            focus: self.focus,
            ru: self.ru,
            pending: self.pending,
            reply: self.reply.clone(),
            queued: s.ordered_count(),
            bridge: self.connected(),
            preview_ref:self.row().and_then(|r|match &r.key{Key::Item(slot)=>self.idx.as_ref()?.shop.get(*slot as usize).cloned(),Key::Manifest(id)=>Some(id.clone()),_=>None}),
        }
    }
    fn row(&self) -> Option<&Row> {
        let n = self.tab as usize;
        self.pages[n].get(self.selected[n])
    }
    fn nav(&mut self, offset: i32, scroll: &mut i32) {
        if self.tab == Tab::Console {
            *scroll = scroll.saturating_add(offset).clamp(0, 2000);
            return;
        }
        let n = self.tab as usize;
        let len = self.pages[n].len();
        if len > 0 {
            self.selected[n] = (self.selected[n] as i32 + offset).rem_euclid(len as i32) as usize
        }
    }
    pub(super) fn wheel(&mut self, step: f32, scroll: &mut i32) {
        if !step.is_finite() {
            return;
        }
        self.wheel_credit += step.clamp(-32., 32.);
        let d = self.wheel_credit.trunc() as i32;
        self.wheel_credit -= d as f32;
        if d != 0 {
            self.nav(if self.tab == Tab::Console { -3 * d } else { -d }, scroll)
        }
    }
    fn recall(&mut self, prev: bool, input: &mut String) {
        if self.history.is_empty() {
            return;
        }
        let n = self.cursor.unwrap_or(self.history.len());
        if self.cursor.is_none() {
            self.draft = input.clone()
        }
        let next = if prev {
            n.saturating_sub(1)
        } else {
            (n + 1).min(self.history.len())
        };
        if let Some(s) = self.history.get(next) {
            self.cursor = Some(next);
            *input = s.clone()
        } else {
            self.cursor = None;
            *input = self.draft.clone()
        }
    }
    fn command(&mut self, s: &mut LiveShip, text: &str) -> Result<String, String> {
        self.reply = None;
        self.cursor = None;
        if self.ready && !text.trim().is_empty() {
            if self.history.len() == 32 {
                self.history.pop_front();
            }
            if self.history.back().is_none_or(|x| x != text) {
                self.history.push_back(text.to_owned())
            }
            if self.connected() && s.smart_unknown(text) {
                if let Some(result) = self.dispatch(text)? {
                    self.reply = Some(result.into());
                    self.tab = Tab::Console;
                    self.focus = false;
                    return Ok("CoreCLR".into());
                }
            }
        }
        let was_ready = self.ready;
        s.submit(text).map_err(|e| e.to_string())?;
        self.rebuild(s);
        self.tab = match text.trim().to_lowercase().as_str() {
            _ if !self.ready || s.smart_pending() => Tab::Console,
            _ if !was_ready => Tab::Moons,
            "магазин" | "store" => Tab::Store,
            "луны" | "moons" => Tab::Moons,
            _ => Tab::Console,
        };
        self.focus = !self.ready;
        Ok(s.terminal_notice().to_owned())
    }
    fn checkout(&mut self, s: &mut LiveShip) -> Result<String, String> {
        if self.cart.marked.is_empty() {
            return Err(pick(self.ru, "Корзина пуста", "Cart is empty").into());
        }
        if s.smart_pending() {
            return Err(pick(
                self.ru,
                "Сначала завершите запрос в консоли",
                "Resolve the CLI prompt first",
            )
            .into());
        }
        let mut native = Vec::new();
        let mut ext = Vec::new();
        for (k, r) in &self.cart.marked {
            match k {
                Key::Item(id) => native.push((*id, r.qty, r.price)),
                Key::Extension {
                    slug, moon: false, ..
                } => ext.push(format!("{slug}:{}", r.qty)),
                _ => return Err("Invalid cart".into()),
            }
        }
        if !ext.is_empty() {
            if !native.is_empty() {
                return Err(pick(
                    self.ru,
                    "Нет общей доставки с модом. Списания нет.",
                    "Mixed fulfilment unavailable. No debit.",
                )
                .into());
            }
            let preview = self.dispatch(&format!("bridge preview {}", ext.join(" ")))?;
            self.reply = Some(
                preview
                    .unwrap_or_else(|| "No native delivery binding".into())
                    .into(),
            );
            self.tab = Tab::Console;
            return Err(pick(
                self.ru,
                "Предпросмотр мода. Списания нет.",
                "Mod preview only. No debit.",
            )
            .into());
        }
        let units = self.cart.units();
        let cost = self.cart.total();
        s.smart_checkout(&native)?;
        self.last = std::mem::take(&mut self.cart);
        self.rebuild(s);
        Ok(format!(
            "{}  {units}   /   -${cost}",
            pick(self.ru, "К выдаче", "Queued")
        ))
    }
    fn activate(&mut self, s: &mut LiveShip) -> Result<String, String> {
        let Some(row) = self.row().cloned() else {
            return Ok(String::new());
        };
        match &row.key {
            Key::Moon(id) => {
                if s.smart_pending() {
                    return Err(pick(
                        self.ru,
                        "Завершите запрос в консоли",
                        "Resolve the CLI prompt first",
                    )
                    .into());
                }
                s.smart_route(*id, row.price.ok_or("No route price")?)?;
                self.rebuild(s);
                Ok(format!(
                    "{}   /   {}",
                    pick(self.ru, "Курс принят", "Route accepted"),
                    row.name
                ))
            }
            Key::Extension {
                verb, moon: true, ..
            } => {
                if s.smart_pending() {
                    return Err("CLI pending".into());
                }
                self.reply = Some(
                    self.dispatch(verb)?
                        .unwrap_or_else(|| "No managed handler".into())
                        .into(),
                );
                self.tab = Tab::Console;
                Ok(pick(
                    self.ru,
                    "Ответ мода. Курс пока не изменён.",
                    "Mod reply. Course unchanged.",
                )
                .into())
            }
            Key::Item(_) | Key::Extension { moon: false, .. } => {
                self.cart.toggle(&row);
                Ok(
                    if row.available || !self.cart.marked.contains_key(&row.key) {
                        String::new()
                    } else {
                        pick(
                            self.ru,
                            "В черновике. Физическая выдача недоступна.",
                            "Draft only. Physical delivery unavailable.",
                        )
                        .into()
                    },
                )
            }
            Key::Code(code) => {
                if s.smart_pending() {
                    return Err("CLI pending".into());
                }
                let _ = self.command(s, code)?;
                Ok(pick(
                    self.ru,
                    "Нет привязанного устройства. Состояние мира не менялось.",
                    "No linked device. World unchanged.",
                )
                .into())
            }
            Key::Info | Key::Manifest(_) => Ok(format!("{}   /   {}  {}", row.name, row.detail, row.right)),
        }
    }
}

impl App {
    pub(super) fn desk_click(&mut self) {
        let Some(g) = self.gpu.as_ref() else { return };
        let [cw,ch]=crate::client_graphics::TERMINAL_CANVAS_SIZE;
        let l=Layout::new(cw as usize,ch as usize);
        let Some((x,y))=g.terminal_texel(self.cursor) else{return};
        let s = self.ship.as_ref().unwrap();
        let p = self.desk.view(s);
        if let Some(action) = l.hit(&p,x,y) {
            self.desk_action(action)
        }
    }
    pub(super) fn desk_key(&mut self, k: KeyCode, repeat: bool, typing: Option<&str>) {
        use KeyCode::*;
        let edit = self.desk.focus || !self.input.is_empty() || !self.desk.ready;
        if repeat
            && matches!(
                k,
                Escape | Tab | Enter | NumpadEnter | F1 | F2 | F3 | F4 | F5 | F6 | F7 | Delete | F9
            )
        {
            return;
        }
        let action = match k {
            Escape if self.desk.ready && edit && !self.input.is_empty() => {
                self.input.clear();
                self.desk.focus = false;
                self.desk.cursor = None;
                return;
            }
            Escape => Action::Close,
            Tab if self.desk.ready => Action::Switch(self.desk.tab.next(1)),
            F1 | F2 | F3 | F4 | F5 | F6 if self.desk.ready => {
                let n = match k {
                    F1 => 0,
                    F2 => 1,
                    F3 => 2,
                    F4 => 3,
                    F5 => 4,
                    _ => 5,
                };
                Action::Switch(self::Tab::ALL[n])
            }
            F7 if self.desk.ready => Action::Language,
            F9 if self.desk.ready && !edit && self.desk.tab == self::Tab::Store => {
                if self.desk.cart.marked.is_empty() {
                    self.desk.cart = self.desk.last.clone()
                }
                return;
            }
            Delete if !edit && self.desk.tab == self::Tab::Store => Action::Clear,
            Enter | NumpadEnter if edit || self.desk.tab != self::Tab::Store => Action::Send,
            Enter | NumpadEnter => Action::Pay,
            Space if !self.desk.ready && self.input.is_empty() && !repeat => Action::Send,
            Space if !edit && self.desk.tab != self::Tab::Console => {
                if repeat {
                    return;
                }
                Action::Activate
            }
            Backspace => {
                self.input.pop();
                self.desk.cursor = None;
                if self.input.is_empty() {
                    self.desk.focus = false
                }
                return;
            }
            PageUp => Action::Move(-6),
            PageDown => Action::Move(6),
            ArrowUp | ArrowDown if edit || self.desk.tab == self::Tab::Console => {
                if self.desk.ready {
                    self.desk.recall(k == ArrowUp, &mut self.input);
                    self.desk.focus = true;
                }
                return;
            }
            ArrowUp => Action::Move(-1),
            ArrowDown => Action::Move(1),
            ArrowRight | NumpadAdd | Equal if !edit && self.desk.tab == self::Tab::Store => {
                Action::Change(1)
            }
            ArrowLeft | NumpadSubtract | Minus if !edit && self.desk.tab == self::Tab::Store => {
                Action::Change(-1)
            }
            _ => {
                let t = if k == Space {
                    " "
                } else {
                    typing.unwrap_or("")
                };
                let ship = self.ship.as_ref().unwrap();
                let limit = ship.max_terminal_input().min(1024);
                let mut room = limit.saturating_sub(self.input.encode_utf16().count());
                let before = self.input.len();
                for c in t.chars().filter(|c| !c.is_control()) {
                    if room < c.len_utf16() {
                        break;
                    }
                    room -= c.len_utf16();
                    self.input.push(c);
                }
                if self.input.len() > before {
                    self.desk.focus = true;
                    self.desk.cursor = None;
                    self.media.cue("terminal.key")
                }
                return;
            }
        };
        self.desk_action(action);
    }
    pub(super) fn desk_action(&mut self, a: Action) {
        use Action::*;
        let s = self.ship.as_mut().unwrap();
        let ru = self.desk.ru;
        if !s.view().terminal_open {
            return;
        }
        if matches!(a, Select(_) | Change(_) | Pay | Activate) && self.input.is_empty() {
            self.desk.focus = false
        }
        if !self.input.is_empty() && matches!(a, Activate | Pay | Clear | Change(_) | Select(_)) {
            self.notice = pick(
                ru,
                "Сначала отправьте или отмените ввод",
                "Send or cancel your command first",
            )
            .into();
            return;
        }
        let prev = (
            s.ordered_count(),
            s.credits(),
            s.media_terminal_node().map(|v| v.0),
        );
        let result = match a {
            Close => {
                s.close_terminal();
                self.media.cue("terminal.close");
                self.input.clear();
                self.scroll = 0;
                self.notice.clear();
                self.desk.cart = Basket::default();
                self.lock(true);
                return;
            }
            Focus => {
                self.desk.focus = true;
                return;
            }
            Language => {
                self.desk.ru = !ru;
                self.desk.rebuild(s);
                self.notice.clear();
                return;
            }
            Switch(t) => {
                self.desk.tab = t;
                self.scroll = 0;
                self.desk.focus = !self.input.is_empty() || t == Tab::Console;
                self.notice.clear();
                self.desk.cursor = None;
                self.desk.wheel_credit = 0.;
                self.media.cue("terminal.key");
                return;
            }
            Clear => {
                self.desk.cart = Basket::default();
                self.notice.clear();
                return;
            }
            Move(delta) => {
                self.desk.nav(delta, &mut self.scroll);
                return;
            }
            Change(d) => {
                if self.desk.tab == Tab::Store
                    && let Some(key) = self.desk.row().map(|r| r.key.clone())
                {
                    self.desk.cart.change(&key, d);
                    self.notice.clear();
                }
                return;
            }
            Select(index) => {
                let t = self.desk.tab;
                if index >= self.desk.pages[t as usize].len() {
                    return;
                }
                self.desk.selected[t as usize] = index;
                if t != Tab::Radar {
                    return;
                }
                self.desk.activate(s)
            }
            Send => {
                let mut text = std::mem::take(&mut self.input);
                if text.trim().is_empty() {
                    if self.desk.ready {
                        self.desk.focus = false;
                        return;
                    }
                    text = " ".into();
                }
                self.desk.command(s, &text)
            }
            Pay => {
                if self.desk.focus {
                    return;
                }
                self.desk.checkout(s)
            }
            Activate => self.desk.activate(s),
        };
        self.scroll = 0;
        self.notice = result.unwrap_or_else(|e| e);
        let presented = s.media_terminal_node().map(|v| v.0) != prev.2;
        if presented || matches!(a, Send | Pay) {
            self.media.cue("terminal.submit")
        } else {
            self.media.cue("terminal.key")
        }
        if presented {
            self.media.terminal_presented(s)
        }
        if s.ordered_count() > prev.0 && s.credits() < prev.1 {
            self.media.cue("order.paid")
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: i32, price: i32) -> Row {
        Row {
            key: Key::Item(id),
            name: format!("sample{id}"),
            detail: String::new(),
            right: String::new(),
            price: Some(price),
            available: true,
        }
    }
    #[test]
    fn multiselect_retains_each_quantity_and_removes() {
        let mut b = Basket::default();
        let one = item(7, 15);
        let two = item(10, 8);
        b.change(&one.key, 1);
        b.toggle(&one);
        b.toggle(&two);
        assert_eq!((b.units(), b.total()), (3, 38));
        b.change(&two.key, 1);
        assert_eq!(b.total(), 46);
        b.toggle(&one);
        assert_eq!(b.total(), 16);
        b.change(&two.key, -99);
        assert_eq!(b.total(), 8);
        b.change(&two.key, 99);
        assert_eq!(b.units(), 12);
    }
    #[test]
    fn history_restores_unsent_line() {
        let mut d = Desk::default();
        d.history.push_back("bridge echo Кот".into());
        let mut input = "купить ".into();
        d.recall(true, &mut input);
        assert_eq!(input, "bridge echo Кот");
        d.recall(false, &mut input);
        assert_eq!(input, "купить ")
    }
    #[test]
    fn fine_scroll_and_tab_cycle() {
        let mut d = Desk::default();
        d.pages[0] = Arc::new(vec![item(1, 5), item(2, 6), item(3, 7)]);
        let mut x = 0;
        d.wheel(-0.25, &mut x);
        assert_eq!(d.selected[0], 0);
        d.wheel(-0.75, &mut x);
        assert_eq!(d.selected[0], 1);
        d.wheel(2., &mut x);
        assert_eq!(d.selected[0], 2);
        assert_eq!(Tab::Items.next(1), Tab::Moons)
    }
}
