//! The menu flow of the sandbox (docs/47 section 6): `ss-frontend` menus drawn by the overlay pass, with the lists the data offers.
//! Behind `--menu` in `ss-native`; the race starts from the `Selection` the menu returns.
use crate::archives::entry;
use ss_assets::ark::{find, ArkSource};
pub use ss_career::{Outcome, Played};
use ss_career::data::{car_ids, Catalog, Season};
use ss_career::original::{import, Names};
use ss_career::{Career, Profile};
use ss_frontend::menu::{Menu, MenuData};
use ss_frontend::screens::{Language, Source};
use ss_hud::Canvas;
use ss_render::overlay::Overlay;
use ss_settings::{Env, Settings, Storage};

/// The extracted-folder naming of `resident.ark` over the archive: `_unnamed/<hash>.<ext>` for the entries without a path, else the path.
pub struct ResidentSource<'a>(pub &'a dyn ArkSource);

impl Source for ResidentSource<'_> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        match path.strip_prefix("_unnamed/") {
            Some(f) => {
                let hash = u32::from_str_radix(f.get(..8)?, 16).ok()?;
                find(self.0.entries(), hash).filter(|e| e.stored > 0).and_then(|e| self.0.read(e))
            }
            None => entry(self.0, path),
        }
    }
}

/// Levels the sandbox can load (docs/34).
pub const TRACKS: [(&str, &str); 5] = [("downtown", "DOWNTOWN"), ("docks", "DOCKS"), ("airport_test_03", "AIRPORT"), ("powerplant", "POWER PLANT"), ("graveyard", "GRAVEYARD")];

/// Survival levels: reached through the season only (docs/51 section 9).
pub const SEASON_TRACKS: [&str; 4] = ["nem_downtown", "nem_graveyard", "nem_storm", "nem_warehouse"];

/// Vehicle ids of `vehicles/vehicledatabase.xml` in `CarSelectOrder`, lower case.
pub fn vehicle_ids(xml: &str) -> Vec<String> {
    let attr = |tag: &str, k: &str| tag.split_once(&format!(" {k}=\"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.to_string());
    let mut v: Vec<(u32, String)> = xml
        .split("<Car ")
        .skip(1)
        .filter_map(|t| {
            let t = &format!(" {t}");
            Some((attr(t, "CarSelectOrder").and_then(|o| o.parse().ok()).unwrap_or(u32::MAX), attr(t, "ID")?.to_ascii_lowercase()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|c| c.1).collect()
}

pub fn menu_data(resident: &dyn ArkSource) -> MenuData {
    let cars = entry(resident, "vehicles/vehicledatabase.xml").map(|b| vehicle_ids(&String::from_utf8_lossy(&b))).unwrap_or_default();
    MenuData {
        modes: vec!["TEXT_GAMEMODE_NAME_RACE".into()],
        tracks: TRACKS.iter().map(|t| (t.0.to_string(), t.1.to_string())).collect(),
        season_tracks: SEASON_TRACKS.iter().map(|t| t.to_string()).collect(),
        cars: cars.into_iter().map(|c| (c.clone(), c.replace('_', " ").to_ascii_uppercase())).collect(),
    }
}

/// [`MenuLayer::pre_race`] on a bare menu.
pub fn pre_race(menu: &mut Menu, resident: &dyn ArkSource, base: crate::Options) {
    let Some(sel) = menu.pending_pre_race() else { return };
    let request = sel.event.and_then(|e| menu.career()?.season.rig_request(e).map(|(sub, rig)| (sub.to_ascii_lowercase(), rig.to_owned())));
    let (subtrack, light_rig) = request.map_or((base.subtrack, None), |(sub, rig)| (sub, Some(rig)));
    let options = crate::mode::options(resident, menu.career(), sel.event, crate::Options { level: sel.track, car: sel.car, race: true, subtrack, light_rig, ..base });
    let generated = options.time_trial.or(options.survival).or(options.heli);
    menu.show_pre_race(&ResidentSource(resident), generated, options.laps, options.subtrack);
}

/// Menu canvas size; the overlay pass scales it to the window.
const SIZE: (usize, usize) = (1280, 720);

pub struct MenuLayer {
    pub menu: Menu,
    overlay: Overlay,
    backdrop: Option<crate::frontend3d::Backdrop>,
    lit: bool,
}

impl MenuLayer {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, lang: Language, settings: Settings, env: Env, storage: Box<dyn Storage>) -> Result<MenuLayer, String> {
        Self::with_tracks(device, format, resident, lang, settings, env, storage, &|_| true)
    }

    /// As [`MenuLayer::new`], offering only the tracks `keep` accepts (a browser holds the archives of the levels the user picked).
    #[allow(clippy::too_many_arguments)]
    pub fn with_tracks(device: &wgpu::Device, format: wgpu::TextureFormat, resident: &dyn ArkSource, lang: Language, settings: Settings, env: Env, storage: Box<dyn Storage>, keep: &dyn Fn(&str) -> bool) -> Result<MenuLayer, String> {
        let mut data = menu_data(resident);
        data.tracks.retain(|t| keep(&t.0));
        data.season_tracks.retain(|t| keep(t));
        let menu = Menu::new(&ResidentSource(resident), lang, data, settings, env, storage).ok_or("the front-end movies or string table are missing from resident.ark")?;
        Ok(MenuLayer { menu, overlay: Overlay::new(device, format), backdrop: None, lit: false })
    }

    /// Rebuilds what lives on the GPU for a new device (`Renderer::recycled`), keeping the menu state; the backdrop is gone, attach a new one.
    pub fn rebind(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        self.overlay = Overlay::new(device, format);
        self.backdrop = None;
        self.lit = false;
    }

    /// Draws the front-end 3D layers behind the menus (native GPU path); `movies` is `data/movies` of the game folder.
    pub fn attach_backdrop(&mut self, resident: &dyn ArkSource, movies: std::path::PathBuf, format: wgpu::TextureFormat) -> Result<(), String> {
        self.backdrop = Some(crate::frontend3d::Backdrop::new(resident, movies, format)?);
        Ok(())
    }

    /// The 3D backdrop taken out for an asynchronous load (the menu draws without it meanwhile) and put back with [`MenuLayer::put_backdrop`].
    pub fn take_backdrop(&mut self) -> Option<crate::frontend3d::Backdrop> {
        self.backdrop.take()
    }

    pub fn put_backdrop(&mut self, b: crate::frontend3d::Backdrop) {
        self.backdrop = Some(b);
    }

    /// What [`crate::frontend3d::Backdrop::prepare_with`] needs for the current screen: stage, card count, selected card, selected car.
    pub fn backdrop_view(&self) -> (ss_frontend::flow::Stage, usize, usize, Option<String>) {
        (self.menu.flow.stage, self.menu.main_menu().cards.len(), self.menu.main_menu().selected, self.menu.selected_car().map(str::to_owned))
    }

    /// Loads the layer of the current screen when it is new; call once per frame before [`MenuLayer::draw`].
    pub async fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, resident: &dyn ArkSource, size: (u32, u32)) {
        if let Some(b) = &mut self.backdrop {
            b.prepare(device, queue, resident, self.menu.flow.stage, self.menu.main_menu(), self.menu.selected_car(), size).await;
            for l in b.log.drain(..) {
                eprintln!("{l}");
            }
        }
    }

    /// Attaches the season (docs/49). `store` holds the port profile; when it is empty, `original` (the bytes of an original `.sav`, read only) is imported
    /// and written there. Returns what the profile parser and the importer reported.
    pub fn attach_career(&mut self, resident: &dyn ArkSource, store: Box<dyn Storage>, original: Option<&[u8]>) -> Result<Vec<String>, String> {
        let text = |p: &str| entry(resident, p).map(|b| String::from_utf8_lossy(&b).into_owned());
        let season = Season::parse(&text("ui/logic/season.xml").ok_or("ui/logic/season.xml is missing from resident.ark")?);
        let catalog = text("ui/logic/trackfiltration.xml").map(|x| Catalog::parse(&x)).unwrap_or_default();
        let mut store = store;
        let (profile, warnings) = match (store.load(), original) {
            (Some(t), _) => Profile::parse(&t),
            (None, Some(raw)) => {
                let cars = text("vehicles/vehicledatabase.xml").map(|x| car_ids(&x)).unwrap_or_default();
                let imp = import(raw, &Names::from_catalog(&catalog, &cars)).map_err(|e| format!("original save: {e}"))?;
                (imp.profile, imp.warnings)
            }
            (None, None) => (Profile::named("Player"), Vec::new()),
        };
        let mut career = Career::new(season, profile);
        career.boards = text("ui/network/leaderboard_def.xml").map(|x| ss_career::Boards::parse(&x)).unwrap_or_default();
        store.store(&career.profile.to_text())?;
        self.menu.attach_career(&ResidentSource(resident), career, store).ok_or("the season card movie is missing")?;
        Ok(warnings)
    }

    /// Result hook: records the race `outcome` of season event `event` (`Selection::event`) and rewrites the profile.
    pub fn record_outcome(&mut self, event: (usize, usize), outcome: &ss_career::Outcome) -> Option<ss_career::Reward> {
        self.menu.record_outcome(event, outcome)
    }

    /// Shows the pre-race screen of the race just chosen (docs/49 section 5e.1), if the menu waits for one: `base` is the host's options before the selection, from which the
    /// race's options (the mode's laps and generated results) are built the way the host builds them to start it. Call it every update; it does nothing otherwise.
    pub fn pre_race(&mut self, resident: &dyn ArkSource, base: crate::Options) {
        pre_race(&mut self.menu, resident, base);
    }

    /// `size` and `dt` (seconds) feed the 3D backdrop, when there is one.
    /// End of any race: career, local leaderboard, profile and the results screen (docs/49 section 5d).
    pub fn finish_race(&mut self, resident: &dyn ArkSource, played: &ss_career::Played, outcome: &ss_career::Outcome) -> Option<&ss_career::Summary> {
        self.menu.finish_race(&ResidentSource(resident), played, outcome)
    }

    pub fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, view: &wgpu::TextureView, size: (u32, u32), dt: f32) {
        self.lit = self.backdrop.as_mut().is_some_and(|b| b.render(device, queue, view, size, dt));
        let mut canvas = Canvas::new(SIZE.0, SIZE.1);
        self.menu.draw_over(&mut canvas, self.lit);
        let (over, add) = canvas.to_overlay();
        self.overlay.upload(queue, SIZE.0 as u32, SIZE.1 as u32, &over, &add);
        let mut enc = device.create_command_encoder(&Default::default());
        if !self.lit {
            drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("menu_clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.02, g: 0.02, b: 0.04, a: 1.0 }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
            }));
        }
        self.overlay.draw(&mut enc, view);
        queue.submit([enc.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vehicle_ids_follow_the_select_order() {
        let xml = r#"<Root><Car ID="Musclecar_02" X="1" CarSelectOrder="9"/>
 <Car ID="Musclecar_01" Lives="3" CarSelectOrder="1"/><Car ID="NoOrder"/></Root>"#;
        assert_eq!(vehicle_ids(xml), ["musclecar_01", "musclecar_02", "noorder"]);
    }
}
