//! Screen graph and menu input of the exe (docs/47 section 2) and the reduced flow of the port: title, main menu, quick play
//! (mode, circuit, vehicle), race.

/// A front-end screen: id passed to the base-class constructor `0x456a40`, layer of `FrontendMapV2.xml` and class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub id: u32,
    pub layer: &'static str,
    pub class: &'static str,
    pub ctor: u32,
}

macro_rules! screens {
    ($(($id:expr, $layer:expr, $class:expr, $ctor:expr)),* $(,)?) => { &[$(Screen { id: $id, layer: $layer, class: $class, ctor: $ctor }),*] };
}

/// All 22 layers; the ids are the first argument of `0x456a40` in each constructor **[obs]**.
pub const SCREENS: &[Screen] = screens![
    (7, "FE_title_screen", "cTitleScreenLayer", 0x44d810),
    (9, "FE_main_menu", "cMainMenu", 0x47e660),
    (10, "FE_quick_play", "cNewQuickPlay", 0x479770),
    (0x31, "FE_quick_match", "cQuickMatch", 0x474690),
    (0x30, "FE_create_match", "cCreateMatch", 0x478910),
    (0x1b, "FE_online_play", "cOnlinePlay", 0x478cc0),
    (0x2e, "FE_lobby", "cLobby", 0x4764a0),
    (0x35, "FE_start_game", "cStartGameLayer", 0x474d70),
    (0x2d, "FE_vehicle_select", "cVehicleSelect", 0x472b90),
    (0x37, "FE_event_select", "cEventSelect", 0x47bcc0),
    (0x36, "FE_episode_select", "cEpisodeSelect", 0x47dfd0),
    (0x10, "FE_decals_viewer", "cDecalsViewer", 0x46d770),
    (0x1e, "FE_options", "cOptions", 0x470c80),
    (0x38, "FE_configure_controls", "cConfigureControlsPC", 0x44f530),
    (0x1d, "FE_stats", "cStats", 0x468c40),
    (0x0f, "FE_leaderboards", "cLeaderboards", 0x46ee10),
    (0x1c, "FE_more", "cMore", 0x46fdf0),
    (0x2f, "FE_popup", "cPopUpScreen", 0x46cb60),
    (0x24, "FE_PCProfileSelection", "cPCProfileSelection", 0x46b900),
    (0x29, "FE_PCFriendSelection", "cPCFriendSelection", 0x4696f0),
    (0x28, "FE_PCInviteSelection", "cPCInviteSelection", 0x46aa30),
    (0x0d, "FE_credits", "cCredits3D", 0x468450),
];

pub fn screen(id: u32) -> Option<&'static Screen> {
    SCREENS.iter().find(|s| s.id == id)
}

/// Where each item of the main menu leads (`cMainMenu` input handler `0x47edd0`, switch on the selected item) **[obs]**; the order of
/// the cards on screen follows the menu configuration object (`0x47e2c0` sets each card active) and was not mapped to these indices.
pub const MAIN_MENU_TARGETS: [(u32, &str); 10] = [
    (0x36, "episode select (season); first visit flag at +0x144"),
    (10, "quick play (QuickPlayCamera, mode 3)"),
    (0, "online: profile check, then `0x4260d0(0x26)` or the PC wait popup"),
    (0, "online variant `0x47ec70`"),
    (0x24, "profile selection"),
    (10, "split screen: second controller, mode 2"),
    (0x1e, "options"),
    (0x38, "configure controls"),
    (0x1c, "more"),
    (0, "quit confirmation popup (`TEXT_CONFIRM_QUITGAME`)"),
];

/// The 10-byte input record every screen's handler receives (docs/47 section 2.3). Bytes 8 and 9 act as accept and back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuInput {
    pub accept: bool,
    pub back: bool,
    pub option1: bool,
    pub option2: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

/// Key codes `0x4dca10` sends to the movie for one record: a single arrow (up, down, left, right in that order of priority), then
/// Enter (accept), Space (back), Shift (option 1), Ctrl (option 2).
pub fn flash_keys(i: &MenuInput) -> Vec<u8> {
    let mut k = Vec::new();
    if i.up {
        k.push(0x26);
    } else if i.down {
        k.push(0x28);
    } else if i.left {
        k.push(0x25);
    } else if i.right {
        k.push(0x27);
    }
    for (on, code) in [(i.accept, 0x0d), (i.back, 0x20), (i.option1, 0x10), (i.option2, 0x11)] {
        if on {
            k.push(code);
        }
    }
    k
}

pub use ss_settings::Key;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Title,
    MainMenu,
    /// Season: the twelve episodes (`FE_episode_select`).
    Episode,
    /// Season: the six events of an episode (`FE_event_select`).
    Event,
    /// Mode list of the quick play (`CHOISIR LE MODE DE JEU`).
    Mode,
    /// Circuit list (`CHOISIR LE CIRCUIT`).
    Track,
    /// Vehicle list (`CHOIX VÉHICULE`).
    Vehicle,
    Settings,
    Race,
}

/// Main-menu items of the port, in card order.
pub const ITEMS: [&str; 3] = ["TEXT_QUICKPLAY", "TEXT_OPTIONS", "TEXT_QUIT"];
/// The same with a career attached: the season card leads, as item 0 of `cMainMenu` does in the exe.
pub const SEASON_ITEMS: [&str; 4] = ["TEXT_SEASON", "TEXT_QUICKPLAY", "TEXT_OPTIONS", "TEXT_QUIT"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub mode: usize,
    pub track: String,
    pub car: String,
    /// (episode, event) when the race comes from the season.
    pub event: Option<(usize, usize)>,
}

/// One season event as the menu shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventView {
    pub label: String,
    pub open: bool,
    /// Level id the sandbox loads; empty when the event's track is not one of the playable levels.
    pub track: String,
    pub fixed_car: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpisodeView {
    pub label: String,
    pub open: bool,
    pub events: Vec<EventView>,
}

#[derive(Clone, Debug)]
pub struct Flow {
    pub stage: Stage,
    pub main: usize,
    pub mode: usize,
    pub track: usize,
    pub car: usize,
    pub modes: usize,
    pub tracks: Vec<String>,
    pub cars: Vec<String>,
    pub quit: bool,
    /// Present when a career is attached.
    pub season: Vec<EpisodeView>,
    pub episode: usize,
    pub event: usize,
    /// Cars the garage offers; empty means all.
    pub car_open: Vec<bool>,
    from_season: bool,
}

fn step(i: usize, n: usize, k: Key) -> usize {
    match k {
        Key::Left | Key::Up if n > 0 => (i + n - 1) % n,
        Key::Right | Key::Down if n > 0 => (i + 1) % n,
        _ => i,
    }
}

impl Flow {
    pub fn new(modes: usize, tracks: Vec<String>, cars: Vec<String>) -> Flow {
        Flow { stage: Stage::Title, main: 0, mode: 0, track: 0, car: 0, modes, tracks, cars, quit: false, season: Vec::new(), episode: 0, event: 0, car_open: Vec::new(), from_season: false }
    }

    /// Preselects a track and car (command-line choice) without changing the stage.
    pub fn preselect(&mut self, track: Option<&str>, car: Option<&str>) {
        if let Some(i) = track.and_then(|t| self.tracks.iter().position(|x| x == t)) {
            self.track = i;
        }
        if let Some(i) = car.and_then(|c| self.cars.iter().position(|x| x == c)).filter(|&i| self.car_open.get(i).copied().unwrap_or(true)) {
            self.car = i;
        }
    }

    pub fn items(&self) -> &'static [&'static str] {
        if self.season.is_empty() { &ITEMS } else { &SEASON_ITEMS }
    }

    pub fn selection(&self) -> Option<Selection> {
        if self.stage != Stage::Race {
            return None;
        }
        let car = self.cars[self.car].clone();
        match self.season.get(self.episode).and_then(|e| e.events.get(self.event)).filter(|_| self.from_season) {
            Some(ev) => Some(Selection { mode: 0, track: ev.track.clone(), car, event: Some((self.episode, self.event)) }),
            None => Some(Selection { mode: self.mode, track: self.tracks[self.track].clone(), car, event: None }),
        }
    }

    fn car_step(&mut self, k: Key) {
        let n = self.cars.len();
        for _ in 0..n {
            self.car = step(self.car, n, k);
            if self.car_open.get(self.car).copied().unwrap_or(true) {
                break;
            }
        }
    }

    fn event_open(&self) -> bool {
        self.season.get(self.episode).and_then(|e| e.events.get(self.event)).is_some_and(|e| e.open && !e.track.is_empty())
    }

    /// The race is over: back to the list it was chosen from.
    pub fn after_race(&mut self) {
        if self.stage == Stage::Race {
            self.stage = if self.from_season { Stage::Event } else { Stage::MainMenu };
        }
    }

    /// Settings hands control back with this.
    pub fn close_settings(&mut self) {
        if self.stage == Stage::Settings {
            self.stage = Stage::MainMenu;
        }
    }

    pub fn key(&mut self, k: Key) {
        self.stage = match (self.stage, k) {
            (Stage::Title, Key::Accept) => Stage::MainMenu,
            (Stage::MainMenu, Key::Back) => Stage::Title,
            (Stage::MainMenu, Key::Accept) => match self.items().get(self.main).copied().unwrap_or("") {
                "TEXT_SEASON" => Stage::Episode,
                "TEXT_QUICKPLAY" => {
                    self.from_season = false;
                    Stage::Mode
                }
                "TEXT_OPTIONS" => Stage::Settings,
                _ => {
                    self.quit = true;
                    Stage::MainMenu
                }
            },
            (Stage::MainMenu, _) => {
                self.main = step(self.main, self.items().len(), k);
                Stage::MainMenu
            }
            (Stage::Episode, Key::Back) => Stage::MainMenu,
            (Stage::Episode, Key::Accept) if self.season.get(self.episode).is_some_and(|e| e.open) => {
                self.event = 0;
                Stage::Event
            }
            (Stage::Episode, Key::Accept) => Stage::Episode,
            (Stage::Episode, _) => {
                self.episode = step(self.episode, self.season.len(), k);
                Stage::Episode
            }
            (Stage::Event, Key::Back) => Stage::Episode,
            (Stage::Event, Key::Accept) if self.event_open() => {
                self.from_season = true;
                let fixed = self.season[self.episode].events[self.event].fixed_car.clone();
                match fixed.and_then(|f| self.cars.iter().position(|c| *c == f)) {
                    Some(i) => {
                        self.car = i;
                        Stage::Race
                    }
                    None => {
                        self.car_step(Key::Right);
                        Stage::Vehicle
                    }
                }
            }
            (Stage::Event, Key::Accept) => Stage::Event,
            (Stage::Event, _) => {
                let n = self.season.get(self.episode).map_or(0, |e| e.events.len());
                self.event = step(self.event, n, k);
                Stage::Event
            }
            (Stage::Mode, Key::Back) => Stage::MainMenu,
            (Stage::Mode, Key::Accept) => Stage::Track,
            (Stage::Mode, _) => {
                self.mode = step(self.mode, self.modes, k);
                Stage::Mode
            }
            (Stage::Track, Key::Back) => Stage::Mode,
            (Stage::Track, Key::Accept) => Stage::Vehicle,
            (Stage::Track, _) => {
                self.track = step(self.track, self.tracks.len(), k);
                Stage::Track
            }
            (Stage::Vehicle, Key::Back) => if self.from_season { Stage::Event } else { Stage::Track },
            (Stage::Vehicle, Key::Accept) => Stage::Race,
            (Stage::Vehicle, _) => {
                self.car_step(k);
                Stage::Vehicle
            }
            (Stage::Settings, Key::Back) => Stage::MainMenu,
            (s, _) => s,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flow() -> Flow {
        Flow::new(2, vec!["downtown".into(), "docks".into()], vec!["a".into(), "b".into(), "c".into()])
    }

    #[test]
    fn screen_ids_are_unique_and_found() {
        for (i, s) in SCREENS.iter().enumerate() {
            assert!(SCREENS[i + 1..].iter().all(|o| o.id != s.id), "{}", s.layer);
        }
        assert_eq!(screen(9).unwrap().class, "cMainMenu");
        assert_eq!(SCREENS.len(), 22);
    }

    #[test]
    fn keys_follow_the_exe_record() {
        let i = MenuInput { up: true, down: true, accept: true, back: true, ..Default::default() };
        assert_eq!(flash_keys(&i), [0x26, 0x0d, 0x20]);
        assert_eq!(flash_keys(&MenuInput { right: true, option2: true, ..Default::default() }), [0x27, 0x11]);
        assert!(flash_keys(&MenuInput::default()).is_empty());
    }

    #[test]
    fn quick_play_reaches_the_race_and_back_unwinds() {
        let mut f = flow();
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::MainMenu);
        f.key(Key::Accept);
        f.key(Key::Right);
        assert_eq!(f.mode, 1);
        f.key(Key::Accept);
        f.key(Key::Left);
        assert_eq!(f.track, 1);
        f.key(Key::Accept);
        f.key(Key::Down);
        f.key(Key::Down);
        f.key(Key::Down);
        assert_eq!(f.car, 0);
        assert!(f.selection().is_none());
        f.key(Key::Accept);
        assert_eq!(f.selection(), Some(Selection { mode: 1, track: "docks".into(), car: "a".into(), event: None }));
        let mut g = flow();
        for k in [Key::Accept, Key::Accept, Key::Accept, Key::Accept, Key::Back, Key::Back, Key::Back, Key::Back, Key::Back] {
            g.key(k);
        }
        assert_eq!(g.stage, Stage::Title);
    }

    #[test]
    fn settings_and_quit() {
        let mut f = flow();
        f.key(Key::Accept);
        f.key(Key::Down);
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::Settings);
        f.close_settings();
        assert_eq!(f.stage, Stage::MainMenu);
        f.key(Key::Down);
        f.key(Key::Accept);
        assert!(f.quit);
    }

    fn season_flow() -> Flow {
        let ev = |open: bool, track: &str, fixed: Option<&str>| EventView { label: "e".into(), open, track: track.into(), fixed_car: fixed.map(str::to_string) };
        let mut f = flow();
        f.season = vec![
            EpisodeView { label: "one".into(), open: true, events: vec![ev(true, "docks", None), ev(false, "docks", None), ev(true, "downtown", Some("c"))] },
            EpisodeView { label: "two".into(), open: false, events: vec![ev(true, "docks", None)] },
        ];
        f.car_open = vec![false, true, true];
        f
    }

    #[test]
    fn season_events_lead_to_the_race_with_the_garage_and_fixed_cars() {
        let mut f = season_flow();
        assert_eq!(f.items()[0], "TEXT_SEASON");
        f.key(Key::Accept);
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::Episode);
        f.key(Key::Down);
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::Episode, "a closed episode refuses");
        f.key(Key::Up);
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::Event);
        f.key(Key::Down);
        f.key(Key::Accept);
        assert_eq!(f.stage, Stage::Event, "a locked event refuses");
        f.key(Key::Up);
        f.key(Key::Accept);
        assert_eq!((f.stage, f.car), (Stage::Vehicle, 1), "the first open car");
        f.key(Key::Down);
        f.key(Key::Down);
        assert_eq!(f.car, 1, "car 0 is closed: 1 -> 2 -> 1");
        f.key(Key::Accept);
        assert_eq!(f.selection(), Some(Selection { mode: 0, track: "docks".into(), car: "b".into(), event: Some((0, 0)) }));
        let mut g = season_flow();
        for k in [Key::Accept, Key::Accept, Key::Accept, Key::Down, Key::Down, Key::Accept] {
            g.key(k);
        }
        assert_eq!(g.selection(), Some(Selection { mode: 0, track: "downtown".into(), car: "c".into(), event: Some((0, 2)) }), "a fixed car skips the vehicle screen");
    }

    #[test]
    fn quick_play_is_second_when_a_season_is_attached() {
        let mut f = season_flow();
        for k in [Key::Accept, Key::Down, Key::Accept] {
            f.key(k);
        }
        assert_eq!(f.stage, Stage::Mode);
        for k in [Key::Accept, Key::Accept, Key::Accept] {
            f.key(k);
        }
        assert_eq!(f.selection().unwrap().event, None);
    }

    #[test]
    fn preselect_picks_known_names_only() {
        let mut f = flow();
        f.preselect(Some("docks"), Some("nope"));
        assert_eq!((f.track, f.car), (1, 0));
    }
}
