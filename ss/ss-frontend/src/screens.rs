//! The title and main-menu movies driven the way the screens do (docs/47 section 3), drawn on an `ss-hud` canvas.
use std::rc::Rc;

use ss_gfx_formats::GfxFile;
use ss_gfx_vm::Arg;
use ss_hud::{Canvas, FontLib, Movie, Options};

use crate::{Bank, Dict};

/// Archive paths (relative to the extracted `resident.ark`) the front-end needs.
pub mod path {
    pub const FONT_LIB: &str = "_unnamed/48533c4e.gfx";
    /// A texture bank and, for a resident doubled container, its `.streamtex` entry (docs/47 section 5).
    pub type Bank = (&'static str, Option<&'static str>);
    pub const FLASH: Bank = ("_unnamed/8ffc02ac.sxet", None);
    pub const DEMO: Bank = ("_unnamed/b51ef6db.sxet", None);
    /// `ui/hud/textures/hud.textures` with `ui/hud/textures/hud.streamtex`.
    pub const HUD: Bank = ("_unnamed/0fd414f3.sxet", Some("_unnamed/1481c1cc.bin"));
    /// `ui/ingame/textures/ingame{1,2,3}` and `ui/ingame/vehicleselect/textures/vehicleselect`.
    pub const INGAME: [Bank; 4] = [
        ("_unnamed/36d94ac6.sxet", Some("_unnamed/ce234659.bin")),
        ("_unnamed/2b22bbe5.sxet", Some("_unnamed/6307f91a.bin")),
        ("_unnamed/1f6c2d04.sxet", Some("_unnamed/f7ecabdb.bin")),
        ("_unnamed/773cf831.sxet", Some("_unnamed/9a35464e.bin")),
    ];
    pub const PRESS_START: &str = "ui/frontend/flash/fe_pressstart_overlay.gfx";
    pub const MEDIA_MODULE: &str = "ui/frontend/flash/fe_mediamodule03_movie.gfx";
    pub const PROMPT_BAR: &str = "ui/commonui/prompt_bar.gfx";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    French,
    Spanish,
    German,
    Italian,
}

impl Language {
    /// `ssversion.ini` `[LOCALISATION] LANG`: 1 is the default, 2 is French in the shipped install **[obs]**; the rest of the
    /// numbering is **[inf]**.
    pub fn from_lang(n: u32) -> Language {
        match n {
            2 => Language::French,
            3 => Language::Spanish,
            4 => Language::German,
            5 => Language::Italian,
            _ => Language::English,
        }
    }

    pub fn dict_path(self) -> &'static str {
        match self {
            Language::English => "_unnamed/69b0ab81.txt",
            Language::French => "_unnamed/9ffa88c5.txt",
            Language::Spanish => "_unnamed/0bbc887d.txt",
            Language::German => "_unnamed/332da382.txt",
            Language::Italian => "_unnamed/5bc9e3ea.txt",
        }
    }
}

/// Where archive entries come from (extracted folder, `.ark` reader, browser blobs).
pub trait Source {
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// The images of the listed banks; a bank missing from the source is skipped.
pub fn load_bank(src: &dyn Source, banks: impl IntoIterator<Item = path::Bank>) -> Option<Bank> {
    let mut bank = Bank::default();
    for (sxet, stream) in banks {
        if let Some(b) = src.read(sxet) {
            let st = stream.and_then(|p| src.read(p));
            bank.add_sxet_streamed(&b, st.as_deref())?;
        }
    }
    Some(bank)
}

pub struct Assets {
    pub lib: FontLib,
    pub dict: Rc<Dict>,
    pub bank: Rc<Bank>,
}

impl Assets {
    pub fn load(src: &dyn Source, lang: Language) -> Option<Assets> {
        let lib = FontLib::new(&GfxFile::parse(&src.read(path::FONT_LIB)?).ok()?);
        let dict = Rc::new(Dict::parse(src.read(lang.dict_path())?)?);
        let banks = [path::FLASH, path::DEMO, path::HUD].into_iter().chain(path::INGAME);
        Some(Assets { lib, dict, bank: Rc::new(load_bank(src, banks)?) })
    }

    pub fn movie(&self, src: &dyn Source, p: &str) -> Option<Movie> {
        let mut m = Movie::new(&GfxFile::parse(&src.read(p)?).ok()?, &self.lib);
        let bank = self.bank.clone();
        m.attach_bitmaps(|stem| bank.get(stem).cloned());
        let dict = self.dict.clone();
        m.set_localizer(move |k| dict.get(k).map(str::to_string));
        Some(m)
    }
}

fn call(m: &mut Movie, name: &str, args: &[Arg]) {
    let _ = m.vm.invoke(name, args);
}

/// `FE_title_screen` layer: the 3D logo is in the level data, the 2D part is the press-start overlay (`cPressStartLayer` `0x4809d0`).
pub struct Title {
    pub press: Movie,
}

impl Title {
    pub fn new(a: &Assets, src: &dyn Source) -> Option<Title> {
        let mut press = a.movie(src, path::PRESS_START)?;
        call(&mut press, "SetActive", &[Arg::Bool(true)]);
        Some(Title { press })
    }

    pub fn advance(&mut self, dt: f64) {
        self.press.advance(dt);
    }

    pub fn draw(&self, c: &mut Canvas) {
        let k = c.w as f32 / self.press.stage.0;
        self.press.render(c, &[k, 0.0, 0.0, k, 0.0, (c.h as f32 - self.press.stage.1 * k) / 2.0], &Options::default());
    }
}

/// The prompt bar of `ui/commonui/prompt_bar.gfx`: screen title, help line and the two buttons (drives `main.bar_mc`, docs/47 section 3.3).
pub struct PromptBar {
    pub movie: Movie,
    dict: Rc<Dict>,
}

impl PromptBar {
    pub fn new(a: &Assets, src: &dyn Source) -> Option<PromptBar> {
        let mut movie = a.movie(src, path::PROMPT_BAR)?;
        call(&mut movie, "main.gotoAndPlay", &[Arg::str("On")]);
        call(&mut movie, "main.bar_mc.gotoAndPlay", &[Arg::str("ScrollOn")]);
        movie.vm.set_path("main.version_txt.text", &Arg::str(""));
        Some(PromptBar { movie, dict: a.dict.clone() })
    }

    /// `title` and `help` are `TEXT_*` keys or literal text; the buttons are `TEXT_SELECT` (A, Enter) and `TEXT_BACK` (B, Esc).
    pub fn set(&mut self, title: &str, help: &str) {
        let (title, help) = (self.dict.text(title).trim().to_string(), self.dict.text(help).trim().to_string());
        let vm = &mut self.movie.vm;
        vm.set_path("main.bar_mc.title_mc.helpText1_txt.text", &Arg::Str(title));
        vm.set_path("main.bar_mc.help_mc.helpText1_txt.text", &Arg::Str(help));
        for (button, key, cap) in [("buttonA_mc", "TEXT_SELECT", "ENTER"), ("buttonB_mc", "TEXT_BACK", "ESC")] {
            vm.set_path(&format!("main.bar_mc.{button}.icon_mc.keyText_txt.text"), &Arg::str(cap));
            vm.set_path(&format!("main.bar_mc.{button}.text_txt.text"), &Arg::str(self.dict.text(key)));
            vm.set_path(&format!("main.bar_mc.{button}._alpha"), &Arg::Num(100.0));
            let _ = vm.invoke(&format!("main.bar_mc.{button}.icon_mc.gotoAndStop"), &[Arg::str("PC_GenKey")]);
        }
    }

    pub fn advance(&mut self, dt: f64) {
        self.movie.advance(dt);
    }

    pub fn draw(&self, c: &mut Canvas) {
        let k = c.w as f32 / self.movie.stage.0;
        self.movie.render(c, &[k, 0.0, 0.0, k, 0.0, (c.h as f32 - self.movie.stage.1 * k) / 2.0], &Options::default());
    }
}

/// Cards of the original main menu **[obs]** `TEXT_SEASON`, `TEXT_QUICKPLAY`, `TEXT_ONLINE` (the two keys with a `_HELP` twin
/// are the ones read off the screenshots); the rest of the original list is **[?]**.
pub const ORIGINAL_CARDS: [(&str, &str); 5] = [
    ("TEXT_SEASON", "TEXT_SEASON_HELP"),
    ("TEXT_QUICKPLAY", "TEXT_QUICKPLAY_HELP"),
    ("TEXT_ONLINE", "TEXT_ONLINE_HELP"),
    ("TEXT_STATISTICS", "TEXT_STATISTICS_HELP"),
    ("TEXT_OPTIONS", "TEXT_OPTIONS_HELP"),
];

/// The ten cards of the exe's main menu, in order **[obs]** (parallel tables of `cMainMenu`: names `0xd0fd00`, help `0xd0fd50`, videos `0xd0fda0`):
/// name key, help key, number `n` of `Screens/MainMenu/FE_MM_Generic<n>.bik`.
pub const MAIN_MENU_CARDS: [(&str, &str, u32); 10] = [
    ("TEXT_SEASON", "TEXT_SEASON_HELP", 1),
    ("TEXT_QUICKPLAY", "TEXT_QUICKPLAY_HELP", 2),
    ("TEXT_ONLINE", "TEXT_FE_online_play_NAME_HELP", 3),
    ("TEXT_LAN", "TEXT_LAN_HELP", 7),
    ("TEXT_PROFILE", "TEXT_PROFILE_HELP", 8),
    ("TEXT_SPLIT_SCREEN", "TEXT_SPLIT_SCREEN_HELP", 4),
    ("TEXT_OPTIONS", "TEXT_OPTIONS_HELP", 5),
    ("TEXT_CONTROLS", "TEXT_CONTROLS_HELP", 9),
    ("TEXT_EXTRAS", "TEXT_EXTRAS_HELP", 6),
    ("TEXT_QUIT", "TEXT_QUIT_HELP", 10),
];

pub struct MainMenu {
    pub cards: Vec<Movie>,
    pub bar: PromptBar,
    pub selected: usize,
    dict: Rc<Dict>,
    keys: Vec<(&'static str, &'static str)>,
}

impl MainMenu {
    pub fn new(a: &Assets, src: &dyn Source, keys: &[(&'static str, &'static str)]) -> Option<MainMenu> {
        let bar = PromptBar::new(a, src)?;
        let mut cards = Vec::new();
        for _ in keys {
            cards.push(a.movie(src, path::MEDIA_MODULE)?);
        }
        let mut m = MainMenu { cards, bar, selected: 0, dict: a.dict.clone(), keys: keys.to_vec() };
        m.apply();
        Some(m)
    }

    fn apply(&mut self) {
        for (i, (m, (key, _))) in self.cards.iter_mut().zip(&self.keys).enumerate() {
            let label = self.dict.text(key).to_string();
            call(m, "SetActive", &[Arg::Str(label), Arg::Bool(i == self.selected)]);
        }
        let help = self.keys[self.selected].1;
        self.bar.set("TEXT_MAIN_MENU", if self.dict.get(help).is_some() { help } else { "" });
    }

    /// Number `n` of `FE_MM_Generic<n>.bik` of card `i` (the card's key in [`MAIN_MENU_CARDS`]).
    pub fn video_index(&self, i: usize) -> Option<u32> {
        let key = self.keys.get(i)?.0;
        MAIN_MENU_CARDS.iter().find(|c| c.0 == key).map(|c| c.2)
    }

    /// Only the prompt bar: the cards are the 3D models of the layer.
    pub fn draw_bar(&self, c: &mut Canvas) {
        self.bar.draw(c);
    }

    pub fn select(&mut self, i: usize) {
        self.selected = i.min(self.cards.len() - 1);
        self.apply();
    }

    pub fn advance(&mut self, dt: f64) {
        for c in &mut self.cards {
            c.advance(dt);
        }
        self.bar.advance(dt);
    }

    /// Flat layout of the carousel: the active card large on the left third, the others in a row to its right.
    pub fn draw(&self, c: &mut Canvas) {
        let h = c.h as f32;
        let (big, small) = (h * 0.52, h * 0.32);
        let mut x = c.w as f32 * 0.40;
        for (i, m) in self.cards.iter().enumerate() {
            let side = if i == self.selected { big } else { small };
            let (ox, oy) = if i == self.selected { (c.w as f32 * 0.12, h * 0.14) } else { (x, h * 0.26) };
            if i != self.selected {
                x += small * 0.64;
            }
            let k = side / m.stage.1;
            m.render(c, &[k, 0.0, 0.0, k, ox, oy], &Options::default());
        }
        self.bar.draw(c);
    }
}

/// HUD labels from the string table (`TEXT_LAP`, `TEXT_POSITION_n_SUFFIX`), replacing the screenshot-derived `Labels::french`.
pub fn hud_labels(d: &Dict) -> ss_hud::feed::Labels {
    ss_hud::feed::Labels { lap: d.text("TEXT_LAP").into(), ordinal: [1, 2, 3, 4].map(|n| d.text(&format!("TEXT_POSITION_{n}_SUFFIX")).into()) }
}
