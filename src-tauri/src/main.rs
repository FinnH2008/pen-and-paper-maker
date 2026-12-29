// Kein Konsolenfenster in der fertigen Windows-App
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    pnpm_app::run();
}
