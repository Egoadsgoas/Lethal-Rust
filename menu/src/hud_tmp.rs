//! Bound to three original normal-weight, top-left TMP labels on the visor.
use crate::{hud_sprite::HudVertex, visor_hud::HudQuad};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, Deserialize)]
pub struct ExperimentationIntro {
    pub source: String,
    pub header: String,
    pub summary: String,
    pub risk_level: Option<String>,
}
#[derive(Debug, Deserialize)]
struct Label {
    text: String,
    font: String,
    material: String,
    size: [f32; 2],
    pivot: [f32; 2],
    color: [f32; 4],
    font_size: f32,
    character_spacing: f32,
    line_spacing: f32,
    paragraph_spacing: f32,
    extra_padding: bool,
}
#[derive(Debug, Deserialize)]
struct Font {
    name: String,
    material: String,
    fallbacks: Vec<String>,
    dynamic_cmap: Vec<u32>,
    pages: Vec<AtlasPage>,
    characters: BTreeMap<u32, Character>,
    glyphs: BTreeMap<u32, Glyph>,
    pairs: BTreeMap<u32, Pair>,
    point_size: f32,
    scale: f32,
    line_height: f32,
    ascent: f32,
    descent: f32,
    baseline: f32,
    tab_width: f32,
    tab_size: f32,
    normal_style: f32,
    normal_spacing: f32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct AtlasPage {
    pub source: String,
    /// Relative to the local metadata directory. Alpha8, PNG RGB is all zero.
    pub file: Option<String>,
    pub size: [u32; 2],
    pub sha256: Option<String>,
}
#[derive(Debug, Clone, Copy, Deserialize)]
struct Character {
    glyph: u32,
    scale: f32,
}
#[derive(Debug, Clone, Copy, Deserialize)]
struct Glyph {
    size: [f32; 2],
    bearing: [f32; 2],
    advance: f32,
    rect: [f32; 4],
    scale: f32,
    page: usize,
}
#[derive(Debug, Clone, Copy, Deserialize)]
struct Pair {
    first: [f32; 4],
    second: [f32; 4],
    flags: u32,
}
#[derive(Debug, Deserialize)]
struct Material {
    floats: BTreeMap<String, f32>,
    colors: BTreeMap<String, Channels>,
    keywords: Vec<String>,
}
#[derive(Debug, Clone, Copy, Deserialize)]
struct Channels {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}
impl Channels {
    fn rgba(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfParams {
    pub face: [f32; 4],
    pub outline: [f32; 4],
    pub underlay: [f32; 4],
    pub face_dilate: f32,
    pub weight_normal: f32,
    pub outline_width: f32,
    pub outline_softness: f32,
    pub underlay_on: bool,
    pub underlay_offset: [f32; 2],
    pub underlay_softness: f32,
    pub underlay_dilate: f32,
    pub gradient_scale: f32,
    pub ratios: [f32; 3],
    pub scale_xy: [f32; 2],
    pub perspective_filter: f32,
    /// Managed ShaderUtilities.GetPadding, not the font packing padding.
    pub mesh_padding_px: f32,
}
#[derive(Debug)]
pub struct GlyphBatch {
    pub font: String,
    pub atlas: AtlasPage,
    pub sdf: SdfParams,
    pub vertices: Vec<HudVertex>,
    pub indices: Vec<u16>,
}
#[derive(Debug)]
pub struct TmpRun {
    pub batches: Vec<GlyphBatch>,
    pub color: [u8; 4],
    /// Local y-up baseline of each row containing glyphs (explicit/soft wrap accounted for).
    pub baselines: Vec<f32>,
    pub glyph_count: usize,
    pub substitutions: Vec<(char, char)>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum GlyphLookup {
    Baked {
        font: String,
        glyph: u32,
        rendered: char,
    },
    RequiresNativeDynamicAtlas {
        font: String,
        character: char,
    },
    RequiresSourceSprite {
        character: char,
    },
}
#[derive(Debug, Deserialize)]
pub struct SourceTmp {
    schema: u32,
    experiment: ExperimentationIntro,
    settings: String,
    missing: u32,
    fallback_font: String,
    fallback_sprite_codes: Vec<u32>,
    match_material_preset: bool,
    fields: BTreeMap<String, Label>,
    fonts: BTreeMap<String, Font>,
    materials: BTreeMap<String, Material>,
    #[serde(skip)]
    site_layout: Option<serde_json::Value>,
}
const SYNTHESIZED: &[u32] = &[3, 9, 10, 11, 13, 1564, 8203, 8206, 8207, 8232, 8233, 8288];
const ZERO_GLYPH: Glyph = Glyph {
    size: [0.; 2],
    bearing: [0.; 2],
    advance: 0.,
    rect: [0.; 4],
    scale: 1.,
    page: 0,
};
#[derive(Clone, Copy)]
struct Resolved<'a> {
    font_id: &'a str,
    font: &'a Font,
    shown: char,
    gid: u32,
    char_scale: f32,
    glyph: Glyph,
}
enum LoadChoice<'a> {
    Found(Resolved<'a>),
    Dynamic(&'a str, char),
    Sprite(char),
    Absent,
}
impl SourceTmp {
    /// Input directory is the owner-local menu/private/hud-tmp export.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(dir.join("metadata.json")).map_err(|e| e.to_string())?;
        let mut source: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let expected_count = match source.schema {
            1 => 3,
            2 => 5,
            _ => return Err("unsupported original TMP schema".into()),
        };
        if source.settings != "resources.assets:1038"
            || source.experiment.source != "sharedassets3.assets:34528"
            || source.fields.len() != expected_count
            || ["level3:6759", "level3:6689", "level3:6695"]
                .iter()
                .any(|id| !source.fields.contains_key(*id))
            || source.fonts.len() != 4
            || source.missing != 9633
            || !source.match_material_preset
        {
            return Err("unsupported authored TMP label dataset".into());
        }
        if source.schema == 2 {
            let path = dir.join("site-layout.json");
            let data = std::fs::read(path).map_err(|e| e.to_string())?;
            let layout: serde_json::Value =
                serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            let nodes = layout["hud"]["nodes"]
                .as_array()
                .ok_or("no original Site labels in sidecar")?;
            if layout["schema"] != 1
                || layout["source_scene"] != "level3"
                || layout["site"] != "level3:5840"
                || layout["level_asset"] != source.experiment.source
                || nodes.len() != 2
                || source.experiment.risk_level.as_deref() != Some("D")
            {
                return Err("unsupported original Site label source".into());
            }
            for (node, id) in nodes.iter().zip(["level3:6690", "level3:6696"]) {
                let comp = &node["source_component"];
                let source_label = source
                    .fields
                    .get(id)
                    .ok_or("missing original Site label font row")?;
                let leaf = node["root_to_leaf"]
                    .as_array()
                    .and_then(|a| a.last())
                    .ok_or("missing original Site rect")?;
                if comp["id"] != id
                    || comp["fields"]["m_fontAsset"]["ref"] != source_label.font
                    || comp["fields"]["m_sharedMaterial"]["ref"] != source_label.material
                    || comp["fields"]["m_text"] != source_label.text
                    || leaf["transform"]["m_Father"]["ref"] != "level3:5840"
                {
                    return Err("original Site label PPtr/rect mismatch".into());
                }
            }
            source.site_layout = Some(layout);
        }
        Ok(source)
    }
    /// Extend the validated local v81 dataset only with the authored PlanetDescription.
    pub fn bind_orbit_label(&mut self, data: serde_json::Value)->Result<(),String>{
        let l:Label=serde_json::from_value(data).map_err(|e|e.to_string())?;
        if l.font!="sharedassets0.assets:60" || l.material!="sharedassets0.assets:2" || l.font_size!=27.3 || l.pivot!=[0.5;2] || l.size[0]<400. || l.size[0]>455. || l.size[1]<250. || l.size[1]>315. || !self.fonts.contains_key(&l.font) || !self.materials.contains_key(&l.material) {return Err("unexpected v81 orbital TMP binding".into())}
        self.fields.insert("level3:6733".into(),l); Ok(())
    }
    /// Original saved (inactive) layout. The renderer can clone it and apply
    /// its separately decoded Site animation before calling authored_quads.
    pub fn site_layout(&self) -> Option<&serde_json::Value> {
        self.site_layout.as_ref()
    }
    pub fn site_quads(&self, display: [u32; 2]) -> Result<Vec<HudQuad>, String> {
        crate::visor_hud::authored_quads(
            self.site_layout()
                .ok_or("Site labels not present in legacy TMP source")?,
            display,
        )
    }
    pub fn experimentation(&self) -> &ExperimentationIntro {
        &self.experiment
    }
    pub fn font_for_component(&self, component: &str) -> Option<(&str, &str)> {
        let lab = self.fields.get(component)?;
        Some((&lab.font, &self.fonts.get(&lab.font)?.name))
    }
    fn lookup_font<'a>(&'a self, id: &'a str, ch: char, depth: usize) -> LoadChoice<'a> {
        if depth > 8 {
            return LoadChoice::Absent;
        }
        let Some(f) = self.fonts.get(id) else {
            return LoadChoice::Absent;
        };
        let u = ch as u32;
        if let Some(c) = f.characters.get(&u) {
            if let Some(g) = f.glyphs.get(&c.glyph) {
                return LoadChoice::Found(Resolved {
                    font_id: id,
                    font: f,
                    shown: ch,
                    gid: c.glyph,
                    char_scale: c.scale,
                    glyph: *g,
                });
            }
            return LoadChoice::Absent;
        }
        if f.dynamic_cmap.binary_search(&u).is_ok() {
            return LoadChoice::Dynamic(id, ch);
        }
        if SYNTHESIZED.contains(&u) {
            return LoadChoice::Found(Resolved {
                font_id: id,
                font: f,
                shown: ch,
                gid: 0,
                char_scale: 1.,
                glyph: ZERO_GLYPH,
            });
        }
        for f in &f.fallbacks {
            let r = self.lookup_font(f, ch, depth + 1);
            if !matches!(r, LoadChoice::Absent) {
                return r;
            }
        }
        LoadChoice::Absent
    }
    fn resolve<'a>(&'a self, font: &'a str, ch: char) -> LoadChoice<'a> {
        for id in [font, &self.fallback_font] {
            let r = self.lookup_font(id, ch, 0);
            if !matches!(r, LoadChoice::Absent) {
                return r;
            }
        }
        if self.fallback_sprite_codes.contains(&(ch as u32)) {
            return LoadChoice::Sprite(ch);
        }
        let missing = char::from_u32(self.missing).expect("validated U+25A1");
        for (id, ch) in [
            (font, missing),
            (&self.fallback_font, missing),
            (font, ' '),
            (font, '\u{3}'),
        ] {
            let r = self.lookup_font(id, ch, 0);
            if !matches!(r, LoadChoice::Absent) {
                return r;
            }
        }
        LoadChoice::Absent
    }
    pub fn lookup(&self, component: &str, ch: char) -> Result<GlyphLookup, String> {
        let l = self
            .fields
            .get(component)
            .ok_or("not a supported original TMP HUD label")?;
        Ok(match self.resolve(&l.font, ch) {
            LoadChoice::Found(r) => GlyphLookup::Baked {
                font: r.font_id.into(),
                glyph: r.gid,
                rendered: r.shown,
            },
            LoadChoice::Dynamic(id, character) => GlyphLookup::RequiresNativeDynamicAtlas {
                font: id.into(),
                character,
            },
            LoadChoice::Sprite(character) => GlyphLookup::RequiresSourceSprite { character },
            LoadChoice::Absent => return Err("original replacement glyph unavailable".into()),
        })
    }
    pub fn run_for_quad(
        &self,
        quad: &HudQuad,
        display: [u32; 2],
        text_override: Option<&str>,
    ) -> Result<TmpRun, String> {
        let label = self
            .fields
            .get(&quad.component)
            .ok_or("not a supported original TMP HUD label")?;
        if quad.fields["m_fontAsset"]["ref"].as_str() != Some(&label.font)
            || quad.fields["m_sharedMaterial"]["ref"].as_str() != Some(&label.material)
        {
            return Err("original TMP label binding differs".into());
        }
        let input = text_override.unwrap_or(&label.text);
        // Original authored text/runtime mission strings are plain. Refuse rather than emulate
        // unsupported rich text tags, soft hyphens, or changing alignment.
        if input.chars().count() > 4096
            || input.contains(['<', '\0', '\u{ad}'])
            || input.contains('\\')
        {
            return Err("outside bounded original TMP plain-text assembly".into());
        }
        let mut substitutions = Vec::new();
        let data = input
            .chars()
            .map(|ch| match self.resolve(&label.font, ch) {
                LoadChoice::Found(r) => {
                    if r.shown != ch {
                        substitutions.push((ch, r.shown));
                    }
                    Ok(r)
                }
                LoadChoice::Dynamic(id, ch) => Err(format!(
                    "original TMP dynamic FontEngine atlas needed: {id} U+{:04X}",
                    ch as u32
                )),
                LoadChoice::Sprite(ch) => Err(format!(
                    "original TMP SpriteAsset renderer needed for U+{:04X}",
                    ch as u32
                )),
                LoadChoice::Absent => Err("native TMP replacement missing".into()),
            })
            .collect::<Result<Vec<_>, String>>()?;
        let base = &self.fonts[&label.font];
        let em = label.font_size * 0.01;
        let base_scale = label.font_size / base.point_size * base.scale;
        let base_gap = base.line_height - (base.ascent - base.descent);
        let calc = |g: Resolved<'_>| {
            label.font_size / g.font.point_size * g.font.scale * g.char_scale * g.glyph.scale
        };
        let mut row_lo = 0;
        let mut line_offset = 0.;
        let mut lines = Vec::new();
        let mut packed = Vec::new();
        let mut first_asc = None;
        while row_lo < data.len() {
            let mut cursor: f32 = 0.;
            let mut row_max_asc = f32::MIN;
            let mut row_min_desc = f32::MAX;
            let mut row = Vec::new();
            let mut break_after = None;
            let mut row_end = row_lo;
            let mut paragraph = false;
            for i in row_lo..data.len() {
                let g = data[i];
                let scale = calc(g);
                let ch = g.shown;
                let visible = !ch.is_whitespace() && !matches!(ch, '\u{3}' | '\u{200b}');
                if visible
                    && i != row_lo
                    && cursor.abs() + g.glyph.advance * scale > label.size[0] + 0.0001
                {
                    // This path is the original saved whitespace/hyphen state for source ASCII.
                    // An unbreakable overflowing word is outside the scoped label rendering.
                    let Some((r, j, a, d)) = break_after else {
                        return Err(
                            "longer than one authored TMP line without a source break".into()
                        );
                    };
                    row.truncate(r);
                    row_end = j;
                    row_max_asc = a;
                    row_min_desc = d;
                    break;
                }
                if i == row_lo || !ch.is_whitespace() {
                    row_max_asc = row_max_asc.max(g.font.ascent * scale);
                    row_min_desc = row_min_desc.min(g.font.descent * scale);
                }
                let mut adjust = [0.; 4];
                let mut spacing = label.character_spacing;
                if let Some(next) = data.get(i + 1) {
                    if let Some(p) = g.font.pairs.get(&((next.gid << 16) | g.gid)) {
                        adjust = p.first;
                        if p.flags != 0 {
                            return Err("unreviewed original TMP pair lookup flags".into());
                        }
                    }
                }
                if i > 0 {
                    if let Some(p) = g.font.pairs.get(&((g.gid << 16) | data[i - 1].gid)) {
                        for (a, v) in adjust.iter_mut().zip(p.second) {
                            *a += v;
                        }
                        if p.flags != 0 {
                            return Err("unreviewed original TMP pair lookup flags".into());
                        }
                    }
                }
                if visible {
                    row.push((g, cursor, scale, adjust));
                }
                if ch == '\t' {
                    let tab = g.font.tab_width * g.font.tab_size * scale;
                    let to = (cursor / tab).ceil() * tab;
                    cursor = if to > cursor { to } else { cursor + tab };
                } else {
                    if !spacing.is_finite() {
                        spacing = 0.;
                    }
                    cursor += (g.glyph.advance + adjust[2]) * scale
                        + (g.font.normal_spacing + spacing) * em;
                }
                row_end = i + 1;
                if ch == '\r' {
                    cursor = 0.;
                }
                if matches!(ch, '\n' | '\u{b}' | '\u{2028}' | '\u{2029}' | '\u{3}') {
                    paragraph = matches!(ch, '\n' | '\u{2029}');
                    break;
                }
                if (ch.is_whitespace() || ch == '-' || ch == '\u{200b}')
                    && !matches!(
                        ch,
                        '\u{a0}' | '\u{2007}' | '\u{2011}' | '\u{202f}' | '\u{2060}'
                    )
                {
                    break_after = Some((row.len(), i + 1, row_max_asc, row_min_desc));
                }
            }
            let anchor_asc = *first_asc.get_or_insert(row_max_asc);
            let top = label.size[1] * (1. - label.pivot[1]);
            if !row.is_empty() {
                lines.push((top - anchor_asc) - line_offset);
            }
            packed.extend(row.into_iter().map(|p| (p, line_offset)));
            if row_end <= row_lo {
                return Err("original TMP row made no progress".into());
            }
            if row_end < data.len() {
                let next = data[row_end];
                let boundary = if paragraph {
                    row_max_asc
                } else {
                    next.font.ascent * calc(next)
                };
                let spacing = label.line_spacing
                    + if paragraph {
                        label.paragraph_spacing
                    } else {
                        0.
                    };
                line_offset += -row_min_desc + boundary + base_gap * base_scale + spacing * em;
            }
            row_lo = row_end;
        }
        let mut run = TmpRun {
            batches: Vec::new(),
            color: label
                .color
                .map(|v| (v.clamp(0., 1.) * 255.).round_ties_even() as u8),
            glyph_count: packed.len(),
            baselines: lines,
            substitutions,
        };
        let baseline_anchor = (label.size[1] * (1. - label.pivot[1])) - first_asc.unwrap_or(0.);
        let offset_x = -label.size[0] * label.pivot[0];
        let mut batch_ix = BTreeMap::new();
        for ((g, cursor, scale, adjust), dy) in packed {
            let atlas = g
                .font
                .pages
                .get(g.glyph.page)
                .ok_or("original TMP atlas page missing")?;
            if atlas.file.is_none() {
                return Err("no native atlas pixels for original emitted glyph".into());
            }
            let key = (g.font_id, g.glyph.page);
            let ix = if let Some(&v) = batch_ix.get(&key) {
                v
            } else {
                let ix = run.batches.len();
                let sdf = self.sdf(label, g.font)?;
                run.batches.push(GlyphBatch {
                    font: g.font_id.into(),
                    atlas: atlas.clone(),
                    sdf,
                    vertices: Vec::new(),
                    indices: Vec::new(),
                });
                batch_ix.insert(key, ix);
                ix
            };
            let b = &mut run.batches[ix];
            let p = b.sdf.mesh_padding_px;
            let weight = g.font.normal_style / 4. * b.sdf.gradient_scale * b.sdf.ratios[0];
            let p = if weight + p > b.sdf.gradient_scale {
                b.sdf.gradient_scale - weight
            } else {
                p
            };
            let sdf_baseline = g.font.baseline
                * (label.font_size / g.font.point_size * g.font.scale)
                * g.font.scale;
            let left = cursor + (g.glyph.bearing[0] - p - weight + adjust[0]) * scale;
            let top = sdf_baseline + (g.glyph.bearing[1] + p + adjust[1]) * scale - dy;
            let bot = top - (g.glyph.size[1] + p * 2.) * scale;
            let right = left + (g.glyph.size[0] + p * 2. + weight * 2.) * scale;
            let [x, y, w, h] = g.glyph.rect;
            let [aw, ah] = atlas.size.map(|v| v as f32);
            let uv_min = [(x - p - weight) / aw, (y - p - weight) / ah];
            let uv_max = [(x + p + weight + w) / aw, (y + p + weight + h) / ah];
            let index = u16::try_from(b.vertices.len()).map_err(|e| e.to_string())?;
            for (p, uv) in [
                ([left, bot], uv_min),
                ([left, top], [uv_min[0], uv_max[1]]),
                ([right, top], uv_max),
                ([right, bot], [uv_max[0], uv_min[1]]),
            ] {
                b.vertices.push(project(
                    quad,
                    display,
                    label,
                    [p[0] + offset_x, p[1] + baseline_anchor],
                    uv,
                )?);
            }
            b.indices
                .extend([index, index + 1, index + 2, index + 2, index + 3, index]);
        }
        Ok(run)
    }
    fn sdf(&self, l: &Label, f: &Font) -> Result<SdfParams, String> {
        let target = self
            .materials
            .get(&f.material)
            .ok_or("original TMP fallback material missing")?;
        let style = self
            .materials
            .get(&l.material)
            .ok_or("original TMP label material missing")?;
        // TMP_MaterialManager copies the source material, replacing atlas-related
        // scalars from the target selected when matchMaterialPreset is true.
        let style_float = |k: &str| style.floats.get(k).copied().unwrap_or(0.);
        let col = |k: &str| {
            style
                .colors
                .get(k)
                .copied()
                .map(Channels::rgba)
                .unwrap_or([0.; 4])
        };
        let float = |k: &str| target.floats.get(k).copied().unwrap_or(0.);
        let kw = |k: &str| style.keywords.iter().any(|s| s == k);
        let gradient_scale = float("_GradientScale");
        if gradient_scale <= 0. {
            return Err("original TMP material is not signed-distance field".into());
        }
        let face = style_float("_FaceDilate");
        let softness = style_float("_OutlineSoftness");
        let width = style_float("_OutlineWidth");
        let underlay_on = kw("UNDERLAY_ON");
        let ux = style_float("_UnderlayOffsetX");
        let uy = style_float("_UnderlayOffsetY");
        let us = style_float("_UnderlaySoftness");
        let ud = style_float("_UnderlayDilate");
        let gn = style_float("_GlowOffset");
        let go = style_float("_GlowOuter");
        let weight = float("_WeightNormal").max(float("_WeightBold")) / 4.;
        let ratios = if kw("RATIOS_OFF") {
            [1.; 3]
        } else {
            let usable = gradient_scale - 1.;
            let remaining = (usable - (weight + face) * usable).max(0.);
            [
                usable / (gradient_scale * (weight + face + width + softness).max(1.)),
                remaining / (gradient_scale * (gn + go).max(1.)),
                remaining / (gradient_scale * (ux.abs().max(uy.abs()) + ud + us).max(1.)),
            ]
        };
        let face_padding = face * ratios[0];
        let mut p = (width * ratios[0] + softness * ratios[0] + face_padding).max(
            face_padding
                + if kw("GLOW_ON") {
                    gn * ratios[1] + go * ratios[1]
                } else {
                    0.
                },
        );
        if underlay_on {
            let base = face_padding + ud * ratios[2] + us * ratios[2];
            p = p
                .max(base - ux * ratios[2])
                .max(base - uy * ratios[2])
                .max(base + ux * ratios[2])
                .max(base + uy * ratios[2]);
        }
        let padding =
            (0f32.max(p) + if l.extra_padding { 4. } else { 0. }).min(1.) * gradient_scale + 1.25;
        Ok(SdfParams {
            face: col("_FaceColor"),
            outline: col("_OutlineColor"),
            underlay: col("_UnderlayColor"),
            face_dilate: face,
            weight_normal: float("_WeightNormal"),
            outline_width: width,
            outline_softness: softness,
            underlay_on,
            underlay_offset: [ux, uy],
            underlay_softness: us,
            underlay_dilate: ud,
            gradient_scale,
            ratios,
            scale_xy: [style_float("_ScaleX"), style_float("_ScaleY")],
            perspective_filter: style_float("_PerspectiveFilter"),
            mesh_padding_px: padding,
        })
    }
}
fn project(
    q: &HudQuad,
    display: [u32; 2],
    label: &Label,
    xy: [f32; 2],
    uv: [f32; 2],
) -> Result<HudVertex, String> {
    if display.contains(&0)
        || label.size.into_iter().any(|x| !x.is_finite() || x <= 0.)
        || q.camera_depths_m.iter().any(|&v| !v.is_finite() || v <= 0.)
    {
        return Err("invalid original TMP canvas pose".into());
    }
    let unit = std::array::from_fn::<_, 2, _>(|k| {
        f64::from(xy[k]) / f64::from(label.size[k]) + f64::from(label.pivot[k])
    });
    let clip: [[f64; 3]; 4] = std::array::from_fn(|i| {
        let w = q.camera_depths_m[i];
        let p = q.pixels[i];
        [
            (p[0] * 2. / f64::from(display[0]) - 1.) * w,
            (p[1] * 2. / f64::from(display[1]) - 1.) * w,
            w,
        ]
    });
    let side = |a, b, k| a + (b - a) * k;
    let clip_xyw = std::array::from_fn(|k| {
        side(
            side(clip[0][k], clip[1][k], unit[0]),
            side(clip[3][k], clip[2][k], unit[0]),
            unit[1],
        ) as f32
    });
    if clip_xyw.iter().any(|v| !v.is_finite()) || clip_xyw[2] <= 0. {
        return Err("TMP glyph outside camera clip plane".into());
    }
    Ok(HudVertex {
        clip_xyw,
        inverse_w: clip_xyw[2].recip(),
        uv,
    })
}
