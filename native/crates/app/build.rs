//! Packt die Symboldateien aus assets/icons komprimiert ins Programm, dazu die freiwilligen Bilder aus assets/ui.
use std::{env, fs, io::Write, path::PathBuf};

fn main() {
    let src = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../../assets/icons");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}", src.display());
    let mut names: Vec<String> = fs::read_dir(&src)
        .expect("assets/icons")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".json").map(String::from))
        .collect();
    names.sort();
    let mut list = String::from("pub static ICON_FILES: &[(&str, &[u8])] = &[\n");
    for n in names {
        let data = fs::read(src.join(format!("{n}.json"))).expect("Symboldatei");
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(&data).unwrap();
        let file = out.join(format!("{n}.bin"));
        fs::write(&file, enc.finish().unwrap()).unwrap();
        list.push_str(&format!("    (\"{n}\", include_bytes!({:?})),\n", file.display().to_string()));
    }
    list.push_str("];\n");
    fs::write(out.join("icons.rs"), list).unwrap();

    // Eigene Bilder für die Oberfläche; fehlen sie, zeichnet das Programm selbst (assets/ui/README.md).
    let ui = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../../assets/ui");
    let mut list = String::from("static UI_ART: &[(&str, &[u8])] = &[\n");
    // PNP_OHNE_GRAFIKEN=1 baut ohne sie, um die gezeichnete Fassung zu prüfen
    println!("cargo:rerun-if-env-changed=PNP_OHNE_GRAFIKEN");
    let bare = env::var_os("PNP_OHNE_GRAFIKEN").is_some();
    if ui.is_dir() && !bare {
        println!("cargo:rerun-if-changed={}", ui.display());
        let mut add = |dir: &PathBuf, prefix: &str| {
            let mut files: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).collect();
            files.sort();
            for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "png" || e == "jpg")) {
                let name = format!("{prefix}{}", f.file_stem().unwrap().to_string_lossy());
                list.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", f.canonicalize().unwrap().display().to_string()));
            }
        };
        add(&ui, "");
        add(&ui.join("portraits"), "portraits/");
        add(&ui.join("props"), "props/");
        for d in ["portraits", "props"] {
            println!("cargo:rerun-if-changed={}", ui.join(d).display());
        }
    }
    list.push_str("];\n");
    let map = if bare { None } else { fs::read_to_string(ui.join("props/map.json")).ok() }.unwrap_or_else(|| "{}".into());
    list.push_str(&format!("/// art-Kennung → gemaltes Kartenobjekt\npub static PROP_MAP: &str = {map:?};\n"));
    fs::write(out.join("ui_art.rs"), list).unwrap();

    // Ohne Grafiktreiber fehlt vulkan-1.dll: erst beim ersten Zugriff laden, sonst startet die exe nicht
    let msvc = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
    if msvc && env::var_os("CARGO_FEATURE_KI").is_some() {
        println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }

    // Symbol der exe
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("assets/app.rc", embed_resource::NONE).manifest_optional().unwrap();
    }
}
