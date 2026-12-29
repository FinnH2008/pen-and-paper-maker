//! Pen & Paper Maker als native Windows-App: eine exe, Spielleitung ist zugleich Server.
//! Schalter (für Tests): `--lokal` (nur dieser Rechner), `--daten ORDNER`, `--demo` (Beispielabenteuer sofort öffnen),
//! `--beitreten DATEI|TICKET`, `--name NAME`, `--passwort WORT`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod art;
mod icons;
mod map;
mod session;
mod store;
mod terrain;
mod theme;
mod ui;
mod widgets;

fn main() -> eframe::Result {
    let args = ui::Args::parse(std::env::args().skip(1));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Pen & Paper Maker")
            .with_app_id("penandpaper")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let result = eframe::run_native("Pen & Paper Maker", options, Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, args)))));
    #[cfg(windows)]
    if let Err(e) = &result {
        // ohne Konsole sonst unsichtbar
        rfd::MessageDialog::new().set_title("Pen & Paper Maker").set_description(format!("Die App konnte nicht starten:\n{e}")).show();
    }
    result
}
