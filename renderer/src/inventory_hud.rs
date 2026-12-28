//! Exact two :6963 utility-slot transforms/sprites and the source TMP weight atlas.
//! No claimed Animator-driven frame pulse, no placeholder item icon when empty.
use glam::Vec2;
use lre_original_menu::{
    hud_sprite::{HudMesh, Shape, SourceSprites, SpriteImage, mesh_for_quad},
    hud_tmp::SourceTmp,
    visor_hud::{HudQuad, authored_quads},
};
use serde_json::Value as J;
use std::path::Path;
fn read(p: impl AsRef<Path>) -> Result<J, String> {
    serde_json::from_slice(&std::fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn xy(v: &J, a: &str, b: &str) -> Result<[f32; 2], String> {
    Ok([
        v[a].as_f64().ok_or("missing source number")? as f32,
        v[b].as_f64().ok_or("missing source number")? as f32,
    ])
}
/// Only admitted local actor types have icons. Do not select by slot fullness.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum ItemIcon{Flashlight,ProFlashlight,Apparatus}
impl ItemIcon{
    pub(super) fn for_source(id:&str)->Option<Self>{match id{
        "sharedassets1.assets:17510"=>Some(Self::Flashlight),
        "sharedassets1.assets:17517"=>Some(Self::ProFlashlight),
        "sharedassets1.assets:17515"=>Some(Self::Apparatus),
        _=>None,
    }}
    pub(super) fn sprite_id(self)->&'static str{match self{
        Self::Flashlight=>"sharedassets1.assets:2631",
        Self::ProFlashlight=>"sharedassets1.assets:2658",
        Self::Apparatus=>"sharedassets1.assets:2661",
    }}
    pub(super) fn texture_key(self)->&'static str{match self{
        Self::Flashlight=>"inventory:TinyFlashlightIcon",
        Self::ProFlashlight=>"inventory:ProFlashlightIcon",
        Self::Apparatus=>"inventory:ApparatusIcon",
    }}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn inventory_sprites_are_bound_only_to_actual_admitted_items(){
        for (item,sprite,tex) in [
            ("sharedassets1.assets:17510","sharedassets1.assets:2631","inventory:TinyFlashlightIcon"),
            ("sharedassets1.assets:17517","sharedassets1.assets:2658","inventory:ProFlashlightIcon"),
            ("sharedassets1.assets:17515","sharedassets1.assets:2661","inventory:ApparatusIcon")
        ]{let icon=ItemIcon::for_source(item).unwrap();assert_eq!(icon.sprite_id(),sprite);assert_eq!(icon.texture_key(),tex);}
        // Stock catalog-only records must never fall back to the flashlight sprite.
        for item in ["sharedassets1.assets:17533","sharedassets1.assets:17553","unknown",""]{
            assert!(ItemIcon::for_source(item).is_none());
        }
    }
}
pub struct Extras {
    pub layout: J,
    pub tmp: SourceTmp,
    pub atlas: String,
    source: J,
    pub apparatus_icon: Option<J>,
    pub pro_icon:Option<J>,
    controls: std::collections::BTreeMap<String,(String,J)>,
}
impl Extras {
    pub fn load(root: &Path, main: &J) -> Result<Self, String> {
        let source = read(root.join("assets/flashlight-hud-fixture/manifest.json"))?;
        let mut layout = read(root.join("renderer/private-output/utility-slot-layout.json"))?;
        let ordinary=read(root.join("assets/flashlight-hud-fixture/normal-slot-leaves.json"))?;
        if ordinary["schema"]!=1 || ordinary["owner"]!="level3:6963" || ordinary["slots"].as_array().map(Vec::len)!=Some(4) {return Err("invalid original normal-slot fixture".into())}
        let mut controls=std::collections::BTreeMap::new();
        for (i,r) in ordinary["slots"].as_array().unwrap().iter().enumerate(){
            let role=format!("inventoryItem{i}");let comp=&r["source_component"];let leaf=&r["leaf"];let tr=&leaf["transform"];
            let f=main["hud"]["nodes"].as_array().and_then(|v|v.iter().find(|f| f["role"]==format!("inventory{i}"))).ok_or("missing genuine normal frame")?;
            let mut path=f["root_to_leaf"].as_array().ok_or("missing original frame ancestors")?.clone();
            let ptr=&source["typed_source_links"]["itemSlotIcons"][i]["ref"];
            if r["slot"]!=i || comp["id"]!=*ptr || r["frame"]!=f["source_component"]["id"] || r["frame"]!=source["typed_source_links"]["itemSlotIconFrames"][i]["ref"] || comp["fields"]["m_Enabled"]!=0 || tr["m_Father"]["ref"]!=path.last().ok_or("empty frame ancestry")?["transform"]["id"] || comp["game_object"]!=tr["m_GameObject"]["ref"]{return Err("incorrect original HUD normal slot binding".into())}
            controls.insert(role.clone(),(comp["id"].as_str().ok_or("missing image id")?.to_owned(),tr.clone()));
            path.push(leaf.clone());layout["hud"]["nodes"].as_array_mut().ok_or("missing utility layout")?.push(serde_json::json!({"role":role,"source_component":comp,"root_to_leaf":path,"source_sprite":comp["fields"]["m_Sprite"]["ref"]}));
        }
        let tmp = SourceTmp::load(&root.join("menu/private/hud-tmp"))?;
        let qs = authored_quads(main, [1280, 720])?;
        let q = qs
            .iter()
            .find(|q| q.component == "level3:6759")
            .ok_or("no original weight counter")?;
        let trial = tmp.run_for_quad(q, [1280, 720], Some("0.0 кг"))?;
        if trial.batches.len() != 1
            || trial.batches[0].atlas.source != "sharedassets0.assets:4"
            || trial.batches[0].sdf.underlay_on
            || trial.batches[0].sdf.outline_width != 0.
        {
            return Err("unexpected weight TMP atlas or outline".into());
        }
        let atlas = trial.batches[0]
            .atlas
            .file
            .clone()
            .ok_or("missing native font page")?;
        if source["normal_item_sprite"]["source_id"] != "sharedassets1.assets:2631"
            || source["normal_item_sprite"]["png_local"] != "normal-item-icon-original.png"
            || source["typed_source_links"]["itemOnlySlotIcon"]["ref"] != "level3:7179"
            || source["native_weight_display_examples"]["normal_flashlight_only_lb"] != 0
        {
            return Err("not source utility receipt".into());
        }
        let path=root.join(lre_original_ship_walk::APPARATUS_MANIFEST);
        let apparatus_icon=if path.is_file(){let data=read(path)?;let icon=data["icon"].clone();if icon["source_id"]!="sharedassets1.assets:2661"||icon["png_local"]!="apparatus-icon.png"{return Err("wrong stock apparatus inventory sprite".into())}Some(icon)}else{None};
        let pro_path=root.join("assets/pro-flashlight-fixture/manifest.json");
        let pro_icon=if pro_path.is_file(){let pro=read(pro_path)?;let i=&pro["original_item_sprite"];
            if pro["source_item_id"]!="sharedassets1.assets:17517" || i["source_sprite_id"]!="sharedassets1.assets:2658"||i["path"]!="hud-icon-original.png"{return Err("wrong Pro inventory sprite".into())}
            Some(serde_json::json!({"native_rect":i["authored_sprite_rect"],"native_texture_rect_offset":i["source_atlas_rect_offset"],"native_atlas_rect":i["source_atlas_rect"]}))
        }else{None};
        Ok(Self {
            pro_icon,apparatus_icon,layout,
            tmp,
            atlas,
            source, controls,
        })
    }
    pub fn utility_mesh(
        &self,
        q: &HudQuad,
        slots: &HudQuad,
        sprites: &SourceSprites,
        display: [u32; 2], icon:Option<ItemIcon>,
    ) -> Result<(HudMesh, String), String> {
        let normal=self.controls.get(&q.role);
        let l=normal.map(|r|&r.1).unwrap_or(&self.source["source_control_rects"][&q.role]["native_rect_layout"]);
        let size = xy(&l["m_SizeDelta"], "x", "y")?;
        let (mut im, key) = if q.role == "itemOnlySlotIconFrame" {
            if q.component != "level3:7396" {
                return Err("unexpected utility frame".into());
            }
            let mut im = sprites.image(slots)?;
            im.size = size;
            im.multiplied_pixels_per_unit = 9.829999923706055;
            im.pivot = xy(&l["m_Pivot"], "x", "y")?;
            (im, sprites.texture(slots)?.to_owned())
        } else {
            if normal.map_or(q.component != "level3:7179",|r|q.component!=r.0) {
                return Err("unexpected utility icon".into());
            }
            let icon=icon.ok_or("no admitted source sprite for occupied slot")?;
            let v=match icon{
                ItemIcon::Flashlight=>&self.source["normal_item_sprite"],
                ItemIcon::ProFlashlight=>self.pro_icon.as_ref().ok_or("missing source Pro inventory sprite")?,
                ItemIcon::Apparatus=>self.apparatus_icon.as_ref().ok_or("no sprite for present stock apparatus")?,
            };
            let wh = Vec2::from_array(xy(&v["native_rect"], "width", "height")?);
            let lo = Vec2::from_array(xy(&v["native_texture_rect_offset"], "x", "y")?);
            let exposed = Vec2::from_array(xy(&v["native_atlas_rect"], "width", "height")?);
            let hi = wh - lo - exposed;
            (
                SpriteImage {
                    size,
                    pivot: xy(&l["m_Pivot"], "x", "y")?,
                    sprite_size: wh.to_array(),
                    padding: [lo.x, lo.y, hi.x, hi.y],
                    border: [0.; 4],
                    outer_uv: [0., 0., 1., 1.],
                    inner_uv: [0., 0., 1., 1.],
                    multiplied_pixels_per_unit: 9.8299999,
                    preserve_aspect: false,
                    fill_center: true,
                    shape: Shape::Simple,
                    origin: 0,
                    clockwise: true,
                    fill: 1.,
                },
                icon.texture_key().to_owned(),
            )
        };
        im.fill = 1.;
        Ok((mesh_for_quad(q, display, im, None)?, key))
    }
}
