//! The title and main-menu movies driven the way the screens do (docs/47 section 3), drawn on an `ss-hud` canvas.
use std::rc::Rc;

use ss_gfx_formats::GfxFile;
use ss_gfx_vm::Arg;
use ss_hud::{Canvas, FontLib, Movie, Options};

use crate::{Bank, Dict};

/// Archive paths (relative to the extracted `resident.ark`) the front-end needs.
pub mod path {
    pub const FONT_LIB: &str = "_unnamed/48533c4e.gfx";
    pub const BANKS: [&str; 2] = ["_unnamed/8ffc02ac.sxet", "_unnamed/b51ef6db.sxet"];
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

pub struct Assets {
    pub lib: FontLib,
    pub dict: Rc<Dict>,
    pub bank: Rc<Bank>,
}

impl Assets {
    pub fn load(src: &dyn Source, lang: Language) -> Option<Assets> {
        let lib = FontLib::new(&GfxFile::parse(&src.read(path::FONT_LIB)?).ok()?);
        let dict = Rc::new(Dict::parse(src.read(lang.dict_path())?)?);
        let mut bank = Bank::default();
        for p in path::BANKS {
            if let Some(b) = src.read(p) {
                bank.add_sxet(&b)?;
            }
        }
        Some(Assets { lib, dict, bank: Rc::new(bank) })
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

/// One card of the main-menu carousel: `TEXT_*` key of its label.
pub const MAIN_MENU_CARDS: [&str; 5] = ["TEXT_SEASON", "TEXT_QUICKPLAY", "TEXT_ONLINE", "TEXT_STATISTICS", "TEXT_OPTIONS"];

pub struct MainMenu {
    pub cards: Vec<Movie>,
    pub bar: Movie,
    pub selected: usize,
    dict: Rc<Dict>,
    help: Vec<&'static str>,
}

impl MainMenu {
    pub fn new(a: &Assets, src: &dyn Source) -> Option<MainMenu> {
        let mut bar = a.movie(src, path::PROMPT_BAR)?;
        call(&mut bar, "main.gotoAndPlay", &[Arg::str("On")]);
        call(&mut bar, "main.bar_mc.gotoAndPlay", &[Arg::str("ScrollOn")]);
        let mut cards = Vec::new();
        for _ in MAIN_MENU_CARDS {
            cards.push(a.movie(src, path::MEDIA_MODULE)?);
        }
        let mut m = MainMenu { cards, bar, selected: 0, dict: a.dict.clone(), help: vec!["TEXT_SEASON_HELP", "TEXT_QUICKPLAY_HELP"] };
        m.apply();
        Some(m)
    }

    fn apply(&mut self) {
        for (i, (m, key)) in self.cards.iter_mut().zip(MAIN_MENU_CARDS).enumerate() {
            let label = self.dict.text(key).to_string();
            call(m, "SetActive", &[Arg::Str(label), Arg::Bool(i == self.selected)]);
        }
        let title = self.dict.text("TEXT_MAIN_MENU").to_string();
        let help = self.help.get(self.selected).map_or(String::new(), |k| self.dict.text(k).trim().to_string());
        self.bar.vm.set_path("main.bar_mc.title_mc.helpText1_txt.text", &Arg::Str(title));
        for (button, key, cap) in [("buttonA_mc", "TEXT_SELECT", "ENTER"), ("buttonB_mc", "TEXT_BACK", "ESC")] {
            self.bar.vm.set_path(&format!("main.bar_mc.{button}.icon_mc.keyText_txt.text"), &Arg::str(cap));
            self.bar.vm.set_path(&format!("main.bar_mc.{button}.text_txt.text"), &Arg::str(self.dict.text(key)));
            self.bar.vm.set_path(&format!("main.bar_mc.{button}._alpha"), &Arg::Num(100.0));
            let _ = self.bar.vm.invoke(&format!("main.bar_mc.{button}.icon_mc.gotoAndStop"), &[Arg::str("PC_GenKey")]);
        }
        self.bar.vm.set_path("main.bar_mc.help_mc.helpText1_txt.text", &Arg::Str(help));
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
        let k = c.w as f32 / self.bar.stage.0;
        self.bar.render(c, &[k, 0.0, 0.0, k, 0.0, (h - self.bar.stage.1 * k) / 2.0], &Options::default());
    }
}

/// HUD labels from the string table (`TEXT_LAP`, `TEXT_POSITION_n_SUFFIX`), replacing the screenshot-derived `Labels::french`.
pub fn hud_labels(d: &Dict) -> ss_hud::feed::Labels {
    ss_hud::feed::Labels { lap: d.text("TEXT_LAP").into(), ordinal: [1, 2, 3, 4].map(|n| d.text(&format!("TEXT_POSITION_{n}_SUFFIX")).into()) }
}
