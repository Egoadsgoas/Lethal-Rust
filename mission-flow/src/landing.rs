#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrewShip {
    pub in_ship_phase: bool,
    pub travelling: bool,
    pub loading: bool,
    pub landed: bool,
    pub leaving: bool,
    pub left_automatically: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lever {
    pub single_player_enabled: bool,
    pub pulled: bool,
    pub trigger_interactable: bool,
    pub update_interval: f32,
    pub has_displayed_time_warning: bool,
    pub ready_to_push: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartInput {
    pub scene_count: i32,
    pub dungeon_generating: bool,
    /// The original `connectedPlayersAmount` excludes one local player.
    pub connected_other_players: i32,
    pub fully_loaded_players: i32,
    pub is_server: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartCommand {
    Ignore,
    BeginLocally,
    RequestHost,
    CancelPendingPlayers,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeverAnimation {
    None,
    PullStart,
    PushLeave,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeginLanding {
    /// Actual selected level asset's scene name, not a loaded scene.
    pub requested_additive_scene: String,
    pub request_lobby_exit: bool,
    pub reset_loaded_players_notice: bool,
    pub request_planet_land_animation: bool,
}
impl Lever {
    /// StartMatchLever.LeverAnimation decision, not a whole interaction or animator graph.
    pub fn preview_animation(
        &mut self,
        ship: CrewShip,
        player_dead: bool,
        scene_count: i32,
        connected_other_players: i32,
    ) -> LeverAnimation {
        if player_dead
            || ship.travelling
            || (ship.in_ship_phase
                && connected_other_players.wrapping_add(1) <= 1
                && !self.single_player_enabled)
            || ship.loading
            || (scene_count > 1 && ship.in_ship_phase)
        {
            return LeverAnimation::None;
        }
        let (pulled, outcome) = if ship.landed {
            (false, LeverAnimation::PushLeave)
        } else if ship.in_ship_phase {
            (true, LeverAnimation::PullStart)
        } else {
            return LeverAnimation::None;
        };
        self.pulled = pulled;
        self.trigger_interactable = false;
        outcome
    }
    /// StartMatchLever.StartGame is the original post-lever animation callback.
    /// No account, authentication, lobby connection or platform code is called here.
    pub fn start_game(&mut self, ship: CrewShip, input: StartInput) -> StartCommand {
        let players = input.connected_other_players.wrapping_add(1);
        if ship.travelling
            || !ship.in_ship_phase
            || ship.loading
            || input.scene_count > 1
            || input.dungeon_generating
            || (players <= 1 && !self.single_player_enabled)
        {
            return StartCommand::Ignore;
        }
        if input.fully_loaded_players < players {
            self.update_interval = 4.0;
            self.pulled = false;
            return StartCommand::CancelPendingPlayers;
        }
        if input.is_server {
            StartCommand::BeginLocally
        } else {
            StartCommand::RequestHost
        }
    }
    /// StartMatchLever.EndGame request only. Leave animation/unloading/casualty/mission effects
    /// are external and do not happen merely from flipping this lever state.
    pub fn end_game(
        &mut self,
        ship: &mut CrewShip,
        player_dead: bool,
        player_id: u64,
    ) -> Option<i32> {
        if (player_dead || ship.landed) && !ship.leaving && !ship.left_automatically {
            self.trigger_interactable = false;
            ship.leaving = true;
            Some(player_id as i32)
        } else {
            None
        }
    }
}
impl CrewShip {
    /// Host-side StartOfRound.StartGame state prefix and actual scene name requested later by it.
    /// Selector actions/routing, map-seed generation, and external connected scene work are distinct.
    pub fn begin_landing(
        &mut self,
        lever: &mut Lever,
        is_server: bool,
        game_started: &mut bool,
        loaded_players: &mut Vec<u64>,
        selected_scene: &str,
    ) -> Option<BeginLanding> {
        if !is_server || !self.in_ship_phase {
            return None;
        }
        self.loading = true;
        let request_lobby_exit = !*game_started;
        *game_started = true;
        loaded_players.clear();
        lever.trigger_interactable = false;
        Some(BeginLanding {
            requested_additive_scene: selected_scene.to_owned(),
            request_lobby_exit,
            reset_loaded_players_notice: true,
            request_planet_land_animation: true,
        })
    }
    /// Apply when the original-equivalent opening coroutine reaches its initial post-generation segment.
    pub fn opening_sequence_started(&mut self) {
        self.in_ship_phase = false;
        self.loading = false;
        self.left_automatically = false;
    }
    /// The original sets this much later in openingDoorsSequence, not on request or scene selection.
    pub fn opening_sequence_reaches_landed(&mut self, lever: &mut Lever) {
        self.landed = true;
        lever.trigger_interactable = true;
        lever.has_displayed_time_warning = false;
        lever.ready_to_push = true;
    }
}
