use super::*;
#[path = "native_front_qa.rs"]
mod qa;
use lre_original_menu::native::{Front, Outcome, Page, Profile};
const PHYSICAL: [KeyCode; lre_original_menu::native::PHYSICAL_KEYS.len()] = {
    use KeyCode::*;
    [
        KeyW,
        KeyA,
        KeyS,
        KeyD,
        ShiftLeft,
        ShiftRight,
        ControlLeft,
        ControlRight,
        Space,
        KeyE,
        KeyF,
        KeyG,
        Tab,
        KeyB,
        KeyC,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyT,
        KeyU,
        KeyV,
        KeyX,
        KeyY,
        KeyZ,
        Digit0,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
    ]
};
fn physical_index(key: KeyCode) -> Option<u8> {
    PHYSICAL.iter().position(|&k| k == key).map(|i| i as u8)
}
impl App {
    pub(super) fn input_key(&self,k:KeyCode,terminal_open:bool)->Option<KeyCode>{
        if terminal_open {Some(k)} else {self.gameplay_key(k)}
    }
    pub(super) fn gameplay_key(&self, k: KeyCode) -> Option<KeyCode> {
        let Some(m) = &self.front else { return Some(k) };
        let Some(index) = physical_index(k) else {
            return Some(k);
        };
        m.profile
            .keys
            .iter()
            .position(|&id| id == index)
            .map(|i| PHYSICAL[i])
            .or_else(|| matches!(k, KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4).then_some(k))
    }
    pub(super) fn setup_front(&mut self) -> R<()> {
        if !self.opt.main_menu {
            return Ok(());
        }
        let def = Profile::initial([self.opt.width, self.opt.height]);
        let mut path = self.settings_path();
        // Never upgrade the stable launcher's profile in place.
        if !self.opt.menu_probe && !path.try_exists().map_err(msg)? {
            path = self.opt.root.join("user-settings/native-menu-v2.json");
            if !path.try_exists().map_err(msg)? {
                path = self.opt.root.join("user-settings/native-menu-v1.json");
            }
        }
        let (profile, warning) = match Profile::load(&path, def.clone()) {
            Ok(p) => (p, None),
            Err(e) => (
                def,
                Some(format!("Unreadable settings; defaults active: {e}")),
            ),
        };
        self.opt.width = profile.window[0];
        self.opt.height = profile.window[1];
        self.media.master_gain = profile.volume_linear();
        self.media.set_intro_announcer(profile.intro_announcer);
        let mut m = Front::load(&self.opt.root, profile.window, profile)?;
        if let Some(w) = warning {
            m.view.status = w;
        }
        self.menu_open = true;
        self.front = Some(m);
        self.media.set_main_menu(true);
        Ok(())
    }
    fn settings_path(&self) -> PathBuf {
        if self.opt.menu_probe {
            self.opt
                .root
                .join("target")
                .join(format!("qa-live-menu-{}/settings.json", std::process::id()))
        } else {
            self.opt.root.join("user-settings/native-menu-v3.json")
        }
    }
    pub(super) fn menu_apply(&mut self, write: bool) -> R<()> {
        let p = self.front.as_ref().ok_or("Missing menu")?.draft.clone();
        let g = self.gpu.as_mut().ok_or("Missing native surface")?;
        g.menu_picture(&p)?;
        self.media.master_gain = p.volume_linear();
        self.media.set_intro_announcer(p.intro_announcer);
        let win = self.win.as_ref().ok_or("Missing native window")?;
        if !self.opt.smoke {
            if p.borderless {
                win.set_fullscreen(Some(winit::window::Fullscreen::Borderless(
                    win.current_monitor(),
                )))
            } else {
                if win.fullscreen().is_some() {
                    win.set_fullscreen(None)
                }
                let sz = PhysicalSize::new(p.window[0], p.window[1]);
                if win.inner_size() != sz {
                    let _ = win.request_inner_size(sz);
                }
            }
        } else if !p.borderless {
            let sz = PhysicalSize::new(p.window[0], p.window[1]);
            if win.inner_size() != sz {
                let _ = win.request_inner_size(sz);
            }
            let sz = win.inner_size();
            g.resize(sz.width, sz.height);
            if let Some(m) = self.front.as_mut() {
                m.resize([sz.width, sz.height])?;
            }
        }
        if write && self.front.as_ref().unwrap().needs_confirmation() {
            return self.front.as_mut().unwrap().begin_preview(Instant::now());
        }
        self.commit_profile(write)
    }
    fn commit_profile(&mut self, write: bool) -> R<()> {
        self.front.as_mut().unwrap().applied()?;
        let p = &self.front.as_ref().unwrap().profile;
        if write {
            let result = p.save(&self.settings_path());
            self.front.as_mut().unwrap().view.status = match result {
                Ok(()) => "Настройки сохранены".into(),
                Err(e) => format!("Applied for this session; could not save: {e}"),
            };
        }
        Ok(())
    }
    fn finish_preview(&mut self, keep: bool) -> R<()> {
        let win = self.win.as_ref().ok_or("Missing preview window")?;
        let menu = self.front.as_mut().ok_or("Missing menu")?;
        let p = &menu.draft;
        let matches = if p.borderless {
            win.fullscreen().is_some()
        } else {
            win.fullscreen().is_none()
                && win.inner_size() == PhysicalSize::new(p.window[0], p.window[1])
        };
        let accepted = keep && matches && !menu.preview_expired(Instant::now());
        menu.end_preview(accepted)?;
        if accepted {
            self.commit_profile(true)
        } else {
            self.menu_apply(false)?;
            self.front.as_mut().unwrap().view.status = "Прежние настройки восстановлены".into();
            Ok(())
        }
    }
    pub(super) fn tick_preview(&mut self, now: Instant) -> R<()> {
        if self.front.as_mut().is_some_and(|m| m.preview_expired(now)) {
            self.finish_preview(false)?;
        }
        Ok(())
    }
    fn menu_outcome(&mut self, el: &ActiveEventLoop, result: Outcome) -> R<()> {
        match result {
            Outcome::None => {}
            Outcome::Apply => self.menu_apply(true)?,
            Outcome::Keep => self.finish_preview(true)?,
            Outcome::Restore => self.finish_preview(false)?,
            Outcome::Play => {
                if self.opt.mission&&self.opt.use_return&& (!self.opt.smoke || self.campaign_qa()) && !self.front.as_ref().unwrap().view.in_game {
                    self.campaign_menu()?;return Ok(())
                }
                self.enter_play()?;
            }
            Outcome::CampaignChoice{slot,resume}=>{
                let label=format!("campaign-{slot}");
                match self.ship.as_mut().unwrap().choose_campaign(&label,resume){
                    Ok(())=>self.enter_play()?,
                    Err(e)=>{
                        self.campaign_menu()?;
                        self.front.as_mut().unwrap().view.status=format!("Cannot open slot: {e}");
                    }
                }
            }
            Outcome::Quit => {
                self.media.set_main_menu(false);
                self.lock(false);
                el.exit();
            }
        }
        Ok(())
    }
    fn enter_play(&mut self)->R<()>{
                self.media.set_main_menu(false);
                self.menu_open = false;
                self.front.as_mut().unwrap().home(true)?;
                self.carry = 0.;
                self.last = Instant::now();
                self.lock(true);
                Ok(())
    }
    fn campaign_qa(&self)->bool{
        self.opt.menu_probe && std::env::var("LRE_QA_CAMPAIGNS").as_deref()==Ok("1")
        && self.opt.root.file_name().is_some_and(|n|n.to_string_lossy().starts_with("qa-campaign-"))
    }
    fn campaign_menu(&mut self)->R<()>{
        let ru=self.front.as_ref().unwrap().profile.is_russian();
        let rows=(1..=3).map(|id|{
            match LiveShip::campaign_slot_summary(&self.opt.root,&format!("campaign-{id}")){
                Ok(None)=>(format!("{} {id}  //  {}",if ru{"СЛОТ"}else{"SLOT"},if ru{"НОВАЯ ИГРА"}else{"NEW GAME"}),Some(false)),
                Ok(Some((cred,quota,days)))=>(format!("{} {id}  //  {}  |  ${cred}  /  ${quota}  /  {days}d",if ru{"СЛОТ"}else{"SLOT"},if ru{"ПРОДОЛЖИТЬ"}else{"CONTINUE"}),Some(true)),
                Err(_)=>(format!("{} {id}  //  {}",if ru{"СЛОТ"}else{"SLOT"},if ru{"НЕ ПОДДЕРЖИВАЕТСЯ"}else{"UNAVAILABLE"}),None)
            }
        }).collect::<Vec<_>>();
        self.front.as_mut().unwrap().campaigns(rows)
    }
    pub(super) fn menu_key(&mut self, el: &ActiveEventLoop, k: KeyCode) -> R<bool> {
        if self.front.is_none() {
            return Ok(false);
        }
        if !self.menu_open {
            let term = self.ship.as_ref().is_some_and(|s| s.view().terminal_open);
            if k != KeyCode::Escape || term {
                return Ok(false);
            }
            self.lock(false);
            self.menu_open = true;
            let m = self.front.as_mut().unwrap();
            m.home(true)?;
            return Ok(true);
        }
        let m = self.front.as_mut().unwrap();
        use KeyCode::*;
        if m.view.capturing.is_some() {
            if k == Escape {
                m.capture_key(None)?;
            } else if let Some(id) = physical_index(k) {
                m.capture_key(Some(id))?;
            }
            return Ok(true);
        }
        let out = match k {
            Escape if m.view.binding_page => {
                m.close_bindings()?;
                Outcome::None
            }
            ArrowLeft | ArrowRight if m.view.binding_page => {
                if m.view.focus < 14 {
                    m.view.focus = (m.view.focus + 7) % 14;
                }
                Outcome::None
            }
            Escape if m.view.confirm_seconds.is_some() => Outcome::Restore,
            ArrowLeft | ArrowRight if m.view.confirm_seconds.is_some() => {
                m.focus_step(1);
                Outcome::None
            }
            Escape if matches!(m.view.page,Page::Settings|Page::Campaign) => {
                m.home(m.view.in_game)?;
                Outcome::None
            }
            Escape if m.view.in_game => Outcome::Play,
            ArrowUp => {
                m.focus_step(-1);
                Outcome::None
            }
            ArrowDown | Tab => {
                m.focus_step(1);
                Outcome::None
            }
            ArrowLeft | ArrowRight
                if m.view.page == Page::Settings
                    && !matches!(
                        m.view.rows[m.view.focus].id,
                        lre_original_menu::native::Action::Apply
                            | lre_original_menu::native::Action::Back
                    ) =>
            {
                m.activate(if k == ArrowRight { 1 } else { -1 })?
            }
            Enter | Space => m.activate(1)?,
            _ => Outcome::None,
        };
        self.menu_outcome(el, out)?;
        Ok(true)
    }
    pub(super) fn menu_click(&mut self, el: &ActiveEventLoop, d: i32) -> R<()> {
        let m = self.front.as_mut().ok_or("Missing menu")?;
        if m.view.capturing.is_some() {
            return m.capture_key(None);
        }
        if d < 0 && m.view.confirm_seconds.is_some() {
            return self.menu_outcome(el, Outcome::Restore);
        }
        let o = m.click(self.cursor.0, self.cursor.1, d)?;
        self.menu_outcome(el, o)?;
        Ok(())
    }
}
