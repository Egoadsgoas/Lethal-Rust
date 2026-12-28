use super::{client_graphics::{Gpu,ArrivalLoad,FactoryLoad,SceneKey}, client_ui::Data};
use glam::Vec3;
use lre_original_ship_walk::{Input, LiveShip};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};
#[path="native_front.rs"] mod native_front;
#[path="smart_terminal.rs"] pub(crate) mod smart_terminal;
#[path="smart_terminal_qa.rs"] mod smart_terminal_qa;
#[path="native_stance_qa.rs"] mod native_stance_qa;
#[path="native_hud_stamina_qa.rs"] mod native_hud_stamina_qa;
#[path="native_item_qa.rs"] mod native_item_qa;
#[path="native_factory_loot_walk_qa.rs"] mod native_factory_loot_walk_qa;
#[path="campaign_cargo_qa.rs"] mod campaign_cargo_qa;
#[path="native_crew.rs"] mod native_crew;
#[path="native_cpu_profile.rs"] mod native_cpu_profile;
use native_cpu_profile::{Lane as CpuLane,Profile as CpuProfile,Probe as CpuProbe};
#[path="native_march_qa.rs"] mod native_march_qa;
#[path="scanner.rs"] pub(crate) mod scanner;
#[path="native_weather_qa.rs"] mod native_weather_qa;
#[path="native_scanner_qa.rs"] mod native_scanner_qa;
type R<T> = Result<T, String>;
fn msg<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
struct Opt {
    main_menu: bool, menu_probe: bool,
    local_crew: Option<(std::net::SocketAddr,i32)>, crew_probe: bool, crew_body_probe:bool,
    source_map_seed:Option<i32>,
    root: PathBuf,
    width: u32,
    height: u32,
    smoke: bool,
    source_lights: bool,
    terminal_audio_probe: bool,
    gait_probe: bool,
    scene_probe: bool,
    door_probe: bool,
    exit_probe: bool,
    supply_probe: bool,
    ground_probe: bool,
    roundtrip_probe: bool,
    use_shadow: bool,
    shadow_probe: bool,
    arm_probe: bool,
    use_arms: bool,
    use_interior: bool,
    use_inventory: bool,
    use_crt: bool,
    crt_probe: bool,
    use_intro: bool,
    intro_probe: bool,
    sky_probe: bool,
    use_exterior_mask: bool,
    exterior_mask_probe: bool,
    use_return: bool,
    return_probe: bool,
    use_visor: bool,
    use_hud: bool,
    pixel_preset: Option<usize>,
    use_torch: bool,
    use_sponge: bool,
    sponge_probe: bool,
    visor_probe: bool,
    mission: bool,
}
impl Opt {
    fn load() -> R<Self> {
        let mut main_menu=std::env::args_os().len()==1;let mut menu_probe=false;
        let mut root = None;
        let mut width = 1280;
        let mut height = 720;
        let mut smoke = false;
        let mut source_lights = false;
        let mut terminal_audio_probe = false;
        let mut gait_probe = false;
        let mut use_hud = false;
        let mut pixel_preset = None;
        let mut use_torch = false;
        let mut use_sponge = false;
        let mut sponge_probe = false;
        let mut scene_probe = false;
        let mut door_probe = false;
        let mut exit_probe = false;
        let mut supply_probe = false;
        let mut ground_probe = false;
        let mut roundtrip_probe = false;
        let (mut use_shadow, mut shadow_probe) = (false, false);
        let mut arm_probe = false;
        let mut use_arms = false;
        let mut use_interior = false;
        let mut use_inventory = false;
        let (mut use_crt, mut crt_probe) = (false, false);
        let (mut use_visor, mut visor_probe) = (false, false);
        let mut mission = false;
        let mut sky_probe = false;
        let (mut use_exterior_mask, mut exterior_mask_probe) = (false, false);
        let (mut use_return, mut return_probe) = (false, false);
        let (mut use_intro, mut intro_probe) = (false, false);
        let mut args = std::env::args_os().skip(1);
        let mut source_map_seed=None;
        let mut local_crew=None; let mut crew_probe=false; let mut crew_body_probe=false;
        while let Some(v) = args.next() {
            match v.to_str().unwrap_or("") {
                "--root" => {
                    root = Some(PathBuf::from(
                        args.next().ok_or("--root requires a prepared private cache")?,
                    ))
                }
                "--width" => {
                    width = args
                        .next()
                        .ok_or("--width requires pixels")?
                        .to_string_lossy()
                        .parse::<u32>()
                        .map_err(msg)?
                }
                "--height" => {
                    height = args
                        .next()
                        .ok_or("--height requires pixels")?
                        .to_string_lossy()
                        .parse::<u32>()
                        .map_err(msg)?
                }
                "--local-crew"=>{
                    let endpoint=args.next().ok_or("--local-crew requires LOOPBACK:PORT SEED")?.to_string_lossy().parse::<std::net::SocketAddr>().map_err(msg)?;
                    let seed=args.next().ok_or("--local-crew requires seed")?.to_string_lossy().parse::<i32>().map_err(msg)?;
                    if !endpoint.ip().is_loopback() || endpoint.port()==0{return Err("crew accepts explicit loopback only".into())}
                    local_crew=Some((endpoint,seed));
                }
                "--hidden-crew-smoke"=>{crew_probe=true;smoke=true;}
                "--hidden-crew-body-smoke"=>{crew_probe=true;crew_body_probe=true;smoke=true;}
                "--main-menu"=>main_menu=true,
                "--hidden-menu-smoke"=>{main_menu=true;menu_probe=true;smoke=true;},
                "--hidden-smoke" => smoke = true,
                "--hidden-gait-smoke" => { smoke=true; gait_probe=true; use_arms=true; }
                "--hidden-terminal-media-smoke" => {
                    smoke = true;
                    terminal_audio_probe = true;
                }
                "--source-lights" => source_lights = true,
                "--spot-shadow" => {
                    source_lights = true;
                    use_shadow = true;
                }
                "--source-inventory" => {
                    use_hud = true;
                    use_inventory = true;
                }
                "--source-crt" | "--hidden-crt-smoke" => {
                    use_crt = true;
                    use_interior = true;
                    source_lights = true;
                    if v == "--hidden-crt-smoke" {
                        smoke = true;
                        crt_probe = true;
                    }
                }
                "--source-intro" | "--hidden-moon-intro-smoke" => {
                    use_intro = true;
                    mission = true;
                    if v == "--hidden-moon-intro-smoke" {
                        smoke = true;
                        intro_probe = true;
                    }
                }
                "--source-interior" => use_interior = true,
                "--source-arms" => use_arms = true,
                "--source-hud" => use_hud = true,
                "--source-sponge" | "--hidden-sponge-smoke" => {
                    if v == "--hidden-sponge-smoke" {
                        smoke = true;
                        sponge_probe = true;
                    }
                    use_sponge = true;
                    source_lights = true;
                    if pixel_preset.is_none() {
                        pixel_preset = Some(0);
                    }
                }
                "--source-torch" => {
                    source_lights = true;
                    use_torch = true;
                }
                "--source-screen" => pixel_preset = Some(0),
                "--pixel-preset" => {
                    let i: usize = args
                        .next()
                        .ok_or("missing source pixel preset")?
                        .to_string_lossy()
                        .parse()
                        .map_err(msg)?;
                    if i > 3 {
                        return Err("source pixel preset must be 0..3".into());
                    }
                    pixel_preset = Some(i);
                }
                "--source-visor" => {
                    source_lights = true;
                    use_visor = true;
                }
                "--hidden-visor-smoke" => {
                    source_lights = true;
                    smoke = true;
                    use_visor = true;
                    visor_probe = true;
                }
                "--hidden-arm-skin-smoke" => {
                    smoke = true;
                    arm_probe = true;
                }
                "--hidden-shadow-smoke" => {
                    smoke = true;
                    source_lights = true;
                    use_shadow = true;
                    shadow_probe = true;
                }
                "--source-map-seed" => {
                    let i=args.next().ok_or("--source-map-seed needs an integer")?.to_string_lossy().parse::<i32>().map_err(msg)?;
                    if source_map_seed.replace(i).is_some(){return Err("more than one source-map-seed".into())}
                }
                "--mission" => mission = true,
                "--hidden-delivery-route-smoke" => {
                    mission = true;
                    smoke = true;
                    exit_probe = true;
                    ground_probe = true;
                    roundtrip_probe = true;
                }
                "--source-return" | "--hidden-return-smoke" => {
                    use_return = true;
                    mission = true;
                    if v == "--hidden-return-smoke" {
                        smoke = true;
                        return_probe = true;
                    }
                }
                "--source-camera-mask" => use_exterior_mask = true,
                "--hidden-original-camera-mask-smoke" => {
                    use_exterior_mask = true;
                    exterior_mask_probe = true;
                    smoke = true;
                    mission = true;
                    ground_probe = true;
                    exit_probe = true;
                    source_lights = true;
                    use_sponge = true;
                    if pixel_preset.is_none() {
                        pixel_preset = Some(0);
                    }
                }
                "--hidden-source-sky-smoke" => {
                    smoke = true;
                    mission = true;
                    ground_probe = true;
                    exit_probe = true;
                    sky_probe = true;
                    source_lights = true;
                    use_sponge = true;
                    if pixel_preset.is_none() {
                        pixel_preset = Some(0);
                    }
                }
                "--hidden-ground-smoke" => {
                    mission = true;
                    smoke = true;
                    exit_probe = true;
                    ground_probe = true;
                }
                "--hidden-delivery-smoke" => {
                    mission = true;
                    smoke = true;
                    exit_probe = true;
                    supply_probe = true;
                }
                "--hidden-exit-smoke" => {
                    mission = true;
                    smoke = true;
                    exit_probe = true;
                }
                "--hidden-door-smoke" => {
                    smoke = true;
                    door_probe = true;
                }
                "--hidden-mission-smoke" => {
                    mission = true;
                    smoke = true;
                }
                "--hidden-scene-smoke" => {
                    smoke = true;
                    scene_probe = true;
                }
                _ => return Err(format!("unknown option: {}", v.to_string_lossy())),
            }
        }
        if main_menu {source_lights=true;use_shadow=true;use_interior=true;use_arms=true;use_hud=true;use_inventory=true;use_torch=true;use_crt=true;use_intro=true;use_visor=true;pixel_preset=Some(0);use_sponge=true;use_exterior_mask=true;mission=true;use_return=true;}
        if crew_probe && local_crew.is_none(){return Err("crew smoke needs --local-crew".into())}
        if local_crew.is_some() && (main_menu||mission||use_return||source_map_seed.is_some()||smoke!=crew_probe){return Err("local crew is a separate ship-only mode; no mission/menu or unrelated probes".into())}
        if !(320..=3840).contains(&width) || !(240..=2160).contains(&height) {
            return Err("invalid size".into());
        }
        // A public build never scans its ancestors, source checkout or an installed
        // game. Only the user's explicit prepared per-user cache is admitted.
        let root=root.ok_or("Local resources required. Prepare a licensed private cache with the launcher, then use --root <prepared-cache>")?;
        lre_original_ship_walk::prepared_input::validate_prepared(&root)
            .map_err(|e|format!("Local resources unavailable: {e}. Run the launcher preparation first."))?;
        let root=root.canonicalize().map_err(msg)?;
        Ok(Self {
            main_menu,menu_probe,local_crew,crew_probe,crew_body_probe,
            source_map_seed,
            root,
            width,
            height,
            smoke,
            terminal_audio_probe,
            gait_probe,
            source_lights,
            scene_probe,
            door_probe,
            exit_probe,
            supply_probe,
            ground_probe,
            roundtrip_probe,
            use_shadow,
            shadow_probe,
            arm_probe,
            use_arms,
            use_interior,
            use_inventory,
            use_crt,
            crt_probe,
            use_intro,
            intro_probe,
            sky_probe,
            use_exterior_mask,
            exterior_mask_probe,
            use_return,
            return_probe,
            use_visor,
            use_hud,
            pixel_preset,
            use_torch,
            use_sponge,
            sponge_probe,
            visor_probe,
            mission,
        })
    }
}
fn to(v: &[f32; 3], w: &[f32; 3]) -> (f32, f32) {
    let d = (Vec3::from_array(*w) - Vec3::from_array(*v)).normalize_or_zero();
    (
        d.x.atan2(d.z).to_degrees(),
        d.y.clamp(-1., 1.).asin().to_degrees(),
    )
}
struct App {
    front:Option<lre_original_menu::native::Front>,menu_open:bool,cursor:(f64,f64),
    media: super::client_media::Bus,
    scanner:Option<scanner::Scanner>,
    loot: scanner::LootPulse,
    cpu_profile:CpuProbe,
    native_mod_snapshot: Option<lre_original_mod_bridge::live_snapshot::PlayerState>,
    native_mod_tick: u64,
    opt: Opt,
    crew: Option<native_crew::Crew>, crew_jump:bool,
    ship: Option<LiveShip>,
    gpu: Option<Gpu>,
    win: Option<Arc<Window>>,
    keys: HashSet<KeyCode>,
    motion: [f32; 2],
    locked: bool,
    focused: bool,
    input: String,
    desk: smart_terminal::Desk,
    scroll: i32,
    notice: String,
    last: Instant,
    carry: f64,
    near: f32,
    far: f32,
    error: Option<String>,
    audit: Vec<Value>,
    prepared_arrival: bool,
    pending_arrival:Option<ArrivalLoad>,
    pending_factory:Option<FactoryLoad>,
    factory_generation:u64,
    factory_error:Option<String>,
    arrival_error:Option<String>,
    last_held_slot: Option<u8>,
    hull_samples: Vec<Value>,
}
impl App {
    fn new(opt: Opt) -> Self {
        let cpu_profile=CpuProfile::from_environment(opt.smoke);
        let media = super::client_media::Bus::load(&opt.root, opt.smoke);
        let scanner=match scanner::Scanner::load(&opt.root){Ok(v)=>Some(v),Err(e)=>{eprintln!("source scan unavailable: {e}");None}};
        let notice = media.warning().map(|e| format!("User media disabled: {e}")).unwrap_or_default();
        Self {
            front:None,menu_open:false,cursor:(-1.,-1.),
            media,
            scanner,
            loot: scanner::LootPulse::default(),
            cpu_profile,
            native_mod_snapshot: None,
            native_mod_tick: 0,
            opt,
            crew:None,crew_jump:false,
            ship: None,
            gpu: None,
            win: None,
            keys: Default::default(),
            motion: [0.; 2],
            locked: false,
            focused: false,
            input: String::new(),
            scroll: 0,
            desk: Default::default(),
            notice,
            last: Instant::now(),
            carry: 0.,
            near: 0.05,
            far: 400.,
            error: None,
            audit: vec![],
            prepared_arrival: false,
            pending_arrival:None,
            pending_factory:None,factory_generation:0,factory_error:None,
            arrival_error:None,
            last_held_slot: None,
            hull_samples: vec![],
        }
    }
    fn init(&mut self, el: &ActiveEventLoop) -> R<()> {
        let init_begin=CpuProfile::mark(&self.cpu_profile);
        let menu_begin=CpuProfile::mark(&self.cpu_profile);
        self.setup_front()?;
        if self.menu_open{CpuProfile::record(&mut self.cpu_profile,CpuLane::MenuInit,menu_begin);}
        let cp: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("renderer/private-output/source-camera-6903.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        if cp["camera_component"] != "level3:3645" || cp["character_controller"] != "level3:4687" {
            return Err("camera capsule/profile mismatch".into());
        }
        self.near = cp["camera_parameters"]["near clip plane"]
            .as_f64()
            .ok_or("near plane missing")? as f32;
        self.far = cp["camera_parameters"]["far clip plane"]
            .as_f64()
            .ok_or("far plane missing")? as f32;
        let ship_begin=CpuProfile::mark(&self.cpu_profile);
        self.ship = Some(
            (if self.opt.use_return {
                LiveShip::load_mission_with_return(&self.opt.root)
            } else if self.opt.mission {
                LiveShip::load_mission(&self.opt.root)
            } else {
                LiveShip::load(&self.opt.root)
            })
            .map_err(msg)?,
        );
        // The two constructors immediately above begin a fresh ordinary MissionSession::new,
        // never a persisted/challenge slot. Future slot-loading paths must supply their own real stats.
        if self.opt.mission||self.opt.use_return{self.media.observe_session_audio(Some((0,false)));}
        if let Some(seed)=self.opt.source_map_seed {
            self.ship.as_mut().unwrap().configure_factory_seed_override(seed).map_err(msg)?;
        }
        CpuProfile::record(&mut self.cpu_profile,CpuLane::ShipPhysicsInit,ship_begin);
        let renderer_begin=CpuProfile::mark(&self.cpu_profile);
        let attr = Window::default_attributes()
            .with_title("LRE | Lethal Company вЂў HangarShip")
            .with_title(if self.opt.main_menu {"Lethal Rust"}else{"LRE | Lethal Company - HangarShip"})
            .with_inner_size(PhysicalSize::new(self.opt.width, self.opt.height))
            .with_min_inner_size(PhysicalSize::new(480, 320))
            .with_visible(!self.opt.smoke)
            .with_active(!self.opt.smoke);
        let win = Arc::new(el.create_window(attr).map_err(msg)?);
        self.gpu = Some(Gpu::new(
            win.clone(),
            &self.opt.root,
            self.opt.source_lights,
            self.opt.use_shadow,
            self.opt.use_visor,
            self.opt.use_hud,
            self.opt.pixel_preset,
            self.opt.use_torch,
            self.opt.use_sponge,
            self.opt.use_interior,
            self.opt.use_inventory,
            self.opt.use_crt,
            self.opt.use_intro,
            self.opt.sky_probe || self.opt.exterior_mask_probe,
            self.opt.use_exterior_mask,
        )?);
        if self.opt.use_arms {
            self.gpu
                .as_mut()
                .unwrap()
                .load_earned_hands(&self.opt.root)?;
        }
        // The second paid lamp is available only when this window's actual distinct
        // hand mesh, cookie/optics and HUD texture loaded successfully. Structured
        // source and physical Drop/Grab rules are checked by LiveSupply as well.
        self.ship.as_mut().unwrap().set_pro_presentation(self.gpu.as_ref().unwrap().pro_presentation_ready());
        if let Some(vis) = &mut self.gpu.as_mut().unwrap().visor {
            let v = self.ship.as_ref().unwrap().view();
            vis.tick(v.eye, v.look, 1. / 60.)
        }
        if let Some((endpoint,seed))=self.opt.local_crew{self.gpu.as_mut().unwrap().init_remote_crew(&self.opt.root)?;self.crew=Some(native_crew::Crew::start(endpoint,seed)?);win.set_title("Lethal Rust - local crew test");}
        self.win = Some(win);
        if self.front.is_some(){self.menu_apply(false)?;}
        CpuProfile::record(&mut self.cpu_profile,CpuLane::RendererInit,renderer_begin);
        CpuProfile::record(&mut self.cpu_profile,CpuLane::InitTotal,init_begin);
        self.last = Instant::now();
        Ok(())
    }
    fn lock(&mut self, b: bool) {
        if self.opt.smoke {
            self.locked = b;
            return;
        }
        if let Some(w) = &self.win {
            if b {
                let ok = w
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined))
                    .is_ok();
                w.set_cursor_visible(!ok);
                self.locked = ok;
                if !ok {
                    self.notice = "Mouse capture unavailable. Arrow keys also look around.".into()
                }
            } else {
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                w.set_cursor_visible(true);
                self.locked = false;
                self.keys.clear();
                self.motion = [0.; 2]
            }
        }
    }
    fn ui(&self) -> Data {
        let s = self.ship.as_ref().unwrap();
        let v = s.view();
        Data {
            menu:if self.menu_open{self.front.as_ref().map(|m|m.view.clone())}else{None},
            locked: self.locked,
            authored_hud: self.opt.use_hud,
            carried: self.loot.view(),
            local_hp:if self.crew.is_none() && !self.menu_open && self.opt.mission{s.local_health_percent()}else{None},
            russian: self.front.as_ref().map_or(true, |m| m.profile.is_russian()),
            scan:if self.menu_open{scanner::ScanUi::default()}else{
                self.scanner.as_ref().map_or_else(scanner::ScanUi::default,|a|a.ui(s,
                    self.front.as_ref().map_or(v.fov,|m|m.profile.fov(v.fov)),self.gpu.as_ref().map_or(1.7,Gpu::scanner_aspect)))
            },
            usable: v.can_use_terminal && self.crew.as_ref().is_none_or(|c|c.remote_snapshot().is_some_and(|(s,_)|s.terminal_holder.is_none())),
            lever: self.opt.mission && s.can_use_lever(),
            supply: self.opt.mission && self.prepared_arrival && s.can_open_supply(),
            grab_apparatus: self.opt.mission && self.prepared_arrival && s.aimed_apparatus().is_some(),
            grab_flashlight: self.opt.mission
                && self.prepared_arrival
                && s.targeted_flashlight().is_some(),
            cut_speaker: !v.terminal_open && self.media.intro_is_playing() && s.current_interact_source().ok().flatten().is_some_and(|(id,_)|id=="level3:4267"),
            ladder: self.opt.mission && self.prepared_arrival && s.can_use_ladder(),
            climbing: self.opt.mission && s.ladder_active(),
            terminal: v.terminal_open,
            desk: v.terminal_open.then(||{let p=self.desk.view(s);if let Some(c)=self.crew.as_ref(){c.page(p)}else{p}}),
            text: if v.terminal_open {
                s.terminal_text().into()
            } else {
                String::new()
            },
            input: self.input.clone(),
            credits: self.crew.as_ref().and_then(|c|c.credits()).unwrap_or_else(||s.credits()),
            scroll: self.scroll,
            notice: if let Some(c)=&self.crew{c.notice()}else if let Some(error)=&self.arrival_error{
                format!("РќРµ СѓРґР°Р»РѕСЃСЊ Р·Р°РіСЂСѓР·РёС‚СЊ СЃС†РµРЅСѓ: {error}. Esc вЂ” РјРµРЅСЋ.")
            }else if self.pending_arrival.is_some(){
                "Р—Р°РіСЂСѓР·РєР° РїРѕРІРµСЂС…РЅРѕСЃС‚Рё Рё С„РёР·РёРєРё...".into()
            }else if let Some(error)=&self.factory_error{
                format!("Интерьер не готов: {error}. Вход закрыт до следующего рейса.")
            }else if self.pending_factory.as_ref().is_some_and(|t|
                s.factory_scene_request().is_some_and(|seed|t.current(seed,self.factory_generation))){
                "Генерация исходного интерьера Factory... Можно осматривать поверхность.".into()
            }else if let Some(saved)=s.campaign_save_notice(){
                saved
            }else if !self.notice.is_empty() {
                self.notice.clone()
            } else if v.terminal_open {
                s.terminal_notice().into()
            } else if let Some(door) = s.main_entrance_notice() {
                door.to_owned()
            } else if self.opt.mission && !self.opt.use_hud {
                s.mission_notice().unwrap_or_default().into()
            } else {
                String::new()
            },
        }
    }
    fn render(&mut self, probe: bool) -> R<bool> {
        let factory_loading=self.pending_factory.as_ref().is_some_and(|t|
            self.ship.as_ref().and_then(|s|s.factory_scene_request()).is_some_and(|seed|t.current(seed,self.factory_generation)));
        let stage=if self.menu_open{0}else if self.pending_arrival.is_some()||factory_loading{1}else{2};
        let prep_begin=CpuProfile::mark(&self.cpu_profile);
        let ui = self.ui();
        if let Some(c)=&self.crew{self.gpu.as_mut().unwrap().sync_remote_crew(c.remote_snapshot())?;}
        let ready=self.gpu.as_ref().unwrap().company_monster_model_ready();self.ship.as_mut().unwrap().ack_company_model_ready(ready).map_err(|e|e.to_string())?;
        let s = self.ship.as_ref().unwrap();
        self.gpu.as_mut().unwrap().sync_company_window(s.company_desk_frame().as_ref())?;
        if self.opt.use_crt {
            let orbit=s.stable_orbit_checkpoint().is_some() || (s.crew_landing_clip_time().is_none() && !s.landed_scene() && s.return_phase().is_none());
            self.gpu.as_mut().unwrap().set_orbital_page(orbit,s.present_destination().map(|d|(d.level_asset_ref.as_str(),d.planet_name.as_str())))?;
        }
        let v = s.view();
        if self.opt.use_arms {
            self.gpu
                .as_mut()
                .unwrap()
                .sync_held_lens(s.equipped_flashlight())?;
        }
        if let Some(t) = self.gpu.as_mut().unwrap().torch.as_mut() {
            t.input = s.active_flashlight_beam();
            if t.input.is_none(){if let Some((b,p,q))=s.loose_flashlight_beam(){
                t.input=Some(b);t.hand=Some((Vec3::from_array(p),glam::Quat::from_array(q)));
            }}
        }
        if let Some(h) = self.gpu.as_mut().unwrap().hud.as_mut() {
            h.bind_stamina(s.gait_observation().3)?;
            h.bind_items(s.flashlight_slots(),s.inventory_item_sources());
            let physical_pounds=((s.player_carry_weight()-1.).clamp(0.,100.))*105.;
            h.weight_lb=physical_pounds.round_ties_even() as i32;
            h.weight_kg_tenths=super::hud_gpu::metric_weight_tenths(physical_pounds);
            h.active_slot=s.selected_inventory_slot();
            h.slot_charges=s.inventory_charges();
            h.charge = s.flashlight_charge().or_else(|| {
                s.active_flashlight_beam()
                    .filter(|v| v.uses_helmet_light)
                    .map(|v| v.charge)
            });
        }
        CpuProfile::record(&mut self.cpu_profile,[CpuLane::MenuRenderPrep,CpuLane::LoadingRenderPrep,CpuLane::WorldRenderPrep][stage],prep_begin);
        let draw_begin=CpuProfile::mark(&self.cpu_profile);
        let result=self.gpu
            .as_mut()
            .unwrap()
            .draw(v.eye, v.look, self.front.as_ref().map_or(v.fov,|m|m.profile.fov(v.fov)), self.near, self.far, &ui, probe);
        let lane=if !matches!(&result,Ok(true)){CpuLane::DrawNoPresent}
            else if probe{CpuLane::QaProbeDraw}
            else{[CpuLane::MenuDrawSubmit,CpuLane::LoadingDrawSubmit,CpuLane::WorldDrawSubmit][stage]};
        CpuProfile::record(&mut self.cpu_profile,lane,draw_begin);
        result
    }
    pub(super) fn wheel(&mut self,delta:MouseScrollDelta) {
        if self.ship.as_ref().is_some_and(|s|s.local_player_dead()){return}
        if self.menu_open||self.crew.is_some(){return}
        if self.ship.as_ref().unwrap().view().terminal_open{
            let n=match delta{MouseScrollDelta::LineDelta(_,y)=>y,MouseScrollDelta::PixelDelta(p)=>p.y as f32/42.};
            self.desk.wheel(n,&mut self.scroll);
        }else if self.locked{
            let y=match delta{MouseScrollDelta::LineDelta(_,y)=>y,MouseScrollDelta::PixelDelta(p)=>p.y as f32};
            if y!=0.{self.ship.as_mut().unwrap().scroll_flashlight_slot(y>0.);}
        }
    }
    fn secondary_click(&mut self)->R<bool>{
        if self.ship.as_ref().is_some_and(|s|s.local_player_dead()){return Ok(false)}
        if self.menu_open||(!self.locked&&!self.opt.smoke)||!self.opt.use_hud{return Ok(false)}
        let Some(scanner)=self.scanner.as_mut()else{return Ok(false)};
        let s=self.ship.as_ref().ok_or("no live scanner player")?;
        let accepted=scanner.press(s);
        if accepted{self.media.cue("scan.ping")}
        Ok(accepted)
    }
    fn primary_click(&mut self) -> R<bool> {
        if self.ship.as_ref().is_some_and(|s|s.local_player_dead()){return Ok(false)}
        if self.ship.as_ref().unwrap().view().terminal_open {
            if self.crew.is_none(){self.desk_click();}
            return Ok(false);
        }
        if !self.locked {
            self.lock(true);
            return Ok(false);
        }
        if self.crew.is_some(){return Ok(false)}
        let s = self.ship.as_mut().unwrap();
        if s.place_company_apparatus().map_err(msg)?{self.last_held_slot=None;self.notice.clear();return Ok(true)}
        let used = s.use_flashlight().map_err(msg)?;
        self.media.flashlight(s);
        Ok(used)
    }
    fn interact(&mut self) -> R<bool> {
        if self.ship.as_ref().is_some_and(|s|s.local_player_dead()){return Ok(false)}
        let s = self.ship.as_mut().unwrap();
        if !s.view().terminal_open && s.current_interact_source().map_err(msg)?.is_some_and(|(id,_)|id=="level3:4267") { if self.media.cut_intro(s)?{self.notice.clear();} return Ok(true); }
        if self.opt.mission
            && self.prepared_arrival
            && s.can_use_ladder()
            && s.interact_ladder().map_err(msg)?
        {
            self.notice.clear();
            return Ok(true);
        }
        if self.opt.mission && self.prepared_arrival {if let Some(slot)=s.interact_apparatus().map_err(msg)?{self.last_held_slot=Some(slot);self.notice.clear();return Ok(true)}}
        if self.opt.mission && self.prepared_arrival && s.targeted_flashlight().is_some() {
            if let Some(slot) = s.interact_flashlight().map_err(msg)? {
                self.last_held_slot = Some(slot);
                self.media.cue("item.pickup");
                self.notice.clear();
                return Ok(true);
            }
        }
        if self.opt.mission && self.prepared_arrival && s.place_company_apparatus().map_err(msg)?{self.last_held_slot=None;self.notice.clear();return Ok(true)}
        if self.opt.mission && self.prepared_arrival && s.interact_company_bell().map_err(msg)?{self.notice.clear();return Ok(true)}
        if self.opt.mission && self.prepared_arrival && s.can_open_supply() {
            let placed = s.interact_supply().map_err(msg)?;
            if placed > 0 {
                self.media.supply_opened(s);
                self.notice.clear();
                return Ok(true);
            }
        }
        let b = s.interact().map_err(msg)?;
        if b {
            self.input.clear();
            self.scroll = 0;
            self.notice.clear();
            self.keys.clear();
            self.motion = [0.; 2];
            if s.view().terminal_open {
                self.media.cue("terminal.open");
                self.media.terminal_presented(s);
                self.desk.open(s,&self.opt.root);
                if let Some(front)=&self.front{self.desk.language(s,front.profile.is_russian());}
                self.notice=self.desk.problem.clone();
                self.lock(false)
            }
        }
        Ok(b)
    }
    fn press(&mut self, k: KeyCode, down: bool, repeat: bool, typing: Option<&str>) -> R<()> {
        if self.ship.as_ref().is_some_and(|s|s.local_player_dead()){self.keys.clear();self.motion=[0.;2];if k==KeyCode::Escape{self.lock(false)}return Ok(())}
        // The terminal consumes physical typing, never the remapped game actions.
        let terminal_open = self.ship.as_ref().unwrap().view().terminal_open;
        let Some(k) = self.input_key(k, terminal_open) else { return Ok(()) };
        if !down {
            self.keys.remove(&k);
            return Ok(());
        }
        if terminal_open {
            if let Some(c)=self.crew.as_mut(){c.desk_key(self.ship.as_ref().unwrap(),&mut self.input,k,repeat,typing);return Ok(())}
            self.desk_key(k,repeat,typing);
            return Ok(());
        }
        self.keys.insert(k);
        if self.crew.is_some(){if !repeat{match k{KeyCode::Space=>self.crew_jump=true,KeyCode::Escape=>self.lock(false),
                KeyCode::KeyE|KeyCode::KeyF if self.ship.as_ref().unwrap().view().can_use_terminal=>{self.input.clear();self.crew.as_mut().unwrap().open();}
                _=>{}}}return Ok(())}
        if !repeat {
            match k {
                KeyCode::Tab => {
                    self.ship.as_mut().unwrap().toggle_flashlight_utility_slot();
                }
                KeyCode::Digit1|KeyCode::Digit2|KeyCode::Digit3|KeyCode::Digit4=>{
                    let slot=match k{KeyCode::Digit1=>0,KeyCode::Digit2=>1,KeyCode::Digit3=>2,_=>3};
                    self.ship.as_mut().unwrap().select_inventory_slot(slot);
                }
                KeyCode::ControlLeft|KeyCode::ControlRight=>{self.ship.as_mut().unwrap().press_crouch().map_err(msg)?;}
                KeyCode::Space => {
                    self.ship.as_mut().unwrap().press_jump();
                }
                KeyCode::KeyG => {
                    if let Some((pos,rot))=self.gpu.as_ref().and_then(|g|g.actual_held_pose()){
                        let ship=self.ship.as_mut().unwrap();if ship.apparatus_held(){ship.discard_apparatus(pos,rot).map_err(msg)?;}else{ship.discard_flashlight(pos,rot).map_err(msg)?;}
                    }
                }
                KeyCode::KeyE | KeyCode::KeyF => {
                    self.interact()?;
                }
                KeyCode::Escape => self.lock(false),
                _ => {}
            }
        }
        Ok(())
    }
    fn step(&mut self) -> R<()> {
        let step_begin=CpuProfile::mark(&self.cpu_profile);
        let movement_begin=CpuProfile::mark(&self.cpu_profile);
        let open = self.ship.as_ref().unwrap().view().terminal_open;
        let axis =
            |p, n| (self.keys.contains(&p) as u8 as f32) - (self.keys.contains(&n) as u8 as f32);
        let input = if open {
            Input::default()
        } else {
            Input {
                forward: axis(KeyCode::KeyW, KeyCode::KeyS),
                right: axis(KeyCode::KeyD, KeyCode::KeyA),
                yaw_delta_deg: self.motion[0] + 1.5 * axis(KeyCode::ArrowRight, KeyCode::ArrowLeft),
                pitch_delta_deg: self.motion[1] + 1.25 * axis(KeyCode::ArrowUp, KeyCode::ArrowDown),
            }
        };
        let held =
            !open && (self.keys.contains(&KeyCode::KeyE) || self.keys.contains(&KeyCode::KeyF));
        let sprint=!open && (self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight));
        let s = self.ship.as_mut().unwrap();
        if let Some(c)=&mut self.crew{
            let advanced=c.receive(s)?;
            if c.submit(input,sprint,self.crew_jump)?{self.motion=[0.;2];self.crew_jump=false}
            if !advanced{CpuProfile::record(&mut self.cpu_profile,CpuLane::NetworkNoAdvance,movement_begin);return Ok(())}
        }else{
            self.motion=[0.;2];
            s.tick_with_sprint(input,sprint).map_err(msg)?;
        }
        CpuProfile::record(&mut self.cpu_profile,CpuLane::MovementAccepted,movement_begin);
        let mut scene_begin=None;
        if self.opt.mission {
            let mission_begin=CpuProfile::mark(&self.cpu_profile);
            s.mission_tick(1. / 60., held).map_err(msg)?;
            CpuProfile::record(&mut self.cpu_profile,CpuLane::MissionSimulation,mission_begin);
            scene_begin=CpuProfile::mark(&self.cpu_profile);
            let g = self.gpu.as_mut().ok_or("no mission renderer")?;
            g.scaled_camera_ticks=g.scaled_camera_ticks.saturating_add(1);
            g.observe_march_time(s.outdoor_source_light_clock().map(|c|c.normalized));
            let returning = self.opt.use_return && s.return_phase().is_some();
            if !returning {g.clear_stable_return_basis();}

            if let Some(frame) = s.door_collision_frame() {
                if let Some(carry) = s.return_hull_frame() {
                    g.carry_source_return(
                        carry,
                        frame,
                        s.return_camera_up().unwrap_or([0., 1., 0.]),
                    )?;
                } else {
                    g.apply_door_frame(frame)?;
                }
            }
            if let Some(request) = s.return_scene_detach_request().cloned() {
                if let Some(t)=self.pending_factory.as_ref(){t.cancel();}
                self.factory_generation=self.factory_generation.checked_add(1).ok_or("Factory generation exhausted")?;
                self.factory_error=None;
                g.detach_factory();
                g.detach_source_return(&request)?;
                s.acknowledge_return_scene_detached(&request).map_err(msg)?;
                self.media.cue("scene.detached");
                self.prepared_arrival = false;
                self.pending_arrival=None;
                self.arrival_error=None;
            }
            if !self.prepared_arrival && self.arrival_error.is_none() {
                if let Some(req) = s.arrival_request().cloned() {
                    if !req.additive_request { return Err("expected additive source arrival".into()); }
                    let key=match(req.destination.serialized_scene.as_str(),req.destination.unity_project_path.as_str(),
                        req.destination.level_asset_ref.as_str()){
                        ("level4","Assets/Scenes/Level1Experimentation.unity","sharedassets3.assets:34528")=>SceneKey::Experimentation,
                        ("level7","Assets/Scenes/CompanyBuilding.unity","sharedassets3.assets:34522")=>SceneKey::Gordion,
                        ("level9","Assets/Scenes/Level4March.unity","sharedassets3.assets:34536")=>SceneKey::March,
                        ("level5","Assets/Scenes/Level2Assurance.unity","sharedassets3.assets:34521")=>SceneKey::Assurance,
                        ("level12","Assets/Scenes/Level7Offense.unity","sharedassets3.assets:34537")=>SceneKey::Offense,
                        ("level6","Assets/Scenes/Level3Vow.unity","sharedassets3.assets:34563")=>SceneKey::Vow,
                        ("level15","Assets/Scenes/Level10Adamance.unity","sharedassets3.assets:34519")=>SceneKey::Adamance,
                        _=>return Err("unbound original destination, refusing substitution".into())
                    };
                    let asynchronous=!self.opt.smoke || std::env::var("LRE_QA_ASYNC_ARRIVAL").as_deref()==Ok("1");
                    if asynchronous {
                        let result=(||->R<bool>{
                            if self.pending_arrival.is_none(){
                                self.pending_arrival=Some(g.begin_arrival(&self.opt.root,key)?);
                            }
                            let arrival_begin=CpuProfile::mark(&self.cpu_profile);
                            if let Some(terrain)=g.poll_arrival(self.pending_arrival.as_mut().unwrap(),key)? {
                                self.pending_arrival=None;
                                s.renderer_scene_ready_with_terrain(&req.destination,terrain).map_err(msg)?;
                                CpuProfile::record(&mut self.cpu_profile,CpuLane::ArrivalCommit,arrival_begin);
                                if let Some(p)=self.cpu_profile.as_deref_mut(){p.arrival(&g.scene_metrics());}
                                return Ok(true)
                            }
                            Ok(false)
                        })();
                        match result {
                            Ok(done)=>self.prepared_arrival=done,
                            Err(e) if self.opt.smoke=>return Err(e),
                            Err(e)=>{
                                self.pending_arrival=None;
                                self.arrival_error=Some(e.clone());
                                eprintln!("scene arrival failed, retaining native ship: {e}");
                                // The loader never substitutes another destination.
                                // A failed result remains in the non-traversable loading state.
                            }
                        }
                    }else{
                        match key {
                            SceneKey::Experimentation=>g.prepare_experimentation(&self.opt.root)?,
                            SceneKey::Gordion=>g.prepare_gordion(&self.opt.root)?,
                            SceneKey::March|SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance=>g.prepare_mesh_or_march(&self.opt.root,key)?,
                            _=>unreachable!()
                        }
                        g.bind_crew_motion(&self.opt.root)?;
                        let commit_begin=CpuProfile::mark(&self.cpu_profile);
                        s.renderer_scene_ready(&req.destination).map_err(msg)?;
                        CpuProfile::record(&mut self.cpu_profile,CpuLane::ArrivalCommit,commit_begin);
                        if let Some(p)=self.cpu_profile.as_deref_mut(){p.arrival(&g.scene_metrics());}
                        self.prepared_arrival=true;
                    }
                }
            }
            // Retain even a cancelled worker until its one bounded channel
            // drains. A returning ship or new generation cannot adopt it.
            let wanted_factory=if self.prepared_arrival&&!returning{s.factory_scene_request()}else{None};
            if let Some(t)=self.pending_factory.as_mut(){
                let current=wanted_factory.is_some_and(|seed|t.current(seed,self.factory_generation));
                if current&&(s.factory_floor_identity().is_some()||s.is_inside_factory()||g.factory_packet().is_some()){
                    return Err("native Factory entrance/render half-admitted while worker pending".into())
                }
                if !current{t.cancel();}
                if current&&t.timed_out(){
                    t.cancel();self.factory_error=Some("Превышено время подготовки проверенного интерьера".into());
                    if self.opt.smoke{return Err(self.factory_error.clone().unwrap())}
                }
                if let Some(result)=t.poll(){
                    let ticket=self.pending_factory.take().unwrap();
                    if current && self.factory_error.is_none(){
                        let seed=wanted_factory.unwrap();
                        let committed=result.and_then(|packet|g.commit_factory_load(s,&ticket,packet,seed,self.factory_generation));
                        match committed {
                            Ok(packet)=>{if let Some(p)=self.cpu_profile.as_deref_mut(){p.factory_worker(&packet);}}
                            Err(e) if self.opt.smoke=>return Err(e),
                            Err(e)=>{self.factory_error=Some(e.clone());eprintln!("Factory admission failed; entrance remains blocked: {e}");}
                        }
                    }
                }
            }
            if self.prepared_arrival && !returning {
                // Retained ship tools and physically dropped items remain visible
                // on any attached destination; the order/spawn logic is unchanged.
                g.sync_cargo(&self.opt.root, s.flashlight_placements())?;
                if let Some(frame) = s.supply_render_frame() {
                    let need = g.supply_phase.is_none_or(|(id, t, _)| {
                        id != frame.clip_source_id || t.to_bits() != frame.seconds.to_bits()
                    });
                    if need {
                        let (visible, bytes) =
                            g.apply_supply_parts(frame.render_parts.iter().map(|p| {
                                (p.renderer_id, p.transform_id, &p.unity_world, p.visible)
                            }))?;
                        g.supply_phase = Some((frame.clip_source_id, frame.seconds, visible));
                        g.supply_copied += bytes as u64;
                    }
                }
                if s.landed_scene() {
                    g.activate_landed_experimentation()?;
                    if let Some(seed)=s.factory_scene_request(){
                        let asynchronous=!self.opt.smoke || std::env::var_os("LRE_QA_ASYNC_FACTORY").as_deref()==Some(std::ffi::OsStr::new("1"));
                        if asynchronous {
                            if self.pending_factory.is_none() && self.factory_error.is_none(){
                                match g.begin_factory_load(&self.opt.root,seed,self.factory_generation){
                                    Ok(ticket)=>self.pending_factory=Some(ticket),
                                    Err(e) if self.opt.smoke=>return Err(e),
                                    Err(e)=>{self.factory_error=Some(e.clone());eprintln!("Factory preparation rejected; entrance remains blocked: {e}");}
                                }
                            }
                        }else{
                        let factory_physics=CpuProfile::mark(&self.cpu_profile);
                        let id=s.prepare_factory_physics(&self.opt.root,seed).map_err(msg)?;
                        CpuProfile::record(&mut self.cpu_profile,CpuLane::FactoryPhysicalPrepare,factory_physics);
                        let factory_render=CpuProfile::mark(&self.cpu_profile);
                        let p=g.prepare_factory(&self.opt.root,seed as i64)?;
                        CpuProfile::record(&mut self.cpu_profile,CpuLane::FactoryRenderPrepare,factory_render);
                        if p["map_seed"]!=id.map_seed || p["dungeon_seed"]!=id.dungeon_seed ||
                           p["rooms"].as_u64()!=Some(id.original_rooms as u64) || p["matching_collider_inputs"].as_u64()!=Some(id.physical_shapes as u64){
                            return Err("Factory GPU packet and physical floor do not identify the same original run".into())
                        }
                        let clone_sets=p["qa_original_door_meshes"]["renderer_instances"].as_u64();
                        if (id.active_postgen_shapes,clone_sets)!=(None,None) && !((id.active_postgen_shapes,clone_sets)==(Some(1948),Some(168)) && p["qa_postgen_destroyed_omitted"]==2238 && p["qa_postgen_inactive_omitted"]==79){
                            return Err("Factory physics and visual post-generation cannot be applied separately".into())
                        }
                        s.acknowledge_factory_renderer(seed,id.original_rooms,id.physical_shapes).map_err(msg)?;
                        }
                    }
                    if let Some(id)=s.factory_floor_identity() {
                        if g.factory_active()!=s.is_inside_factory(){g.set_factory_active(id.map_seed as i64,s.is_inside_factory())?;}
                        g.sync_factory_start_lamp(if self.crew.is_none(){s.factory_start_lamp_sample()}else{None})?;
                    }
                } else if let Some(t) = s.crew_landing_clip_time() {
                    let pose = g.set_crew_landing_frame(t as f64)?;
                    if self.opt.smoke
                        && (self
                            .hull_samples
                            .last()
                            .and_then(|v| v["time_s"].as_f64())
                            .is_none_or(|last| t as f64 - last > 3.0))
                    {
                        self.hull_samples
                            .push(json!({"time_s":t,"world_position_unity":pose}));
                    }
                }
            }
        }
        CpuProfile::record(&mut self.cpu_profile,CpuLane::SceneSync,scene_begin);
        let presentation_begin=CpuProfile::mark(&self.cpu_profile);
        if let Some(i) = &mut self.gpu.as_mut().unwrap().intro {
            i.elapsed = if s.present_destination().is_some_and(|d|d.serialized_scene=="level4"){s.planet_intro_elapsed()}else{None};
        }
        if self.opt.use_crt {
            let v = s.view();
            self.gpu.as_mut().unwrap().tick_crt(
                v.eye,
                v.look,
                v.fov,
                self.near,
                self.far,
                v.terminal_open,
                !self.prepared_arrival
                    && (s.return_phase().is_none() || s.stable_orbit_checkpoint().is_some()),
            )?;
        }
        self.media.listener(s);
        if self.opt.use_arms {
            self.gpu
                .as_mut()
                .unwrap()
                .animate_earned_hands(s, &mut self.media)?;
            s.set_stance_camera(self.gpu.as_ref().unwrap().stance_eye).map_err(msg)?;
        }
        // World actor geometry must not disappear merely because hand animation
        // rendering was disabled. A held mesh still requires the actual holder pose.
        self.gpu.as_mut().unwrap().sync_apparatus(&self.opt.root,&s.apparatus_presentations())?;
        self.gpu.as_mut().unwrap().sync_weather(s);
        let g = self.gpu.as_mut().unwrap();
        let v = s.view();
        let (e, l, _) = g.relative_return_camera(v.eye, v.look);
        if let Some(vis) = &mut g.visor {
            vis.tick(e, l, 1. / 60.);
        }
        self.loot.step(s);
        if let Some(scan)=self.scanner.as_mut(){
            scan.step(s,self.front.as_ref().map_or(v.fov,|m|m.profile.fov(v.fov)),g.scanner_aspect())?;
        }
        // Publish only the accepted native physics/mission state. No script can
        // mutate it, and no CLR or user DLL is loaded in this shipping path yet.
        CpuProfile::record(&mut self.cpu_profile,CpuLane::PresentationSync,presentation_begin);
        let snapshot_begin=CpuProfile::mark(&self.cpu_profile);
        self.native_mod_tick = self.native_mod_tick.checked_add(1).ok_or("native snapshot tick exhausted")?;
        self.native_mod_snapshot = Some(lre_original_mod_bridge::live_snapshot::PlayerState::from_live(s,self.native_mod_tick)?);
        CpuProfile::record(&mut self.cpu_profile,CpuLane::RustModSnapshot,snapshot_begin);
        let audio_begin=CpuProfile::mark(&self.cpu_profile);
        self.media.tick(s,self.menu_open);
        CpuProfile::record(&mut self.cpu_profile,CpuLane::AudioTick,audio_begin);
        CpuProfile::record(&mut self.cpu_profile,CpuLane::FixedAccepted,step_begin);
        Ok(())
    }
    fn fail(&mut self, e: &ActiveEventLoop, why: String) {
        self.error = Some(why);
        if self.locked {
            self.lock(false)
        }
        e.exit()
    }
    fn qa(&mut self, n: &str) -> R<()> {
        let mut ok = false;
        for _ in 0..5 {
            if self.render(true)? {
                ok = true;
                break;
            }
        }
        if !ok {
            return Err("no native swapchain presentation".into());
        }
        let g = self.gpu.as_ref().unwrap();
        if !g.readback_varying.is_some_and(|v| v > 20) {
            return Err(format!("no varying pixels from native swapchain at {n}"));
        }
        self.audit.push(json!({"state":n,"local_health":self.ship.as_ref().and_then(|s|s.local_health_receipt()),"orbital_screen":g.orbital_receipt(),"colors_sampled":g.readback_varying,"green_glyph_pixels":g.readback_green,"submitted_draws":g.last_draws,"physical_supply_cursor_and_visible_mesh_count":g.supply_phase,"exterior_draw_sections":g.exterior_draws,"eye_unity":self.ship.as_ref().unwrap().view().eye,"source_clip_time":self.ship.as_ref().unwrap().crew_landing_clip_time(),"landed":self.ship.as_ref().unwrap().landed_scene(),"terminal_open":self.ship.as_ref().unwrap().view().terminal_open}));
        Ok(())
    }
    /// GPU resource lifecycle QA only. Source landmarks below are observer/test coordinates,
    /// not a player spawn, route, collision, mission or touchdown.
    fn door_probe(&mut self) -> R<()> {
        use lre_original_physics::{CollisionFilter, ShipCollision, door::HangarDoorAnimation};
        let root = &self.opt.root;
        let data: Value = serde_json::from_slice(
            &fs::read(root.join("assets/original-experimentation-traversal.json")).map_err(msg)?,
        )
        .map_err(msg)?;
        let h = &data["crew_hatch_probe"];
        let point = |s: &str| -> R<[f32; 3]> {
            let v = &h[s];
            Ok([
                v[0].as_f64().ok_or("invalid probe x")? as f32,
                v[1].as_f64().ok_or("invalid probe y")? as f32,
                v[2].as_f64().ok_or("invalid probe z")? as f32,
            ])
        };
        let start = point("probe_start_unity")?;
        let end = point("probe_end_unity")?;
        let ray = Vec3::from_array(end) - Vec3::from_array(start);
        let mut world =
            ShipCollision::load(root.join("assets/ship-collision-fixture/manifest.json"))
                .map_err(msg)?;
        let clip = HangarDoorAnimation::load(root.join("assets/original-ship-door-curves.json"))
            .map_err(msg)?;
        let (_, open_end) = clip
            .clip_range("ShipDoorOpen")
            .ok_or("missing source ShipDoorOpen")?;
        let (_, close_end) = clip
            .clip_range("ShipDoorClose")
            .ok_or("missing source ShipDoorClose")?;
        let ui = self.ui();
        let fov = self.ship.as_ref().unwrap().view().fov;
        let g = self.gpu.as_mut().unwrap();
        let mut evidence = vec![];
        let mut initial = vec![];
        let mut opened = vec![];
        for (i, (name, time)) in [
            ("ShipDoorOpen", 0.),
            ("ShipDoorOpen", open_end * 0.5),
            ("ShipDoorOpen", open_end),
            ("ShipDoorClose", close_end),
        ]
        .into_iter()
        .enumerate()
        {
            let frame = world
                .apply_hangar_door_clip(&clip, name, time)
                .map_err(msg)?;
            g.apply_door_frame(&frame)?;
            let before = g.door_uploads;
            g.apply_door_frame(&frame)?;
            if before != g.door_uploads {
                return Err("duplicate stopped door frame reuploaded".into());
            }
            let mut hits = vec![];
            for id in ["level3:4214", "level3:4238", "level3:4219"] {
                let filter = CollisionFilter {
                    only_source: Some(id),
                    ..Default::default()
                };
                if let Some(h) = world
                    .raycast(start, ray.to_array(), ray.length(), filter)
                    .map_err(msg)?
                {
                    hits.push(h.source.collider_id.clone());
                }
            }
            let mut shown = false;
            for _ in 0..5 {
                if g.draw(start, end, fov, self.near, self.far, &ui, true)? {
                    shown = true;
                    break;
                }
            }
            if !shown || g.readback_samples.is_empty() {
                return Err("no native hatch frame".into());
            }
            let img = &g.readback_samples;
            if i == 0 {
                initial = img.clone()
            }
            if i == 2 {
                opened = img.clone()
            }
            let changed = initial.iter().zip(img).filter(|(p, q)| p != q).count();
            if i == 0 && hits.len() != 3
                || i == 2 && (!hits.is_empty() || changed < img.len() / 10)
                || i == 3 && (hits.len() != 3 || opened == *img)
            {
                return Err(format!(
                    "hatch GPU/physics invariant failed: key={i}, hits={hits:?}, different={changed}"
                ));
            }
            evidence.push(json!({"i":i,"gpu_physical_frame":g.door_evidence,"ray_hits":hits,"pixel_samples_different_from_closed":changed,"samples":img.len()}));
        }
        let report = json!({"status":"pass","native_window":true,"actual_swapchain_readback":true,"basis":"same original aperture probe","gpu":g.info,"evidence":evidence,"limits":"Direct clip playback: the same successfully applied Rapier frame drives the original mesh vertices. No player switch, AI, replication, or outdoor walk proved by this isolated check."});
        fs::write(
            root.join("renderer/private-output/client-door-smoke.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .map_err(msg)?;
        Ok(())
    }
    fn scene_probe(&mut self) -> R<()> {
        let begin = Instant::now();
        let data: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("assets/experimentation-world-fixture/manifest.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        if data["source_scene"] != "level4" || data["coverage"]["status"] != "complete" {
            return Err("export not complete or not original level4".into());
        }
        let anchor = |id: &str| -> R<[f32; 3]> {
            let v = &data["reference_anchors"][id]["position_unity"];
            if v.as_array().is_none_or(|a| a.len() != 3) {
                return Err("missing original observer anchor".into());
            }
            Ok([
                v[0].as_f64().ok_or("bad x")? as f32,
                v[1].as_f64().ok_or("bad y")? as f32,
                v[2].as_f64().ok_or("bad z")? as f32,
            ])
        };
        let nav = anchor("level4:2191")?;
        let exit = anchor("level4:1523")?;
        let supply = anchor("level4:2439")?;
        let root = &self.opt.root;
        let v = self.ship.as_ref().unwrap().view();
        let ui = self.ui();
        let near = self.near;
        let far = self.far;
        let g = self.gpu.as_mut().unwrap();
        fn probe(
            g: &mut Gpu,
            eye: [f32; 3],
            look: [f32; 3],
            fov: f32,
            near: f32,
            far: f32,
            ui: &Data,
        ) -> R<Vec<[u8; 3]>> {
            for _ in 0..5 {
                if g.draw(eye, look, fov, near, far, ui, true)? {
                    if g.readback_samples.is_empty() {
                        return Err("no native color probes".into());
                    }
                    return Ok(g.readback_samples.clone());
                }
            }
            Err("no presented surface frame".into())
        }
        let base = probe(g, v.eye, v.look, v.fov, near, far, &ui)?;
        let before = g.scene_metrics();
        g.prepare_experimentation(root)?;
        g.prepare_experimentation(root)?;
        let loaded = g.scene_metrics();
        if loaded["exterior_gpu_loads"] != 1
            || loaded["moon"]["instances"] != 600
            || loaded["moon"]["triangles"] != 485729
            || loaded["exterior_visible"] != false
        {
            return Err("original exterior GPU evidence mismatch".into());
        }
        let invisible = probe(g, v.eye, v.look, v.fov, near, far, &ui)?;
        if invisible != base || g.exterior_draws != 0 {
            return Err("preloaded level4 leaked into ship".into());
        }
        let only_ship = probe(g, nav, exit, v.fov, near, far, &ui)?;
        g.activate_landed_experimentation()?;
        let both = probe(g, nav, exit, v.fov, near, far, &ui)?;
        let sections1 = g.exterior_draws;
        let difference = only_ship.iter().zip(&both).filter(|(p, q)| p != q).count();
        let near_color = g.readback_varying;
        let second = probe(g, exit, supply, v.fov, near, far, &ui)?;
        let sections2 = g.exterior_draws;
        if sections1 < 1 || sections2 < 1 || difference < 100 || second == both {
            return Err(format!(
                "level4 observer proof failed sections={sections1}/{sections2} changes={difference}"
            ));
        }
        g.bind_crew_motion(root)?;
        let mut hull = vec![];
        for time in [0.0, 5.0, 11.0, 15.683333396911621] {
            let pos = g.set_crew_landing_frame(time)?;
            let pic = probe(g, nav, exit, v.fov, near, far, &ui)?;
            let changed = pic.iter().zip(&both).filter(|(p, q)| p != q).count();
            if time <= 5. && changed < 100 {
                return Err("hull moving did not affect stationary exterior observer".into());
            }
            if time > 15.68 && changed > pic.len() / 30 {
                return Err("crew endpoint drift too high".into());
            }
            hull.push(json!({"s":time,"position_unity":pos,"different_from_landed":changed}));
        }
        g.unload_experimentation();
        let after = g.scene_metrics();
        let back = probe(g, v.eye, v.look, v.fov, near, far, &ui)?;
        if back != base || g.exterior_draws != 0 || !after["moon"].is_null() {
            return Err("ship not restored after eviction".into());
        }
        let report = json!({"status":"pass","native_window":true,"window_visible":false,"actual_swapchain_readback":true,"original_crew_hull_curve":hull,"original_observers":["level4:2191","level4:1523","level4:2439"],"before":before,"loaded":loaded,"after":after,"prepared_twice_uploaded_once":true,"preloaded_ship_raw_pixels_unchanged":true,"after_unload_ship_raw_pixels_unchanged":true,"changed_pixel_samples_after_activation":difference,"samples":both.len(),"samples_unique_colors":near_color,"exterior_draw_sections":[sections1,sections2],"gpu":g.info,"resolution":[g.config.width,g.config.height],"total_qa_elapsed_ms":begin.elapsed().as_secs_f64()*1000.,"limits":"Original additive meshes drawn at serialized transforms. QA observers are original scene landmark positions, not proof of walking, mission, ship landing or collision."});
        fs::write(
            root.join("renderer/private-output/client-scene-smoke.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .map_err(msg)?;
        Ok(())
    }
    fn smoke_landed_exit(&mut self) -> R<Value> {
        use std::collections::BTreeSet;
        let s = self.ship.as_ref().unwrap();
        if !s.landed_scene() {
            return Err("exit walk before source touchdown".into());
        }
        let f = s
            .door_collision_frame()
            .ok_or("no physical hatch frame after landing")?;
        if f.source_clip != "sharedassets3.assets:1272" || f.sampled_seconds < 0.68 {
            return Err(format!(
                "cannot traverse unresolved hatch: {} {}",
                f.source_clip, f.sampled_seconds
            ));
        }
        let observed_at_start = self.gpu.as_ref().unwrap().door_evidence.clone();
        let data: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("assets/original-experimentation-traversal.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        let h = &data["crew_hatch_probe"];
        let point = |s: &str| -> R<[f32; 3]> {
            let v = &h[s];
            Ok([
                v[0].as_f64().ok_or("bad probe x")? as f32,
                v[1].as_f64().ok_or("bad probe y")? as f32,
                v[2].as_f64().ok_or("bad probe z")? as f32,
            ])
        };
        let (a, b) = (point("probe_start_unity")?, point("probe_end_unity")?);
        let start = s.view().eye;
        let mut prior = start;
        let mut max_step = 0f32;
        let mut floors = BTreeSet::<String>::new();
        let mut path = vec![];
        let mut ticks = 0;
        for (i, pt) in [a, b].into_iter().enumerate() {
            self.press(KeyCode::KeyW, true, false, None)?;
            for _ in 0..410 {
                let s = self.ship.as_ref().unwrap();
                let v = s.view();
                let dx = v.eye[0] - pt[0];
                let dz = v.eye[2] - pt[2];
                if dx.hypot(dz) < 0.20 {
                    break;
                }
                let flat = [pt[0], v.eye[1], pt[2]];
                let (ya, pa) = to(&v.eye, &v.look);
                let (yb, pb) = to(&v.eye, &flat);
                self.motion = [(yb - ya + 180.).rem_euclid(360.) - 180., pb - pa];
                self.step()?;
                let s = self.ship.as_ref().unwrap();
                let at = s.view().eye;
                let dh = (at[0] - prior[0]).hypot(at[2] - prior[2]);
                max_step = max_step.max(dh);
                prior = at;
                ticks += 1;
                if s.on_ground() {
                    if let Some(id) = s.current_floor_source() {
                        floors.insert(id.to_string());
                    }
                }
                if ticks % 35 == 0 {
                    path.push(json!({"tick":ticks,"eye":at,"floor":s.current_floor_source(),"grounded":s.on_ground()}));
                }
            }
            self.press(KeyCode::KeyW, false, false, None)?;
            let s = self.ship.as_ref().unwrap();
            let v = s.view();
            let dist = (v.eye[0] - pt[0]).hypot(v.eye[2] - pt[2]);
            if dist >= 0.20 {
                return Err(format!(
                    "actual exit movement blocked at target {i}: eye {:?}, floor {:?}, missed by {dist}, samples {:?}",
                    v.eye,
                    s.current_floor_source(),
                    path
                ));
            }
            self.qa(if i == 0 {
                "walked-to-inside-hatch"
            } else {
                "walked-through-original-hatch"
            })?;
        }
        let end = self.ship.as_ref().unwrap().view().eye;
        if max_step > 0.20
            || !floors.contains("level3:4195") && !floors.iter().any(|id| id.starts_with("level4:"))
        {
            return Err(format!(
                "no original catwalk/terrain contact or discontinuity: {floors:?}, max={max_step}"
            ));
        }
        Ok(
            json!({"source_hatch_probe":h["probe_end_unity"],"start_eye":start,"end_eye":end,"walk_ticks":ticks,"travel_xz_m":(end[0]-start[0]).hypot(end[2]-start[2]),"maximum_single_tick_xz_m":max_step,"grounded_original_source_contacts":floors,"original_moon_floor_observed":floors.iter().any(|id|id.starts_with("level4:")),"shared_door_applied_before_walk":observed_at_start,"path_samples":path,"limits":"Physical WASD traversal to authored outside-hatch point; reaching the ship catwalk is not reaching the factory or proving a complete outdoor route."}),
        )
    }
    // QA steers ordinary mouse and key handlers. It never writes a position to LiveShip.
    fn qa_aim(&mut self, pt: [f32; 3]) {
        let v = self.ship.as_ref().unwrap().view();
        let (a, b) = to(&v.eye, &v.look);
        let (c, d) = to(&v.eye, &pt);
        self.motion = [(c - a + 180.).rem_euclid(360.) - 180., d - b]
    }
    fn smoke_moon_ground(&mut self) -> R<Value> {
        let dir = &self.opt.root;
        let load = |path: &str| -> R<Value> {
            serde_json::from_slice(&fs::read(dir.join(path)).map_err(msg)?).map_err(msg)
        };
        let proof = load("ladder-port/target/catwalk-6896-to-moon.json")?;
        let camera = load("renderer/private-output/source-camera-6903.json")?;
        let local =
            super::scene::world(&camera["camera_trs_in_player"])?.transform_point3(Vec3::ZERO);
        let point = |v: &Value| -> R<[f32; 3]> {
            Ok([
                v[0].as_f64().ok_or("no x")? as f32,
                v[1].as_f64().ok_or("no y")? as f32,
                v[2].as_f64().ok_or("no z")? as f32,
            ])
        };
        let aim = point(&proof["aim"])?;
        let route = proof["grounded_approach_samples"]
            .as_array()
            .ok_or("no physically tested catwalk approach")?;
        if route.len() != 70
            || proof["picked"] != "level3:4329"
            || proof["trigger"] != "level3:6896"
            || proof["landed_source"] != "level4:4325"
        {
            return Err("unexpected independent ladder certificate".into());
        }
        let mut targets = vec![
            point(&route[0])?,
            point(&route[66])?,
            point(&proof["approach_body"])?,
        ];
        let mut actual_path = Vec::new();
        // Cancel only engine momentum by releasing keys; no pose assignment.
        for _ in 0..8 {
            self.step()?
        }
        let body = |v: lre_original_ship_walk::View| {
            let a = to(&v.eye, &v.look).0.to_radians();
            let (sn, cs) = a.sin_cos();
            [
                v.eye[0] - (cs * local.x + sn * local.z),
                v.eye[1] - local.y,
                v.eye[2] - (-sn * local.x + cs * local.z),
            ]
        };
        let mut move_ticks = 0;
        for (i, p) in targets.drain(..).enumerate() {
            let tol = if i < 2 { 0.045 } else { 0.0007 };
            let mut ok = false;
            for _ in 0..190 {
                let s = self.ship.as_ref().unwrap();
                let v = s.view();
                let b = body(v);
                let (dx, dz) = (p[0] - b[0], p[2] - b[2]);
                let dist = dx.hypot(dz);
                if dist < tol {
                    ok = true;
                    actual_path.push(json!({"target_xz":[p[0],p[2]],"actual_eye":v.eye,"actual_body":b,"floor":s.current_floor_source(),"distance":dist}));
                    break;
                }
                if i == 2 && dist < 0.024 {
                    // Two unit keyboard taps with symmetric directions can resolve fractions of one acceleration tick.
                    // These are only calculated mouse headings; all translation remains original MoveTowards + capsule contact.
                    let bearing = dx.atan2(dz);
                    let tap = 0.01278f32;
                    let half = (dist / (2. * tap)).clamp(0., 1.).acos();
                    let h = bearing + half;
                    for sub in 0..2 {
                        let current = self.ship.as_ref().unwrap().view();
                        let at = body(current);
                        let heading = if sub == 0 {
                            h
                        } else {
                            (p[0] - at[0]).atan2(p[2] - at[2])
                        };
                        self.qa_aim([
                            current.eye[0] + heading.sin(),
                            current.eye[1],
                            current.eye[2] + heading.cos(),
                        ]);
                        self.press(KeyCode::KeyW, true, false, None)?;
                        self.step()?;
                        self.press(KeyCode::KeyW, false, false, None)?;
                        for _ in 0..3 {
                            self.step()?
                        }
                        move_ticks += 4;
                    }
                    continue;
                }
                // Cell-by-cell motion near the narrow authentic entry ray. Controller acceleration & deceleration do the movement.
                let go = if dist > 0.85 {
                    6
                } else if dist > 0.32 {
                    3
                } else if dist > 0.09 {
                    2
                } else {
                    1
                };
                let flat = [v.eye[0] + dx, v.eye[1], v.eye[2] + dz];
                self.qa_aim(flat);
                self.press(KeyCode::KeyW, true, false, None)?;
                for _ in 0..go {
                    self.step()?;
                    move_ticks += 1
                }
                self.press(KeyCode::KeyW, false, false, None)?;
                for _ in 0..7 {
                    self.step()?;
                    move_ticks += 1
                }
                let s = self.ship.as_ref().unwrap();
                if !s.on_ground() || s.current_floor_source() != Some("level3:4195") {
                    return Err(format!(
                        "lost original catwalk on approach {i}: {:?}, {:?}",
                        s.view().eye,
                        s.current_floor_source()
                    ));
                }
            }
            if !ok {
                return Err(format!(
                    "input could not reach physical ladder approach {i} from {:?} ({actual_path:?})",
                    self.ship.as_ref().unwrap().view().eye
                ));
            }
        }
        for _ in 0..3 {
            self.qa_aim(aim);
            self.step()?
        }
        let s = self.ship.as_ref().unwrap();
        if !s.can_use_ladder() {
            return Err(format!(
                "authentic ladder not pointed at from earned eye {:?} path {actual_path:?}",
                s.view().eye
            ));
        }
        self.qa("real-catwalk-ladder-ray")?;
        self.press(KeyCode::KeyE, true, false, None)?;
        self.press(KeyCode::KeyE, false, false, None)?;
        if !self.ship.as_ref().unwrap().ladder_active() {
            return Err(format!(
                "the real entry line or cooldown rejected ladder at {:?}",
                self.ship.as_ref().unwrap().view().eye
            ));
        }
        self.press(KeyCode::KeyS, true, false, None)?;
        let mut phases = vec![];
        let mut phase = String::new();
        let mut climb_ticks = 0;
        let probe_ladder = self.opt.use_arms && std::env::var("LRE_QA_LADDER").as_deref()==Ok("1");
        let mut ladder_rows=vec![];
        let mut snap_done=false;
        for _ in 0..120 {
            self.step()?;
            climb_ticks += 1;
            let s = self.ship.as_ref().unwrap();
            let p = s.ladder_phase().unwrap_or_default();
            if p != phase {
                phase = p.clone();
                phases.push(json!({"frame":climb_ticks,"phase":p,"eye":s.view().eye,"floor":s.current_floor_source()}))
            }
            let active=s.ladder_active();
            if probe_ladder && active {
                let v=s.view();
                let ev=self.gpu.as_ref().unwrap().hand_evidence.clone();
                let mut changed=0usize;
                if climb_ticks%4==0 {
                    let mut snaps=vec![];
                    for hide in [false,true,false] {
                        self.gpu.as_mut().unwrap().hide_hand=hide;
                        self.qa("live ship ladder: fixed camera + pose, draw/hide/draw original skin")?;
                        snaps.push(self.gpu.as_ref().unwrap().readback_samples.clone());
                    }
                    if snaps[0]!=snaps[2]{return Err(format!("unfrozen ladder GPU comparison at tick {climb_ticks}"))}
                    changed=snaps[0].iter().zip(&snaps[1]).filter(|(a,b)|a!=b).count();
                    if !snap_done && changed>100 && phase=="Climbing" && std::env::var("LRE_QA_LADDER_FRAME").as_deref()==Ok("1") {
                        let dest=self.opt.root.join("renderer/private-output/Original-ladder-climb.png");
                        if dest.exists(){return Err("refusing to overwrite ladder picture".into())}
                        self.gpu.as_mut().unwrap().save_next_png=Some(dest);
                        self.qa("actual player on original ladder")?;
                        snap_done=true;
                    }
                }
                ladder_rows.push(json!({"k":climb_ticks,"actual_physical_stage":phase,"eye":v.eye,"layer":ev["source_special_state"],"layer_weight":ev["source_special_weight"],"clip":ev["source_special_clip"],"time_s":ev["source_special_seconds"],"source_skin_samples":changed}));
            }
            if !active {
                break;
            }
        }
        if probe_ladder {
            let from=ladder_rows.iter().any(|e|e["clip"]=="sharedassets3.assets:1318" && e["layer_weight"].as_f64().unwrap_or(0.)>0.);
            let to=ladder_rows.iter().any(|e|e["clip"]=="sharedassets3.assets:1305" && e["source_skin_samples"].as_u64().unwrap_or(0)>0);
            let pass=from && to;
            let report=json!({"passed":pass,"source_trigger":"level3:6896","local_actor":"level3:6903","empty_hands":true,
                "resolution":[self.opt.width,self.opt.height],"restored_aba":true,"rows":ladder_rows});
            fs::write(self.opt.root.join("renderer/private-output/native-ladder-hands.json"),serde_json::to_vec_pretty(&report).unwrap()).map_err(msg)?;
            if !pass{return Err(format!("ladder render did not expose both source states: enter={from} climb with skin={to}"))}
        }
        self.press(KeyCode::KeyS, false, false, None)?;
        let mut settle = 0;
        let mut found = false;
        for _ in 0..45 {
            self.step()?;
            settle += 1;
            let s = self.ship.as_ref().unwrap();
            if s.on_ground() && s.current_floor_source() == Some("level4:4325") {
                found = true;
                break;
            }
        }
        if !found {
            return Err(format!(
                "did not earn original level4 floor after actual ladder: phase={phase}, eye={:?}, evidence={phases:?}",
                self.ship.as_ref().unwrap().view().eye
            ));
        }
        self.qa("first-authentic-experimentation-ground")?;
        let start = self.ship.as_ref().unwrap().view().eye;
        self.qa_aim([start[0], start[1], start[2] - 8.]);
        self.press(KeyCode::KeyW, true, false, None)?;
        let mut kept = 0;
        for _ in 0..25 {
            self.step()?;
            let s = self.ship.as_ref().unwrap();
            if s.on_ground() && s.current_floor_source() == Some("level4:4325") {
                kept += 1
            }
        }
        self.press(KeyCode::KeyW, false, false, None)?;
        let end = self.ship.as_ref().unwrap().view().eye;
        let dist = (end[0] - start[0]).hypot(end[2] - start[2]);
        if kept < 15 || dist < 0.7 {
            return Err(format!("surface movement not proven: {kept}, {dist}"));
        }
        self.qa("moved-on-original-moon-terrain")?;
        if self.opt.exterior_mask_probe {
            let v = self.ship.as_ref().unwrap().view().eye;
            self.qa_aim([v[0], v[1] + 1.8, v[2] - 8.]);
            self.step()?;
            let s = self.ship.as_ref().unwrap();
            let camera = s.view();
            if !s.on_ground() || s.current_floor_source() != Some("level4:4325") {
                return Err("actual moon contact lost in source camera QA".into());
            }
            let ui = self.ui();
            let mut report = self.gpu.as_mut().unwrap().verify_exterior_camera_mask(
                camera.eye,
                camera.look,
                camera.fov,
                self.near,
                self.far,
                &ui,
            )?;
            report["actual_ground_collision"] = "level4:4325".into();
            report["collision_read_only_unchanged"] = true.into();
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-original-camera-mask-smoke.json"),
                serde_json::to_string_pretty(&report).unwrap(),
            )
            .map_err(msg)?;
            if report["status"] != "pass" {
                return Err(format!(
                    "native source gameplay layer QA not proven: {report}"
                ));
            }
        }
        if self.opt.sky_probe {
            let v = self.ship.as_ref().unwrap().view().eye;
            self.qa_aim([v[0], v[1] + 1.8, v[2] - 8.]);
            self.step()?;
            let s = self.ship.as_ref().unwrap();
            let camera = s.view();
            if s.current_floor_source() != Some("level4:4325") || !s.on_ground() {
                return Err("diagnostic native sky lost original ground contact".into());
            }
            let ui = self.ui();
            let mut r = self.gpu.as_mut().unwrap().verify_source_sky(
                camera.eye,
                camera.look,
                camera.fov,
                self.near,
                self.far,
                &ui,
            )?;
            r["ground_source"] = "level4:4325".into();
            r["actual_route_required"] = true.into();
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-original-sky-smoke.json"),
                serde_json::to_string_pretty(&r).unwrap(),
            )
            .map_err(msg)?;
            if r["status"] != "pass" {
                return Err(format!("authored source sky probe did not pass: {r}"));
            }
            if std::env::var("LRE_CAPTURE_SOURCE_SKY").as_deref() == Ok("1") {
                use std::time::{SystemTime, UNIX_EPOCH};
                let stamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(msg)?
                    .as_millis();
                let g = self.gpu.as_mut().unwrap();
                let opt = g.sky.as_mut().ok_or("no verified sky to capture")?;
                opt.active = true;
                opt.source_clock_s = 0.;
                g.save_next_png = Some(self.opt.root.join(format!(
                    "renderer/private-output/Experimentation-Original-Sky-{stamp}.png"
                )));
                self.qa("actual source outdoor camera, HDRI, helmet and HUD")?;
                self.gpu.as_mut().unwrap().sky.as_mut().unwrap().active = false;
            }
        }
        Ok(
            json!({"ladder_source":"level3:6896","interaction_collider":"level3:4329","aim":aim,"approach_input_ticks":move_ticks,"approach":actual_path,"ladder_control":"E edge, S descend","climb_ticks":climb_ticks,"phases":phases,"settle_ticks_until_ground":settle,"ground_collider":"level4:4325","landed_eye":start,"end_eye":end,"horizontal_distance_on_moon":dist,"grounded_moon_ticks":kept,"limits":"No teleport or replacement floor. Ship catwalk to nearby ground only, not a factory route."}),
        )
    }
    // Hidden test only. Starts in the continuous terminal/lever/catwalk/ground run above.
    // Every movement, camera turn, ladder use, and jump below goes through the window's handlers.
    fn smoke_gordion_counter(&mut self,hatch:Value) -> R<()> {
        // Waypoints are observations from the independent level7-route-witness; not spawn positions.
        // Control only the usual key/mouse path. No item or sale is supplied by the test.
        let mut path=vec![];
        let travel=|app:&mut Self,x:f32,z:f32,tol:f32| -> R<()> {
            for _ in 0..570 {
                let v=app.ship.as_ref().unwrap().view().eye;
                let d=(v[0]-x).hypot(v[2]-z);
                if d<tol {app.press(KeyCode::KeyW,false,false,None)?; return Ok(())}
                app.qa_aim([x,v[1],z]);app.press(KeyCode::KeyW,true,false,None)?;
                for _ in 0..if d>1.{6}else{1} {app.step()?;}
                if d<0.7 {app.press(KeyCode::KeyW,false,false,None)?;for _ in 0..6{app.step()?;}}
            }
            Err(format!("blocked Gordion walking waypoint [{x},{z}] at {:?}, floor {:?}",app.ship.as_ref().unwrap().view().eye,app.ship.as_ref().unwrap().current_floor_source()))
        };
        travel(self,-7.46,-17.85,0.12)?;
        for _ in 0..12{self.step()?;}
        let start=self.ship.as_ref().unwrap().view().eye;
        self.qa_aim([start[0]-5.,start[1],start[2]]);self.step()?;
        self.press(KeyCode::Space,true,false,None)?;self.press(KeyCode::Space,false,false,None)?;
        if !self.ship.as_ref().unwrap().jump_in_progress(){return Err("jump refused on source catwalk".into())}
        self.press(KeyCode::KeyW,true,false,None)?;
        let mut floor=None;
        for i in 0..118 {
            self.step()?;let s=self.ship.as_ref().unwrap();
            if i%7==0 {path.push(json!({"i":i,"eye":s.view().eye,"floor":s.current_floor_source()}));}
            if s.on_ground() && s.current_floor_source().is_some_and(|id|id.starts_with("level7:")){
                floor=s.current_floor_source().map(str::to_owned);break;
            }
        }
        self.press(KeyCode::KeyW,false,false,None)?;
        if floor.is_none(){return Err(format!("no original Gordion ground from {start:?}: {path:?}"))}
        for _ in 0..9{self.step()?;}
        self.qa("continuous-ship-to-gordion-ground")?;
        if std::env::var("LRE_QA_GORDION_PICTURE").as_deref()==Ok("1") {
            travel(self,-18.0,-24.73,0.16)?;
            for _ in 0..15 {self.qa_aim([-29.124724,-0.6,-31.067976]); self.step()?;}
            let png=self.opt.root.join("renderer/private-output/Gordion-from-real-ground.png");
            if png.exists(){return Err("refusing to overwrite a local Gordion frame".into())}
            self.gpu.as_mut().unwrap().save_next_png=Some(png);
            self.qa("Gordion Company facade, player on physical level7 ground")?;
        }
        travel(self,-22.24,-28.92,0.15)?;
        travel(self,-25.83,-30.04,0.12)?;
        for _ in 0..13{self.step()?;}
        self.qa_aim([-29.124724,-0.89362,-31.067976]); self.step()?;
        let pick=self.ship.as_ref().unwrap().current_interact_source().map_err(msg)?;
        if !pick.as_ref().is_some_and(|(id,d)|id=="level7:3052" && *d<=3.) {
            return Err(format!("native counter ray failed at {:?}: {pick:?}",self.ship.as_ref().unwrap().view().eye))
        }
        self.qa("original-gordion-deposit-counter")?;
        let g=self.gpu.as_ref().unwrap();let s=self.ship.as_ref().unwrap();
        let data=json!({"status":"pass","source_destination":"sharedassets3.assets:34522","scene":"level7","native_present":true,"window_visible":false,
          "credits":s.credits(),"ordered":s.ordered_count(),"gordion_ground":floor,"jump_samples":path,"hatch_walk":hatch,"counter_pick":pick,
          "counter_eye_unity":s.view().eye,"audio":self.media.report(),"world":g.scene_metrics(),"rendered":g.exterior_draws,"audit":self.audit,"limits":"Original empty-handed route to the native desk. No sale, Gordion departure, level7 deliveries, multiplayer, full lighting or playable Factory asserted."});
        if data["world"]["moon"]["scene"]!="level7"||data["world"]["moon"]["instances"]!=103||g.exterior_draws==0||s.credits()!=60||s.ordered_count()!=0{return Err("Gordion geometry, economy or native rendering verification failed".into())}
        fs::write(self.opt.root.join("renderer/private-output/client-gordion-counter.json"),serde_json::to_string_pretty(&data).unwrap()).map_err(msg)?;
        let with_item=std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1");
        let initial_actor=if with_item{
            let s=self.ship.as_ref().unwrap();let items=s.apparatus_scrap_inventory();let held=items.iter().filter(|v|v.held_by_local&&v.was_touched&&!v.in_ship).collect::<Vec<_>>();
            if held.len()!=1||s.company_sale_receipt().is_some() {return Err(format!("no single transported authenticated item at counter: {items:?}"))}
            let saved=held[0].instance_id;let credits=s.credits();if !self.primary_click()?{return Err("physical :3052 LMB placement rejected".into())}
            self.step()?;let s=self.ship.as_ref().unwrap();if s.apparatus_held()||s.credits()!=credits||s.apparatus_receipt()["actors"][0]["state"]!="company-counter"{return Err("inventory/counter pre-payment state violated".into())}Some(saved)
        }else{None};
        if std::env::var("LRE_QA_GORDION_BELL").as_deref()==Ok("1") || with_item {
            travel(self,-26.45,-30.04,0.07)?;
            let bell=[-28.647999,-1.154,-29.561001];
            for _ in 0..15{self.qa_aim(bell);self.step()?;}
            let hit=self.ship.as_ref().unwrap().current_interact_source().map_err(msg)?;
            if !hit.as_ref().is_some_and(|(x,t)|x=="level7:2943"&&*t<3.){return Err(format!("wrong genuine bell ray {hit:?} {:?}",self.ship.as_ref().unwrap().view().eye))}
            let mut rows=vec![]; let baseline=self.gpu.as_ref().unwrap().company_window_audit();
            for press in 1..=5{
                self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;self.step()?;
                let f=self.ship.as_ref().unwrap().company_desk_frame().ok_or("no accepted Gordion desk visit")?;
                if f.seq!=press||!f.listener_received||f.last_press_opened!=(press==5){return Err(format!("bell {press} was not original noise: {f:?}"))}
                self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;self.step()?;
                if self.ship.as_ref().unwrap().company_bell_receipt().map(|(n,_)|n)!=Some(press){return Err("duplicate E within source cooldown".into())}
                let mut render_rows=vec![];for i in 0..32{self.step()?;if press==5&&[1,5,12,30].contains(&i){self.qa("real company bell woke original window mesh")?;let g=self.gpu.as_ref().unwrap().company_window_audit();render_rows.push(json!({"after":i+2,"gpu":g,"clip_s":self.ship.as_ref().unwrap().company_desk_frame().unwrap().seconds}));}}
                rows.push(json!({"press":press,"heard":f.heard,"listener_received":f.listener_received,"last_press_opened":f.last_press_opened,"visit":f.visit,"source_position":f.audio_position,"render_trace":render_rows}));
            }
            for _ in 0..18{self.step()?;}self.qa_aim([-29.124724,-0.75,-31.067976]);self.step()?;self.qa("open Gordion desk window after five real E presses")?;
            let a=self.gpu.as_ref().unwrap().company_window_audit().ok_or("no Gordion GPU evidence")?;
            let f=self.ship.as_ref().unwrap().company_desk_frame().unwrap();
            let d:[f32;3]=serde_json::from_value(a["panel_obj_delta"].clone()).map_err(msg)?;
            if f.state!="Open"||f.stop.is_some()||a["vbo_updates"].as_u64().unwrap_or(0)<4||d.iter().map(|x|x*x).sum::<f32>()<0.05||self.ship.as_ref().unwrap().credits()!=60{return Err(format!("window not physically rendered in scene: {:?}, {a}",f))}
// This branch only drives ordinary mouse/E through the physically walked route above.
if !with_item && std::env::var("LRE_QA_GORDION_JEB").as_deref()==Ok("1"){
 let initial=self.ship.as_ref().unwrap().view().eye;let mut vis=0;let mut seen=0;let mut last=None;
 for tick in 0..9600{
  let was=self.ship.as_ref().unwrap().company_desk_frame().ok_or("lost active Gordion bell")?;
  if tick%36==0&&!self.ship.as_ref().unwrap().local_player_dead(){
   self.qa_aim(bell);self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;
  }
  self.step()?;
  if let Some((serial,t,_))=self.ship.as_ref().unwrap().company_desk_frame().and_then(|f|f.jeb_pose){
    if last!=Some(serial){seen+=1;last=Some(serial)}
    if vis<16 && t%3==0{
     self.qa("local player looking toward the animated Gordion source skinned mesh")?;
     let on=self.gpu.as_ref().unwrap().readback_samples.clone();
     self.gpu.as_mut().unwrap().qa_mask_gordion_actor(true)?;
     self.qa("same frozen frame, only two stock Gordion skins hidden")?;
     let off=self.gpu.as_ref().unwrap().readback_samples.clone();
     self.gpu.as_mut().unwrap().qa_mask_gordion_actor(false)?;
     self.qa("same frozen frame, stock skins restored")?;let restored=&self.gpu.as_ref().unwrap().readback_samples;
     if on!=*restored{return Err("nonstationary Gordion frame on/hidden/on".into())}
     vis=vis.max(on.iter().zip(&off).filter(|(a,b)|a!=b).count());
    }
  }
  if self.ship.as_ref().unwrap().local_player_dead(){
   let s=self.ship.as_ref().unwrap();let health=s.local_health_receipt().ok_or("no native owner")?;
   if health["lastImpact"][0]!="CompanyMonster"||seen==0||vis<16||s.local_health_percent()!=Some(0){return Err(format!("Gordion reached death but lacks correlated visible contact: {vis} {health}"))}
   let j=json!({"status":"pass","native_menu_to_company":true,"physical_player_walk":true,"no_teleport_no_forced_roll":true,"real_bell_presses":was.seq,"roll_chosen_by_test":false,"live_attack_count":seen,"render_aba_diff_samples":vis,"physical_activating_eye":initial,"local_vitals":health,"corpse_or_multiplayer_proven":false});
   fs::write(self.opt.root.join("renderer/private-output/actual-gordion-jeb-contact.json"),serde_json::to_vec_pretty(&j).map_err(msg)?).map_err(msg)?;return Ok(())
  }
 }
 return Err(format!("no accepted physical attack within 160s; attacks={seen} visible={vis}"));
}
            if let Some(id)=initial_actor{
               let mut photographed=false;for _ in 0..1200{self.step()?;
                   if !photographed&&std::env::var("LRE_QA_DESK_FRAME").as_deref()==Ok("1")&&self.ship.as_ref().unwrap().company_desk_frame().is_some_and(|f|f.state=="Hook"&&(0.44..0.72).contains(&f.seconds)){
                      let png=self.opt.root.join("renderer/private-output/actual-company-hook-sale.png");if !png.exists(){self.gpu.as_mut().unwrap().save_next_png=Some(png);self.qa("real Gordion desk hook, sold Factory apparatus")?;}photographed=true;
                   }
                   if self.ship.as_ref().unwrap().company_sale_receipt().is_some(){break}}
               let s=self.ship.as_ref().unwrap();let receipt=s.company_sale_receipt().ok_or_else(||format!("no actual payment {:?}",s.company_desk_frame()))?;
               if receipt["physicalActorIds"]!=json!([id])||receipt["physicallyAbsent"]!=true||s.apparatus_scrap_inventory().iter().any(|v|v.instance_id==id){return Err("paid roster was not actually removed".into())}
               self.qa("actual Company sale: native physical object disappeared and balance changed")?;
               let s=self.ship.as_ref().unwrap();let report=json!({"status":"pass","same_native_process":true,"source_item":"sharedassets1.assets:17515","factoryPickup":if std::env::var("LRE_QA_FULL_EARNED_ROUTE").as_deref()==Ok("1"){"real E/G/E following continuous physical route from entrance; carried to ship by ordinary movement"}else{"real E/G/E from explicit near-apparatus checkpoint; boarded endpoint restored; not a walk from the Apparatus room"},"real_ship_return_then_gordion":true,"actual_held_slot_left_on_LMB":true,"actual_desk_pick":pick,"bell":rows,"payment":s.company_sale_receipt(),"remaining_live_items":s.apparatus_scrap_inventory().len(),"persisted_across_processes":false});
               fs::write(self.opt.root.join("renderer/private-output/actual-apparatus-gordion-sale.json"),serde_json::to_vec_pretty(&report).map_err(msg)?).map_err(msg)?;
               if std::env::var("LRE_QA_GORDION_PAID_RETURN").as_deref()==Ok("1"){
                  // Follow the gross waypoints of the independently cast return route using actual W/E input.
                  // Ground, ladder pickup, moving hull, desk removal and slot commit are checked at runtime.
                  for (x,z) in [(-22.24,-28.92),(-11.27,-18.0),(-8.47,-18.0)]{travel(self,x,z,0.085)?;}
                  for _ in 0..14{self.step()?;} self.qa_aim([-5.32248,-0.366017,-18.582975]);self.step()?;
                  let s=self.ship.as_ref().unwrap();if !s.current_interact_source().map_err(msg)?.is_some_and(|(id,_)|id=="level3:4329"){return Err(format!("no actual Gordion return ladder from {:?}: {:?}, floor {:?}",s.view().eye,s.current_interact_source(),s.current_floor_source()))}
                  self.press(KeyCode::KeyE,true,false,None)?;self.step()?;self.press(KeyCode::KeyE,false,false,None)?;
                  self.press(KeyCode::KeyW,true,false,None)?;let mut climbed=false;
                  for _ in 0..170{self.step()?;let s=self.ship.as_ref().unwrap();climbed|=s.ladder_active();if climbed&&!s.ladder_active(){break}}
                  self.press(KeyCode::KeyW,false,false,None)?;for _ in 0..20{self.step()?}
                  let s=self.ship.as_ref().unwrap();if !climbed||!s.on_ground()||!s.current_floor_source().is_some_and(|id|id.starts_with("level3:")){return Err(format!("native Gordion ladder did not reboard: {:?}, {:?}, {climbed}",s.view().eye,s.current_floor_source()))};
                  // Walk back along the catwalk, then cross the hatch centreline
                  // used by smoke_landed_exit. A diagonal here clips the jamb
                  // when the live controller carries momentum out of the turn.
                  for (x,z) in [(-5.62,-17.61),(-7.42,-17.61),(-7.42,-14.50),(-5.11,-14.50),(-4.3,-15.09),(6.14,-15.09),(7.26,-14.81)]{
                      travel(self,x,z,0.13)?;
                  }
                  for _ in 0..18{self.step()?}self.qa_aim([9.835266,1.7574385,-14.57672]);self.step()?;
                  let s=self.ship.as_ref().unwrap();if !s.can_use_lever(){return Err(format!("real paid Gordion lever not available {:?} {:?}",s.view().eye,s.mission_state()))}
                  self.press(KeyCode::KeyE,true,false,None)?;for _ in 0..52{self.step()?;if self.ship.as_ref().unwrap().return_phase().is_some(){break}}self.press(KeyCode::KeyE,false,false,None)?;
                  let mut detach=false;let mut rolled=false;
                  for _ in 0..3400{self.step()?;let s=self.ship.as_ref().unwrap();detach|=!s.landed_scene();rolled|=s.return_hull_frame().is_some_and(|f|f.clip_source_id=="sharedassets3.assets:1298"&&f.time_s>0.5);
                    if s.mission_state().is_some_and(|j|j["nativePaidOrbitSlot"]["revision"].as_u64().is_some()){break}}
                  let s=self.ship.as_ref().unwrap();let state=s.mission_state().ok_or("no returned Company session")?;
                  if !detach||!rolled||state["originalReturnPhase"]!="StableOrbit"||state["nativePaidOrbitSlot"]["credits"]!=report["payment"]["after"]["credits"]||state["nativePaidOrbitSlot"]["sold"]!=report["payment"]["after"]["sold"]{return Err(format!("Gordion paid return not proven: {detach} {rolled} {state}"))}
                  self.qa("paid Gordion stable orbit, source window, native hull and Rust save")?;let q=serde_json::json!({"sale":report["payment"],"physical_return_without_reposition":true,"scene_unloaded":detach,"hull_moved":rolled,"orbit":state["nativePaidOrbitSlot"]});
                  fs::write(self.opt.root.join("renderer/private-output/actual-apparatus-gordion-paid-orbit.json"),serde_json::to_vec_pretty(&q).map_err(msg)?).map_err(msg)?;
               }
               return Ok(())
            }
            let receipt=json!({"status":"pass","native_window":true,"genuine_nearest_source_pick":hit,"presses":rows,"gpu_before":baseline,"gpu_after":a,"reached_phase":f.state,"actor_eye":self.ship.as_ref().unwrap().view().eye,"credits_unchanged":60,"native_audio_report":self.media.report(),"scope":"Real empty-handed local solo ship-to-Gordion bell and stock panel/hook clip. No sale, post-wake attack, fatal injury, multiplayer or particle parity."});
            fs::write(self.opt.root.join("renderer/private-output/earned-company-bell-window.json"),serde_json::to_vec_pretty(&receipt).map_err(msg)?).map_err(msg)?;
        }

        Ok(())
    }
    fn qa_apparatus_probe(&mut self,restore:bool)->R<()>{
                let v=self.ship.as_mut().unwrap().qa_apparatus_checkpoint().map_err(msg)?;
                self.step()?;if std::env::var("LRE_QA_APPARATUS_FRAME").as_deref()==Ok("1"){let p=self.opt.root.join("target/qa-crawler-world-20261228/Apparatus-Factory-live.png");if p.exists(){return Err("refusing to overwrite existing apparatus capture".into())}self.gpu.as_mut().unwrap().save_next_png=Some(p);}
                self.qa("actual docked source apparatus")?;
                let gpu_before=self.gpu.as_ref().unwrap().apparatus_gpu_receipt();let id=v["expected_id"].as_u64().ok_or("no actual source apparatus")?;
                if gpu_before["triangles"]!=4382 || gpu_before["visible_actor_ids"][0]!=id{return Err(format!("source apparatus not rendered: {gpu_before}"));}
                let scan_proof=if std::env::var_os("LRE_QA_SCAN_APPARATUS").is_some(){Some(self.qa_scan_apparatus_before(id)?)}else{None};
                self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;for _ in 0..32{self.step()?;}
                if !self.ship.as_ref().unwrap().apparatus_held()||self.gpu.as_ref().unwrap().actual_held_pose().is_none(){return Err("did not hold real two-hand source actor".into())}
                if let Some(proof)=scan_proof.as_ref(){self.qa_scan_apparatus_carried(id,proof)?;}
                let counter = self.loot.view();
                if counter.amount != 80 || counter.delta != 80 {return Err(format!("invalid carried amount {counter:?}"))}
                if std::env::var_os("LRE_SMART_FRAME").is_some(){
                    self.gpu.as_mut().unwrap().save_next_png=Some(self.opt.root.join("renderer/private-output/LR-Carried.png"));
                    self.qa("carried value and inventory")?;
                }
                if std::env::var("LRE_QA_APPARATUS_FRAME").as_deref()==Ok("1"){let p=self.opt.root.join("target/qa-crawler-world-20261228/Apparatus-held-live.png");if p.exists(){return Err("refusing to overwrite existing held capture".into())}self.gpu.as_mut().unwrap().save_next_png=Some(p);self.qa("actual held source apparatus")?;}
                let held=self.ship.as_ref().unwrap().apparatus_receipt();let actual_slot=self.ship.as_ref().unwrap().flashlight_slots();
                for key in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4] {
                    self.press(key,true,false,None)?; self.press(key,false,false,None)?;
                    if !self.ship.as_ref().unwrap().apparatus_held() { return Err("two-handed digit lock failed".into()); }
                }
                self.wheel(MouseScrollDelta::LineDelta(0.,1.));self.press(KeyCode::Tab,true,false,None)?;self.press(KeyCode::Tab,false,false,None)?;
                if self.ship.as_ref().unwrap().flashlight_slots()!=actual_slot||!self.ship.as_ref().unwrap().apparatus_held(){return Err("two hand slot lock lost existing actor".into())}
                self.press(KeyCode::KeyG,true,false,None)?;self.press(KeyCode::KeyG,false,false,None)?;for _ in 0..240{self.step()?;}
                self.qa("dropped physical source apparatus")?;
                if self.loot.view() != scanner::Carried::default() {return Err("carried value after drop".into())}
                let dropped=self.ship.as_ref().unwrap().apparatus_receipt();
                if self.ship.as_ref().unwrap().apparatus_held()||dropped["actors"][0]["state"]!="dropped"||dropped["actors"][0]["id"]!=id||dropped["actors"][0]["value"]!=80{return Err(format!("drop/identity failed: {dropped}"))}
                let mut found=false;for _ in 0..8{let fr=self.ship.as_ref().unwrap().apparatus_presentations();if let Some(lre_original_ship_walk::ApparatusPose::World{position,..})=fr.first().map(|i|i.pose){self.qa_aim(position);self.step()?;}if self.ship.as_ref().unwrap().aimed_apparatus().is_some(){found=true;break;}}
                if !found{return Err("could not physically re-target the dropped apparatus".into())}
                self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;self.step()?;
                if !self.ship.as_ref().unwrap().apparatus_held(){return Err("could not regrab same item".into())}
                let reacquired=self.ship.as_ref().unwrap().apparatus_receipt();
                let evidence=json!({"bounded_checkpoint":v,"docked_gpu":gpu_before,"held_id":id,"first_pickup":held,"drop":dropped,"regrab":reacquired,"slots":actual_slot,"scope":"Normal E/G and real Factory, explicit near-item test checkpoint; not a full walk or sale."});
                fs::write(self.opt.root.join("target/qa-crawler-world-20261228/apparatus-physical-client.json"),serde_json::to_vec_pretty(&evidence).map_err(msg)?).map_err(msg)?;
                if restore{self.ship.as_mut().unwrap().qa_return_apparatus_checkpoint(&v).map_err(msg)?;}
                Ok(())
    }
    fn smoke_factory_outer(&mut self) -> R<Value> {
        let carry_requested=std::env::var("LRE_QA_CARRY_FACTORY").as_deref()==Ok("1");
        let carry_before=carry_requested.then(||{let s=self.ship.as_ref().unwrap();(s.flashlight_slots(),s.selected_flashlight_instance(),s.flashlight_charge())});
        let read = |s:&str| -> R<Value> {serde_json::from_slice(&fs::read(self.opt.root.join(s)).map_err(msg)?).map_err(msg)};
        let proof=read("ladder-port/target/6896-south-bridge-to-factory.json")?;
        let ingress=read("dungeon-port/private/bridge-to-factory-entrance.json")?;
        let point=|v:&Value| -> R<[f32;3]> {serde_json::from_value(v.clone()).map_err(msg)};
        let mut ticks=0;let mut detours=0;
        let mut travel=|app:&mut Self, way:[f32;3], tol:f32, tag:&str| -> R<()> {
            let at=app.ship.as_ref().unwrap().view().eye;let mut last=at;let mut idle=0;let mut tries=0;
            for _ in 0..650 {
                let v=app.ship.as_ref().unwrap().view().eye;
                let dx=way[0]-v[0]; let dz=way[2]-v[2];
                let d=dx.hypot(dz);
                if d<tol {app.press(KeyCode::KeyW,false,false,None)?; return Ok(());}
                if (carry_requested && tag.starts_with("leg ")) || tag=="4466 real approach" {
                    if (v[0]-last[0]).hypot(v[2]-last[2])<0.0025{idle+=1}else{idle=0}
                    if idle>=12 && tries<4 {
                        // Only ordinary local inputs: a source jump on a small ledge, then bounded
                        // lateral steps if the capsule is blocked. Never move a transform directly.
                        idle=0; tries+=1;detours+=1;
                        if tries==1{
                            app.qa_aim([way[0],v[1],way[2]]);app.press(KeyCode::Space,true,false,None)?;app.press(KeyCode::KeyW,true,false,None)?;
                            for _ in 0..15{app.step()?;ticks+=1;}app.press(KeyCode::Space,false,false,None)?;app.press(KeyCode::KeyW,false,false,None)?;
                            for _ in 0..20{app.step()?;ticks+=1;}
                        }else{
                            let sign=if tries%2==0{1.}else{-1.};let x=v[0]+dz/d*sign;let z=v[2]-dx/d*sign;
                            app.qa_aim([x,v[1],z]);app.press(KeyCode::KeyW,true,false,None)?;
                            for _ in 0..(12+4*tries){app.step()?;ticks+=1;}app.press(KeyCode::KeyW,false,false,None)?;
                            for _ in 0..7{app.step()?;ticks+=1;}
                        }
                        last=app.ship.as_ref().unwrap().view().eye;continue
                    }last=v;
                }
                app.qa_aim([way[0],v[1],way[2]]);
                app.press(KeyCode::KeyW,true,false,None)?;
                let n=if d>1.3 {8} else if d>0.42 {3} else {1};
                for _ in 0..n {app.step()?; ticks+=1;}
                if d<0.7 {app.press(KeyCode::KeyW,false,false,None)?; for _ in 0..7 {app.step()?;ticks+=1;}}
            }
            Err(format!("blocked {tag}: {at:?} -> {way:?}, current {:?}, floor {:?},phase {:?},tries {tries}",app.ship.as_ref().unwrap().view().eye,app.ship.as_ref().unwrap().current_floor_source(),app.ship.as_ref().unwrap().return_phase()))
        };
        let legs=&proof["legs"];
        if carry_requested{
            let at=self.ship.as_ref().unwrap().view().eye;
            if at[0]< -46.||at[0]>-29.||at[2]< -11.||at[2]>5.{return Err(format!("unexpected real delivery endpoint: {at:?}"))}
            if at[0] > -37.5 {
                let start=point(legs[0]["turn_points"].as_array().and_then(|v|v.last()).ok_or("missing authentic delivery-hub waypoint")?)?;
                travel(self,start,0.12,"delivered items to south-bridge junction")?;
            } // The player's second legitimate pickup is already west of the cargo hull, next to source leg 1.
        }
        for i in if carry_requested{&[1usize][..]}else{&[0,1][..]} {let i=*i;
            let p=legs[i]["turn_points"].as_array().ok_or("missing genuine exterior route")?;
            for (j,w) in p.iter().enumerate() { travel(self,point(w)?,if carry_requested{0.045}else if j+1==p.len(){0.06}else{0.20},&format!("leg {i} turn {j}"))?; }
        }
        let aim=point(&legs[2]["pick"]["aim"])?;
        for _ in 0..4 {self.qa_aim(aim);self.step()?;}
        if !self.ship.as_ref().unwrap().can_use_ladder() {return Err(format!("original south ladder not hovered: {:?}",self.ship.as_ref().unwrap().view().eye));}
        self.press(KeyCode::KeyE,true,false,None)?; self.press(KeyCode::KeyE,false,false,None)?;
        if !self.ship.as_ref().unwrap().ladder_active(){return Err("south ladder rejected action".into());}
        self.press(KeyCode::KeyW,true,false,None)?;
        let mut climb=0;
        let probe_ladder=self.opt.use_arms && std::env::var("LRE_QA_LADDER").as_deref()==Ok("1");
        let mut steady=0usize;
        let mut long_rows=vec![];
        let mut pic=false;
        while self.ship.as_ref().unwrap().ladder_active() && climb<300 {
            if probe_ladder && self.ship.as_ref().unwrap().source_ladder_stage()==lre_original_ship_walk::LadderStage::Climbing {
                steady+=1;
                // Exercise genuine key release, reversed input, then climb to the top without warping.
                if steady==15 {self.press(KeyCode::KeyW,false,false,None)?;}
                if steady==26 {self.press(KeyCode::KeyS,true,false,None)?;}
                if steady==33 {self.press(KeyCode::KeyS,false,false,None)?;self.press(KeyCode::KeyW,true,false,None)?;}
            }
            self.step()?;climb+=1;
            if probe_ladder && self.ship.as_ref().unwrap().source_ladder_stage()==lre_original_ship_walk::LadderStage::Climbing {
                let v=self.ship.as_ref().unwrap().view();
                let ev=self.gpu.as_ref().unwrap().hand_evidence.clone();
                let mut contribution=0usize;
                if [8,12,17,21,28,30,36,44].contains(&steady) {
                    let mut snaps=vec![];
                    for hide in [false,true,false] {
                        self.gpu.as_mut().unwrap().hide_hand=hide;
                        self.qa("physical outdoor ladder: skin draw A/B/A")?;
                        snaps.push(self.gpu.as_ref().unwrap().readback_samples.clone());
                    }
                    if snaps[0]!=snaps[2]{return Err("outdoor ladder GPU comparison was not restored".into());}
                    contribution=snaps[0].iter().zip(&snaps[1]).filter(|(a,b)|a!=b).count();
                    if !pic && contribution>100 && [8,12,36,44].contains(&steady) && std::env::var("LRE_QA_LONG_LADDER_FRAME").as_deref()==Ok("1"){
                        let dest=self.opt.root.join("renderer/private-output/Original-south-ladder-climb.png");
                        if dest.exists(){return Err("refusing to overwrite ladder picture".into())}
                        self.gpu.as_mut().unwrap().save_next_png=Some(dest);
                        self.qa("original outdoor ladder, normal moving player camera")?;pic=true;
                    }
                }
                long_rows.push(json!({"k":steady,"time":ev["source_special_seconds"],"clip":ev["source_special_clip"],"eye":v.eye,"arm_samples":contribution}));
            }
        }
        if probe_ladder {
            let at=|k:u64|long_rows.iter().find(|r|r["k"]==k);
            let val=|k:u64,key:&str|at(k).and_then(|r|if key=="y" {r["eye"][1].as_f64()} else {r[key].as_f64()});
            let delta=|a:u64,b:u64,key:&str|val(b,key).zip(val(a,key)).map(|(x,y)|x-y);
            let samples=long_rows.iter().filter(|r|r["clip"]=="sharedassets3.assets:1305").map(|r|r["arm_samples"].as_u64().unwrap_or(0)).max().unwrap_or(0);
            let paused=delta(18,23,"y").is_some_and(|x|x.abs()<1e-5) && delta(18,23,"time").is_some_and(|x|x.abs()<1e-6);
            let signed=delta(8,12,"y").is_some_and(|x|x>0.) && delta(27,30,"y").is_some_and(|x|x<0.)
                && delta(35,38,"y").is_some_and(|x|x>0.);
            let pass=samples>0 && paused && signed;
            let evidence=json!({"passed":pass,"source_ladder":"level4:4962","pause_body_and_clip":paused,"real_rise_reverse_rise":signed,"max_skin_samples":samples,"resolution":[self.opt.width,self.opt.height],"rows":long_rows});
            fs::write(self.opt.root.join("renderer/private-output/native-outdoor-ladder-hands.json"),serde_json::to_vec_pretty(&evidence).unwrap()).map_err(msg)?;
            if !pass {return Err(format!("outdoor ladder 1305 QA: paused {paused}, signed height {signed}, samples {samples}"));}
        }
        self.press(KeyCode::KeyW,false,false,None)?;
        if climb>=300 {return Err("source outdoor ladder never released".into());}
        for _ in 0..30 {self.step()?;}
        for w in legs[3]["turn_points"].as_array().ok_or("missing bridge")? {travel(self,point(w)?,0.075,"upper bridge")?;}
        for _ in 0..14 {self.step()?;}
        if self.ship.as_ref().unwrap().current_floor_source()!=Some("level4:4255"){return Err("south bridge not physically reached".into());}
        if self.opt.smoke && std::env::var("LRE_QA_BRIDGE_CONTACT").as_deref()==Ok("1"){
            let mut rows=Vec::new();
            // Only normal key/mouse handlers. No forced transforms, no saved pose import.
            for (i,way) in [[-77.72665,7.7536817,-43.438217],[-77.72665,7.7536817,-41.55],
                [-77.72665,7.7536817,-43.438217]].into_iter().enumerate() {
                travel(self,way,0.115,"recorded CementRaisedBridge walkthrough")?;
                for _ in 0..10 {self.step()?;}
                let ship=self.ship.as_ref().unwrap();
                let body=ship.player_body_pose().0;let dist=(body[0]-way[0]).hypot(body[2]-way[2]);
                if dist>0.25{return Err(format!("physical bridge trace missed mark {i}: {body:?}, distance {dist}"))}
                rows.push(json!({"mark":i,"body":body,"distance_xz":dist,"support":ship.current_floor_source()}));
            }
            if !rows.iter().any(|r|r["support"]=="level4:4637"){
                return Err(format!("visited coordinates, never supported on recorded collider: {rows:?}"))
            }
            fs::write(self.opt.root.join("renderer/private-output/native-bridge-contact.json"),
                serde_json::to_vec_pretty(&json!({"evidence":"real W and mouse movement from ship through south ladder; no teleport","waypoints":rows})).map_err(msg)?).map_err(msg)?;
            return Ok(json!({"status":"pass","scope":"native physical recorded crash bridge walkthrough; no Factory claims","markers":rows,"floor":self.ship.as_ref().unwrap().current_floor_source()}));
        }

        let mut jumps=0;
        if self.opt.smoke && std::env::var("LRE_QA_WALK_4466").as_deref()==Ok("1") {
            // Detour using ordinary keys and mouse from the reached ladder: cross
            // the exposed support, then return to the same approach and enter normally.
            let mut rows=Vec::new();
            for point in [[-77.73,0.,-43.44],[-80.07375,0.,-41.358696],[-80.07375,0.,-41.05],
                          [-80.07375,0.,-42.25],[-77.73,0.,-43.44],[-75.0054,0.,-43.9827]] {
                travel(self,point,0.10,"4466 real approach")?;
                for _ in 0..10 {self.step()?;}
                let sh=self.ship.as_ref().unwrap();
                let p=sh.player_body_pose().0;
                let miss=(p[0]-point[0]).hypot(p[2]-point[2]);
                rows.push(json!({"position":p,"miss_xz":miss,"floor":sh.current_floor_source()}));
                fs::write(self.opt.root.join("renderer/private-output/native-4466-walk.json"),serde_json::to_vec_pretty(&rows).map_err(msg)?).map_err(msg)?;
                if miss>0.25 {return Err(format!("missed physical 4466 approach: {rows:?}"))}
            }
            if !rows.iter().any(|r| r["floor"]=="level4:4466"){return Err(format!("did not walk on actual 4466: {rows:?}"))}
            fs::write(self.opt.root.join("renderer/private-output/native-4466-walk.json"),serde_json::to_vec_pretty(&rows).map_err(msg)?).map_err(msg)?;
        }
        let mut launches=Vec::new();
        for i in 0..220 {
            let s=self.ship.as_ref().unwrap();
            let e=s.view().eye;
            if s.on_ground() && !s.jump_in_progress() && jumps<3 {
                self.press(KeyCode::Space,true,false,None)?;self.press(KeyCode::Space,false,false,None)?;
                if self.ship.as_ref().unwrap().jump_in_progress() {jumps+=1; launches.push((i,e));}
            }
            self.qa_aim([e[0]-10.,e[1],e[2]]);
            self.press(KeyCode::KeyW,true,false,None)?;self.step()?;
        }
        self.press(KeyCode::KeyW,false,false,None)?;
        if jumps!=3 || self.ship.as_ref().unwrap().current_floor_source()!=Some("level4:4325"){return Err(format!("bridge landing failed {jumps}, launches={launches:?}: {:?} {:?}",self.ship.as_ref().unwrap().view().eye,self.ship.as_ref().unwrap().current_floor_source()));}
        let hit=point(&ingress["raw_query_hit"]["position"])?;
        let ways=ingress["waypoints"].as_array().ok_or("missing authentic entrance approach")?;
        for (i,w) in ways.iter().enumerate() {
            let target=point(w)?;
            if i+1==ways.len() && std::env::var("LRE_QA_FACTORY_FRAME").as_deref()==Ok("1") {
                // Capture a genuine readable exterior view on our walk in, not a Unity image or detached camera.
                let at=self.ship.as_ref().unwrap().view().eye;
                let dx=at[0]-target[0];let dz=at[2]-target[2];let len=dx.hypot(dz);
                if len<=5.0 {return Err("no continuous exterior photo approach".into());}
                travel(self,[target[0]+4.2*dx/len,target[1],target[2]+4.2*dz/len],0.13,"outside door overview")?;
                for _ in 0..14 {self.qa_aim(hit);self.step()?;}
                let png=self.opt.root.join("renderer/private-output/Factory-outer-original-reached.png");
                if png.exists(){return Err("refusing to overwrite an existing screenshot".into());}
                self.gpu.as_mut().unwrap().save_next_png=Some(png);
                self.qa("actual player outside main Factory entrance on continuous walk")?;
            }
            travel(self,target,0.11,"factory entry")?;
        }
        for _ in 0..18 {self.step()?;}
        for _ in 0..5 {self.qa_aim(hit);self.step()?;}
        if self.ship.as_ref().unwrap().main_entrance_notice()!=Some("Enter: hold [E]"){return Err(format!("actual doorway not hovered {:?}",self.ship.as_ref().unwrap().view()));}
        self.qa("normal mission reached the original Factory front door")?;
        let before=self.ship.as_ref().unwrap().player_body_pose().0;
        self.press(KeyCode::KeyE,true,false,None)?;
        let mut wait=0;
        if self.opt.source_map_seed==Some(139) {
            for i in 1..=94 {self.step()?;if self.ship.as_ref().unwrap().is_inside_factory(){wait=i;break}}
            self.press(KeyCode::KeyE,false,false,None)?;
            if !(90..=92).contains(&wait) || !self.gpu.as_ref().unwrap().factory_active(){return Err(format!("physical + GPU original entry failed at {wait}"))}
            let start=self.ship.as_ref().unwrap().view().eye;
            for _ in 0..35 {self.step()?;}
            let landed=self.ship.as_ref().unwrap().current_floor_source().unwrap_or("").to_string();
            if !landed.starts_with("factory:1:"){return Err(format!("not on genuine source StartRoom: {landed}"))}
            if std::env::var("LRE_QA_APPARATUS_WALK").as_deref()==Ok("1"){self.qa_factory_loot_walk()?;} else if std::env::var("LRE_QA_APPARATUS_PROBE").as_deref()==Ok("1"){self.qa_apparatus_probe(true)?;}
            let carry=if let Some((ids,Some(hand),Some(before_charge)))=carry_before{
                let s=self.ship.as_ref().unwrap();if s.flashlight_slots()!=ids||s.selected_flashlight_instance()!=Some(hand)||s.flashlight_charge()!=Some(before_charge)||!s.is_inside_factory(){return Err("carried instance or battery changed during entry".into())}
                if !self.primary_click()?{return Err("actual held light refused LMB in Factory".into())}
                for _ in 0..32{self.step()?;}
                let s=self.ship.as_ref().unwrap();let charge=s.flashlight_charge().ok_or("no battery in Factory")?;
                if !s.active_flashlight_beam().is_some_and(|b|!b.uses_helmet_light)||charge>=before_charge{return Err("Factory source light did not drain normally".into())}
                if !self.primary_click()?{return Err("real light failed to turn off in room".into())}
                json!({"ids_inside":ids,"held_id":hand,"charge_at_entry":before_charge,"charge_after_use":charge,"used_held_inside":true})
            }else{Value::Null};
            self.qa("original Factory entrance entered by holding E, actual player on StartRoom floor")?;
            self.press(KeyCode::KeyW,true,false,None)?;
            for _ in 0..28 {self.step()?;}
            self.press(KeyCode::KeyW,false,false,None)?;
            for _ in 0..12{self.step()?;}
            let moved=self.ship.as_ref().unwrap().view().eye;
            let dist=(start[0]-moved[0]).hypot(start[2]-moved[2]);
            if dist<0.7 || self.gpu.as_ref().unwrap().factory_draw_count()==0 {return Err(format!("no original Factory in-room control or GPU draw; distance={dist}"))}
            if std::env::var("LRE_QA_FACTORY_INDOOR_PICTURE").as_deref()==Ok("1") {
                let v=self.ship.as_ref().unwrap().view().eye;
                self.qa_aim([v[0]+4.,v[1]-0.45,v[2]+1.0]);self.step()?;
                let dest=self.opt.root.join("renderer/private-output/Factory-inside-original-reached.png");
                if dest.exists(){return Err("refusing to overwrite an existing Factory gameplay frame".into())}
                self.gpu.as_mut().unwrap().save_next_png=Some(dest);
            }
            self.qa("walked inside real Factory under collision")?;
            let packet=self.gpu.as_ref().unwrap().factory_packet().cloned().ok_or("lost Factory GPU evidence")?;
            let drawn=self.gpu.as_ref().unwrap().factory_draw_count();
            // Return near the REAL entrance marker by ordinary movement. No body/camera reset.
            travel(self,[start[0],moved[1],start[2]],0.12,"inside main doorway")?;
            for _ in 0..16 { self.step()?; }
            let inside_hit=[-17.156672,-218.04066,65.89083]; // measured :15601 center, not a teleport point
            for _ in 0..5 {self.qa_aim(inside_hit);self.step()?;}
            if self.ship.as_ref().unwrap().main_entrance_notice()!=Some("Exit: hold [E]"){return Err(format!("no retained native exit at {:?}, tip {:?}",self.ship.as_ref().unwrap().view(),self.ship.as_ref().unwrap().main_entrance_notice()))}
            self.press(KeyCode::KeyE,true,false,None)?;
            let mut out=0;
            for i in 1..=100 {self.step()?;if !self.ship.as_ref().unwrap().is_inside_factory(){out=i;break;}}
            self.press(KeyCode::KeyE,false,false,None)?;
            if !(47..=50).contains(&out) || self.gpu.as_ref().unwrap().factory_active(){return Err(format!("no original outward E transition {out}"))}
            for _ in 0..45 {self.step()?;}
            self.qa("returned to actual Experimentation after using original Factory exit")?;
            let s=self.ship.as_ref().unwrap();let id=s.factory_floor_identity().ok_or("missing source identity")?;
            if let Some((ids,hand,_))=carry_before{if s.flashlight_slots()!=ids||s.selected_flashlight_instance()!=hand||s.flashlight_charge().map(f64::from)!=carry["charge_after_use"].as_f64(){return Err("carried instance/battery changed on true exit".into())}}
            if !s.current_floor_source().is_some_and(|id|id.starts_with("level4:"))||s.factory_transitions().len()!=2{return Err("no source lunar floor or transition receipt after return".into())}
            return Ok(json!({"status":"pass","live_ship_spawn_to_exterior_entrance":true,"route_input_ticks":ticks,
                "climb_ticks":climb,"space_jumps":jumps,"source_map_seed_override":id.map_seed,"dungeon_seed":id.dungeon_seed,
                "slots":id.source_slots,"door_source":"level4:5053","door_collider":"level4:4525","inside_support":landed,
                "carry":carry,"ordinary_outdoor_detour_attempts":detours,"entered_after":wait,"indoor_eye_observed":start,"indoor_walk_metres":dist,"indoor_eye_after_walk":moved,
                "factory_sections_drawn":drawn,"start_room_power":s.factory_start_lamp_receipt(),"returned_after":out,"outside_floor":s.current_floor_source(),
                "transitions":s.factory_transitions(),"gpu_floor":packet,"indoor_world":false,
                "scope":"Actual local handler-driven round trip on explicit original map seed override 139; static Factory + main door only, not ordinary random seeds, procedural props, AI, loot or HDRP parity."}));
        }
        for i in 1..=94 {self.step()?;if self.ship.as_ref().unwrap().main_entrance_notice()==Some("The entrance appears to be blocked."){wait=i;break;}}
        self.press(KeyCode::KeyE,false,false,None)?;
        if !(90..=92).contains(&wait) || self.ship.as_ref().unwrap().player_body_pose().0!=before {return Err(format!("unverified missing-counterpart state after {wait} ticks"));}
        self.qa("original unavailable entrance feedback; no teleport")?;
        Ok(json!({"status":"pass","live_ship_spawn_to_exterior_entrance":true,"route_input_ticks":ticks,"outdoor_ladder":"level4:4962","climb_ticks":climb,"source_bridge_floor":"level4:4255","space_jumps":jumps,"door_source":"level4:5053","door_collider":"level4:4525","hold_frames":wait,"eye":self.ship.as_ref().unwrap().view().eye,"indoor_world":false}))
    }
    /// One continuous playable trajectory after the independently gated original crew, door, ladder and ground.
    fn pro_smoke(&self)->bool{self.opt.smoke && std::env::var("LRE_QA_PRO_FLASHLIGHT").as_deref()==Ok("1")}
    fn smoke_delivery_route(&mut self) -> R<Value> {
        let pro=self.pro_smoke();let due=if pro{4}else{30};
        use std::collections::BTreeMap;
        let j: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("ladder-port/target/6896-supply-factory-route.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        let leg = &j["legs"][0];
        if leg["success"] != true
            || leg["pick"]["pick_source"] != "level4:4612"
            || leg["pick"]["ground"] != "level4:4325"
            || leg["requested_source"] != "level4:4612"
        {
            return Err(format!(
                "invalid physical pad route proof: requested {}, required {}, success {}",
                leg["requested_source"], leg["required_ground"], leg["success"]
            ));
        }
        let point = |v: &Value| -> R<[f32; 3]> {
            Ok([
                v[0].as_f64().ok_or("missing coordinate")? as f32,
                v[1].as_f64().ok_or("missing coordinate")? as f32,
                v[2].as_f64().ok_or("missing coordinate")? as f32,
            ])
        };
        let pts = leg["turn_points"]
            .as_array()
            .ok_or("missing physical pad landmarks")?;
        if pts.len() < 3 || pts.len() > 100 {
            return Err("invalid waypoint count".into());
        }
        let start = self.ship.as_ref().unwrap().view().eye;
        let mut ticks = 0;
        let mut trace = Vec::new();
        let mut floors = BTreeMap::<String, u32>::new();
        let mut odometer = 0f32;
        let mut prev = start;
        let mut max_step = 0f32;
        // Final alignment is intentionally a real walk into a 3m ray, not an assigned player/mesh position.
        for (i, p) in pts.iter().enumerate() {
            let target = point(p)?;
            let mut reached = false;
            for _ in 0..230 {
                let v = self.ship.as_ref().unwrap().view();
                let dx = target[0] - v.eye[0];
                let dz = target[2] - v.eye[2];
                let d = dx.hypot(dz);
                let tol = if i + 1 == pts.len() { 0.035 } else { 0.12 };
                if d <= tol {
                    reached = true;
                    trace.push(json!({"i":i,"eye":v.eye,"miss_xz":d,"ground":self.ship.as_ref().unwrap().current_floor_source()}));
                    break;
                }
                let go = if d > 1.0 {
                    6
                } else if d > 0.36 {
                    3
                } else if d > 0.10 {
                    2
                } else {
                    1
                };
                self.qa_aim([v.eye[0] + dx, v.eye[1], v.eye[2] + dz]);
                self.press(KeyCode::KeyW, true, false, None)?;
                for pass in 0..2 {
                    let n = if pass == 0 {
                        go
                    } else {
                        if d > 1.0 { 0 } else { 7 }
                    };
                    if pass == 1 {
                        self.press(KeyCode::KeyW, false, false, None)?
                    }
                    for _ in 0..n {
                        self.step()?;
                        ticks += 1;
                        let s = self.ship.as_ref().unwrap();
                        let e = s.view().eye;
                        let gap = (e[0] - prev[0]).hypot(e[2] - prev[2]);
                        odometer += gap;
                        max_step = max_step.max(gap);
                        prev = e;
                        if s.on_ground() {
                            if let Some(id) = s.current_floor_source() {
                                *floors.entry(id.into()).or_default() += 1
                            }
                        }
                    }
                }
            }
            if !reached {
                return Err(format!(
                    "physical cargo route blocked at turn {i} target {target:?} eye {:?}, floors={floors:?}, previous={trace:?}",
                    self.ship.as_ref().unwrap().view().eye
                ));
            }
        }
        let aim = point(&leg["pick"]["aim"])?;
        let mut waited = 0;
        for _ in 0..90 * 60 {
            self.qa_aim(aim);
            self.step()?;
            waited += 1;
            if self.ship.as_ref().unwrap().can_open_supply() {
                break;
            }
        }
        let s = self.ship.as_ref().unwrap();
        let before = s.flashlight_placements().len();
        let eye = s.view().eye;
        if !s.can_open_supply() || before != 0 || s.credits() != due || max_step > 0.18 {
            return Err(format!(
                "no original delivery ray from {eye:?}: state={:?}, maxstep={max_step}, reached={trace:?}",
                s.mission_state()
            ));
        }
        self.qa("earned-delivery-trigger-ray")?;
        self.press(KeyCode::KeyE, true, false, None)?;
        self.press(KeyCode::KeyE, false, false, None)?;
        for _ in 0..26 {
            self.step()?
        }
        let s = self.ship.as_ref().unwrap();
        let slots = s.flashlight_placements();
        if slots.len() != 2
            || s.credits() != due
            || slots.iter().any(|p|if pro{p.item_asset_ref!="sharedassets1.assets:17517" || p.prefab_ref!="sharedassets1.assets:4221" || p.collider_source_id!="sharedassets1.assets:15484"}else{p.item_asset_ref!="sharedassets1.assets:17510"})
            || slots[0].slot_transform_id != "level4:1738"
            || slots[1].slot_transform_id != "level4:1405"
        {
            return Err(format!(
                "two source flashlight placements not earned: {slots:?}"
            ));
        }
        let places=slots.iter().map(|p|json!({"item":p.item_asset_ref,"prefab":p.prefab_ref,"slot":p.slot_transform_id,"origin":p.world_position,"rotation":p.world_rotation_xyzw,"collider":p.collider_source_id,"collider_center":p.collider_center})).collect::<Vec<_>>();
        let target = slots[1].collider_center.map(|x| x as f32);
        for _ in 0..3 {
            self.qa_aim(target);
            self.step()?
        }
        let mut samples = Vec::new();
        let mut proved = false;
        let mut target_index = None;
        let mut pickup_walk = Vec::new();
        // Reach the nearer original cargo door by walking around, not through, the dynamic hull. Local offsets are
        // physical QA input targets only, derived from the genuine second slot position, never gameplay spawns.
        for (i, p) in [
            [target[0] + 4.15, 0., target[2] + 0.72],
            [target[0] + 2.7, 0., target[2] + 0.62],
            [target[0] + 1.8, 0., target[2] + 0.3],
        ]
        .into_iter()
        .enumerate()
        {
            for k in 0..105 {
                self.qa_aim(target);
                self.step()?;
                let s = self.ship.as_ref().unwrap();
                let v = s.view();
                if k % 10 == 0 || s.targeted_flashlight().is_some() {
                    let ui = self.ui();
                    let p = self
                        .gpu
                        .as_mut()
                        .unwrap()
                        .verify_cargo_in_view(v.eye, v.look, v.fov, &ui)?;
                    if p["changed_samples_only_placed_cargo"].as_u64().unwrap_or(0) > 1 {
                        proved = true
                    }
                    samples.push(p);
                    if proved && s.targeted_flashlight().is_some() {
                        target_index = s.targeted_flashlight();
                        break;
                    }
                }
                let dx = p[0] - v.eye[0];
                let dz = p[2] - v.eye[2];
                if dx.hypot(dz) < 0.13 {
                    break;
                }
                self.qa_aim([v.eye[0] + dx, v.eye[1], v.eye[2] + dz]);
                self.press(KeyCode::KeyW, true, false, None)?;
                for _ in 0..3 {
                    self.step()?
                }
                self.press(KeyCode::KeyW, false, false, None)?;
            }
            let s = self.ship.as_ref().unwrap();
            pickup_walk.push(json!({"point":i,"eye":s.view().eye,"floor":s.current_floor_source(),"near_flashlight":target_index}));
            if target_index.is_some() {
                break;
            }
        }
        if !proved || target_index.is_none() {
            return Err(format!(
                "authentic props created; no reachable pickup from tested course: visual={proved}, {pickup_walk:?}, target={target:?}"
            ));
        }
        self.qa("paid-flashlights-rendered-on-moon")?;
        self.press(KeyCode::KeyE, true, false, None)?;
        self.press(KeyCode::KeyE, false, false, None)?;
        for _ in 0..3 {
            self.step()?
        }
        let s = self.ship.as_ref().unwrap();
        let after = s.flashlight_placements().len();
        let held = s.held_flashlights();
        if self.last_held_slot.is_none() || held != 1 || after != 1 || s.credits() != due {
            return Err(format!(
                "actual near pickup did not transfer from world into inventory, remaining {after}, held {held}, slot {:?}",
                self.last_held_slot
            ));
        }
        self.qa("one-earned-flashlight-moved-to-inventory")?;
        let initial_charge = self
            .ship
            .as_ref()
            .unwrap()
            .flashlight_charge()
            .ok_or("no original battery on earned item")?;
        self.lock(false);
        if self.primary_click()?
            || self
                .ship
                .as_ref()
                .unwrap()
                .active_flashlight_beam()
                .is_some()
        {
            return Err("mouse capture activated an item".into());
        }
        for _ in 0..5 {
            self.step()?;
        } // real 75ms input guard after grabbing
        if !self.primary_click()? {
            return Err("LMB did not activate original held item".into());
        }
        let source_id = self
            .ship
            .as_ref()
            .unwrap()
            .active_flashlight_beam()
            .ok_or("source beam did not start")?
            .spot
            .source_id;
        if source_id != (if pro{"sharedassets1.assets:16721"}else{"sharedassets1.assets:16744"}) {
            return Err("incorrect first-person held light".into());
        }
        for _ in 0..60 {
            self.step()?;
        }
        let actual_sixty_charge = self
            .ship
            .as_ref()
            .unwrap()
            .flashlight_charge()
            .ok_or("missing held source charge")?;
        let mut hand_visual = Value::Null;
        if self.opt.use_arms {
            let v = self.ship.as_ref().unwrap().view();
            let forward = (Vec3::from_array(v.look) - Vec3::from_array(v.eye)).normalize();
            let forward = Vec3::new(forward.x, 0., forward.z).normalize();
            let target = (Vec3::from_array(v.eye) + forward * 6.).to_array();
            self.qa_aim(target);
            for _ in 0..48 {
                self.step()?;
            }
            let mut snaps = vec![];
            for (h, i) in [(false, false), (true, false), (false, true), (false, false)] {
                let g = self.gpu.as_mut().unwrap();
                g.hide_hand = h;
                g.hide_item = i;
                self.qa("genuine :6903 weighted grip in native player camera")?;
                snaps.push(self.gpu.as_ref().unwrap().readback_samples.clone());
            }
            let diff =
                |a: &[[u8; 3]], b: &[[u8; 3]]| a.iter().zip(b).filter(|(x, y)| x != y).count();
            let arm_px = diff(&snaps[0], &snaps[1]);
            let item_px = diff(&snaps[0], &snaps[2]);
            let same = snaps[0] == snaps[3];
            let source = self.gpu.as_ref().unwrap().hand_evidence.clone();
            hand_visual = json!({"source":source,"pixels_tested":snaps[0].len(),"arm_changed_samples":arm_px,"item_changed_samples":item_px,"restored":same,"optical":self.gpu.as_ref().unwrap().torch.as_ref().map(|t|t.report())});
            let report = self
                .opt
                .root
                .join("renderer/private-output/client-earned-held-grip.json");
            fs::write(
                &report,
                serde_json::to_string_pretty(&hand_visual).map_err(msg)?,
            )
            .map_err(msg)?;
            if !same || arm_px < 25 || item_px < 15 {
                return Err(format!(
                    "authored grip native frame not proven: arm={arm_px} lamp={item_px} restored={same}: {source}"
                ));
            }
            if std::env::var_os("LRE_CAPTURE_EARNED_HAND").is_some() {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(msg)?
                    .as_millis();
                self.gpu.as_mut().unwrap().save_next_png = Some(self.opt.root.join(format!(
                    "renderer/private-output/Earned-Glove-and-Flashlight-{stamp}.png"
                )));
                self.qa("earned source glove and Flashlight final frame")?;
            }
        }
        let mut inventory_visual = Value::Null;
        if self.opt.use_inventory {
            let mut pics = vec![];
            for mask in [127u8, 111, 95, 63, 127] {
                self.gpu.as_mut().unwrap().hud.as_mut().unwrap().mask = mask;
                self.qa("genuine utility slot and original TMP carry weight")?;
                pics.push(self.gpu.as_ref().unwrap().readback_samples.clone());
            }
            let count = |j: usize| pics[0].iter().zip(&pics[j]).filter(|(x, y)| x != y).count();
            let h = self.gpu.as_ref().unwrap().hud.as_ref().unwrap();
            let valid = h.slot50
                && h.weight_lb == (if pro{5}else{0}) && h.weight_kg_tenths == (if pro{24}else{0}) && h.pro_mask==(if pro{16}else{0})
                && pics[0] == pics[4]
                && count(1) > 3
                && count(2) > 3
                && count(3) > 2;
            inventory_visual = json!({"status":if valid{"pass"}else{"fail"},"icon_source":if pro{"sharedassets1.assets:2658"}else{"sharedassets1.assets:2631"},"weight_kg":h.weight_kg_tenths as f32 * 0.1,"actual_slot":50,"icon_component":"level3:7179","frame_component":"level3:7396","text_component":"level3:6759","source":h.report(),"delta_item_only":count(1),"delta_frame_only":count(2),"delta_original_weight_text_only":count(3),"restored":pics[0]==pics[4]});
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-source-utility-hud.json"),
                serde_json::to_string_pretty(&inventory_visual).map_err(msg)?,
            )
            .map_err(msg)?;
            if !valid {
                return Err(format!(
                    "real utility HUD at earned state not visible: {inventory_visual}"
                ));
            }
        }
        let mut optical = Value::Null;
        if self.opt.use_torch {
            self.press(KeyCode::Tab, true, false, None)?;
            self.press(KeyCode::Tab, false, false, None)?;
            let beam = self
                .ship
                .as_ref()
                .unwrap()
                .active_flashlight_beam()
                .ok_or("source lit item vanished on pocket")?;
            if !beam.uses_helmet_light || beam.has_glow || beam.spot.source_id != (if pro{"level3:4642"}else{"level3:4651"}) {
                return Err("source pocket headlight not selected".into());
            }
            let mut pics = Vec::new();
            for gain in [1., 0., 1.] {
                self.gpu
                    .as_mut()
                    .unwrap()
                    .torch
                    .as_mut()
                    .unwrap()
                    .diagnostic_gain = gain;
                self.qa("source actual pocketed lamp contribution")?;
                pics.push(self.gpu.as_ref().unwrap().readback_samples.clone());
            }
            let changed = pics[0].iter().zip(&pics[1]).filter(|(x, y)| x != y).count();
            if changed < 20 || pics[0] != pics[2] {
                return Err(format!(
                    "earned original helmet lamp did not light this real moon view: {changed} samples"
                ));
            }
            optical = json!({"source":self.gpu.as_ref().unwrap().torch.as_ref().unwrap().report(),"changed":changed,"samples":pics[0].len(),"restored":true,"held_source_supplied_before_switch":source_id});
            for _ in 0..19 {
                self.step()?;
            }
            self.press(KeyCode::Tab, true, false, None)?;
            self.press(KeyCode::Tab, false, false, None)?;
            for _ in 0..5 {
                self.step()?;
            }
            if self
                .ship
                .as_ref()
                .unwrap()
                .active_flashlight_beam()
                .is_none_or(|b| b.uses_helmet_light)
            {
                return Err(
                    "returning original utility slot did not restore original hand-light state"
                        .into(),
                );
            }
        }
        let remaining = self
            .ship
            .as_ref()
            .unwrap()
            .flashlight_charge()
            .ok_or("original battery disappeared")?;
        if remaining >= initial_charge
            || !self.primary_click()?
            || self
                .ship
                .as_ref()
                .unwrap()
                .active_flashlight_beam()
                .is_some()
        {
            return Err("source active charge or LMB release toggling failed".into());
        }
        let drop_regrab=if self.opt.use_arms && (pro || std::env::var("LRE_QA_EARNED_DROP").as_deref()==Ok("1")){Some(self.smoke_earned_drop_regrab()?)}else{None};
        let power = json!({"source_action":"Movement.ActivateItem","mouse":"left","capture_click_ignored":true,"hand_spot":source_id,"initial_charge":initial_charge,"charge_after_60_ticks":actual_sixty_charge,"end_charge":remaining,"second_click_off":true});
        Ok(
            json!({"purchase_kind":if pro{"Pro-flashlight"}else{"Flashlight"},"drop_regrab":drop_regrab,"start_eye":start,"last_approach_eye":eye,"waypoints":trace,"walk_ticks":ticks,"odometer_xz_m":odometer,"max_step_xz_m":max_step,"source_support_ticks":floors,"waited_ticks_for_actual_supply_anim_event":waited,"picked_delivery_trigger":"level4:4612","earned_slots":places,"credit_balance":self.ship.as_ref().unwrap().credits(),"actual_received_mesh_pixels":samples,"reachable_flashlight_index":target_index,"pickup_path":pickup_walk,"held_inventory_count":held,"held_inventory_slot":self.last_held_slot,"default_item_input":power,"source_utility_hud":inventory_visual,"source_held_rig":hand_visual,"original_helmet_optics":optical,"remaining_world_flashlights":after,"limits":"Source pad and pickup rays; real local world-to-inventory transfer. No held-mesh, held hand optic, network or rigidbody parity claim. Headlamp-only optics are reported separately when tested."}),
        )
    }
    fn smoke_populate_each_normal_slot(&mut self, hand:u64, utility:u64)->R<Vec<Value>>{
        let mut rows=vec![];
        for slot in [1usize,2,3,0]{
            let v=self.ship.as_ref().unwrap().view().eye;
            // Face away from the real landed supply hull, towards the existing west-approach ground.
            for _ in 0..22{self.qa_aim([v[0]-0.45,v[1]-0.35,v[2]-2.]);self.step()?;}
            self.press(KeyCode::KeyG,true,false,None)?;self.press(KeyCode::KeyG,false,false,None)?;
            for _ in 0..67{self.step()?;}
            let s=self.ship.as_ref().unwrap();let dropped=s.flashlight_placements().iter().find(|p|p.instance_id==hand).ok_or("could not drop genuinely held normal-slot item")?;
            let ctr=dropped.collider_center.map(|n|n as f32);
            if s.flashlight_slots()!=[None,None,None,None,Some(utility)]{return Err(format!("G affected an unrelated slot: {:?}",s.flashlight_slots()))}
            self.wheel(MouseScrollDelta::LineDelta(0.,1.));self.step()?;
            for _ in 0..22 {self.qa_aim(ctr);self.step()?;}
            let s=self.ship.as_ref().unwrap();
            if !s.targeted_flashlight().and_then(|i|s.flashlight_placements().get(i)).is_some_and(|p|p.instance_id==hand){return Err(format!("slot {slot}: actual ray missed re-grab. eye {:?}, object {ctr:?}",s.view().eye))}
            self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;
            for _ in 0..22{self.step()?;}
            let s=self.ship.as_ref().unwrap();let ids=s.flashlight_slots();
            if ids[slot]!=Some(hand)||ids[4]!=Some(utility)||s.held_flashlights()!=2||s.selected_flashlight_instance()!=Some(hand){return Err(format!("slot {slot}: wrong actual input-driven ownership {ids:?}"))}
            let mut px=vec![];for hide in [false,true,false]{
               self.gpu.as_mut().unwrap().hud.as_mut().unwrap().qa_hide_normal_icons=hide;
               self.qa("genuine regrab populated chosen original normal slot; exact image only visibility A/B/A")?;
               px.push(self.gpu.as_ref().unwrap().readback_samples.clone());
            }
            let changed=px[0].iter().zip(&px[1]).filter(|(a,b)|a!=b).count();
            let h=self.gpu.as_ref().unwrap().hud.as_ref().unwrap().report();
            if changed==0 || px[0]!=px[2] || h["filled_normal_slots_mask"].as_u64()!=Some(1u64<<slot){return Err(format!("slot {slot} original image missing; A/B samples {changed}, restored {}",px[0]==px[2]))}
            rows.push(json!({"slot":slot,"source_image":(["level3:7366","level3:7377","level3:6989","level3:7462"][slot]),"owned":ids,"actual_pixel_samples":changed,"same_id_after_grab":hand,"pickup_source_ctr":ctr}));
        }
        Ok(rows)
    }
    fn smoke_paid_inventory(&mut self, utility:u64, hand:u64)->R<()>{
        if self.opt.source_map_seed!=Some(139){return Err("paid carry test needs explicit certified seed".into())}
        let expected=[Some(hand),None,None,None,Some(utility)];
        if hand==utility||self.ship.as_ref().unwrap().flashlight_slots()!=expected{return Err("two separately paid instances not in distinct slots".into())}
        let mut pixels=vec![];
        for hide in [false,true,false]{
            self.gpu.as_mut().unwrap().hud.as_mut().ok_or("no original HUD")?.qa_hide_normal_icons=hide;
            self.qa("two earned flashlight icons; only original normal Item image toggled for readback")?;
            pixels.push(self.gpu.as_ref().unwrap().readback_samples.clone());
        }
        let changed=pixels[0].iter().zip(&pixels[1]).filter(|(x,y)|x!=y).count();
        let hud=self.gpu.as_ref().unwrap().hud.as_ref().unwrap().report();
        if changed==0||pixels[0]!=pixels[2]||hud["filled_normal_slots_mask"]!=1||hud["utility_slot_50_filled"]!=true||
            !hud["visible_roles"].as_array().is_some_and(|v|v.iter().any(|a|a=="inventoryItem0")&&v.iter().any(|a|a=="itemOnlySlotIcon")) {return Err(format!("normal slot did not contribute actual original pixels {changed} {hud}"))}
        for (dir,want) in [(1.,None),(-1.,Some(hand))]{
           for _ in 0..22{self.step()?;}self.wheel(MouseScrollDelta::LineDelta(0.,dir));self.step()?;
           if self.ship.as_ref().unwrap().selected_flashlight_instance()!=want||self.ship.as_ref().unwrap().flashlight_slots()!=expected{return Err("wheel/reset lost original items".into())}
        }
        let slots_verified=if std::env::var("LRE_QA_EACH_SLOT").as_deref()==Ok("1"){self.smoke_populate_each_normal_slot(hand,utility)?}else{vec![]};
        if !slots_verified.is_empty(){let evidence=json!({"status":"pass","paid_ids":expected,"actual_originating_hud_image_changed_samples":changed,"all_normal_images":slots_verified,"correct_utility_preserved":true,"credits":self.ship.as_ref().unwrap().credits(),"factory":false});fs::write(self.opt.root.join("renderer/private-output/earned-four-original-slot-images.json"),serde_json::to_vec_pretty(&evidence).map_err(msg)?).map_err(msg)?;}
        let r=self.smoke_factory_outer()?;
        if self.ship.as_ref().unwrap().flashlight_slots()!=expected || r["carry"]["used_held_inside"]!=true{return Err(format!("same actual factory carry not confirmed: {r}"))}
        let proof=json!({"status":"pass","paid":true,"ids_normal0123_utility50":expected,"credits":self.ship.as_ref().unwrap().credits(),"actual_original_item_image_changed_samples":changed,"restored_same_frame":true,"normal_icon":"level3:7366","all_normal_images":slots_verified,"utility_icon":"level3:7179","hud":hud,"door_roundtrip":r,"input":["terminal","E","LMB","G","E","E","Tab","wheel","W","Space","E","LMB","E"],"scope":"Two separately earned Flashlights, slots 0 and 50; remaining three stock normal slots empty. No loot/warehouse/sale asserted."});
        fs::write(self.opt.root.join("renderer/private-output/earned-inventory-factory-roundtrip.json"),serde_json::to_vec_pretty(&proof).map_err(msg)?).map_err(msg)
    }
    fn smoke_earned_drop_regrab(&mut self)->R<Value>{
        let s=self.ship.as_ref().unwrap();
        let id=s.selected_flashlight_instance().ok_or("no actual paid/equipped flashlight")?;
        let charge=s.flashlight_charge().ok_or("no real item battery")?;
        let other=s.flashlight_placements().iter().map(|p|p.instance_id).collect::<Vec<_>>();
        let count_before=s.held_flashlights();
        if other.contains(&id)||count_before!=1 || s.active_flashlight_beam().is_some(){return Err("unexpected inventory at G probe".into())}
        let origin=s.view().eye;
        // Face away from the original supply bay; the stock rays choose a world/floor position.
        self.qa_aim([origin[0]+2.,origin[1]-0.45,origin[2]+1.]);
        for _ in 0..22 {self.step()?;}
        if self.gpu.as_ref().unwrap().actual_held_pose().is_none(){return Err("actual animated holder pose not available".into())}
        self.press(KeyCode::KeyG,true,false,None)?;self.press(KeyCode::KeyG,false,false,None)?;
        let mut path=vec![];
        let item_qa=std::env::var("LRE_QA_ITEM_ANIM").as_deref()==Ok("1");let mut item_rows=vec![];
        for i in 0..65 {
            if i==0||i==4||i==10||i==40||i==64{
                let s=self.ship.as_ref().unwrap();
                let p=s.flashlight_placements().iter().find(|p|p.instance_id==id).ok_or("G did not move the held instance to the live world")?;
                path.push(json!({"tick":i,"position":p.world_position,"rotation":p.world_rotation_xyzw}))
            }
            self.step()?;if item_qa && [0,1,2,6,9,15,32,63].contains(&i){item_rows.push(self.item_qa_row("G-drop",i,i<=2||i==6)?);}
        }
        let s=self.ship.as_ref().unwrap();
        if s.held_flashlights()!=0||s.selected_flashlight_instance().is_some()||s.flashlight_placements().len()!=other.len()+1||s.utility_flashlight_item().is_some(){return Err("G did not clear the genuine utility inventory".into())};
        let p=s.flashlight_placements().iter().find(|p|p.instance_id==id).ok_or("dropped instance disappeared")?;
        let item_source=p.item_asset_ref;let prefab_source=p.prefab_ref;let ctr=p.collider_center.map(|n|n as f32);
        if path[0]["position"]==path[3]["position"]||path[3]["position"]!=path[4]["position"]||p.world_rotation_xyzw==[0.,0.,0.,1.]{return Err(format!("drop did not follow and settle on source floor: {path:?}"))}
        for _ in 0..8{self.qa_aim(ctr);self.step()?;}
        self.qa("dropped paid Flashlight with original falling curve and rotated collider")?;
        let s=self.ship.as_ref().unwrap();
        if !s.targeted_flashlight().and_then(|i|s.flashlight_placements().get(i)).is_some_and(|p|p.instance_id==id){return Err(format!("real E ray missed dropped {id} from {:?} aimed at {ctr:?}",s.view().eye))}
        self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;
        self.step()?;
        let s=self.ship.as_ref().unwrap();
        if s.selected_flashlight_instance()!=Some(id)||s.held_flashlights()!=1||s.flashlight_charge()!=Some(charge)||
          s.flashlight_placements().iter().any(|p|p.instance_id==id)||s.credits()!=(if self.pro_smoke(){4}else{30}){return Err("E did not restore SAME battery and item instance".into())}
        self.qa("grabbed same real object back into source utility slot")?;
        if std::env::var("LRE_QA_SMART").as_deref()==Ok("1") {
            let slots=self.ship.as_ref().unwrap().flashlight_slots();
            for (key,slot) in [(KeyCode::Digit1,0),(KeyCode::Digit2,1),(KeyCode::Digit3,2),(KeyCode::Digit4,3),(KeyCode::Tab,50)] {
                for _ in 0..24 { self.step()?; }
                self.press(key,true,false,None)?; self.press(key,false,false,None)?;
                self.step()?;
                let ship=self.ship.as_ref().unwrap();
                if ship.selected_inventory_slot()!=Some(slot) || ship.flashlight_slots()!=slots {
                    return Err(format!("slot selection {key:?} got {:?}",ship.selected_inventory_slot()));
                }
            }
            if self.ship.as_ref().unwrap().flashlight_charge()!=Some(charge) {return Err("battery changed while pocketed".into());}
            fs::write(self.opt.root.join("renderer/private-output/smart-slot-cycle.json"),
                json!({"instance":id,"slots":[0,1,2,3,50],"same_charge":charge,"main_menu":self.front.is_some()}).to_string()).map_err(msg)?;
        }
        let r=json!({"status":"pass","instance_id":id,"unchanged_other_instances":other,"paid":true,"direct_spawn":false,
          "source_item":item_source,"source_prefab":prefab_source,"authored_curve_owner":"level3:6899","drop_regrab_charge":charge,
          "drop_trace":path,"world_target":ctr,"first_e_ray":true,"same_id_after_regrab":true,"native_present":true,"input":["G","E"]});
        fs::write(self.opt.root.join("renderer/private-output/earned-flashlight-G-and-E.json"),serde_json::to_string_pretty(&r).unwrap()).map_err(msg)?;
        if item_qa{self.smoke_paid_item_animation(id,&other,&mut item_rows)?;if std::env::var("LRE_QA_CARRY_FACTORY").as_deref()==Ok("1"){self.smoke_paid_inventory(id,*other.first().ok_or("no second paid instance")?)?;}}
        Ok(r)
    }
    fn smoke_supply_arrival(&mut self) -> R<Value> {
        let mut idle = false;
        let mut tracks = Vec::new();
        let mut diagnostic = None;
        let mut ticks = 0;
        for i in 0..120 * 60 {
            self.step()?;
            ticks += 1;
            let g = self.gpu.as_ref().unwrap();
            let (clip, t, shown) = g.supply_phase.ok_or("original supply pose missing")?;
            if clip == "sharedassets4.assets:151" {
                idle = true;
            }
            if clip == "sharedassets4.assets:152"
                && (tracks.is_empty()
                    || t - tracks
                        .last()
                        .and_then(|j: &Value| j["t"].as_f64())
                        .unwrap_or(0.) as f32
                        > 1.)
            {
                tracks.push(
                    json!({"t":t,"visible_original_parts":shown,"sim_tick_after_catwalk":i+1}),
                );
            }
            if clip == "sharedassets4.assets:152" && t >= 6.35 && shown == 9 {
                self.qa("source-itemship-land-callback-passed")?;
                let ui = self.ui();
                diagnostic = Some(
                    self.gpu
                        .as_mut()
                        .unwrap()
                        .diagnostic_supply_contribution(&ui)?,
                );
                break;
            }
        }
        let s = self.ship.as_ref().unwrap();
        let g = self.gpu.as_ref().unwrap();
        if !idle || tracks.len() < 4 || s.can_open_supply() || !s.flashlight_placements().is_empty()
        {
            return Err(format!(
                "supply lifecycle/ray isolation failed; idle={idle} samples={tracks:?}, phase={:?}",
                g.supply_phase
            ));
        }
        Ok(
            json!({"limitation":"Camera for contribution proof is an observer only. Player remains on source catwalk; cargo is not opened, delivered as props or held by this test.","true_player_eye":s.view().eye,"original_crew_floor":s.current_floor_source(),"native_visual_contribution":diagnostic.ok_or("no verified ItemShip pixels")?,"same_cpu_physics_source_clip":g.supply_phase,"bytes_written_across_supply_frames":g.supply_copied,"sampled_clip_frames":tracks,"ticks_after_catwalk":ticks,"supply_use_from_ship_blocked":!s.can_open_supply(),"placed_flashlights":s.flashlight_placements().len()}),
        )
    }
    fn smoke_return_aboard(&mut self) -> R<()> {
        // The prior accepted source lever animation may have physically moved the
        // body to its authored position. Real mouse-look input re-acquires the
        // same original physical collider before testing the next accepted hold.
        if !self.ship.as_ref().unwrap().can_use_lever(){
            let doc:Value=serde_json::from_slice(&fs::read(self.opt.root.join("assets/ship-collision-fixture/manifest.json")).map_err(msg)?).map_err(msg)?;
            let c=doc["colliders"].as_array().and_then(|a|a.iter().find(|c|c["collider_id"]=="level3:4268")).ok_or("missing original lever collider")?;
            let ctr=&c["fields"]["m_Center"];
            let p=Vec3::new(ctr["x"].as_f64().ok_or("lever center x")? as f32,ctr["y"].as_f64().ok_or("lever center y")? as f32,ctr["z"].as_f64().ok_or("lever center z")? as f32);
            self.qa_aim(super::scene::world(&c["ancestry"])?.transform_point3(p).to_array());
            self.step()?;
        }
        let switching=self.opt.smoke && std::env::var("LRE_QA_SWITCH_MARCH").as_deref()==Ok("1");
        let mut initial = self.ship.as_ref().unwrap().view();
        let actual_march=self.ship.as_ref().unwrap().present_destination().is_some_and(|d|d.serialized_scene=="level9");
        let mut reposition_origin=None::<[f32;3]>;let mut reposition_end=None::<[f32;3]>;let mut reached_safe_aisle=false;
        let landing=if switching {
            let s=self.ship.as_ref().unwrap();let g=self.gpu.as_ref().unwrap();let scene=g.scene_metrics();
            let want=if self.audit.iter().any(|entry|entry["state"]=="second-sortie-terminal"){"level9"}else{"level4"};
            if !s.landed_scene()||s.present_destination().is_none_or(|d|d.serialized_scene!=want)
                ||scene["moon"]["scene"]!=want||scene["exterior_visible"]!=true||
                scene["moon"]["arrival_worker"]["asynchronous"]!=true||s.ordered_count()!=0 {
                return Err(format!("expected genuine landed terrain with asynchronous matching GPU world {want}; actual {:?}: {:?}",s.mission_state(),scene))
            }
            json!({"sample":"landed before physical return lever",
                "destination":s.present_destination().unwrap(),"native_colliders_attached":s.mission_state().ok_or("no native mission state")?["collidersAttached"],
                "gpu":scene,"crew_eye":initial.eye,"source_floor":s.current_floor_source()})
        }else{Value::Null};
        let mut phases = Vec::new();
        let mut external_active_samples = Vec::new();
        if !self.prepared_arrival
            || !self.ship.as_ref().unwrap().can_use_lever()
            || !self.ship.as_ref().unwrap().on_ground()
        {
            return Err(format!(
                "no original aboard return lever near {:?}",
                initial.eye
            ));
        }
        for (down, frames) in [(true, 24), (false, 1)] {
            self.press(KeyCode::KeyE, down, false, None)?;
            for _ in 0..frames {
                self.step()?;
            }
        }
        if self.ship.as_ref().unwrap().return_phase().is_some() {
            return Err("source partial return hold fired".into());
        }
        self.press(KeyCode::KeyE, true, false, None)?;
        for _ in 0..49 {
            self.step()?;
            if self.ship.as_ref().unwrap().return_phase().is_some() {
                break;
            }
        }
        self.press(KeyCode::KeyE, false, false, None)?;
        if self.ship.as_ref().unwrap().return_phase().is_none() {
            return Err("source held E did not start native return".into());
        }
        let mut ascent = false;
        let mut rolled = false;
        let mut close = false;
        let mut idle = false;
        let mut ack = false;
        let mut max_error = 0.0f32;
        let mut highest = initial.eye[1];
        let mut last_phase = String::new();
        for tick in 0..2500 {
            // A genuine walk back may put the player at a different angle to the lever than the
            // original departure checkpoint. Use the actual post-animation, pre-ascent camera;
            // this still validates every outgoing sample against a fixed landed-space baseline.
            if std::env::var("LRE_QA_FULL_EARNED_ROUTE").as_deref()==Ok("1")&&!self.ship.as_ref().unwrap().return_hull_frame().is_some_and(|f|f.clip_source_id=="sharedassets3.assets:1298"){
                initial=self.ship.as_ref().unwrap().view();
            }
            if actual_march && self.ship.as_ref().unwrap().return_hull_frame().is_none(){
                let view=self.ship.as_ref().unwrap().view();
                if self.ship.as_ref().unwrap().return_clearance_waiting(){
                    // The original authored lever lock has already released here;
                    // use only genuine movement input to take the safe aisle.
                    let at=self.ship.as_ref().unwrap().player_body_pose().0;
                    if reposition_origin.is_none(){reposition_origin=Some(at);}
                    if (at[0]-6.423394).hypot(at[2]+14.563448)<0.13{
                        reached_safe_aisle=true;
                    }
                    if reached_safe_aisle{
                        self.press(KeyCode::KeyW,false,false,None)?;
                        reposition_end=Some(at);
                    }else{
                        self.qa_aim([6.423394,view.eye[1],-14.563448]);
                        self.press(KeyCode::KeyW,true,false,None)?;
                    }
                    initial=view;
                }else if reposition_origin.is_some(){
                    self.press(KeyCode::KeyW,false,false,None)?;
                    initial=view;
                }
            }
            self.step()?;
            let s = self.ship.as_ref().unwrap();
            let phase = format!("{:?}", s.return_phase().ok_or("lost actual return state")?);
            if phase != last_phase {
                phases.push(
                    json!({"t":tick,"source_phase":phase,"root_scene_loaded":s.landed_scene()}),
                );
                last_phase = phase;
            }
            let g = self.gpu.as_ref().unwrap();
            let outgoing = s
                .return_hull_frame()
                .is_some_and(|f| f.clip_source_id == "sharedassets3.assets:1298");
            if outgoing {
                let v = s.view();
                let (e, l, up) = g.relative_return_camera(v.eye, v.look);
                let error = Vec3::from_array(e)
                    .distance(Vec3::from_array(initial.eye))
                    .max(Vec3::from_array(l).distance(Vec3::from_array(initial.look)));
                max_error = max_error.max(error);
                highest = highest.max(v.eye[1]);
                if !s.on_ground() || error > 0.025 || Vec3::from_array(up).distance(Vec3::Y) > 0.001
                {
                    return Err(format!(
                        "carry eye/roll drift or ground lost: {error} {up:?}"
                    ));
                }
            }
            let up = s.return_camera_up().unwrap_or([0., 1., 0.]);
            let rolling = outgoing && (up[0].abs() + up[2].abs()) > 0.01;
            let raised = outgoing && s.view().eye[1] > 40.;
            let closing = outgoing
                && g.return_frame_receipt["source_door_clip"] == "sharedassets3.assets:1271";
            let orbit = s
                .return_hull_frame()
                .is_some_and(|f| f.clip_source_id == "sharedassets3.assets:1297");
            let detached = !g.return_detach_receipt.is_null();
            if (!rolled && rolling)
                || (!ascent && raised)
                || (!close && closing)
                || (!idle && orbit)
                || (!ack && detached)
            {
                external_active_samples.push(json!({"tick":tick,"source":g.return_frame_receipt,"gpu_world":g.scene_metrics(),"shown_eye":s.view().eye,"presented_up":up,"detached":detached}));
                self.qa("native same-sample departure hull and camera")?;
            }
            rolled |= rolling;
            ascent |= raised;
            close |= closing;
            idle |= orbit;
            ack |= detached;
            if self
                .ship
                .as_ref()
                .unwrap()
                .stable_orbit_checkpoint()
                .is_some()
            {
                break;
            }
        }
        self.qa("authored stable local orbit from actual world detachment")?;
        let s = self.ship.as_ref().unwrap();
        let g = self.gpu.as_ref().unwrap();
        let stable = s.stable_orbit_checkpoint().is_some();
        let clearance=s.return_clearance_receipt();
        let reposition_distance=reposition_origin.zip(reposition_end).map_or(0.,|(a,b)|Vec3::from_array(a).distance(Vec3::from_array(b)));
        if actual_march && (!reached_safe_aisle || reposition_distance<0.5 || clearance["complete"]!=true ||
            clearance["blocked_candidate"]["collider"]!="level9:6759"){
            return Err(format!("March departure safety movement missing: {reposition_distance}, {clearance}"))
        }
        let pass = rolled
            && ascent
            && close
            && idle
            && ack
            && stable
            && !s.landed_scene()
            && g.scene_metrics()["moon"].is_null()
            && g.exterior_draws == 0
            && s.credits() == if switching || std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") {60}else if self.pro_smoke(){4}else{30};
        let report = json!({"status":if pass{"pass"}else{"fail"},"remained_on_original_ship":true,"same_actual_lever":"level3:4268","same_pressed_key":"E","short_hold_rejected":true,"original_ascent":ascent,"observed_source_roll":rolled,"original_hatch_close":close,"actual_idle_1297":idle,"native_gpu_detach":g.return_detach_receipt,"source_gpu_motion_samples":external_active_samples,"max_landed_basis_camera_error_m":max_error,"max_absolute_camera_height_m":highest,"round_phases":phases,"orbit_screen_at_native_checkpoints": self.audit.iter().filter_map(|s|s["orbital_screen"].is_object().then(||json!({"state":s["state"],"screen":s["orbital_screen"]}))).collect::<Vec<_>>(),"stable_orbit":stable,"stock_credits":s.credits(),"returned_native_colliders":s.mission_state(),"post_scene":g.scene_metrics(),"scope":"Real local terminal/launch and remaining aboard for return. No remote players, carried loot retrieval route, second launch, results UI, or persistent slot mutation in this test."});
        fs::write(
            self.opt
                .root
                .join("renderer/private-output/client-native-return-smoke.json"),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .map_err(msg)?;
        if !pass {
            return Err(format!(
                "original native return gates failed: {rolled}/{ascent}/{close}/{idle}/{ack}/{stable}"
            ));
        }
        if self.campaign_cargo_route_qa(){return self.verify_saved_campaign_cargo();}
        if switching{
            let level=s.stable_orbit_checkpoint().ok_or("map switch stable checkpoint missing")?.destination().serialized_scene.clone();
            if g.return_detach_receipt["level"]!=level||landing["native_colliders_attached"]!=true||
                landing["gpu"]["moon"]["scene"]!=level {return Err("map switch physical detach/arrival receipt mismatch".into())}
            let file=self.opt.root.join(format!("renderer/private-output/native-switch-{}-round.json",level));
            fs::write(file,serde_json::to_vec_pretty(&json!({"landing":landing,"return":g.return_detach_receipt,
                "committed_days":s.stable_orbit_checkpoint().unwrap().quota().days_left,"credits":s.credits(),"actual_reposition_m":reposition_distance,"clearance":clearance})).map_err(msg)?).map_err(msg)?;
        }
        // Opt-in only: repeat actual launch/return through the ordinary native input
        // handler in this same process. No test mutates a transform or session phase.
        if std::env::var("LRE_QA_TWO_SORTIES").as_deref()==Ok("1")
            && self.audit.iter().all(|entry|entry["state"]!="second-sortie-terminal"){
            let checkpoint=s.stable_orbit_checkpoint().ok_or("first orbit not stable")?;
            let shift=s.return_hull_frame().ok_or("missing orbit source pose")?
                .translation_since_landed().map_err(msg)?.map(|v|v as f32);
            // Same previously certified terminal look target used by smoke().
            let f:Value=serde_json::from_slice(&fs::read(self.opt.root.join("ship-walk/private-output/walk-report.json")).map_err(msg)?).map_err(msg)?;
            let goal=&f["frames"].as_array().and_then(|a|a.last()).ok_or("no genuine keyboard target")?["look"];
            let p:[f32;3]=serde_json::from_value(goal.clone()).map_err(msg)?;
            let target=std::array::from_fn(|i|p[i]+shift[i]);
            let credits=s.credits();let first_uploads=g.scene_metrics()["exterior_gpu_loads"].as_u64().ok_or("missing first upload receipt")?;
            self.press(KeyCode::KeyW,true,false,None)?;
            for _ in 0..380 {
                let view=self.ship.as_ref().unwrap().view();
                if view.can_use_terminal{break}
                self.qa_aim(target);self.step()?;
            }
            self.press(KeyCode::KeyW,false,false,None)?;
            if !self.ship.as_ref().unwrap().view().can_use_terminal {
                return Err(format!("Second sortie actual terminal not reachable: {:?} -> {:?}",self.ship.as_ref().unwrap().view().eye,target))
            }
            self.press(KeyCode::KeyE,true,false,None)?;self.press(KeyCode::KeyE,false,false,None)?;
            if !self.ship.as_ref().unwrap().view().terminal_open||self.ship.as_ref().unwrap().return_phase().is_some()||self.ship.as_ref().unwrap().credits()!=credits {
                return Err("second sortie terminal did not adopt confirmed stable orbit".into())
            }
            for cmd in if std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") {&["route company","confirm"][..]}else if switching {&["route march","confirm"][..]}else{&["moons"][..]}{
                for ch in cmd.chars(){self.press(KeyCode::KeyQ,true,false,Some(&ch.to_string()))?;}
                self.press(KeyCode::Enter,true,false,Some("\r"))?;
            }
            self.press(KeyCode::Escape,true,false,None)?;
            self.step()?;self.qa("second-sortie-terminal")?;
            // Use the existing actual terminal-to-lever input route, not a new
            // LiveShip/Device. This calls smoke_return_aboard a second time.
            self.smoke_mission_after_route()?;
            if std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") {if self.ship.as_ref().unwrap().company_sale_receipt().is_none(){return Err("actual Company sale receipt absent".into())}return Ok(())}
            let s=self.ship.as_ref().unwrap();let g=self.gpu.as_ref().unwrap();
            let second=s.stable_orbit_checkpoint().ok_or("second sortie did not return to a stable orbit")?;
            let second_uploads=g.scene_metrics()["exterior_gpu_loads"].as_u64().ok_or("missing second upload receipt")?;
            let route_ok=if switching{checkpoint.destination().serialized_scene=="level4" && second.destination().serialized_scene=="level9"}else{second.destination()==checkpoint.destination()};
            if !route_ok || s.credits()!=credits || second_uploads!=first_uploads+1 || second.quota().days_left!=checkpoint.quota().days_left-1 {
                return Err(format!("repeat sortie lost actual scene, quota or balance; uploads {first_uploads}/{}",second_uploads))
            }
            fs::write(self.opt.root.join(if switching{"renderer/private-output/native-switch-experimentation-march.json"}else{"renderer/private-output/native-two-sorties.json"}),
                serde_json::to_vec_pretty(&json!({"status":"pass","physical_terminal":true,
                    "same_game_process":true,"same_actual_lever":"level3:4268","first_scene":checkpoint.destination().serialized_scene,"second_scene":second.destination().serialized_scene,
                    "rounds":2,"first_uploads":first_uploads,"second_uploads":second_uploads,
                    "credits":credits,"first_quota":{"credits":checkpoint.quota().credits,
                    "days":checkpoint.quota().days_left},
                    "second_quota":{"credits":second.quota().credits,"days":second.quota().days_left},
                    "last_frame":g.scene_metrics()})).map_err(msg)?).map_err(msg)?;
        }

        Ok(())
    }
    fn probe_moon_intro(&mut self) -> R<Value> {
        let ui = self.ui();
        let v = self.ship.as_ref().unwrap().view();
        self.gpu
            .as_mut()
            .unwrap()
            .verify_intro(v.eye, v.look, v.fov, self.near, self.far, &ui)
    }
    fn smoke_mission_after_route(&mut self) -> R<()> {
        let j: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("assets/ship-collision-fixture/manifest.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        let c = j["colliders"]
            .as_array()
            .and_then(|a| a.iter().find(|c| c["collider_id"] == "level3:4268"))
            .ok_or("no original lever collider")?;
        let ctr = &c["fields"]["m_Center"];
        let world = super::scene::world(&c["ancestry"])?;
        let p = Vec3::new(
            ctr["x"].as_f64().ok_or("lever center x")? as f32,
            ctr["y"].as_f64().ok_or("lever center y")? as f32,
            ctr["z"].as_f64().ok_or("lever center z")? as f32,
        );
        let tgt = world.transform_point3(p).to_array();
        for _ in 0..300 {
            self.step()?
        }
        let mut walk_ticks = 0;
        let mut aisle_evidence = Vec::new();
        let orig = self.ship.as_ref().unwrap().view().eye;
        // Two walking waypoints around the *solid original cabinet*, independently measured by ship-walk.
        // Ordinary key-down/key-up and turn input only. Never assign the player/camera position.
        for (pt, axis, tolerance) in [
            ([orig[0], orig[1], -14.4], 2, 0.2),
            ([8.1, orig[1], -14.4], 0, 0.24),
        ] {
            self.press(KeyCode::KeyW, true, false, None)?;
            let mut rise = 0f32;
            for _ in 0..145 {
                let s = self.ship.as_ref().unwrap();
                let v = s.view();
                if (v.eye[axis] - pt[axis]).abs() < tolerance {
                    break;
                }
                let (y, p) = to(&v.eye, &v.look);
                let (ya, pa) = to(&v.eye, &pt);
                self.motion = [(ya - y + 180.).rem_euclid(360.) - 180., pa - p];
                self.step()?;
                rise = rise.max(self.ship.as_ref().unwrap().last_walk_step_rise());
                walk_ticks += 1;
            }
            self.press(KeyCode::KeyW, false, false, None)?;
            let eye = self.ship.as_ref().unwrap().view().eye;
            aisle_evidence.push(
                json!({"waypoint":pt,"actual_eye_unity":eye,"max_source_consistent_step_m":rise}),
            );
            if (eye[axis] - pt[axis]).abs() >= tolerance {
                return Err(format!(
                    "blocked source aisle waypoint {axis} {pt:?} from {eye:?}"
                ));
            }
        }
        self.press(KeyCode::KeyW, true, false, None)?;
        for _ in 0..235 {
            let s = self.ship.as_ref().unwrap();
            if s.can_use_lever() {
                break;
            }
            let v = s.view();
            let (ya, pa) = to(&v.eye, &v.look);
            let (yb, pb) = to(&v.eye, &tgt);
            self.motion = [(yb - ya + 180.).rem_euclid(360.) - 180., pb - pa];
            self.step()?;
            walk_ticks += 1;
        }
        self.press(KeyCode::KeyW, false, false, None)?;
        if !self.ship.as_ref().unwrap().can_use_lever() {
            let s = self.ship.as_ref().unwrap();
            return Err(format!(
                "could not reach true lever via walking; eye={:?},target={tgt:?}, mission={:?}",
                s.view().eye,
                s.mission_state()
            ));
        }
        self.qa("verified-lever-ray")?;
        self.press(KeyCode::KeyE, true, false, None)?;
        let mut frames = 0;
        let mut sample = false;
        let mut intro_evidence = Vec::new();
        if self.opt.intro_probe {
            intro_evidence.push(self.probe_moon_intro()?);
        }
        for i in 0..2000 {
            self.step()?;
            if self.pending_arrival.is_some(){
                self.render(false)?;
                std::thread::sleep(Duration::from_millis(4));
            }
            if self.prepared_arrival && self.keys.contains(&KeyCode::KeyE) {
                self.press(KeyCode::KeyE, false, false, None)?;
                self.qa("real-exterior-prepared")?
            }
            let s = self.ship.as_ref().unwrap();
            let t = s.crew_landing_clip_time();
            let it = s.planet_intro_elapsed();
            let should_sample = self.opt.intro_probe
                && match intro_evidence.len() {
                    1 => it == Some(0.),
                    2 => it.is_some_and(|t| t >= 0.5),
                    3 => it.is_some_and(|t| t >= 5.2),
                    4 => it.is_some_and(|t| t >= 6.1),
                    5 => it.is_some_and(|t| t >= 8.5),
                    _ => false,
                };
            if should_sample {
                intro_evidence.push(self.probe_moon_intro()?);
            }
            if !sample && t.is_some_and(|t| t > 5.) {
                self.qa("animated-crew-hull")?;
                sample = true
            }
            frames = i + 1;
            if self.ship.as_ref().unwrap().landed_scene() {
                break;
            }
        }
        self.press(KeyCode::KeyE, false, false, None)?;
        if !self.prepared_arrival || !self.ship.as_ref().unwrap().landed_scene() || !sample {
            return Err(format!(
                "no original landing after {frames} ticks: {:?}",
                self.ship.as_ref().unwrap().mission_state()
            ));
        }
        self.qa("genuine-mission-landed")?;
        // QA only: hidden tests run synthetic fixed ticks far faster than a
        // real player. Let the background Factory worker finish in wall time,
        // still stepping and presenting real frames, without injecting an entrance.
        if self.pending_factory.is_some(){
            let deadline=Instant::now()+Duration::from_secs(90);
            while self.pending_factory.is_some(){
                if Instant::now()>=deadline{return Err("native Factory worker QA exceeded wall-time limit".into())}
                self.step()?;self.render(false)?;
                std::thread::sleep(Duration::from_millis(4));
            }
            if let Some(error)=&self.factory_error{return Err(error.clone())}
        }
        if self.opt.smoke && CpuProfile::qa_ordinary(&self.cpu_profile){for _ in 0..96 {self.step()?;self.render(false)?;}}
        if std::env::var("LRE_QA_MARCH").as_deref()==Ok("1") || matches!(std::env::var("LRE_QA_MESH_MOON").as_deref(),Ok("assurance")|Ok("offense")|Ok("vow")|Ok("adamance")){
            let hatch=self.smoke_landed_exit()?;return self.smoke_march_surface(hatch);
        }
        if std::env::var("LRE_QA_GORDION").as_deref()==Ok("1") || (std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1")&&self.ship.as_ref().unwrap().present_destination().is_some_and(|d|d.serialized_scene=="level7")) {
            if self.ship.as_ref().unwrap().present_destination().map(|d|d.serialized_scene.as_str())!=Some("level7") {return Err("did not confirm the real Company route".into())}
            let hatch=self.smoke_landed_exit()?;
            return self.smoke_gordion_counter(hatch);
        }
        if self.opt.intro_probe {
            intro_evidence.push(self.probe_moon_intro()?);
            let d = |i: usize| {
                intro_evidence
                    .get(i)
                    .and_then(|v| v["different_display_samples"].as_u64())
                    .unwrap_or(u64::MAX)
            };
            let labels =
                "actual terminal route and source launch; no tests inject a simulated intro time";
            let pass = intro_evidence.len() == 7
                && intro_evidence[1]["source"]["mission_elapsed"] == 0.0
                && intro_evidence[1]["source"]["authored_clip_height"]
                    .as_f64()
                    .is_some_and(|n| n < 3.)
                && intro_evidence[2]["source"]["authored_clip_height"]
                    .as_f64()
                    .is_some_and(|n| n > 150.)
                && intro_evidence[4]["source"]["original_site_active"] == true
                && intro_evidence[4]["source"]["site_risk"] == "D"
                && intro_evidence[6]["source"]["active"] == false
                && d(0) == 0
                && d(2) > 180
                && d(2) > d(1)
                && d(3) == 0
                && d(4) > 180
                && d(5) == 0
                && d(6) == 0
                && intro_evidence.iter().all(|v| v["restored"] == true);
            let out = json!({"status":if pass{"pass"}else{"fail"},"lifecycle":["before source trigger","source SetTrigger frame","fully opened source mask","after description activation ends","genuine Site risk","after both source cards close","real local touchdown"],"trials":intro_evidence,"scope":labels});
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-moon-intro-smoke.json"),
                serde_json::to_string_pretty(&out).unwrap(),
            )
            .map_err(msg)?;
            if !pass {
                return Err(format!(
                    "authored source moon introduction not validated: {out}"
                ));
            }
        }
        if self.opt.return_probe {
            if std::env::var("LRE_QA_FULL_EARNED_ROUTE").as_deref()==Ok("1"){
                if std::env::var("LRE_QA_APPARATUS_WALK").as_deref()!=Ok("1")||self.ship.as_ref().unwrap().present_destination().is_none_or(|d|d.serialized_scene!="level4"){return Err("full route requires genuine Experimentation and ordinary walking".into())}
                self.smoke_landed_exit()?;self.smoke_moon_ground()?;self.smoke_factory_outer()?;self.qa_experimentation_board_with_apparatus()?;
                self.drop_actual_campaign_cargo()?;
            }else if std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") {self.qa_apparatus_probe(true)?;for _ in 0..15{self.step()?;}}
            return self.smoke_return_aboard();
        }
        if std::env::var("LRE_QA_APPARATUS_NEAR_ONLY").as_deref()==Ok("1") && std::env::var("LRE_QA_APPARATUS_PROBE").as_deref()==Ok("1"){return self.qa_apparatus_probe(false)}
        let exit_walk = if self.opt.exit_probe {
            self.smoke_landed_exit()?
        } else {
            Value::Null
        };
        let ground = if self.opt.ground_probe {
            self.smoke_moon_ground()?
        } else {
            Value::Null
        };
        let exterior_factory = if self.opt.ground_probe && !self.opt.roundtrip_probe && std::env::var("LRE_QA_FACTORY_APPROACH").as_deref()==Ok("1") {
            self.smoke_factory_outer()?
        } else {Value::Null};
        let cargo = if self.opt.roundtrip_probe {
            self.smoke_delivery_route()?
        } else {
            Value::Null
        };
        let delivery = if self.opt.supply_probe {
            self.smoke_supply_arrival()?
        } else {
            Value::Null
        };
        let s = self.ship.as_ref().unwrap();
        let g = self.gpu.as_ref().unwrap();
        let rep = json!({"status":"pass","native_window":true,"window_visible":false,"actual_swapchain_readback":true,"earned_cargo":cargo,"factory_outer":exterior_factory,"moon_ground":ground,"native_supply_arrival":delivery,"opt_in":"--mission","mission":s.mission_state(),"landed_exit_walk":exit_walk,"shared_door_frame":g.door_evidence,"earned_landed":s.landed_scene(),"credits":s.credits(),"ordered":s.ordered_count(),"source_lever_collider":c["collider_id"],"ray_target":tgt,"aisle_input_evidence":aisle_evidence,"walk_ticks_to_lever":walk_ticks,"simulation_ticks_after_press":frames,"source_hull_motion":self.hull_samples,"gpu_worlds":g.scene_metrics(),"native_presented":g.frames,"evidence":self.audit,"limits":"Actual hidden window, handler-driven keys at 60 simulation ticks/s, not a human playthrough. No supply playback or claiming item collection; source crew launch/landing only."});
        fs::write(
            self.opt.root.join(if self.opt.roundtrip_probe {
                "renderer/private-output/client-delivery-route-smoke.json"
            } else if self.opt.ground_probe {
                "renderer/private-output/client-ground-smoke.json"
            } else if self.opt.supply_probe {
                "renderer/private-output/client-delivery-smoke.json"
            } else if self.opt.exit_probe {
                "renderer/private-output/client-exit-smoke.json"
            } else {
                "renderer/private-output/client-mission-smoke.json"
            }),
            serde_json::to_string_pretty(&rep).unwrap(),
        )
        .map_err(msg)?;
        Ok(())
    }
    fn smoke_gait(&mut self) -> R<()> {
        if std::env::var("LRE_QA_HUD_STAMINA").as_deref()==Ok("1"){return self.smoke_native_stamina_hud();}
        self.lock(true);
        // Follow the same collision-verified aisle from the normal spawn as the terminal route.
        let route:Value=serde_json::from_slice(&fs::read(self.opt.root.join("ship-walk/private-output/walk-report.json")).map_err(msg)?).map_err(msg)?;
        let pt=&route["frames"].as_array().and_then(|v|v.last()).ok_or("no aisle target")?["look"];
        let e=self.ship.as_ref().unwrap().view().eye;
        let aim=[pt[0].as_f64().ok_or("aisle x")? as f32,e[1],pt[2].as_f64().ok_or("aisle z")? as f32];
        self.qa_aim(aim);self.step()?;
        let mut evidence = vec![];
        let mut seen: std::collections::BTreeMap<String,usize> = Default::default();
        for (stage, ticks, walking, sprint) in [("idle", 8, false, false),("walk", 22,true,false),("sprint",54,true,true),("stop",45,false,false),("jump",80,false,false)] {
            self.press(KeyCode::KeyW, walking, false, None)?;
            self.press(KeyCode::ShiftLeft, sprint, false, None)?;
            if stage=="jump" {self.press(KeyCode::Space,true,false,None)?;self.press(KeyCode::Space,false,false,None)?;}
            let mut active_motion=0;
            let mut max_pixels=0usize;
            let mut probe_frames=vec![];
            let eye0=self.ship.as_ref().unwrap().view().eye;
            for k in 0..ticks {
                self.step()?;
                let s=self.ship.as_ref().unwrap();
                if s.gait_observation().0 {active_motion+=1;}
                if s.equipped_flashlight().is_some(){return Err("unexpected inventory in native gait QA".into())}
                let ev=self.gpu.as_ref().unwrap().hand_evidence.clone();
                let state=ev["active_base_state"].as_str().ok_or("no authored base")?;
                *seen.entry(state.to_string()).or_insert(0)+=1;
                if k%10==6 || k+1==ticks {
                    // Exactly the same world pose and animation clock; hide only skin between presents.
                    let mut snaps=vec![];
                    for hide in [false,true,false] {
                        self.gpu.as_mut().unwrap().hide_hand=hide;
                        self.qa("same-player-camera source skin A/B")?;
                        snaps.push(self.gpu.as_ref().unwrap().readback_samples.clone());
                    }
                    if snaps[0]!=snaps[2]{return Err(format!("unfrozen gait A/B opaque frame: {stage}/{k}"))}
                    let changed=snaps[0].iter().zip(&snaps[1]).filter(|(a,b)|a!=b).count();
                    max_pixels=max_pixels.max(changed);
                    if stage=="sprint" && k==16 && std::env::var("LRE_QA_GAIT_FRAME").as_deref()==Ok("1") {
                        if !self.ship.as_ref().unwrap().gait_observation().0 || changed==0 {return Err("requested frame has no accepted motion or visible authored skin".into());}
                        let dest=self.opt.root.join("renderer/private-output/Running-original-empty-gloves.png");
                        if dest.exists(){return Err("refusing to overwrite an existing screenshot".into());}
                        self.gpu.as_mut().unwrap().save_next_png=Some(dest);
                        self.qa("source Sprint on actual moving empty-handed player")?;
                    }
                    probe_frames.push(json!({"k":k,"state":state,"original_clip_ids":ev["base_clips"],"sampled_pixels":snaps[0].len(),"arm_only_samples":changed}));
                }
            }
            evidence.push(json!({"input":stage,"ticks":ticks,"moving_contact_ticks":active_motion,"max_visible_arm_samples":max_pixels,"first_eye":eye0,"last_eye":self.ship.as_ref().unwrap().view().eye,"probes":probe_frames,"physical":self.ship.as_ref().unwrap().gait_observation()}));
        }
        let pass=["Base Layer.Idle1","Base Layer.Walk","Base Layer.Sprint","Base Layer.Jump","Base Layer.JumpLand"].iter().all(|n| seen.contains_key(*n)) &&
            evidence[2]["moving_contact_ticks"].as_u64().unwrap_or(0)>0 && evidence[2]["max_visible_arm_samples"].as_u64().unwrap_or(0)>0;
        let result=json!({"passed":pass,"no_inventory":true,"window_visible":false,"actual_source_camera":true,"states":seen,"stages":evidence,"media":self.media.report(),"scope":"Real local keyboard handler and hidden client; samples are restored A/B GPU frame probes, not a Unity parity comparison."});
        fs::write(self.opt.root.join("renderer/private-output/native-gait-empty-hands.json"),serde_json::to_vec_pretty(&result).unwrap()).map_err(msg)?;
        if !pass{return Err(format!("empty-handed original movement or visible Sprint not proven; states: {seen:?}"))}
        Ok(())
    }
    fn smoke(&mut self) -> R<()> {
        self.start_campaign_cargo_route_qa()?;
        if std::env::var_os("LRE_QA_SCAN").is_some(){return self.scanner_smoke()}
        if self.opt.gait_probe {return self.smoke_gait();}
        if self.opt.crt_probe && self.opt.mission && std::env::var("LRE_LOCAL_ORBIT_FRAME").as_deref()==Ok("1"){
            let at=self.gpu.as_ref().unwrap().orbital_aim().ok_or("missing v81 orbit monitor")?;
            self.lock(true); self.qa_aim(at); self.step()?;
            self.gpu.as_mut().unwrap().save_next_png=Some(self.opt.root.join("renderer/private-output/Orbit-Ship-current.png"));
            self.qa("source-orbit-on-ship-screen")?;
            let a=self.gpu.as_ref().unwrap().orbital_receipt();
            fs::write(self.opt.root.join("renderer/private-output/orbit-display-smoke.json"),serde_json::to_string_pretty(&a).unwrap()).map_err(msg)?;
            if a["level_ref"]!="sharedassets3.assets:34521" || a["lit_texels"].as_u64().unwrap_or(0)<100 || a["glyphs"].as_u64().unwrap_or(0)<30 {return Err(format!("invalid real orbital page {a}"))}
            return Ok(())
        }
        if self.opt.crt_probe {
            let at = self
                .gpu
                .as_ref()
                .unwrap()
                .crt_aim()
                .ok_or("no source screen center")?;
            self.lock(true);
            self.qa_aim(at);
            for _ in 0..27 {
                self.step()?;
            }
            let v = self.ship.as_ref().unwrap().view();
            let ui = self.ui();
            let out = self
                .gpu
                .as_mut()
                .unwrap()
                .verify_crt(v.eye, v.look, v.fov, &ui)?;
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-ship-crt-smoke.json"),
                serde_json::to_string_pretty(&out).unwrap(),
            )
            .map_err(msg)?;
            if out["status"] != "pass" {
                return Err(format!("original internal CRT test did not pass: {out}"));
            }
            return Ok(());
        }
        if self.opt.sponge_probe {
            self.lock(true);
            // Real input/camera Turn in place toward original terminal/ship aisle. No observer camera.
            let v = self.ship.as_ref().unwrap().view();
            let dir = Vec3::from_array(v.look) - Vec3::from_array(v.eye);
            let d = Vec3::new(1.0, 0.0, 0.0);
            let yaw = (d.x.atan2(d.z) - dir.x.atan2(dir.z)).to_degrees();
            let pitch = (-0.05f32.asin() - dir.normalize().y.asin()).to_degrees();
            self.motion = [yaw, pitch];
            self.step()?;
            for _ in 0..8 {
                self.step()?;
            }
            let v = self.ship.as_ref().unwrap().view();
            let ui = self.ui();
            let out = self
                .gpu
                .as_mut()
                .unwrap()
                .verify_sponge(v.eye, v.look, v.fov, &ui)?;
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-sponge-smoke.json"),
                serde_json::to_string_pretty(&out).unwrap(),
            )
            .map_err(msg)?;
            if out["status"] != "pass" {
                return Err("source shader contribution not verified".into());
            }
            if std::env::var("LRE_LOCAL_SPONGE_FRAME").as_deref() == Ok("1") {
                use std::time::{SystemTime, UNIX_EPOCH};
                let stamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(msg)?
                    .as_millis();
                let p = self.opt.root.join(format!(
                    "renderer/private-output/Ship-ReadColor-{stamp}.png"
                ));
                self.gpu.as_mut().unwrap().save_next_png = Some(p);
                self.qa("source ReadColor visor actual gameplay view")?;
            }
            return Ok(());
        }
        if self.opt.visor_probe {
            let ui = self.ui();
            let v = self.ship.as_ref().unwrap().view();
            let result = self
                .gpu
                .as_mut()
                .unwrap()
                .verify_source_visor(v.eye, v.look, v.fov, &ui)?;
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-visor-smoke.json"),
                serde_json::to_string_pretty(&result).unwrap(),
            )
            .map_err(msg)?;
            if self.opt.use_hud {
                let h = self
                    .gpu
                    .as_mut()
                    .unwrap()
                    .verify_source_hud(v.eye, v.look, v.fov, &ui)?;
                let dest = self.opt.root.join(format!(
                    "renderer/private-output/client-hud-{}x{}.json",
                    self.opt.width, self.opt.height
                ));
                fs::write(dest, serde_json::to_string_pretty(&h).unwrap()).map_err(msg)?;
                if h["status"] != "pass" {
                    return Err("source HUD didn't prove actual pixels".into());
                }
            }
            if self.opt.pixel_preset.is_some() && !self.opt.use_sponge {
                let h = self
                    .gpu
                    .as_mut()
                    .unwrap()
                    .verify_player_screen(v.eye, v.look, v.fov, &ui)?;
                let dest = self.opt.root.join(format!(
                    "renderer/private-output/client-playerscreen-{}-{}x{}.json",
                    self.opt.pixel_preset.unwrap(),
                    self.opt.width,
                    self.opt.height
                ));
                fs::write(dest, serde_json::to_string_pretty(&h).unwrap()).map_err(msg)?;
                if h["status"] != "pass" {
                    return Err("source PlayerScreen contribution was not verified".into());
                }
            }
            if self.opt.use_hud
                && result["status"] == "pass"
                && std::env::var("LRE_LOCAL_VISOR_FRAME").as_deref() == Ok("1")
            {
                self.lock(true);
                self.gpu.as_mut().unwrap().save_next_png = Some(
                    self.opt
                        .root
                        .join("renderer/private-output/Ship-Visor-HUD-current.png"),
                );
                self.qa("source-visor-hud-live-game-frame")?;
            }
            return if result["status"] == "pass" {
                Ok(())
            } else {
                Err("source visor did not establish peripheral geometry, glass, clear view; see visor report".into())
            };
        }
        if self.opt.arm_probe {
            let ui = self.ui();
            let result = self
                .gpu
                .as_mut()
                .unwrap()
                .verify_authored_arm_skin(&self.opt.root, &ui)?;
            fs::write(
                self.opt
                    .root
                    .join("renderer/private-output/client-arm-skin-smoke.json"),
                serde_json::to_string_pretty(&result).unwrap(),
            )
            .map_err(msg)?;
            return if result["status"] == "pass" {
                Ok(())
            } else {
                Err("no visible authored weighted arm skin".into())
            };
        }
        if self.opt.shadow_probe {
            let ui = self.ui();
            let v = self.ship.as_ref().unwrap().view();
            let g = self.gpu.as_mut().unwrap();
            let mut probes = Vec::new();
            for (p, t) in [
                (v.eye, v.look),
                ([5.5, 2.1, -13.95], [0.2, 0.9, -14.5]),
                ([-2.8, 2.3, -13.25], [3.3, 1.05, -15.1]),
                ([2.9, 1.5, -12.5], [1., 0.38, -15.6]),
            ] {
                let j = g.test_shadow_receiver(p, t, v.fov, &ui)?;
                let good = j["lit_pixels_darkened"].as_u64().unwrap_or(0) > 40
                    && j["lit_pixels_brightened"] == 0
                    && !j["physical_occluder_isolated"].is_null();
                probes.push(j);
                if good {
                    break;
                }
            }
            let pass = probes.iter().any(|j| {
                j["lit_pixels_darkened"].as_u64().unwrap_or(0) > 40
                    && j["lit_pixels_brightened"] == 0
                    && !j["physical_occluder_isolated"].is_null()
            });
            fs::write(self.opt.root.join("renderer/private-output/client-shadow-smoke.json"),serde_json::to_string_pretty(&json!({"status":if pass{"pass"}else{"fail"},"adapter":g.info,"hidden_native":true,"target_size":[g.config.width,g.config.height],"probes":probes})).unwrap()).map_err(msg)?;
            return if pass {
                Ok(())
            } else {
                Err(
                    "no distinguishable cast shadow on another source surface; see shadow report"
                        .into(),
                )
            };
        }
        let f: Value = serde_json::from_slice(
            &fs::read(
                self.opt
                    .root
                    .join("ship-walk/private-output/walk-report.json"),
            )
            .map_err(msg)?,
        )
        .map_err(msg)?;
        let goal = &f["frames"]
            .as_array()
            .and_then(|a| a.last())
            .ok_or("no genuine keyboard target")?["look"];
        let get = |j: usize| {
            goal[j]
                .as_f64()
                .map(|n| n as f32)
                .ok_or("missing source target")
        };
        let aim = [get(0)?, get(1)?, get(2)?];
        self.qa("spawn")?;
        let mut light_control = serde_json::Value::Null;
        if self.opt.source_lights {
            let expected = self.gpu.as_ref().unwrap().readback_samples.clone();
            self.gpu.as_ref().unwrap().qa_source_light_switch(false)?;
            self.qa("same-pose-direct-lights-disabled")?;
            let off = &self.gpu.as_ref().unwrap().readback_samples;
            if expected.len() != off.len() || expected.is_empty() {
                return Err("invalid control readback".into());
            }
            let changed = expected.iter().zip(off).filter(|(a, b)| a != b).count();
            let brighter = expected
                .iter()
                .zip(off)
                .filter(|(a, b)| {
                    a.iter().map(|x| *x as i32).sum::<i32>()
                        > b.iter().map(|x| *x as i32).sum::<i32>()
                })
                .count();
            if changed < expected.len() / 100 || brighter < changed / 2 {
                return Err(format!("light control ineffective: {changed}/{brighter}"));
            }
            self.gpu.as_ref().unwrap().qa_source_light_switch(true)?;
            self.qa("same-pose-restored")?;
            if self.gpu.as_ref().unwrap().readback_samples != expected {
                return Err("same-pose light restore differs".into());
            }
            let mut keys = Vec::new();
            for (time, expected_off) in [(0.0, 6), (0.034, 0), (0.051, 1), (0.068, 0)] {
                let dark = self.gpu.as_mut().unwrap().source_clip_at(time)?;
                if dark.len() != expected_off {
                    return Err(format!(
                        "unexpected original light curve value at {time}: {dark:?}"
                    ));
                }
                self.qa(&format!("source-switch-{time:.3}s"))?;
                let frame = &self.gpu.as_ref().unwrap().readback_samples;
                let delta = frame.iter().zip(&expected).filter(|(p, q)| p != q).count();
                if (expected_off == 0 && delta != 0) || (expected_off == 6 && delta == 0) {
                    return Err("authored light clip's off/on reference-frame mismatch".into());
                }
                keys.push(json!({"time_s":time,"dark_source_ids":dark,"same_pose_samples_different_from_initial":delta}));
            }
            light_control = json!({"original_switch_key_probes":keys,"quarter_resolution_samples":expected.len(),"changed_by_source_light":changed,"brighter_with_lamps":brighter,"restored_byte_identical":true});
        }
        let origin = self.ship.as_ref().unwrap().view().eye;
        if self.interact()? {
            return Err("terminal wrongly reachable at spawn".into());
        }
        for _ in 0..12 {
            self.step()?
        }
        self.press(KeyCode::KeyW, true, false, None)?;
        for _ in 0..155 {
            let v = self.ship.as_ref().unwrap().view();
            let ya = to(&v.eye, &v.look);
            let desired = to(&v.eye, &aim);
            let dy = (desired.0 - ya.0 + 180.).rem_euclid(360.) - 180.;
            self.motion = [dy, desired.1 - ya.1];
            self.step()?;
            if self.ship.as_ref().unwrap().view().can_use_terminal {
                break;
            }
        }
        self.press(KeyCode::KeyW, false, false, None)?;
        let v = self.ship.as_ref().unwrap().view();
        if !v.can_use_terminal {
            return Err("native input did not reach source terminal ray".into());
        }
        self.qa("reachable")?;
        self.press(KeyCode::KeyE, true, false, None)?;
        if !self
            .ship
            .as_ref()
            .unwrap()
            .terminal_text()
            .contains("favorite animal")
        {
            return Err("missing original onboarding".into());
        }
        self.qa("terminal-first")?;
        self.check_monitor_pixels()?;
        if self.opt.smoke && std::env::var("LRE_QA_SMART").as_deref()==Ok("1"){
            return self.smart_smoke();
        }
        let company_qa=self.opt.mission && self.opt.smoke && std::env::var("LRE_QA_GORDION").as_deref()==Ok("1");
        let extra=std::env::var("LRE_QA_MESH_MOON").unwrap_or_default();
        let march_qa=self.opt.mission && self.opt.smoke && (std::env::var("LRE_QA_MARCH").as_deref()==Ok("1") || matches!(extra.as_str(),"assurance"|"offense"|"vow"|"adamance"));
        let pro=self.pro_smoke();let commands:&[&str]=if company_qa || march_qa || std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") || std::env::var("LRE_QA_SWITCH_MARCH").as_deref()==Ok("1") {&["otter","Navigator","help","store"]} else if pro {&["otter","Navigator","help","store","buy pro flashlight 2","confirm"]} else {
            &["otter","Navigator","help","store","buy flashlight 2","confirm"]};
        for &cmd in commands {
            for ch in cmd.chars() {
                self.press(KeyCode::KeyQ, true, false, Some(&ch.to_string()))?
            }
            self.press(KeyCode::Enter, true, false, Some("\r"))?;
            if cmd == "store" {
                if !self
                    .ship
                    .as_ref()
                    .unwrap()
                    .terminal_text()
                    .contains("Flashlight")
                {
                    return Err("store view missing original item".into());
                }
                self.qa("terminal-store")?
            }
        }
        if self.opt.terminal_audio_probe {
            // Exercise the same physical-key handler; do not inject IDs or write the credit balance.
            // Six standard flashlights cost more than the remaining 30 credits.
            // The order itself selects CannotAfford. An extra "confirm" is a different
            // rejected transaction, not a retransmission of that node.
            for _ in 0..30 { self.step()?; }
            for cmd in ["buy flashlight 6"] {
                for c in cmd.chars() {
                    self.press(KeyCode::KeyQ, true, false, Some(&c.to_string()))?;
                }
                self.press(KeyCode::Enter, true, false, Some("\r"))?;
            }
            for _ in 0..30 { self.step()?; }
        }
        self.qa("terminal-confirm")?;
        if self.ship.as_ref().unwrap().credits() != (if company_qa || march_qa || std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") || std::env::var("LRE_QA_SWITCH_MARCH").as_deref()==Ok("1") {60}else if pro{4}else{30})
            || self.ship.as_ref().unwrap().ordered_count() != (if company_qa || march_qa || std::env::var("LRE_QA_GORDION_REAL_APPARATUS").as_deref()==Ok("1") || std::env::var("LRE_QA_SWITCH_MARCH").as_deref()==Ok("1") {0}else{2})
        {
            return Err("checkout mismatch in live window".into());
        }
        if self.opt.mission {
            let ride:&[&str]=match extra.as_str(){
                "offense"=>&["route offense","confirm"],
                "vow"=>&["route vow","confirm"],"adamance"=>&["route adamance","confirm"],
                "assurance"=>&["moons"], // current startup orbit; pull the lever, no new purchase or fake travel
                _ if march_qa=>&["route march","confirm"],_ if company_qa=>&["route company","confirm"],_=>&["route experimentation","confirm"]};
            for &cmd in ride {
                for ch in cmd.chars() {
                    self.press(KeyCode::KeyQ, true, false, Some(&ch.to_string()))?
                }
                self.press(KeyCode::Enter, true, false, Some("\r"))?
            }
            self.qa(if extra=="assurance"{"actual-current-orbit-selected"}else{"original-route-confirmed"})?;
        }
        self.press(KeyCode::Escape, true, false, None)?;
        if self.ship.as_ref().unwrap().view().terminal_open {
            return Err("Esc did not leave terminal".into());
        }
        self.qa("returned-to-ship")?;
        if self.opt.mission {
            return self.smoke_mission_after_route();
        }
        let g = self.gpu.as_ref().unwrap();
        let report = json!({"status":"pass","native_window":true,"source_light_rig":g.rig_report,"source_light_same_pose_control":light_control,"window_visible":false,"actual_swapchain_readback":true,"source_scene":"level3","source_instances":g.source_instance_count,"triangles":g.total_triangles,"gpu":g.info,"font":g.overlay.font_label,"resolution":[g.config.width,g.config.height],"distance":Vec3::from_array(origin).distance(Vec3::from_array(v.eye)),"credits":30,"ordered_flashlights":2,"original_terminal_onboarding_and_store":true,"window_frames_presented":g.frames,"overlay_rasters":g.overlay.cpu_updates,"evidence":self.audit,"limits":"Hidden native Windows window + input handler smoke. Not OS keyboard injection or human legibility test; no original game touched. Bounded static ship; no multiplayer/monsters/full game."});
        fs::write(
            self.opt.root.join(if self.opt.source_lights {
                "renderer/private-output/client-source-lights-smoke.json"
            } else {
                "renderer/private-output/client-smoke.json"
            }),
            serde_json::to_string_pretty(&report).unwrap(),
        )
        .map_err(msg)?;
        Ok(())
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        if let Err(e) = self.init(el) {
            self.fail(el, e);
            return;
        }
        if self.opt.smoke {
            if self.menu_open && CpuProfile::qa_ordinary(&self.cpu_profile){for _ in 0..12 {if let Err(e)=self.render(false){self.fail(el,e);return;}}}
            if let Err(e) = if self.opt.crew_probe { self.crew_smoke() } else if self.opt.menu_probe { self.menu_smoke(el) } else if self.opt.gait_probe && std::env::var("LRE_QA_CROUCH").as_deref()==Ok("1"){self.crouch_smoke()} else if self.opt.door_probe {
                self.door_probe()
            } else if self.opt.scene_probe {
                self.scene_probe()
            } else {
                self.smoke()
            } {
                self.fail(el, e)
            } else {
                el.exit()
            }
        } else if let Some(w) = &self.win {
            w.request_redraw()
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        if self.ship.is_none() || self.opt.smoke {
            return;
        }
        let menu_redraw=!matches!(&ev,WindowEvent::RedrawRequested);
        let result = (|| -> R<()> {
            match ev {
                WindowEvent::CloseRequested => {
                    self.lock(false);
                    el.exit()
                }
                WindowEvent::Focused(f) => {
                    self.focused = f;
                    if !f {
                        self.lock(false);
                        self.keys.clear();if self.crew.is_some(){self.motion=[0.;2];self.crew_jump=false}if let Some(m)=&mut self.front{m.end_drag();}
                    }
                }
                WindowEvent::CursorMoved{position,..} if self.menu_open=>{self.cursor=(position.x,position.y);if let Some(m)=&mut self.front{if !m.drag_to(position.x)?{m.hover(position.x,position.y);}}}
                WindowEvent::MouseInput{state:ElementState::Pressed,button,..} if self.menu_open=>{if button==MouseButton::Left||button==MouseButton::Right{self.menu_click(el,if button==MouseButton::Right{-1}else{1})?;}}
                WindowEvent::MouseInput{state:ElementState::Released,button:MouseButton::Left,..} if self.menu_open=>{if let Some(m)=&mut self.front{m.end_drag();}}
                WindowEvent::MouseWheel{..} if self.menu_open=>{},
                WindowEvent::CursorMoved{position,..} if self.ship.as_ref().is_some_and(|s|s.view().terminal_open)=>{
                    self.cursor=(position.x,position.y);
                }
                WindowEvent::Resized(sz) => {
                    if let Some(m)=&mut self.front{m.resize([sz.width,sz.height])?}
                    if let Some(g) = self.gpu.as_mut() {
                        g.resize(sz.width, sz.height)
                    }
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button: MouseButton::Left,
                    ..
                } => {
                    self.primary_click()?;
                }
                WindowEvent::MouseInput {state:ElementState::Pressed,button:MouseButton::Right,..}=>{
                    self.secondary_click()?;
                }
                WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
                WindowEvent::KeyboardInput { event, .. } => {
                    if let PhysicalKey::Code(k) = event.physical_key {
                        if event.state==ElementState::Pressed && !event.repeat && self.menu_key(el,k)? {return Ok(());}if self.menu_open{return Ok(())}
                        self.press(
                            k,
                            event.state == ElementState::Pressed,
                            event.repeat,
                            event.text.as_deref(),
                        )?
                    }
                }
                WindowEvent::RedrawRequested => {
                    let now = Instant::now();
                    let dt = (now - self.last).as_secs_f64().min(0.10);
                    self.last = now;
                    self.carry += dt;
                    while self.carry >= 1. / 60. {
                        if (self.focused || self.crew.is_some()) && !self.menu_open {
                            self.step()?
                        }
                        self.carry -= 1. / 60.
                    }
                    self.render(false)?;
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.fail(el, e)
        }else if self.menu_open&&menu_redraw{if let Some(w)=&self.win{w.request_redraw();}}
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, ev: DeviceEvent) {
        if self.locked && self.focused {
            if let DeviceEvent::MouseMotion { delta } = ev {
                let step=self.front.as_ref().map_or([(delta.0*0.10)as f32,(-delta.1*0.10)as f32],|m|m.profile.look(delta.0,delta.1));self.motion[0]+=step[0];self.motion[1]+=step[1];
            }
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.opt.smoke || self.win.is_none() {
            return;
        }
        if self.menu_open {
            let now=Instant::now();
            let audio_next=self.media.menu_audio_wake(now);
            if self.front.as_ref().is_some_and(|m|m.view.confirm_seconds.is_some()) {
                let now=Instant::now();
                let before=self.front.as_ref().unwrap().view.confirm_seconds;
                if let Err(e)=self.tick_preview(now) {self.fail(el,e);return;}
                if self.front.as_ref().unwrap().view.confirm_seconds!=before {
                    self.win.as_ref().unwrap().request_redraw();
                }
                let preview_next=now+Duration::from_millis(200);
                el.set_control_flow(ControlFlow::WaitUntil(audio_next.map_or(preview_next,|a|a.min(preview_next))));
            } else {el.set_control_flow(audio_next.map_or(ControlFlow::Wait,ControlFlow::WaitUntil));}
            return;
        }
        let dt = if self.focused {
            self.front.as_ref().map_or_else(|| Duration::from_secs_f64(1. / 60.), |m|m.profile.frame_interval())
        } else {
            Duration::from_millis(150)
        };
        let next = self.last + dt;
        if Instant::now() >= next {
            self.win.as_ref().unwrap().request_redraw();
            el.set_control_flow(ControlFlow::Wait)
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(next))
        }
    }
}
pub fn run() -> R<()> {
    let o = Opt::load()?;
    let root = o.root.clone();
    let smoke = o.smoke;
    let mut app = App::new(o);
    let el = EventLoop::new().map_err(msg)?;
    let run = el.run_app(&mut app).map_err(msg);
    if smoke {
        eprintln!("LRE_MEDIA {}", app.media.report());
    }
    let result = if let Some(e) = app.error { Err(e) } else { run };
    if let Some(p)=app.cpu_profile.as_ref(){match p.write(&root,smoke,result.is_ok(),result.as_ref().err().map(String::as_str)){Ok(path)=>eprintln!("LRE_CPU_PROFILE {}",path.display()),Err(e)=>eprintln!("LRE_CPU_PROFILE_WRITE_ERROR {e}")}}
    if let Err(e) = &result {
        let path = root.join(if smoke {
            "renderer/private-output/client-smoke-error.txt"
        } else {
            "renderer/private-output/client-start-error.txt"
        });
        let _ = fs::write(path, e);
    }
    result
}
