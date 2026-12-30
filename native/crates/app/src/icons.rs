//! Mitgelieferte Symbole (game-icons `gi:` und Emoji `em:`) als SVG-Körper, per resvg gerastert.
use std::collections::HashMap;
use std::io::Read;
use std::sync::{LazyLock, Mutex};
use tiny_skia::{Pixmap, Transform};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

#[derive(serde::Deserialize)]
struct Index {
    chunk: usize,
    size: u32,
    names: Vec<String>,
}

fn unpack(file: &str) -> Option<String> {
    let data = ICON_FILES.iter().find(|f| f.0 == file)?.1;
    let mut out = String::new();
    flate2::read::DeflateDecoder::new(data).read_to_string(&mut out).ok()?;
    Some(out)
}

struct Set {
    index: Index,
    pos: HashMap<String, usize>,
}

fn load_set(name: &str) -> Option<Set> {
    let index: Index = serde_json::from_str(&unpack(&format!("{name}-index"))?).ok()?;
    let pos = index.names.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
    Some(Set { index, pos })
}

static GI: LazyLock<Option<Set>> = LazyLock::new(|| load_set("gi"));
static EM: LazyLock<Option<Set>> = LazyLock::new(|| load_set("em"));
type Chunk = HashMap<String, String>;
static CHUNKS: LazyLock<Mutex<HashMap<String, Chunk>>> = LazyLock::new(Default::default);

/// Vollständiges SVG zu `gi:name` / `em:name`; `color` ersetzt `currentColor`.
fn svg(art: &str, color: &str, px: u32) -> Option<String> {
    let (set_name, name) = art.split_once(':')?;
    let set = match set_name {
        "gi" => GI.as_ref()?,
        "em" => EM.as_ref()?,
        _ => return None,
    };
    let i = *set.pos.get(name)?;
    let key = format!("{set_name}-{}", i / set.index.chunk);
    let mut chunks = CHUNKS.lock().ok()?;
    if !chunks.contains_key(&key) {
        let chunk: Chunk = serde_json::from_str(&unpack(&key)?).ok()?;
        chunks.insert(key.clone(), chunk);
    }
    let body = chunks.get(&key)?.get(name)?;
    let s = set.index.size;
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 {s} {s}\">{}</svg>",
        body.replace("currentColor", color)
    ))
}

/// Rastert ein Symbol auf `px` × `px` (premultipliziertes RGBA).
pub fn render(art: &str, color: &str, px: u32) -> Option<Pixmap> {
    let px = px.clamp(4, 512);
    let text = svg(art, color, px)?;
    let tree = resvg::usvg::Tree::from_str(&text, &Default::default(), &Default::default()).ok()?;
    let mut pm = Pixmap::new(px, px)?;
    let size = tree.size();
    resvg::render(&tree, Transform::from_scale(px as f32 / size.width(), px as f32 / size.height()), &mut pm.as_mut());
    Some(pm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbole_werden_gerastert() {
        for art in ["gi:crown", "gi:dice-twenty-faces-twenty", "gi:fog"] {
            let pm = render(art, "#ff0000", 32).unwrap_or_else(|| panic!("{art} fehlt"));
            assert!(pm.data().chunks(4).any(|p| p[3] > 0 && p[0] > 0));
        }
        assert!(render("gi:gibt-es-nicht", "#fff", 32).is_none());
        assert!(render("em:abacus", "#fff", 32).is_some());
    }

    /// Jedes in der Oberfläche und den Daten benutzte Symbol muss es geben.
    #[test]
    fn regelwerk_symbole_vorhanden() {
        for s in pnp_core::data::systems() {
            for c in &s.conditions {
                assert!(render(&c.icon, "#fff", 16).is_some(), "{}", c.icon);
            }
        }
        for name in crate::art::UI_ICONS.iter().chain(&crate::ui::figuren::PORTRAITS) {
            assert!(render(&format!("gi:{name}"), "#fff", 16).is_some(), "{name}");
        }
    }
}
