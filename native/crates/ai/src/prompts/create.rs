//! Figuren mit KI-Hilfe erschaffen: Charakter, eigene Geschichte und eine gut unterscheidbare Stimme.

use super::lines::{entries, gender, norm, numbers, tidy};
use super::{clip, msg, Message, NpcDraft, Role};
use crate::speech::voices;

/// Stimmfilter, die zu Wesen passen (Kennungen wie in pnp-audio, ohne "silence")
pub const VOICE_FILTERS: [&str; 9] = ["hex", "demon", "fairy", "ghost", "robot", "giant", "water", "radio", "cave"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct VoiceChoice {
    /// id aus `pnp_ai::voices()` (enthält schon die Tonhöhe: "-tief"/"-hoch")
    pub voice: String,
    pub speed: f32,
    /// Stimmfilter oder leer
    pub fx: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NpcCreation {
    /// `gender`: "f", "m" oder ""
    pub name: String,
    pub gender: &'static str,
    pub desc: String,
    pub persona: String,
    /// Sprechweise
    pub manner: String,
    /// Lebensgeschichte
    pub story: String,
    pub knows: String,
    pub secret: String,
    pub goal: String,
    pub voice: VoiceChoice,
}

impl NpcCreation {
    /// Als schlichte Figur: Sprechweise zur Persönlichkeit, Geheimnis zum Wissen. Die Geschichte bleibt extra.
    pub fn draft(&self) -> NpcDraft {
        let with = |a: &str, label: &str, b: &str| {
            if b.is_empty() {
                a.to_string()
            } else {
                format!("{a}\n{label}: {b}").trim().to_string()
            }
        };
        NpcDraft {
            name: self.name.clone(),
            desc: self.desc.clone(),
            persona: with(&self.persona, "Sprechweise", &self.manner),
            knows: with(&self.knows, "Geheimnis", &self.secret),
            goal: self.goal.clone(),
            gender: self.gender,
        }
    }
}

/// Sucht die Stimme, die sich am besten von den vergebenen abhebt. `pitch`: "tief", "hoch" oder "".
pub fn pick_voice(gender: &str, pitch: &str, speed: f32, fx: &str, taken: &[VoiceChoice]) -> VoiceChoice {
    let base = |id: &str| id.split('-').next().unwrap_or_default().to_string();
    let wanted = match pitch {
        "tief" | "hoch" => format!("-{pitch}"),
        _ => String::new(),
    };
    let score = |id: &str| {
        let same = taken.iter().filter(|t| t.voice == id && t.fx == fx).count();
        let sound = taken.iter().filter(|t| base(&t.voice) == base(id)).count();
        let off = usize::from(id[base(id).len()..] != wanted);
        same * 100 + sound * 10 + off * 5
    };
    let voice = voices()
        .into_iter()
        .filter(|v| gender.is_empty() || v.gender == gender)
        .map(|v| v.id)
        .min_by_key(|id| score(id))
        .unwrap_or_else(|| "m1".into());
    // Sind alle Stimmen vergeben, unterscheidet wenigstens das Tempo
    let used = taken.iter().filter(|t| t.voice == voice && t.fx == fx).count();
    let shift = [0.0, 0.12, -0.12, 0.22][used % 4];
    VoiceChoice { voice, speed: (speed + shift).clamp(0.6, 1.6), fx: fx.into() }
}

/// `others`: schon vorhandene Figuren (Name, Persönlichkeit), damit die neue anders wird.
pub fn create_npc_messages(wish: &str, context: &str, others: &[(String, String)]) -> Vec<Message> {
    let system = format!(
        "Du erfindest eine unverwechselbare Figur für ein Pen-&-Paper auf Deutsch, mit eigener Geschichte, Ecken und \
         Widersprüchen. Antworte nur in diesem Format:\n\
         NAME: \nGESCHLECHT: w, m oder d\nAUSSEHEN: 1-2 Sätze\nPERSÖNLICHKEIT: Charakterzüge und Marotten\n\
         SPRECHWEISE: wie die Figur redet, mit einer typischen Redewendung\n\
         GESCHICHTE: was sie erlebt hat, 4-8 Sätze\nWISSEN: was sie weiß und erzählen kann\n\
         GEHEIMNIS: was sie verbirgt\nZIEL: was sie will\nSTIMME: tief, mittel oder hoch\n\
         TEMPO: langsam, normal oder schnell\nFILTER: keiner – nur bei übernatürlichen Wesen eines von {}",
        VOICE_FILTERS.join(", ")
    );
    let wish = if wish.trim().is_empty() { "eine interessante Figur".into() } else { clip(wish, 1500) };
    let known: Vec<String> = others.iter().take(12).map(|(n, p)| format!("{n}: {}", clip(p, 100))).collect();
    let known = if known.is_empty() {
        String::new()
    } else {
        format!("Es gibt schon diese Figuren, die neue soll sich klar unterscheiden:\n{}\n\n", known.join("\n"))
    };
    let user = format!("{}\n\n{known}Erfinde: {wish}", clip(context, 3000));
    vec![msg(Role::System, system), msg(Role::User, user.trim().to_string())]
}

const KEYS: &[(&str, &str)] = &[
    ("name", "name"),
    ("geschlecht", "gender"),
    ("aussehen", "desc"),
    ("persoenlichkeit", "persona"),
    ("charakter", "persona"),
    ("sprechweise", "manner"),
    ("geschichte", "story"),
    ("hintergrund", "story"),
    ("wissen", "knows"),
    ("geheimnis", "secret"),
    ("ziel", "goal"),
    ("stimme", "pitch"),
    ("tempo", "speed"),
    ("filter", "fx"),
];

/// `taken`: Stimmen der vorhandenen Figuren.
pub fn parse_npc_creation(text: &str, taken: &[VoiceChoice]) -> Option<NpcCreation> {
    let found = entries(text, KEYS, &["desc", "persona", "manner", "story", "knows", "secret", "goal"]);
    let get = |key, max| {
        let v = found.iter().find(|(k, v)| *k == key && !v.is_empty()).map_or("", |(_, v)| v.as_str());
        clip(&tidy(v), max)
    };
    let mut npc = NpcCreation {
        name: get("name", 60),
        desc: get("desc", 600),
        persona: get("persona", 1500),
        manner: get("manner", 600),
        story: get("story", 6000),
        knows: get("knows", 3000),
        secret: get("secret", 1500),
        goal: get("goal", 400),
        ..NpcCreation::default()
    };
    if npc.name.is_empty() || (npc.persona.is_empty() && npc.story.is_empty()) {
        return None;
    }
    let g = get("gender", 20);
    npc.gender = gender(g.split_whitespace().next().unwrap_or_default()).unwrap_or("");
    let pitch = norm(&get("pitch", 40));
    let pitch = ["tief", "hoch"].into_iter().find(|p| pitch.starts_with(p)).unwrap_or("");
    let speed = get("speed", 40);
    let speed = match norm(&speed).as_str() {
        s if s.starts_with("langsam") => 0.85,
        s if s.starts_with("schnell") => 1.15,
        _ if speed.contains(['.', ',']) && numbers(&speed).len() == 2 => speed.replace(',', ".").parse().unwrap_or(1.0),
        _ => 1.0,
    };
    let fx = norm(&get("fx", 40));
    let fx = VOICE_FILTERS.into_iter().find(|f| fx == *f).unwrap_or("");
    npc.voice = pick_voice(npc.gender, pitch, speed, fx, taken);
    Some(npc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_character_with_voice() {
        let text = "**NAME:** Grimm\nGESCHLECHT: m\nPERSÖNLICHKEIT: mürrisch\nSPRECHWEISE: knurrt\n\
            GESCHICHTE: Er war Söldner.\nDann nicht mehr.\nGEHEIMNIS: ein Kind\nSTIMME: tief\nTEMPO: langsam\nFILTER: keiner";
        let a = parse_npc_creation(text, &[]).unwrap();
        assert_eq!((a.voice.voice.as_str(), a.voice.speed, a.voice.fx.as_str()), ("m1-tief", 0.85, ""));
        assert_eq!(a.story, "Er war Söldner. Dann nicht mehr.");
        assert_eq!(a.draft().persona, "mürrisch\nSprechweise: knurrt");
        // die zweite klingt anders
        let b = parse_npc_creation(text, std::slice::from_ref(&a.voice)).unwrap();
        assert_eq!(b.voice.voice, "m2-tief");
        assert!(parse_npc_creation("Gern!", &[]).is_none());
    }

    #[test]
    fn voices_stay_distinct() {
        let mut taken = Vec::new();
        for _ in 0..15 {
            let next = pick_voice("f", "", 1.0, "", &taken);
            assert!(next.voice.starts_with('f') && taken.iter().all(|t: &VoiceChoice| t.voice != next.voice));
            taken.push(next);
        }
        assert!(pick_voice("f", "", 1.0, "", &taken).speed > 1.0);
    }
}
