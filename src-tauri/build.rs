use std::env;

/// Nur diese Befehle dürfen aus der Oberfläche aufgerufen werden (siehe capabilities/main.json).
const COMMANDS: &[&str] = &[
    "ai_specs",
    "ai_models",
    "ai_download",
    "ai_cancel_download",
    "ai_delete",
    "ai_load",
    "ai_unload",
    "ai_status",
    "ai_generate",
    "ai_stop",
    "speech_models",
    "stt_transcribe",
    "tts_voices",
    "tts_speak",
];

fn main() {
    // vulkan-1.dll erst bei Bedarf laden: Ohne Grafiktreiber fehlt sie, und die App muss trotzdem starten.
    let is = |key: &str, want: &str| env::var(key).is_ok_and(|v| v == want);
    if env::var_os("CARGO_FEATURE_VULKAN").is_some()
        && is("CARGO_CFG_TARGET_OS", "windows")
        && is("CARGO_CFG_TARGET_ENV", "msvc")
    {
        println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }

    let attributes = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attributes).expect("tauri-build fehlgeschlagen");
}
