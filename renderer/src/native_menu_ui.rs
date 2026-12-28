use super::*;
use lre_original_menu::native::{Page, View};
pub(super) struct Frame {
    rgba: Vec<u8>,
    n: usize,
}
impl Frame {
    pub fn load(root: &Path) -> Option<Self> {
        let p = root.join("menu/private/home-sprites/level2-1504.png");
        let mut d = png::Decoder::new(std::io::BufReader::new(fs::File::open(p).ok()?));
        d.set_transformations(png::Transformations::normalize_to_color8());
        let mut r = d.read_info().ok()?;
        if r.info().width != 396 || r.info().height != 396 {
            return None;
        }
        let mut b = vec![0; r.output_buffer_size()?];
        let i = r.next_frame(&mut b).ok()?;
        if i.color_type != png::ColorType::Rgba {
            return None;
        }
        Some(Self { rgba: b, n: 396 })
    }
    fn draw(&self, px: &mut [u8], w: usize, h: usize) {
        let (x0, x1, y0, y1) = (w * 17 / 1000, w * 973 / 1000, h * 35 / 1000, h * 972 / 1000);
        let span = |a: usize, n: usize| {
            let a = a as f32;
            let n = n as f32;
            let border = (h as f32 / 27.).clamp(6., 30.);
            let last = (self.n - 1) as f32;
            if a < border {
                (a / border * 72.) as usize
            } else if n - a < border {
                (last - (n - a) / border * 72.).max(0.) as usize
            } else {
                (72. + (a - border) / (n - 2. * border) * (last - 144.)) as usize
            }
        };
        for y in y0..y1 {
            let sy = span(y - y0, y1 - y0);
            for x in x0..x1 {
                let sx = span(x - x0, x1 - x0);
                let i = (sy * self.n + sx) * 4;
                let a = self.rgba[i + 3] as u32;
                if a == 0 {
                    continue;
                }
                let k = (y * w + x) * 4;
                for (c, tint) in [116u32, 59, 0].into_iter().enumerate() {
                    let src = self.rgba[i + c] as u32 * tint / 255;
                    px[k + c] = ((px[k + c] as u32 * (255 - a) + src * a) / 255) as u8
                }
            }
        }
    }
}
impl Overlay {
    pub(super) fn native_front(&mut self, px: &mut [u8], w: usize, h: usize, m: &View) {
        if m.page==Page::Settings {self.settings_dashboard(px,w,h,m);return;}
        let red = [235, 64, 43];
        let orange = [234, 123, 53];
        let dim = [165, 88, 46];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let y = i / w;
            let x = i % w;
            let a = (x as f32 / w as f32 - 0.65).abs() + (y as f32 / h as f32 - 0.25).abs();
            let shade = (12. - 7. * a).max(0.) as u8;
            p.copy_from_slice(&[shade + u8::from(y % 3 == 0) * 2, shade / 3, shade / 4, 255])
        }
        if let Some(frame) = &self.home_frame {
            frame.draw(px, w, h)
        }
        let k = (w as f32 / 1280.).min(h as f32 / 720.);
        let sz = |px: f32| (px * k).round().clamp(9., 165.) as u16;
        let text =
            |ov: &mut Self, buf: &mut [u8], x: f64, y: f64, s: &str, size: f32, col: [u8; 3]| {
                ov.menu_text(
                    buf,
                    w,
                    h,
                    (x * w as f64) as usize,
                    (y * h as f64) as usize,
                    s,
                    sz(size),
                    col,
                    w * 96 / 100,
                )
            };
        match m.page {
            Page::Home => {
                text(self, px, 0.055, 0.083, if m.preview.is_russian() {"// КОМПЬЮТЕР КОМПАНИИ"} else {"// COMPANY COMPUTER"}, 16., dim);
                if let Some(b)=&self.brand{b.draw(px,w,h)}else{text(self,px,0.315,0.14,"LETHAL RUST",65.,red);}
                text(
                    self,
                    px,
                    0.328,
                    0.475,
                    if m.preview.is_russian() {"НАТИВНЫЙ КЛИЕНТ   /   ТЕРМИНАЛ УПРАВЛЕНИЯ"} else {"NATIVE CLIENT   /   OPERATIONS TERMINAL"},
                    13.,
                    dim,
                );
            }
            Page::Campaign=>{
                text(self,px,0.12,0.085,if m.preview.is_russian(){"ВЫБОР СЛОТА"}else{"CAMPAIGN SLOT"},34.,red);
                text(self,px,0.12,0.175,if m.preview.is_russian(){"Автосохранение после выхода на орбиту"}else{"Autosave after returning to orbit"},17.,dim);
                text(self,px,0.12,0.695,if m.preview.is_russian(){"Груз на борту сохраняется. Выложите предметы."}else{"Ship cargo saved. Drop items before leaving."},17.,dim);
            }
            Page::Settings => {
                text(self, px, 0.065, 0.069, "SYSTEM SETTINGS", 34., red);
            }
        }
        for (i, row) in m.rows.iter().enumerate() {
            let [x, y, r, b] = row.r;
            let x = w * x as usize / 10000;
            let y = h * y as usize / 10000;
            let r = w * r as usize / 10000;
            let b = h * b as usize / 10000;
            let selected = m.focus == i;
            if selected {
                rect(px, w, h, x.saturating_sub(6), y, r, b, [75, 31, 16, 255]);
                rect(
                    px,
                    w,
                    h,
                    x.saturating_sub(7),
                    y,
                    x.saturating_sub(4),
                    b,
                    [255, 125, 49, 255],
                );
            }
            self.menu_text(
                px,
                w,
                h,
                x + 3,
                y + (b - y) / 12,
                &format!("> {}", row.label),
                sz(if m.page == Page::Home { 27. } else { 22. }),
                if selected { [255, 175, 96] } else { orange },
                r.max(x + 4),
            );
        }
        if m.page == Page::Settings {
            text(
                self,
                px,
                0.066,
                0.855,
                if m.status.is_empty() {
                    "Mouse / arrows: select     Left / Right: adjust     Enter: confirm"
                } else {
                    &m.status
                },
                15.,
                dim,
            );
        } else if m.page==Page::Campaign {
            if !m.status.is_empty(){text(self,px,0.12,0.80,&m.status,15.,orange);}
        } else {
            if m.status.is_empty(){text(self, px, 0.59, 0.885, if m.preview.is_russian() {"ESC  /  МЕНЮ ПАУЗЫ"} else {"ESC  /  PAUSE MENU"}, 15., dim);}else{text(self,px,0.055,0.48,&m.status,15.,orange);}
        }
    }
}
