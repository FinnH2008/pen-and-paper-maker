//! Packt die Symboldateien aus assets/icons komprimiert ins Programm.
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
}
