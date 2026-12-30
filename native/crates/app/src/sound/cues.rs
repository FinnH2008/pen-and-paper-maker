//! Welche Geräusche zu einem Kampf- oder Zaubereffekt gehören.
use pnp_core::FxHit;

/// (Sekunden nach Beginn des Effekts, Geräusch)
pub fn fx(element: &str, form: &str, hits: &[FxHit]) -> Vec<(f32, &'static str)> {
    let first = match (element, form) {
        ("waffe", "hieb") => Some("sword"),
        ("waffe", "schuss") => Some("arrow"),
        ("waffe", _) => None,
        (_, "beschwoerung") => Some("teleport"),
        ("feuer", _) => Some("fireball"),
        ("blitz", "strahl" | "kette" | "linie") => Some("laser"),
        ("blitz", _) => Some("thunder"),
        ("frost", _) => Some("glass"),
        ("wasser", _) => Some("splash"),
        ("erde", _) => Some("explosion"),
        ("klang", _) => Some("bell"),
        ("schatten" | "geist", _) => Some("heartbeat"),
        _ => Some("magic"),
    };
    let mut out: Vec<(f32, &'static str)> = first.into_iter().map(|s| (0.0, s)).collect();
    let any = |kind: &str| hits.iter().any(|h| h.kind == kind);
    if any("heal") {
        out.push((0.25, "heal"));
    }
    if any("dmg") {
        out.push((0.35, "hit"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeder_effekt_nennt_vorhandene_geraeusche() {
        let hit = |kind: &str| FxHit { x: 0.0, y: 0.0, text: String::new(), kind: kind.into() };
        let hits = [hit("dmg"), hit("heal")];
        for element in ["waffe", "feuer", "frost", "blitz", "erde", "wasser", "wind", "licht", "schatten", "natur", "gift", "saeure", "klang", "geist", "kraft", "?"] {
            for form in ["hieb", "schuss", "beruehrung", "strahl", "kugel", "beschwoerung"] {
                for (_, id) in fx(element, form, &hits) {
                    assert!(pnp_audio::SFX.iter().any(|s| s.id == id), "{id}");
                }
            }
        }
        assert_eq!(fx("waffe", "hieb", &[hit("miss")]), [(0.0, "sword")]);
    }
}
