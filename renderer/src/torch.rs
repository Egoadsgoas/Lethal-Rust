//! Exact original camera-relative route when a switched-away Flashlight stays lit.
//! Does not substitute a camera-attached flashlight for an unknown animated grip.
use g::util::DeviceExt;
use glam::{Mat4, Quat, Vec3};
use lre_original_ship_walk::FlashlightBeam;
use serde_json::Value;
use std::path::Path;
use wgpu as g;
#[repr(C)]
#[derive(Debug, Default, PartialEq, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Packet {
    posrange: [f32; 4],
    right_tan: [f32; 4],
    up_inner: [f32; 4],
    dir_outer: [f32; 4],
    rgb_cd: [f32; 4],
    mode: [f32; 4],
    glow_pos_range: [f32; 4],
    glow_rgb_cd: [f32; 4],
}
pub(super) struct Torch {
    pub constants: g::Buffer,
    pub tex: g::TextureView,
    cookie_texture:g::Texture,normal_bytes:Vec<u8>,pro_cookie:Option<(Vec<u8>,[[f32;4];2])>,last_pro:bool,
    pub sampler: g::Sampler,
    scale: Vec3,
    source_cones: [[f32; 4]; 2],
    packet: Packet,
    pub hand: Option<(Vec3, Quat)>,
    pub input: Option<FlashlightBeam>,
    pub diagnostic_gain: f32,
    pub submissions: u64,
}
impl Torch {
    pub(super) fn has_pro(&self)->bool{self.pro_cookie.is_some()}
    pub fn load(root: &Path, d: &g::Device, queue: &g::Queue) -> Result<Self, String> {
        let p = root.join("assets/flashlight-beam-fixture");
        let j: Value = serde_json::from_slice(
            &std::fs::read(p.join("manifest.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let cookie = &j["original_cookie"];
        if cookie["source_texture_id"] != "sharedassets1.assets:665"
            || cookie["path"] != "cookie-original.png"
            || cookie["native_color_space_enum"] != 1
            || cookie["texture_settings"]["m_FilterMode"] != 1
        {
            return Err("not original normal Flashlight cookie".into());
        }
        let row = j["scene_player_held_and_helmet_refs"]
            .as_array()
            .and_then(|a| a.iter().find(|r| r["source_player"] == "level3:6903"))
            .ok_or("no current player's light rig")?;
        let camera = &row["original_gameplay_camera_transform"];
        if camera["source_id"] != "level3:2886"
            || row["flashlight_type_1_helmet_light"]["source_light_id"] != "level3:4651"
        {
            return Err("wrong original camera for headlight".into());
        }
        let cone_for = |rec: &Value, id: &str, hd: &str| -> Result<[f32;4], String> {
            if rec["source_light_id"] != id || rec["hd_additional"]["source_id"] != hd {
                return Err("wrong original spot/HD light association".into());
            }
            let a = rec["native_fields"]["m_SpotAngle"].as_f64().ok_or("missing source spot angle")?;
            let v = rec["hd_additional"]["source_fields"]["m_InnerSpotPercent"].as_f64().ok_or("missing source HD spot percentage")?;
            super::source_lights::hd_spot_cone(a as f32, v as f32)
        };
        let source_cones = [
            cone_for(&j["spotlight_source"], "sharedassets1.assets:16744", "sharedassets1.assets:18604")?,
            cone_for(&row["flashlight_type_1_helmet_light"], "level3:4651", "level3:7771")?,
        ];
        let pro_dir=root.join("assets/pro-flashlight-fixture");
        let pro_cookie=if pro_dir.join("manifest.json").is_file(){
            let pro:Value=serde_json::from_slice(&std::fs::read(pro_dir.join("manifest.json")).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            if pro["source_item_id"]!="sharedassets1.assets:17517" || pro["original_cookie"]["source_texture_id"]!="sharedassets1.assets:546" || pro["original_cookie"]["path"]!="cookie-original.png"
                || pro["original_cookie"]["native_color_space_enum"]!=1 || pro["original_cookie"]["texture_settings"]["m_FilterMode"]!=1{return Err("invalid Pro optical cookie".into())}
            let actor=pro["scene_player_held_and_helmet_refs"].as_array().and_then(|a|a.iter().find(|r|r["source_player"]=="level3:6903")).ok_or("no original local Pro helmet")?;
            let cones=[cone_for(&pro["spotlight_source"],"sharedassets1.assets:16721","sharedassets1.assets:18073")?,cone_for(&actor["selected_helmet_type0"],"level3:4642","level3:7663")?];
            let(w,h,bytes)=super::load_png(&pro_dir.join("cookie-original.png"))?;if (w,h)!=(256,256){return Err("invalid Pro cookie size".into())}Some((bytes,cones))
        }else{None};
        let m = &camera["unity_world_matrix_as_authored"];
        let mut scale = [0.; 3];
        for c in 0..3 {
            let mut length = 0.;
            for r in 0..3 {
                let f = m[r][c].as_f64().ok_or("no source camera matrix")? as f32;
                length += f * f;
            }
            scale[c] = length.sqrt();
        }
        let scale = Vec3::from_array(scale);
        if (scale.max_element() - scale.min_element()).abs() > 1.0e-3 {
            return Err("unsupported nonuniform camera".into());
        }
        let (w, h, bytes) = super::load_png(&p.join("cookie-original.png"))?;
        if (w, h) != (256, 256) {
            return Err("corrupt source Flashlight cookie".into());
        }
        let sz = g::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let tex = d.create_texture(&g::TextureDescriptor {
            label: Some("original bbBulbLight cookie :665"),
            size: sz,
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Rgba8Unorm,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            tex.as_image_copy(),
            &bytes,
            g::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            sz,
        );
        let sampler = d.create_sampler(&g::SamplerDescriptor {
            address_mode_u: g::AddressMode::Repeat,
            address_mode_v: g::AddressMode::Repeat,
            mag_filter: g::FilterMode::Linear,
            min_filter: g::FilterMode::Linear,
            ..Default::default()
        });
        let packet = Packet::default();
        let constants = d.create_buffer_init(&g::util::BufferInitDescriptor {
            label: Some("verified native source light pose and optics"),
            contents: bytemuck::bytes_of(&packet),
            usage: g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
        });
        Ok(Self {
            constants,
            tex: tex.create_view(&Default::default()),cookie_texture:tex,normal_bytes:bytes,pro_cookie,last_pro:false,
            sampler,
            scale,
            source_cones,
            packet,
            hand: None,
            input: None,
            diagnostic_gain: 1.,
            submissions: 0,
        })
    }
    pub fn update(
        &mut self,
        queue: &g::Queue,
        eye: [f32; 3],
        look: [f32; 3],
    ) -> Result<(), String> {
        let mut a = Packet::default();
        if let Some(b) = self.input.filter(|b| {
            if b.uses_helmet_light {
                matches!(b.spot.source_id,"level3:4651"|"level3:4642")
            } else {
                self.hand.is_some() && matches!(b.spot.source_id,"sharedassets1.assets:16744"|"sharedassets1.assets:16721")
            }
        }) {
            let s = b.spot;
            let pro=matches!(s.source_id,"level3:4642"|"sharedassets1.assets:16721");
            if s.cookie_source_id != Some(if pro{"sharedassets1.assets:546"}else{"sharedassets1.assets:665"}) {
                return Err("unexpected source cookie".into());
            }
            if pro!=self.last_pro{
                let bytes=if pro{&self.pro_cookie.as_ref().ok_or("missing source Pro cookie")?.0}else{&self.normal_bytes};
                queue.write_texture(self.cookie_texture.as_image_copy(),bytes,g::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(1024),rows_per_image:Some(256)},g::Extent3d{width:256,height:256,depth_or_array_layers:1});
                self.last_pro=pro;
            }
            let mir = Vec3::new(-1., 1., 1.);
            let (e, rot, scale) = if b.uses_helmet_light {
                if s.source_mount_id != "level3:2886" || b.has_glow {
                    return Err("invalid headlight mount".into());
                }
                let e = Vec3::from_array(eye);
                let dir = (Vec3::from_array(look) - e).normalize_or_zero();
                if dir.length_squared() < 0.5 {
                    return Err("invalid view".into());
                }
                (
                    e,
                    Quat::from_mat4(&Mat4::look_to_lh(Vec3::ZERO, dir, Vec3::Y).inverse())
                        .normalize(),
                    self.scale,
                )
            } else {
                if s.source_mount_id != "level3:2945"
                    || !b.has_glow
                    || b.glow.source_id != (if pro{"sharedassets1.assets:16720"}else{"sharedassets1.assets:16745"})
                {
                    return Err("wrong local held source lights".into());
                }
                let (e, q) = self.hand.unwrap();
                let g = b.glow;
                let p = (e + q * Vec3::from_array(g.local_position)) * mir;
                let t = g
                    .color_temperature_kelvin
                    .map(super::source_lights::kelvin)
                    .unwrap_or([1.; 3]);
                let mut rgb = [0.; 4];
                for i in 0..3 {
                    rgb[i] = super::source_lights::linear(g.color_rgba[i]) * t[i];
                }
                rgb[3] = g.native_intensity_candela;
                a.glow_pos_range = p.extend(g.range_m).to_array();
                a.glow_rgb_cd = rgb;
                (e, q, Vec3::ONE)
            };
            let orient = rot * Quat::from_array(s.local_rotation_xyzw).normalize();
            let mirror = mir;
            let pos = (e + rot * (Vec3::from_array(s.local_position) * scale)) * mir;
            let tan = (s.outer_angle_deg * 0.5).to_radians().tan();
            let cone = if pro{self.pro_cookie.as_ref().ok_or("no Pro cone data")?.1}else{self.source_cones}[usize::from(b.uses_helmet_light)];
            a.posrange = pos.extend(s.range_m).to_array();
            a.right_tan = ((orient * Vec3::X) * mirror).extend(tan).to_array();
            a.up_inner = ((orient * Vec3::Y) * mirror)
                .extend(cone[1])
                .to_array();
            a.dir_outer = ((orient * Vec3::Z) * mirror)
                .extend(cone[0])
                .to_array();
            let temp = s
                .color_temperature_kelvin
                .map(super::source_lights::kelvin)
                .unwrap_or([1.; 3]);
            let mut rgb = [0.; 4];
            for i in 0..3 {
                rgb[i] = super::source_lights::linear(s.color_rgba[i]) * temp[i];
            }
            rgb[3] = s.native_intensity_candela;
            a.rgb_cd = rgb;
            a.mode = [
                self.diagnostic_gain,
                if s.apply_range_attenuation { 1. } else { 0. },
                cone[2],
                cone[3],
            ];
        }
        if a != self.packet {
            queue.write_buffer(&self.constants, 0, bytemuck::bytes_of(&a));
            self.packet = a;
            self.submissions += 1;
        }
        Ok(())
    }
    pub fn report(&self) -> Value {
        serde_json::json!({"origin_obj":self.packet.posrange,"right_tan":self.packet.right_tan,"up_inner":self.packet.up_inner,"forward_outer":self.packet.dir_outer,"rgb_cd":self.packet.rgb_cd,"source":self.input.map(|q|q.spot.source_id),"mount":self.input.map(|q|q.spot.source_mount_id),"glow":self.packet.glow_pos_range,"glow_rgb_cd":self.packet.glow_rgb_cd,"cookie":if self.last_pro{"sharedassets1.assets:546"}else{"sharedassets1.assets:665"},"native_updates":self.submissions,"limits":"Real native selected item source light mount, cookie, finite cone. No torch shadow map or volume scattering."})
    }
}
