//! Personal, owner-local rendering derived from the native v81 level2:215 SettingsPanel.
use super::*;
use lre_original_menu::native::{Action, View};
type C = [u8; 3];
const WHITE: C = [231, 224, 208];
const MUTE: C = [186, 169, 144];
const GOLD: C = [255, 164, 45];
const RED: C = [224, 106, 82];
const DARK: C = [66, 42, 26];
struct Sprite {
    w: usize,
    h: usize,
    b: [usize; 4],
    d: Vec<u8>,
}
pub(super) struct SettingsFonts {
    normal: fontdue::Font,
    alt: Option<fontdue::Font>,
    cache: HashMap<(char, u16), (fontdue::Metrics, Vec<u8>)>,
    art: HashMap<i32, Sprite>,
    bounds: HashMap<String, [i32; 4]>,
}
impl SettingsFonts {
    pub(super) fn load(root: &Path, sys: &Path) -> Option<Self> {
        let dir = root.join("menu/private/settings-style");
        let source: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("reference.json")).ok()?).ok()?;
        if source["level"] != "level2:215" {
            return None;
        }
        let mut art = HashMap::new();
        for id in [33, 36, 37, 40, 24, 27] {
            let prefix = if id == 24 || id == 27 {
                "sharedassets2"
            } else {
                "sharedassets0"
            };
            let m = &source["sprites"][format!("{prefix}.assets:{id}")];
            let name = format!("{prefix}.assets-{id}.png");
            if m["file"] != name {
                return None;
            }
            let mut de = png::Decoder::new(std::io::BufReader::new(
                fs::File::open(dir.join(name)).ok()?,
            ));
            de.set_transformations(png::Transformations::normalize_to_color8());
            let mut d = de.read_info().ok()?;
            let mut img = vec![0; d.output_buffer_size()?];
            let info = d.next_frame(&mut img).ok()?;
            if info.color_type != png::ColorType::Rgba {
                return None;
            }
            let borders =
                std::array::from_fn(|i| m["border"][i].as_f64().unwrap_or(0.).round() as usize);
            art.insert(
                id,
                Sprite {
                    w: info.width as usize,
                    h: info.height as usize,
                    b: borders,
                    d: img,
                },
            );
        }
        let mut bounds = HashMap::new();
        for r in source["rows"].as_array()? {
            let id = r["go"].as_str()?;
            let b = std::array::from_fn(|i| r["box"][i].as_f64().unwrap_or(0.).round() as i32);
            bounds.insert(id.to_owned(), b);
        }
        let font = |p: PathBuf| {
            fontdue::Font::from_bytes(fs::read(p).ok()?, fontdue::FontSettings::default()).ok()
        };
        let normal = font(root.join("terminal/private/3270-Regular.extracted.ttf"))
            .or_else(|| font(root.join("terminal/private-font/3270-Regular.ttf")))?;
        Some(Self {
            normal,
            alt: font(sys.join("consola.ttf")),
            cache: HashMap::new(),
            art,
            bounds,
        })
    }
}
struct Crt<'a> {
    px: &'a mut [u8],
    w: usize,
    h: usize,
    k: f32,
}
impl Crt<'_> {
    fn x(&self, q: i32) -> i32 {
        (q as f32 * self.w as f32 / 1280.).round() as i32
    }
    fn y(&self, q: i32) -> i32 {
        (q as f32 * self.h as f32 / 720.).round() as i32
    }
    fn dot(&mut self, x: i32, y: i32, c: C, a: u16) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a == 0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        for k in 0..3 {
            self.px[i + k] = ((self.px[i + k] as u16 * (255 - a) + c[k] as u16 * a) / 255) as u8
        }
        self.px[i + 3] = 255;
    }
    fn rect(&mut self, r: [i32; 4], c: C) {
        let [l, t, e, b] = [self.x(r[0]), self.y(r[1]), self.x(r[2]), self.y(r[3])];
        if e <= l || b <= t {
            return;
        }
        for y in t.max(0)..b.min(self.h as i32) {
            for x in l.max(0)..e.min(self.w as i32) {
                let i = (y as usize * self.w + x as usize) * 4;
                self.px[i..i + 3].copy_from_slice(&c);
                self.px[i + 3] = 255
            }
        }
    }
    fn sprite(&mut self, a: &SettingsFonts, id: i32, r: [i32; 4], c: C, border: f32) {
        let Some(sp) = a.art.get(&id) else { return };
        let [l, t, e, b] = [self.x(r[0]), self.y(r[1]), self.x(r[2]), self.y(r[3])];
        if e <= l || b <= t {
            return;
        }
        let bs = (border * self.k).round() as usize;
        let map = |i: usize, n: usize, src: usize, st: usize, en: usize| {
            let a = if st > 0 { bs.min(n / 2) } else { 0 };
            let b = if en > 0 { bs.min(n / 2) } else { 0 };
            if bs == 0 {
                (i * src / n).min(src - 1)
            } else if i < a {
                i * st / a
            } else if i >= n - b {
                src - en + (i - (n - b)) * en / b.max(1)
            } else {
                st + (i - a) * (src - st - en) / (n - a - b).max(1)
            }
            .min(src - 1)
        };
        for y in t.max(0)..b.min(self.h as i32) {
            let sy = map((y - t) as usize, (b - t) as usize, sp.h, sp.b[3], sp.b[1]);
            for x in l.max(0)..e.min(self.w as i32) {
                let sx = map((x - l) as usize, (e - l) as usize, sp.w, sp.b[0], sp.b[2]);
                let i = (sy * sp.w + sx) * 4;
                let alpha = sp.d[i + 3];
                if alpha > 0 {
                    self.dot(
                        x,
                        y,
                        std::array::from_fn(|k| (c[k] as u16 * sp.d[i + k] as u16 / 255) as u8),
                        alpha as u16,
                    );
                }
            }
        }
    }
    fn text(&mut self, a: &mut SettingsFonts, x: i32, y: i32, s: &str, size: f32, c: C, end: i32) {
        let size_px = (size * self.k).round() as i32;
        let sz = size_px.clamp(9, 80) as u16;
        self.text_pixels(a, self.x(x), self.y(y) + size_px, s, sz, c, self.x(end));
    }
    fn text_pixels(&mut self, a: &mut SettingsFonts, x: i32, base: i32, s: &str, sz: u16, c: C, right: i32) {
        let mut pen = x as f32;
        for ch in s.chars() {
            let (m, b) = a.cache.entry((ch, sz)).or_insert_with(|| {
                let f = if a.normal.lookup_glyph_index(ch) != 0 {
                    &a.normal
                } else {
                    a.alt.as_ref().unwrap_or(&a.normal)
                };
                f.rasterize(ch, sz as f32)
            });
            if pen + m.advance_width > right as f32 {
                break;
            }
            for r in 0..m.height {
                for k in 0..m.width {
                    let v = b[r * m.width + k];
                    if v > 0 {
                        self.dot(
                            pen.round() as i32 + m.xmin + k as i32,
                            base - m.height as i32 - m.ymin + r as i32,
                            c,
                            v as u16,
                        )
                    }
                }
            }
            pen += m.advance_width
        }
    }
}
impl Overlay {
    // The home overlay's primary font may lack Cyrillic glyphs. Share the
    // settings glyph cache and system fallback without changing its pixel bounds.
    pub(super) fn menu_text(
        &mut self, px: &mut [u8], w: usize, h: usize, x: usize, y: usize,
        text: &str, size: u16, color: C, right: usize,
    ) {
        if !text.is_ascii() {
            if let Some(fonts) = self.settings_fonts.as_mut() {
                Crt { px, w, h, k: 1. }.text_pixels(
                    fonts, x as i32, y as i32 + i32::from(size), text, size, color, right as i32,
                );
                return;
            }
        }
        self.text(px, w, h, x, y, text, size, color, right);
    }

    pub(super) fn settings_dashboard(&mut self, px: &mut [u8], w: usize, h: usize, m: &View) {
        let ru = m.preview.is_russian();
        let tr = |r: &'static str, e: &'static str| if ru { r } else { e };
        let mut s = Crt {
            px,
            w,
            h,
            k: (w as f32 / 1280.).min(h as f32 / 720.),
        };
        let s = &mut s;
        for y in 0..h {
            let yy = (y as f32 / h as f32 - 0.42).abs();
            for x in 0..w {
                let xx = (x as f32 / w as f32 - 0.48).abs();
                let shade = (8. - 5. * xx - 5. * yy) as u8;
                let i = (y * w + x) * 4;
                s.px[i..i + 4].copy_from_slice(&[shade + 4, shade + 1, shade, 255]);
            }
        }
        let Some(a) = self.settings_fonts.as_mut() else {
            self.text(
                s.px,
                w,
                h,
                w / 15,
                h / 8,
                tr("Недоступны ресурсы меню настроек", "Missing owner-local SettingsPanel artwork"),
                18,
                GOLD,
                w,
            );
            return;
        };
        if m.binding_page {
            use lre_original_menu::native::PHYSICAL_KEYS;
            s.sprite(a, 37, [44, 42, 1236, 678], MUTE, 2.);
            s.text(a, 85, 64, tr("УПРАВЛЕНИЕ   /   КЛАВИШИ", "CONTROLS   /   KEY BINDINGS"), 27., GOLD, 1190);
            for (index, row) in m.rows.iter().enumerate() {
                let [x, y, r, b] = row.r.map(i32::from);
                let x = (x * 1280 + 5000) / 10000;
                let r = (r * 1280 + 5000) / 10000;
                let y = (y * 720 + 5000) / 10000;
                let b = (b * 720 + 5000) / 10000;
                let capture = m.capturing == Some(index);
                let focus = m.capturing.map_or(m.focus == index, |i| i == index);
                let ink = if focus { GOLD } else { WHITE };
                if focus {
                    s.rect([x, y, r, b], DARK);
                }
                if let Action::Bind(i) = row.id {
                    s.text(a, x + 12, y + 9, &row.label, 20., ink, r - 180);
                    s.sprite(
                        a,
                        37,
                        [r - 170, y + 2, r - 4, b - 2],
                        if focus { GOLD } else { MUTE },
                        2.,
                    );
                    s.text(
                        a,
                        r - 148,
                        y + 9,
                        if capture {
                            "..."
                        } else {
                            PHYSICAL_KEYS[m.preview.keys[i] as usize]
                        },
                        20.,
                        ink,
                        r - 7,
                    );
                } else {
                    s.text(
                        a,
                        x + 12,
                        y + 9,
                        &row.label,
                        21.,
                        if focus { GOLD } else { RED },
                        r - 8,
                    );
                }
            }
            let hint = if m.capturing.is_some() {
                tr("Нажми A–Z, 0–9, Shift, Ctrl, Space или Tab. Esc отменяет назначение.", "Press A–Z, 0–9, Shift, Ctrl, Space or Tab. Esc cancels.")
            } else {
                tr("Выбери действие. Если клавиша занята, назначения поменяются местами.", "Choose an action. Assigning an occupied key swaps its bindings.")
            };
            s.text(a, 91, 542, hint, 18., MUTE, 1198);
            s.text(
                a,
                666,
                607,
                tr("Затем нажми «Применить изменения»", "Then select Apply changes"),
                17.,
                MUTE,
                1198,
            );
            return;
        }
        if let Some(seconds) = m.confirm_seconds {
            s.sprite(a, 37, [278, 210, 1002, 502], GOLD, 3.);
            s.text(a, 341, 249, tr("Оставить настройки экрана?", "Keep these display settings?"), 30., GOLD, 970);
            let mode = if m.preview.borderless {
                tr("Без рамок", "Borderless").to_string()
            } else {
                format!("{} × {}", m.preview.window[0], m.preview.window[1])
            };
            s.text(
                a,
                343,
                305,
                &format!("{mode}   /   {} {seconds} {}", tr("Автооткат через", "Reverting in"), tr("с", "s")),
                21.,
                WHITE,
                969,
            );
            s.text(a, 343, 341, tr("Esc вернёт прежние настройки", "Esc restores previous settings"), 17., MUTE, 960);
            for (i, row) in m.rows.iter().enumerate() {
                let x = 355 + i as i32 * 300;
                let ink = if i == m.focus { GOLD } else { WHITE };
                if i == m.focus {
                    s.rect([x, 387, x + 269, 441], [89, 43, 7]);
                }
                s.sprite(a, 37, [x, 387, x + 269, 441], ink, 2.);
                s.text(a, x + 48, 398, &row.label, 23., ink, x + 264);
            }
            return;
        }
        let frame = *a.bounds.get("level2:215").unwrap();
        s.sprite(a, 36, frame, [116, 59, 0], 81.);
        for (id, clr) in [
            ("level2:385", MUTE),
            ("level2:307", MUTE),
            ("level2:433", WHITE),
            ("level2:370", WHITE),
        ] {
            let b = a.bounds[id];
            s.sprite(a, 37, b, clr, 3.);
        }
        s.text(a, 44, 12, tr("НАСТРОЙКИ", "SETTINGS"), 31., GOLD, 368);
        s.text(
            a,
            783,
            21,
            "L E T H A L   R U S T   //   SYS.CONFIG",
            14.,
            MUTE,
            1232,
        );
        s.text(a, 952, 73, tr("ЭКРАН", "DISPLAY"), 24., RED, 1220);
        let p = &m.preview;
        let f = m.rows[m.focus].id;
        let fcolor = |v: bool| if v { GOLD } else { WHITE };
        s.sprite(a, 40, [69, 121, 145, 187], GOLD, 0.); // sourced SpeakingSymbol, only a decorative master-output icon; not an active microphone.
        for row in &m.rows {
            use Action::*;
            let [x, y, r, b] = [row.r[0], row.r[1], row.r[2], row.r[3]].map(i32::from);
            let (x, y, r, b) = (
                (x as f32 * 0.128).round() as i32,
                (y as f32 * 0.072).round() as i32,
                (r as f32 * 0.128).round() as i32,
                (b as f32 * 0.072).round() as i32,
            );
            let id = row.id;
            let active = f == id;
            let disabled = (matches!(id, AA | Scale | Gamma | Contrast | Exposure) && !p.clear)
                || (id == Size && p.borderless);
            let ink = if disabled { MUTE } else { fcolor(active) };
            match id {
                GraphicsTab | ControlsTab | AudioTab => {
                    s.text(
                        a,
                        x + 3,
                        y + 1,
                        &row.label,
                        24.,
                        if active { GOLD } else { RED },
                        r,
                    );
                }
                Language => {
                    s.text(a, x + 3, y + 8, &row.label, 18., ink, x + 176);
                    let left = x + 182;
                    if active {
                        s.rect([left, y, r, b], DARK);
                    }
                    s.sprite(a, 37, [left, y, r, b], if active { GOLD } else { MUTE }, 2.);
                    s.text(a, left + 8, y + 8, "<", 18., ink, left + 25);
                    s.text(a, left + 35, y + 8, tr("Русский", "English"), 19., ink, r - 25);
                    s.text(a, r - 21, y + 8, ">", 18., ink, r);
                }
                Bindings | Apply | Back => {
                    if active {
                        s.rect([x + 3, y + 4, r - 3, b - 4], [91, 44, 8]);
                        s.sprite(a, 37, [x, y, r, b], GOLD, 2.);
                    }
                    s.text(a, x + 6, y + 5, &row.label, 25., GOLD, r);
                }
                Volume | Fov | Mouse | VisorOpacity => {
                    let (v, k) = match id {
                        Volume => (format!("{}%", p.volume), p.volume as f32 / 100.),
                        VisorOpacity => (format!("{}%", p.visor_opacity), p.visor_opacity as f32 / 100.),
                        Mouse => (
                            format!("{}%", p.sensitivity),
                            (p.sensitivity as f32 - 25.) / 225.,
                        ),
                        _ => (
                            format!("{:+}°", p.fov_offset),
                            (p.fov_offset as f32 + 20.) / 50.,
                        ),
                    };
                    s.text(a, x, y, &row.label, 19., ink, r - 60);
                    s.text(a, r - 58, y, &v, 17., ink, r);
                    let (l, rr) = (
                        x + ((r - x) as f32 * 0.145) as i32,
                        x + ((r - x) as f32 * 0.845) as i32,
                    );
                    let ty = y + (b - y) * 7 / 10;
                    let thumb = l + ((rr - l) as f32 * k) as i32;
                    s.text(a, x + 5, ty - 13, "−", 19., ink, l - 3);
                    s.text(a, rr + 9, ty - 13, "+", 19., ink, r);
                    s.sprite(a, 37, [l, ty - 3, rr, ty + 4], MUTE, 1.);
                    s.rect([l, ty - 2, thumb, ty + 3], GOLD);
                    s.rect([thumb - 5, ty - 9, thumb + 6, ty + 10], ink);
                    s.rect([thumb - 2, ty - 5, thumb + 3, ty + 5], [34, 23, 11]);
                }
                Preset | Fps | ViewRange | Scale | Exposure | Gamma | Contrast => {
                    let value = match id {
                        Preset => p.preset_label().to_string(),
                        ViewRange => if p.view_range == 0 { tr("Авто", "Auto").into() } else { format!("{} {}", p.view_range, tr("м", "m")) },
                        Fps => {
                            if p.fps_limit == 0 {
                                tr("Без лимита", "Unlimited").into()
                            } else {
                                p.fps_limit.to_string()
                            }
                        }
                        _ if disabled => "—".into(),
                        Scale => format!("{}%", p.scale),
                        Exposure => format!("{:+.1} EV", f32::from(p.exposure) / 10.),
                        Gamma => format!("{:.2}", f32::from(p.gamma) / 100.),
                        _ => format!("{}%", p.contrast),
                    };
                    let big = id == Preset;
                    let vertical = matches!(id, Exposure | Gamma | Contrast);
                    let left = if vertical {
                        x
                    } else if big {
                        x + 205
                    } else {
                        x + 107
                    };
                    let top = if vertical { y + 21 } else { y + 4 };
                    s.text(
                        a,
                        x + 3,
                        if vertical { y - 3 } else { (y + b) / 2 - 13 },
                        &row.label,
                        if big { 20. } else { 17. },
                        ink,
                        if vertical { r } else { left - 2 },
                    );
                    if active {
                        s.rect([left, top, r, b - 3], DARK);
                    }
                    s.sprite(
                        a,
                        37,
                        [left, top, r, b - 3],
                        if active { GOLD } else { MUTE },
                        2.,
                    );
                    let ty = (top + b) / 2 - if big { 16 } else { 13 };
                    s.text(a, left + 8, ty, "<", 18., ink, left + 27);
                    s.text(
                        a,
                        left + if big { 36 } else { 27 },
                        ty,
                        &value,
                        if big { 21. } else { 17. },
                        ink,
                        r - 22,
                    );
                    s.text(a, r - 17, ty, ">", 18., ink, r);
                }
                AA | Vsync | Invert | ShipShadows | MarchPbr | IntroAnnouncer => {
                    s.text(a, x + 1, y + 8, &row.label, 19., ink, r - 29);
                    let (tx, ty) = (r - 27, y + 10);
                    s.sprite(a, 37, [tx, ty, tx + 23, ty + 23], ink, 2.);
                    if if id == AA {
                        p.clear && p.aa
                    } else if id == IntroAnnouncer {
                        p.intro_announcer
                    } else if id == MarchPbr {
                        p.march_pbr
                    } else if id == ShipShadows {
                        p.ship_shadows
                    } else if id == Vsync {
                        p.vsync
                    } else {
                        p.invert_y
                    } {
                        s.sprite(a, 27, [tx + 3, ty + 3, tx + 20, ty + 20], GOLD, 0.);
                    }
                }
                _ => {
                    let v = match id {
                        Mode => {
                            if p.clear {
                                tr("Чёткий", "Clear").into()
                            } else {
                                tr("Оригинал", "Original").into()
                            }
                        }
                        Window => {
                            if p.borderless {
                                tr("Без рамок", "Borderless").into()
                            } else {
                                tr("В окне", "Windowed").into()
                            }
                        }
                        Size => {
                            if p.borderless {
                                tr("Рабочий стол", "Desktop").into()
                            } else {
                                format!("{} × {}", p.window[0], p.window[1])
                            }
                        }
                        _ => continue,
                    };
                    s.text(a, x, y, &row.label, 19., ink, r);
                    let yy = y + 29;
                    s.sprite(
                        a,
                        37,
                        [x, yy, r, b - 3],
                        if active { GOLD } else { MUTE },
                        2.,
                    );
                    if id == Size {
                        s.text(a, x + 9, yy + 1, "<", 20., ink, x + 36);
                        s.text(a, x + 40, yy + 2, &v, 19., ink, r - 31);
                        s.text(a, r - 24, yy + 1, ">", 20., ink, r);
                    } else {
                        s.text(a, x + 11, yy + 2, &v, 20., ink, r - 39);
                        s.sprite(a, 24, [r - 30, yy + 10, r - 12, yy + 22], ink, 0.);
                    }
                }
            }
        }
        s.text(a, 345, 331, tr("ПОДСКАЗКА", "SHORTCUTS"), 20., RED, 622);
        for (i, (key, what)) in [
            ("TAB", tr("выбор", "select")),
            ("← →", tr("изменить", "adjust")),
            ("ENTER", tr("принять", "confirm")),
            ("ESC", tr("назад", "back")),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 382 + 32 * i as i32;
            s.text(a, 347, y, key, 16., GOLD, 423);
            s.text(a, 433, y, what, 16., MUTE, 608);
        }
        let (t, detail) = match f {
            Action::Language => (
                tr("ЯЗЫК", "LANGUAGE"),
                tr("Язык меню меняется сразу. Нажми «Применить изменения», чтобы сохранить выбор и переключить терминал.",
                   "The menu updates immediately. Apply changes to save your choice and switch the terminal."),
            ),
            Action::Bindings => (
                tr("КЛАВИШИ", "KEY BINDINGS"),
                tr("Настрой движение, бег, прыжок и действия с предметами. Ввод в терминале не изменится.", "Remap movement, jumping and actions. Text input in the terminal stays the same."),
            ),
            Action::ViewRange => (tr("ДАЛЬНОСТЬ СЦЕНЫ", "VIEW DISTANCE"), tr("Авто использует камеру локации. Дальше видно больше геометрии; в тумане разница может быть незаметна.", "Auto uses the scene camera. Longer distances reveal more detail in clear weather.")),
            Action::MarchPbr => (tr("СВЕТ НА MARCH", "MARCH LIGHTING"), tr("Исходный солнечный свет, рельеф и блеск грунта. Экспериментальный режим; выключи для сравнения.", "Experimental sunlight, ground relief and reflections. Turn it off to compare.")),
            Action::ShipShadows => (tr("ТЕНИ КОРАБЛЯ", "SHIP SHADOWS"), tr("Включает карту теней прожектора внутри корабля. Не меняет освещение луны или яркость экрана.", "Enable shadows from the interior spotlight. Moon lighting and screen brightness stay the same.")),
            Action::VisorOpacity => (tr("Визор", "VISOR"), tr("0% - скрыт, 100% - исходный вид. Шкалы HUD остаются видимыми.", "0% hides the visor and 100% restores it. HUD meters stay visible.")),
            Action::Preset => (
                tr("КАЧЕСТВО", "QUALITY"),
                tr("Профиль меняет масштаб, сглаживание и цвет. Ручные правки хранятся в профиле «Свой».", "Presets adjust render scale, smoothing and color. Manual edits use the Custom preset."),
            ),
            Action::Scale => (
                tr("МАСШТАБ РЕНДЕРА", "RENDER SCALE"),
                tr("100% — размер окна. Меньше — выше скорость. Больше — сглаживание за счёт детализации.", "100% matches the window. Lower values improve speed and higher values smooth edges."),
            ),
            Action::Vsync => (
                tr("ВЕРТИКАЛЬНАЯ СИНХРОНИЗАЦИЯ", "VERTICAL SYNC"),
                tr("Синхронизирует вывод кадров с монитором. Доступные режимы зависят от драйвера.", "Match frame presentation to the monitor. Available modes depend on the driver."),
            ),
            Action::Fps => (
                tr("ЧАСТОТА КАДРОВ", "FRAME RATE"),
                tr("Ограничивает отрисовку. Частота расчёта физики остаётся 60 Гц.", "Cap the frame rate. Physics updates remain at 60 Hz."),
            ),
            Action::Exposure => (
                tr("ЭКСПОЗИЦИЯ", "EXPOSURE"),
                tr("Меняет яркость сцены до тоновой коррекции. Шаг 0,1 EV. Нейтральное значение 0.", "Adjust brightness before tone mapping in 0.1 EV steps. Zero is neutral."),
            ),
            Action::Gamma => (
                tr("ГАММА", "GAMMA"),
                tr("Регулирует яркость полутонов. Нейтральное значение 1,00.", "Adjust midtone brightness. 1.00 is neutral."),
            ),
            Action::Contrast => (
                tr("КОНТРАСТ", "CONTRAST"),
                tr("Регулирует разницу светлых и тёмных тонов. Нейтральное значение 100%.", "Adjust the difference between light and dark tones. 100% is neutral."),
            ),
            Action::IntroAnnouncer => (tr("ДИКТОР", "ANNOUNCER"), tr("Вступительная речь из динамика корабля. Громкость игры не меняется.", "The ship speaker's first-day message. Other audio is unaffected.")),
            Action::Volume | Action::AudioTab => (
                tr("ГРОМКОСТЬ", "VOLUME"),
                tr("Меняется только звук игры. Громкость Windows не затрагивается.", "Adjust game audio. Windows volume stays the same."),
            ),
            Action::Window | Action::Size => (
                tr("ВИД ЭКРАНА", "DISPLAY MODE"),
                tr("В режиме без рамок игра использует разрешение рабочего стола.", "Borderless mode uses your desktop resolution."),
            ),
            Action::Fov => (tr("ОБЗОР", "FIELD OF VIEW"), tr("Смещение от штатного угла камеры в градусах.", "Offset the default camera angle in degrees.")),
            Action::Mouse | Action::ControlsTab | Action::Invert => {
                (tr("МЫШЬ", "MOUSE"), tr("Настройки влияют на камеру, но не на курсор меню.", "Adjust camera movement. The menu cursor is unaffected."))
            }
            Action::AA => (
                tr("СГЛАЖИВАНИЕ", "ANTI-ALIASING"),
                tr("Смягчает края. Доступно только при чётком изображении.", "Smooth edges in Clear image mode."),
            ),
            _ => (
                tr("ИЗОБРАЖЕНИЕ", "IMAGE"),
                if p.clear {
                    tr("Чёткий режим без пиксельного фильтра. Для родного разрешения выбери масштаб 100%.", "Clear mode disables the pixel filter. Choose 100% for native resolution.")
                } else {
                    tr("Оригинальный режим использует кадр 860 × 520 и пиксельный фильтр.", "Original mode renders at 860 × 520 with a pixel filter.")
                },
            ),
        };
        s.text(a, 650, 536, t, 19., RED, 1229);
        let mut line = String::new();
        let mut j = 0;
        for word in detail.split_whitespace() {
            if line.chars().count() + word.chars().count() > 46 {
                s.text(a, 651, 562 + j * 22, &line, 17., WHITE, 1224);
                j += 1;
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ')
            }
            line.push_str(word);
        }
        s.text(a, 651, 562 + j * 22, &line, 17., WHITE, 1224);
        if m.dirty {
            s.text(a, 650, 644, tr("! ИЗМЕНЕНИЯ НЕ ПРИМЕНЕНЫ", "! UNAPPLIED CHANGES"), 17., GOLD, 1230);
        } else if !m.status.is_empty() {
            let status = match m.status.as_str() {
                "Настройки сохранены" if !ru => "Settings saved",
                "Прежние настройки восстановлены" if !ru => "Previous settings restored",
                other => other,
            };
            s.text(a, 650, 644, status, 17., MUTE, 1230);
        }
        // Fine phosphor scanlines; only menu pixels, never the clear gameplay target.
        if p.clear {
            return;
        }
        let step = (3. * s.k).round().max(3.) as usize;
        for y in (1..h).step_by(step) {
            for p in s.px[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4) {
                for v in &mut p[..3] {
                    *v = (*v as u16 * 247 / 255) as u8;
                }
            }
        }
    }
}
