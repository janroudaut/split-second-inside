//! The port's menu session: title, main menu, quick-play lists, settings (docs/47 section 6). Pure CPU: the host feeds keys
//! and raw pad events, calls `update` and `draw`, and starts the race when `selection` appears.
use ss_career::{Career, EventState};
use ss_hud::Canvas;
use ss_settings::{Env, Key, RawEvent, Settings, SettingsScreen, Storage};

use crate::flow::{EpisodeView, EventView, Flow, Selection, Stage};
use crate::results::{self, Results};
use crate::screens::{Assets, Language, MainMenu, PromptBar, Source, Title};

/// What the lists offer.
#[derive(Clone, Debug, Default)]
pub struct MenuData {
    /// `TEXT_*` keys of the game modes.
    pub modes: Vec<String>,
    /// (id, label)
    pub tracks: Vec<(String, String)>,
    /// Levels only the season offers (the Survival tracks): a season event on one opens, the quick-play track list does not show it.
    pub season_tracks: Vec<String>,
    pub cars: Vec<(String, String)>,
}

const PORT_CARDS: [(&str, &str); 3] = [("TEXT_QUICKPLAY", "TEXT_QUICKPLAY_HELP"), ("TEXT_OPTIONS", "TEXT_OPTIONS_HELP"), ("TEXT_QUIT", "TEXT_QUIT_HELP")];
const SEASON_CARDS: [(&str, &str); 4] = [("TEXT_SEASON", "TEXT_SEASON_HELP"), ("TEXT_QUICKPLAY", "TEXT_QUICKPLAY_HELP"), ("TEXT_OPTIONS", "TEXT_OPTIONS_HELP"), ("TEXT_QUIT", "TEXT_QUIT_HELP")];
const DIM: [f32; 4] = [0.30, 0.31, 0.34, 1.0];
const LIST_FONT: &str = "$HelvNeueLTStd_77_Bold_Cnd";
const CYAN: [f32; 4] = [0.35, 0.95, 1.0, 1.0];
const GREY: [f32; 4] = [0.62, 0.64, 0.68, 1.0];

pub struct Menu {
    assets: Assets,
    pub flow: Flow,
    data: MenuData,
    title: Title,
    main: MainMenu,
    bar: PromptBar,
    settings: Settings,
    screen: Option<SettingsScreen>,
    results: Option<Results>,
    env: Env,
    storage: Box<dyn Storage>,
    shown: Option<Stage>,
    career: Option<(Career, Box<dyn Storage>)>,
    pub warnings: Vec<String>,
    /// FMOD events (`Menu/Menu/...`) the last keys call for, drained by the host **[inf]**: the original plays them from its menu scripts.
    sounds: Vec<&'static str>,
}

impl Menu {
    pub fn new(src: &dyn Source, lang: Language, data: MenuData, settings: Settings, env: Env, storage: Box<dyn Storage>) -> Option<Menu> {
        let assets = Assets::load(src, lang)?;
        let flow = Flow::new(data.modes.len().max(1), data.tracks.iter().map(|t| t.0.clone()).collect(), data.cars.iter().map(|c| c.0.clone()).collect());
        let title = Title::new(&assets, src)?;
        let main = MainMenu::new(&assets, src, &PORT_CARDS)?;
        let bar = PromptBar::new(&assets, src)?;
        Some(Menu { assets, flow, data, title, main, bar, settings, screen: None, results: None, env, storage, shown: None, career: None, warnings: Vec::new(), sounds: Vec::new() })
    }

    /// Attaches the career: the season card appears and the season lists follow its progress. `store` keeps the profile text.
    pub fn attach_career(&mut self, src: &dyn Source, career: Career, store: Box<dyn Storage>) -> Option<()> {
        self.main = MainMenu::new(&self.assets, src, &SEASON_CARDS)?;
        self.career = Some((career, store));
        self.refresh_season();
        Some(())
    }

    pub fn career(&self) -> Option<&Career> {
        self.career.as_ref().map(|c| &c.0)
    }

    /// Records a finished season event and writes the profile; returns the credits it earned.
    pub fn record_result(&mut self, ep: usize, ev: usize, position: i32, score: i32, time: f32, stats: [i32; 7]) -> Option<i32> {
        let (c, store) = self.career.as_mut()?;
        let r = c.record_result(ep, ev, position, score, time, stats);
        if let Err(e) = store.store(&c.profile.to_text()) {
            self.warnings.push(e);
        }
        self.refresh_season();
        Some(r.credits)
    }

    /// Result hook of a finished season race ([`Career::finish_event`]): updates the career, writes the profile and refreshes the lists.
    pub fn record_outcome(&mut self, event: (usize, usize), o: &ss_career::Outcome) -> Option<ss_career::Reward> {
        let (c, store) = self.career.as_mut()?;
        let r = c.finish_event(event.0, event.1, o);
        if let Err(e) = store.store(&c.profile.to_text()) {
            self.warnings.push(e);
        }
        self.refresh_season();
        Some(r)
    }

    /// End of a race (docs/49 section 5d): updates the career and the local leaderboard, writes the profile, returns to the list the race was chosen
    /// from and opens the results screen. `None` without a career or when the results movie is missing.
    pub fn finish_race(&mut self, src: &dyn Source, played: &ss_career::Played, o: &ss_career::Outcome) -> Option<&ss_career::Summary> {
        let (c, store) = self.career.as_mut()?;
        let summary = c.finish_race(played, o);
        if let Err(e) = store.store(&c.profile.to_text()) {
            self.warnings.push(e);
        }
        let player = c.profile.name.clone();
        let episode = played.event.map_or(Default::default(), |(e, _)| ["1", "2", "3"].map(|n| match self.assets.dict.text(&format!("TEXT_EPISODE{}_NAME_LINE{n}", e + 1)) {
            "BLANK" => String::new(),
            t => t.to_string(),
        }));
        let track_id = played.event.and_then(|(e, v)| c.season.episodes.get(e)?.events.get(v)).map_or(played.track.to_string(), |ev| ev.track.to_ascii_lowercase());
        let track = self.data.tracks.iter().find(|t| t.0 == track_id).map_or(track_id.to_uppercase(), |t| t.1.clone());
        let mode = self.data.modes.first().map_or(String::new(), |k| self.assets.dict.text(k).to_string());
        self.refresh_season();
        self.flow.after_race();
        let ctx = results::Context { dict: &self.assets.dict, player: &player, episode_index: played.event.map(|e| e.0), episode, track: &track, mode: &mode };
        self.results = Results::new(&self.assets, src, summary, &ctx);
        self.results.as_ref().map(|r| &r.summary)
    }

    pub fn results(&self) -> Option<&Results> {
        self.results.as_ref()
    }

    fn refresh_season(&mut self) {
        let Some((c, _)) = &self.career else { return };
        let cars = c.unlocked_cars();
        self.flow.car_open = self.data.cars.iter().map(|(id, _)| cars.iter().any(|k| k.eq_ignore_ascii_case(id))).collect();
        self.flow.season = c
            .season
            .episodes
            .iter()
            .enumerate()
            .map(|(e, ep)| EpisodeView {
                label: ["1", "2", "3"].iter().map(|n| self.assets.dict.text(&format!("TEXT_EPISODE{}_NAME_LINE{n}", e + 1)).to_string()).filter(|t| t != "BLANK").collect::<Vec<_>>().join(" "),
                open: c.episode_open(e),
                events: ep
                    .events
                    .iter()
                    .enumerate()
                    .map(|(v, ev)| {
                        let level = ev.track.to_ascii_lowercase();
                        let state = match c.event_state(e, v) {
                            EventState::Locked => "LOCKED".to_string(),
                            EventState::Open => String::new(),
                            EventState::Done(p) => format!("P{}", p + 1),
                        };
                        EventView {
                            label: format!("{}  {}  {} {}  {}", v + 1, ev.game_mode.to_ascii_uppercase(), level.to_ascii_uppercase(), ev.sub_track, state),
                            open: c.event_state(e, v) != EventState::Locked,
                            track: if self.data.tracks.iter().any(|t| t.0 == level) || self.data.season_tracks.contains(&level) { level } else { String::new() },
                            fixed_car: ev.fixed_car.as_ref().map(|f| f.to_ascii_lowercase()),
                        }
                    })
                    .collect(),
            })
            .collect();
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn selection(&self) -> Option<Selection> {
        self.flow.selection()
    }

    /// A rebind is running: pad and key events belong to it.
    pub fn learning(&self) -> bool {
        self.screen.as_ref().is_some_and(|s| s.learning().is_some())
    }

    /// The events to play for the keys since the last call.
    pub fn take_sounds(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.sounds)
    }

    pub fn quit(&self) -> bool {
        self.flow.quit
    }

    pub fn set_env(&mut self, env: Env) {
        self.env = env;
    }

    pub fn raw(&mut self, e: &RawEvent) {
        if let Some(s) = &mut self.screen {
            s.raw(e);
        }
    }

    pub fn key(&mut self, k: Key) {
        if let Some(r) = &mut self.results {
            let n = r.items.len();
            match k {
                Key::Up if n > 0 => r.selected = (r.selected + n - 1) % n,
                Key::Down if n > 0 => r.selected = (r.selected + 1) % n,
                Key::Back => self.results = None,
                Key::Accept => match r.selected {
                    0 => {
                        if !r.next_page() {
                            self.results = None;
                        }
                    }
                    1 => {
                        self.results = None;
                        self.flow.stage = Stage::Race;
                    }
                    _ => {}
                },
                _ => {}
            }
            return;
        }
        if let Some(s) = &mut self.screen {
            s.key(k);
            if s.closed() {
                if let Err(e) = s.save(self.storage.as_mut()) {
                    self.warnings.push(e);
                }
                self.settings = s.settings.clone();
                self.screen = None;
                self.flow.close_settings();
            }
            return;
        }
        let before = (self.flow.stage, self.flow.main, self.flow.mode, self.flow.track, self.flow.car, self.flow.episode, self.flow.event);
        self.flow.key(k);
        let after = (self.flow.stage, self.flow.main, self.flow.mode, self.flow.track, self.flow.car, self.flow.episode, self.flow.event);
        let sound = if after.0 != before.0 {
            match k {
                Key::Back => Some("Menu/Menu/PromptBack"),
                _ => Some("Menu/Menu/PromptConfirm"),
            }
        } else if after != before {
            match k {
                Key::Left => Some("Menu/Menu/Menu_left"),
                Key::Right => Some("Menu/Menu/Menu_right"),
                Key::Up => Some("Menu/Menu/Menu_up"),
                Key::Down => Some("Menu/Menu/Menu_down"),
                _ => None,
            }
        } else if k == Key::Accept && self.flow.stage != Stage::Title {
            Some("Menu/Menu/Locked")
        } else {
            None
        };
        self.sounds.extend(sound);
        self.main.select(self.flow.main);
        if self.flow.stage == Stage::Settings {
            self.screen = Some(SettingsScreen::new(self.settings.clone(), self.env.clone()));
        }
    }

    pub fn update(&mut self, dt: f64) {
        if let Some(r) = &mut self.results {
            r.advance(dt);
        }
        self.title.advance(dt);
        self.main.advance(dt);
        self.bar.advance(dt);
        if self.shown != Some(self.flow.stage) {
            self.shown = Some(self.flow.stage);
            let key = match self.flow.stage {
                Stage::Mode => "TEXT_CHOOSE_GAMEMODE",
                Stage::Track => "TEXT_CHOOSE_TRACK",
                Stage::Episode => "TEXT_CHOOSE_NEXT_EPISODE",
                Stage::Event => "TEXT_SEASON",
                Stage::Vehicle => "TEXT_PLAYER_X_SELECT_VEHICLE",
                Stage::Settings => "TEXT_OPTIONS",
                _ => "TEXT_MAIN_MENU",
            };
            let title = self.assets.dict.text(key).replace("%d", "1");
            self.bar.set(&title, "");
        }
    }

    /// Id of the vehicle row under the cursor.
    pub fn selected_car(&self) -> Option<&str> {
        self.data.cars.get(self.flow.car).map(|c| c.0.as_str())
    }

    pub fn main_menu(&self) -> &MainMenu {
        &self.main
    }

    pub fn draw(&self, c: &mut Canvas) {
        self.draw_over(c, false);
    }

    /// `layer3d`: a 3D layer is drawn behind, so the main menu's cards are not drawn flat.
    pub fn draw_over(&self, c: &mut Canvas, layer3d: bool) {
        if let Some(r) = &self.results {
            r.draw(c);
            let (size, x) = (c.h as f32 * 0.045, c.w as f32 * 0.08);
            for (n, it) in r.items.iter().enumerate() {
                let y = c.h as f32 * 0.74 + n as f32 * size * 1.3;
                self.assets.lib.draw_text(c, LIST_FONT, it, (x, y), size, if n == r.selected { CYAN } else { GREY });
            }
            return;
        }
        match self.flow.stage {
            Stage::Title => self.title.draw(c),
            Stage::MainMenu if layer3d => self.main.draw_bar(c),
            Stage::MainMenu => self.main.draw(c),
            Stage::Mode => {
                let items: Vec<String> = self.data.modes.iter().map(|k| self.assets.dict.text(k).to_string()).collect();
                self.list(c, &items, self.flow.mode, &[]);
            }
            Stage::Track => self.list(c, &self.data.tracks.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), self.flow.track, &[]),
            Stage::Vehicle => self.list(c, &self.data.cars.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), self.flow.car, &self.flow.car_open),
            Stage::Episode => {
                let open: Vec<bool> = self.flow.season.iter().map(|e| e.open).collect();
                self.list(c, &self.flow.season.iter().map(|e| e.label.clone()).collect::<Vec<_>>(), self.flow.episode, &open);
            }
            Stage::Event => {
                let events = self.flow.season.get(self.flow.episode).map(|e| e.events.as_slice()).unwrap_or(&[]);
                let open: Vec<bool> = events.iter().map(|e| e.open && !e.track.is_empty()).collect();
                self.list(c, &events.iter().map(|e| e.label.clone()).collect::<Vec<_>>(), self.flow.event, &open);
            }
            Stage::Settings => self.settings_page(c),
            Stage::Race => {}
        }
    }

    /// `open[n] == false` dims row `n`; an empty slice dims nothing.
    fn list(&self, c: &mut Canvas, items: &[String], sel: usize, open: &[bool]) {
        let (size, x) = (c.h as f32 * 0.05, c.w as f32 * 0.12);
        let row = size * 1.35;
        let visible = ((c.h as f32 * 0.62) / row) as usize;
        let first = sel.saturating_sub(visible / 2).min(items.len().saturating_sub(visible));
        for (n, it) in items.iter().enumerate().skip(first).take(visible) {
            let y = c.h as f32 * 0.12 + (n - first) as f32 * row;
            let col = if !open.get(n).copied().unwrap_or(true) { DIM } else if n == sel { CYAN } else { GREY };
            self.assets.lib.draw_text(c, LIST_FONT, it, (x, y), size, col);
        }
        self.bar.draw(c);
    }

    fn settings_page(&self, c: &mut Canvas) {
        let Some(s) = &self.screen else { return };
        let (size, x) = (c.h as f32 * 0.04, c.w as f32 * 0.12);
        let row = size * 1.45;
        for (n, r) in s.rows().iter().enumerate() {
            let y = c.h as f32 * 0.10 + n as f32 * row;
            let col = if r.selected { CYAN } else { GREY };
            self.assets.lib.draw_text(c, LIST_FONT, &r.label, (x, y), size, col);
            self.assets.lib.draw_text(c, LIST_FONT, &r.value, (c.w as f32 * 0.46, y), size, col);
        }
        self.bar.draw(c);
    }
}
