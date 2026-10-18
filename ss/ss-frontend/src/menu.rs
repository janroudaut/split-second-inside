//! The port's menu session: title, main menu, quick-play lists, settings (docs/47 section 6). Pure CPU: the host feeds keys
//! and raw pad events, calls `update` and `draw`, and starts the race when `selection` appears.
use ss_hud::Canvas;
use ss_settings::{Env, Key, RawEvent, Settings, SettingsScreen, Storage};

use crate::flow::{Flow, Selection, Stage};
use crate::screens::{Assets, Language, MainMenu, PromptBar, Source, Title};

/// What the lists offer.
#[derive(Clone, Debug, Default)]
pub struct MenuData {
    /// `TEXT_*` keys of the game modes.
    pub modes: Vec<String>,
    /// (id, label)
    pub tracks: Vec<(String, String)>,
    pub cars: Vec<(String, String)>,
}

const PORT_CARDS: [(&str, &str); 3] = [("TEXT_QUICKPLAY", "TEXT_QUICKPLAY_HELP"), ("TEXT_OPTIONS", "TEXT_OPTIONS_HELP"), ("TEXT_QUIT", "TEXT_QUIT_HELP")];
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
    env: Env,
    storage: Box<dyn Storage>,
    shown: Option<Stage>,
    pub warnings: Vec<String>,
}

impl Menu {
    pub fn new(src: &dyn Source, lang: Language, data: MenuData, settings: Settings, env: Env, storage: Box<dyn Storage>) -> Option<Menu> {
        let assets = Assets::load(src, lang)?;
        let flow = Flow::new(data.modes.len().max(1), data.tracks.iter().map(|t| t.0.clone()).collect(), data.cars.iter().map(|c| c.0.clone()).collect());
        let title = Title::new(&assets, src)?;
        let main = MainMenu::new(&assets, src, &PORT_CARDS)?;
        let bar = PromptBar::new(&assets, src)?;
        Some(Menu { assets, flow, data, title, main, bar, settings, screen: None, env, storage, shown: None, warnings: Vec::new() })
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
        self.flow.key(k);
        self.main.select(self.flow.main);
        if self.flow.stage == Stage::Settings {
            self.screen = Some(SettingsScreen::new(self.settings.clone(), self.env.clone()));
        }
    }

    pub fn update(&mut self, dt: f64) {
        self.title.advance(dt);
        self.main.advance(dt);
        self.bar.advance(dt);
        if self.shown != Some(self.flow.stage) {
            self.shown = Some(self.flow.stage);
            let key = match self.flow.stage {
                Stage::Mode => "TEXT_CHOOSE_GAMEMODE",
                Stage::Track => "TEXT_CHOOSE_TRACK",
                Stage::Vehicle => "TEXT_PLAYER_X_SELECT_VEHICLE",
                Stage::Settings => "TEXT_OPTIONS",
                _ => "TEXT_MAIN_MENU",
            };
            let title = self.assets.dict.text(key).replace("%d", "1");
            self.bar.set(&title, "");
        }
    }

    pub fn draw(&self, c: &mut Canvas) {
        match self.flow.stage {
            Stage::Title => self.title.draw(c),
            Stage::MainMenu => self.main.draw(c),
            Stage::Mode => {
                let items: Vec<String> = self.data.modes.iter().map(|k| self.assets.dict.text(k).to_string()).collect();
                self.list(c, &items, self.flow.mode);
            }
            Stage::Track => self.list(c, &self.data.tracks.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), self.flow.track),
            Stage::Vehicle => self.list(c, &self.data.cars.iter().map(|t| t.1.clone()).collect::<Vec<_>>(), self.flow.car),
            Stage::Settings => self.settings_page(c),
            Stage::Race => {}
        }
    }

    fn list(&self, c: &mut Canvas, items: &[String], sel: usize) {
        let (size, x) = (c.h as f32 * 0.05, c.w as f32 * 0.12);
        let row = size * 1.35;
        let visible = ((c.h as f32 * 0.62) / row) as usize;
        let first = sel.saturating_sub(visible / 2).min(items.len().saturating_sub(visible));
        for (n, it) in items.iter().enumerate().skip(first).take(visible) {
            let y = c.h as f32 * 0.12 + (n - first) as f32 * row;
            let col = if n == sel { CYAN } else { GREY };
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
