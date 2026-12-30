//! Pen & Paper Maker als native Windows-App: eine exe, Spielleitung ist zugleich Server.
//! Schalter (für Tests): `--lokal` (nur dieser Rechner), `--daten ORDNER`, `--demo` (Beispielabenteuer sofort öffnen),
//! `--beitreten DATEI|TICKET`, `--name NAME`, `--passwort WORT`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod art;
mod assets;
mod imaging;
mod ki;
mod design;
mod fight;
mod icons;
mod map;
mod session;
mod sheet;
mod sound;
mod settings;
mod store;
mod terrain;
mod theme;
mod ui;
mod update;
mod voice;

fn app_icon() -> egui::IconData {
    design::picture("logo").map_or_else(egui::IconData::default, |i| egui::IconData {
        rgba: i.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect(),
        width: i.resolution()[0] as u32,
        height: i.resolution()[1] as u32,
    })
}

fn main() -> eframe::Result {
    update::clean_up_later();
    let args = ui::Args::parse(std::env::args().skip(1));
    // Fensterlage und VSync müssen feststehen, bevor das Fenster entsteht
    let prefs = store::Store::new(args.data.clone().unwrap_or_else(store::default_dir)).prefs();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Pen & Paper Maker")
        .with_app_id("penandpaper")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([900.0, 600.0])
        .with_drag_and_drop(true)
        .with_fullscreen(prefs.gfx.fullscreen)
        .with_icon(app_icon());
    if let Some(geo) = prefs.layout.main {
        viewport = geo.apply(viewport);
    }
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    // Mehrere Fenster mit VSync würden sich gegenseitig ausbremsen; dann regelt die Bildgrenze
    options.glow_options.vsync = prefs.gfx.vsync && !prefs.layout.any_open();
    let result = eframe::run_native("Pen & Paper Maker", options, Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, args)))));
    #[cfg(windows)]
    if let Err(e) = &result {
        // ohne Konsole sonst unsichtbar
        rfd::MessageDialog::new().set_title("Pen & Paper Maker").set_description(format!("Die App konnte nicht starten:\n{e}")).show();
    }
    result
}
