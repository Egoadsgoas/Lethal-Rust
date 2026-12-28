use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};
use wgpu as g;
#[derive(PartialEq, Eq, Clone, Default)]
pub struct Data {
    pub menu: Option<lre_original_menu::native::View>,
    pub locked: bool,
    pub authored_hud: bool,
    pub usable: bool,
    pub lever: bool,
    pub supply: bool,
    pub grab_flashlight: bool,
    pub grab_apparatus: bool,
    pub ladder: bool,
    pub cut_speaker: bool,
    pub climbing: bool,
    pub terminal: bool,
    pub desk: Option<crate::client_window::smart_terminal::Page>,
    pub text: String,
    pub input: String,
    pub notice: String,
    pub credits: i32,
    pub scroll: i32,
    pub scan:crate::client_window::scanner::ScanUi,
    pub carried:crate::client_window::scanner::Carried,
    pub local_hp:Option<u8>,
    pub russian:bool,
}
#[path="native_brand.rs"] mod native_brand;
#[path="native_menu_ui.rs"] mod native_menu_ui;
#[path="native_settings_ui.rs"] mod native_settings_ui;
#[path="scan_art.rs"] mod scan_art;
#[path="terminal_overlay.rs"] mod terminal_overlay;
#[path="terminal_preview.rs"] mod terminal_preview;
pub struct Overlay {
    pub(crate) catalogue:terminal_preview::Catalogue,
    scan_art:Option<scan_art::ScanArt>,
    home_frame: Option<native_menu_ui::Frame>,
    settings_fonts:Option<native_settings_ui::SettingsFonts>,
    brand:Option<native_brand::Brand>,
    font: fontdue::Font,
    terminal_fallback: Option<fontdue::Font>,
    pub font_label: String,
    cache: HashMap<(char, u16), (fontdue::Metrics, Vec<u8>)>,
    pipe: g::RenderPipeline,
    layout: g::BindGroupLayout,
    sampler: g::Sampler,
    tex: Option<g::Texture>,
    bg: Option<g::BindGroup>,
    last: Option<Data>,
    size: (u32, u32),
    pub cpu_updates: u64,
}
fn texture(d: &g::Device, w: u32, h: u32) -> g::Texture {
    d.create_texture(&g::TextureDescriptor {
        label: Some("UI cached atlas composite"),
        size: g::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: g::TextureDimension::D2,
        format: g::TextureFormat::Rgba8UnormSrgb,
        usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
fn rect(px: &mut [u8], w: usize, h: usize, x: usize, y: usize, r: usize, b: usize, c: [u8; 4]) {
    for yy in y.min(h)..b.min(h) {
        for xx in x.min(w)..r.min(w) {
            px[(yy * w + xx) * 4..(yy * w + xx) * 4 + 4].copy_from_slice(&c)
        }
    }
}
pub fn plain(s: &str) -> String {
    let mut o = String::new();
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c == '<' {
            if let Some(n) = s[i..].find('>') {
                let tag = &s[i + 1..i + n];
                if [
                    "color",
                    "/color",
                    "b",
                    "/b",
                    "i",
                    "/i",
                    "size",
                    "/size",
                    "alpha",
                    "u",
                    "/u",
                    "voffset",
                    "/voffset",
                    "sprite",
                    "align",
                    "/align",
                    "br",
                    "indent",
                    "/indent",
                    "mspace",
                    "/mspace",
                    "line-height",
                    "/line-height",
                ]
                .contains(&tag.split(['=', ' ']).next().unwrap_or(""))
                {
                    while it.peek().is_some_and(|(j, _)| *j <= i + n) {
                        it.next();
                    }
                    if tag == "br" {
                        o.push('\n')
                    }
                    continue;
                }
            }
        }
        if c != '\r' {
            o.push(c)
        }
    }
    o
}
impl Overlay {
    pub fn new(d: &g::Device, fmt: g::TextureFormat, root: &Path) -> Result<Self, String> {
        let win =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
        let mut candidates = vec![
            (
                root.join("terminal/private/3270-Regular.extracted.ttf"),
                "source IBM 3270 Regular",
            ),
            (
                root.join("terminal/private-font/3270-Regular.ttf"),
                "source 3270 Regular",
            ),
            (
                root.join("terminal/private-output/3270-Regular.ttf"),
                "source 3270 Regular",
            ),
            (win.join("consola.ttf"), "system Consolas"),
            (win.join("segoeui.ttf"), "system Segoe UI"),
        ];
        if let Ok(p) = std::env::var("LRE_SOURCE_FONT") {
            let f = PathBuf::from(p);
            if f.starts_with(root) {
                candidates.insert(0, (f, "configured local font"))
            }
        }
        let (font, label) = candidates
            .into_iter()
            .find_map(|(p, label)| {
                let bytes = fs::read(p).ok()?;
                let f = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()?;
                Some((f, label))
            })
            .ok_or("no available source font or Windows fallback font")?;
        let shader=d.create_shader_module(g::ShaderModuleDescriptor{label:Some("UI over ship"),source:g::ShaderSource::Wgsl(r#"
 @group(0) @binding(0) var tex:texture_2d<f32>;@group(0) @binding(1)var sm:sampler;
 struct V{@builtin(position)p:vec4<f32>,@location(0)uv:vec2<f32>};
 @vertex fn vs(@builtin(vertex_index)i:u32)->V{var v:V;let uv=vec2<f32>(f32((i<<1u)&2u),f32(i&2u));v.p=vec4<f32>(uv.x*2.-1.,1.-uv.y*2.,0.,1.);v.uv=uv;return v;}
 @fragment fn fs(v:V)->@location(0)vec4<f32>{return textureSample(tex,sm,v.uv);}
 "#.into())});
        let pipe = d.create_render_pipeline(&g::RenderPipelineDescriptor {
            label: Some("terminal text overlay"),
            layout: None,
            vertex: g::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(g::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(g::ColorTargetState {
                    format: fmt,
                    blend: Some(g::BlendState::ALPHA_BLENDING),
                    write_mask: g::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let layout = pipe.get_bind_group_layout(0);
        let sampler = d.create_sampler(&g::SamplerDescriptor {
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            scan_art:scan_art::ScanArt::load(root).unwrap_or_else(|e|{eprintln!("source scan HUD disabled: {e}");None}),
            catalogue:terminal_preview::Catalogue::new(root),
            terminal_fallback: (!font.has_glyph('Я')).then(|| {
                ["consola.ttf","segoeui.ttf"].iter().find_map(|name|{
                    fontdue::Font::from_bytes(fs::read(win.join(name)).ok()?,fontdue::FontSettings::default()).ok()
                })
            }).flatten(),
            font,
            home_frame:native_menu_ui::Frame::load(root),
            settings_fonts:native_settings_ui::SettingsFonts::load(root,&win),
            brand:native_brand::Brand::load(root),
            font_label: label.into(),
            cache: Default::default(),
            pipe,
            layout,
            sampler,
            tex: None,
            bg: None,
            last: None,
            size: (0, 0),
            cpu_updates: 0,
        })
    }
    pub(crate) fn canvas_texture(&self)->Option<&g::Texture>{self.tex.as_ref()}
    pub fn invalidate(&mut self) {
        self.last = None;
    }
    fn text(
        &mut self,
        px: &mut [u8],
        w: usize,
        h: usize,
        x: usize,
        y: usize,
        value: &str,
        sz: u16,
        col: [u8; 3],
        max_x: usize,
    ) {
        let mut pen = x as f32;
        let base = y as i32 + sz as i32;
        for ch in value.chars() {
            let (m, b) = self
                .cache
                .entry((ch, sz))
                .or_insert_with(|| {
                    let font=if self.font.has_glyph(ch){&self.font}else{self.terminal_fallback.as_ref().unwrap_or(&self.font)};
                    font.rasterize(ch,f32::from(sz))
                });
            if pen + m.advance_width > max_x as f32 {
                break;
            }
            let xx = pen.round() as i32 + m.xmin;
            let yy = base - m.height as i32 - m.ymin;
            for row in 0..m.height {
                for k in 0..m.width {
                    let a = u32::from(b[row * m.width + k]);
                    if a == 0 {
                        continue;
                    }
                    let sx = xx + k as i32;
                    let sy = yy + row as i32;
                    if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 {
                        continue;
                    }
                    let p = &mut px[(sy as usize * w + sx as usize) * 4
                        ..(sy as usize * w + sx as usize) * 4 + 4];
                    let ba = u32::from(p[3]) * (255 - a) / 255;
                    let oa = a + ba;
                    for c in 0..3 {
                        p[c] = ((u32::from(col[c]) * a + u32::from(p[c]) * ba) / oa) as u8
                    }
                    p[3] = oa as u8;
                }
            }
            pen += m.advance_width;
        }
    }
    pub fn update(&mut self, d: &g::Device, q: &g::Queue, ow: u32, oh: u32, data: &Data) {
        let ratio = if data.menu.is_some() || data.terminal {1.}else{(1280. / ow as f32).min(1.).min(820. / oh as f32)};
        let w = ((ow as f32 * ratio).round() as usize).max(1);
        let h = ((oh as f32 * ratio).round() as usize).max(1);
        let stable=self.last.as_ref().is_some_and(|last|if data.terminal&&data.menu.is_none()&&last.terminal&&last.menu.is_none(){last.desk==data.desk&&last.input==data.input&&last.text==data.text&&last.notice==data.notice&&last.credits==data.credits&&last.scroll==data.scroll}else{last==data});
        if stable && self.size == (w as u32, h as u32) {
            return;
        }
        let mut px = vec![0u8; w * h * 4];
        let sz = if w < 800 { 13 } else { 17 };
        if let Some(m)=&data.menu {self.native_front(&mut px,w,h,m);} else {
        let green = [3, 231, 21];
        if let Some(desk)=&data.desk {
            self.draw_desk(&mut px,w,h,desk,data);
        }else if data.terminal {
            let l = w / 12;
            let r = w - l;
            let t = h / 14;
            let bot = h - t;
            let pad = if w < 750 { 10 } else { 20 };
            rect(&mut px, w, h, l, t, r, bot, [3, 10, 7, 246]);
            rect(&mut px, w, h, l, t, r, (t + 2).min(bot), [3, 231, 21, 255]);
            self.text(
                &mut px,
                w,
                h,
                l + pad,
                t + pad,
                "COMPANY TERMINAL",
                sz + 2,
                green,
                r - pad,
            );
            let num = format!("$ {}", data.credits);
            self.text(
                &mut px,
                w,
                h,
                r.saturating_sub(100 + pad),
                t + pad,
                &num,
                sz,
                green,
                r - pad,
            );
            let field_x = l + pad;
            let move_y = usize::from(sz) + 4;
            let top = t + pad + move_y * 2;
            let text_bottom = bot.saturating_sub(pad + move_y * 2);
            let lines_fit = (text_bottom.saturating_sub(top) / move_y).max(1);
            let width = r.saturating_sub(pad + field_x);
            let cols = (width as f32 / self.font.metrics('M', f32::from(sz)).advance_width.max(1.))
                .floor()
                .max(8.) as usize;
            let mut lines: Vec<String> = vec![];
            for line in plain(&data.text).split('\n') {
                let chars = line.chars().collect::<Vec<_>>();
                if chars.is_empty() {
                    lines.push(String::new())
                } else {
                    for part in chars.chunks(cols) {
                        lines.push(part.iter().collect())
                    }
                }
            }
            let start = data.scroll.max(0) as usize;
            let start = start.min(lines.len().saturating_sub(lines_fit));
            for (i, line) in lines.iter().skip(start).take(lines_fit).enumerate() {
                self.text(
                    &mut px,
                    w,
                    h,
                    field_x,
                    top + i * move_y,
                    line,
                    sz,
                    green,
                    r - pad,
                );
            }
            let input = format!("> {}_", data.input);
            self.text(
                &mut px,
                w,
                h,
                field_x,
                text_bottom,
                &input,
                sz + 1,
                [151, 255, 162],
                r - pad,
            );
            self.text(
                &mut px,
                w,
                h,
                field_x,
                bot.saturating_sub(pad + usize::from(sz)),
                "ENTER  send     ESC  leave     PGUP / PGDN  scroll",
                sz.saturating_sub(3),
                [113, 157, 120],
                r - pad,
            );
        } else if !data.authored_hud
            || !data.locked
            || data.usable
            || data.lever
            || data.supply
            || data.grab_apparatus
            || data.grab_flashlight
            || data.ladder
            || data.cut_speaker
            || data.climbing
        {
            let x = w / 2;
            let y = h / 2;
            rect(
                &mut px,
                w,
                h,
                x.saturating_sub(2),
                y.saturating_sub(2),
                x + 3,
                y + 3,
                [10, 13, 16, 170],
            );
            rect(&mut px, w, h, x, y, x + 2, y + 2, [245, 245, 239, 240]);
            let hint = if !data.locked {
                "Click to look  |  WASD move  |  E use  |  Esc free mouse"
            } else if data.climbing {
                "W / S   CLIMB LADDER"
            } else if data.cut_speaker {
                if data.russian {"E   ВЫКЛЮЧИТЬ ДИНАМИК"} else {"E   CUT SPEAKER"}
            } else if data.ladder {
                "E   USE LADDER"
            } else if data.grab_apparatus {
                "E   GRAB APPARATUS"
            } else if data.grab_flashlight {
                "E   PICK UP FLASHLIGHT"
            } else if data.supply {
                "E   OPEN DELIVERY"
            } else if data.lever {
                "HOLD E   SHIP LEVER"
            } else if data.usable {
                "E   USE TERMINAL"
            } else {
                "WASD move  |  E use  |  Esc free mouse"
            };
            let width = (hint.len() * 8 + 22).min(w.saturating_sub(12));
            rect(
                &mut px,
                w,
                h,
                8,
                h.saturating_sub(44),
                8 + width,
                h.saturating_sub(8),
                [9, 15, 19, 201],
            );
            self.text(
                &mut px,
                w,
                h,
                16,
                h.saturating_sub(36),
                hint,
                14,
                [230, 237, 235],
                w.saturating_sub(10),
            );
        }
        if !data.terminal {
            self.draw_scan_ui(&mut px,w,h,&data.scan,data.russian);
            self.draw_carried(&mut px,w,h,data.carried,data.russian);
            if data.authored_hud {if let Some(hp)=data.local_hp {
                let size=((h*15/720).clamp(10,26)) as u16;
                let color=match hp {75..=100=>[197,218,191],35..=74=>[245,172,78],_=>[247,100,86]};
                self.text(&mut px,w,h,w*105/1000,h*311/1000,&format!("{hp}%"),size,color,w);
                if hp==0 {self.text(&mut px,w,h,w*39/100,h*45/100,if data.russian{"ЭКИПАЖ ПОГИБ"}else{"CREW LOST"},size.saturating_mul(2),color,w);}
            }}
        }
        if !data.terminal && !data.notice.is_empty() {
            self.text(
                &mut px,
                w,
                h,
                12,
                8,
                &data.notice,
                14,
                [255, 194, 88],
                w.saturating_sub(10),
            );
        }
        }
        if self.size != (w as u32, h as u32) || self.tex.is_none() {
            self.size = (w as u32, h as u32);
            let t = texture(d, w as u32, h as u32);
            let view = t.create_view(&Default::default());
            let bg = d.create_bind_group(&g::BindGroupDescriptor {
                label: Some("overlay"),
                layout: &self.layout,
                entries: &[
                    g::BindGroupEntry {
                        binding: 0,
                        resource: g::BindingResource::TextureView(&view),
                    },
                    g::BindGroupEntry {
                        binding: 1,
                        resource: g::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.bg = Some(bg);
            self.tex = Some(t)
        }
        let tx = self.tex.as_ref().unwrap();
        q.write_texture(
            tx.as_image_copy(),
            &px,
            g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w as u32 * 4),
                rows_per_image: Some(h as u32),
            },
            tx.size(),
        );
        self.last = Some(data.clone());
        self.cpu_updates += 1;
    }
    pub fn draw(&self, enc: &mut g::CommandEncoder, view: &g::TextureView) {
        if let Some(bg) = &self.bg {
            let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("terminal overlay"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: g::Operations {
                        load: g::LoadOp::Load,
                        store: g::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            p.set_pipeline(&self.pipe);
            p.set_bind_group(0, bg, &[]);
            p.draw(0..3, 0..1)
        }
    }
}
