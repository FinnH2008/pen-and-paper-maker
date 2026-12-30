//! Voreinstellungen je Volk und Klasse sowie stimmiger Zufall.

use crate::appearance::*;
use crate::canvas::Rng;

fn hx(v: u32) -> Rgb {
    Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

macro_rules! set { ($a:ident; $($f:ident: $v:expr),+ $(,)?) => {{ $($a.$f = $v;)+ }} }

/// Klassen mit eigener Voreinstellung, in Anzeigereihenfolge.
pub const CLASSES: &[&str] = &[
    "Krieger", "Magier", "Schurke", "Heiler", "Waldläufer", "Barde", "Paladin", "Hexer", "Druide", "Mönch",
    "Barbar", "Zauberin", "Totenbeschwörer", "Ritter", "Assassine", "Händler", "Pirat", "Adliger", "Schmied", "Schamane",
];

impl Appearance {
    /// Volk wechseln und typische Körpermerkmale (Haut, Ohren, Hörner …) mitsetzen.
    /// Wer nur das Feld `race` ändert, behält alle übrigen Einstellungen.
    pub fn set_race(&mut self, r: Race) {
        let a = self;
        let special = |r| matches!(r, Race::Echse | Race::Drachenblut | Race::Skelett | Race::Kraehenvolk | Race::Fuchsvolk | Race::Uhrwerk);
        let was_bald = special(a.race);
        a.race = r;
        set!(a; ears: Ears::Rund, horns: Horns::Keine, tail: Tail::Keiner, wings: Wings::Keine, teeth: Teeth::Keine,
            skin_detail: SkinDetail::Glatt, eye_style: EyeStyle::Normal, skin: hx(0xe4b796), height: 0.5);
        if was_bald && a.hair == Hair::Glatze {
            a.hair = Hair::Kurz;
        }
        match r {
            Race::Mensch => {}
            Race::Elf => set!(a; ears: Ears::Lang, skin: hx(0xf0d2bd), eyes: EyeShape::Mandel, height: 0.6),
            Race::Zwerg => {
                set!(a; build: Build::Staemmig, nose: Nose::Knollig, skin: hx(0xdfa285));
                if a.figure != Figure::Feminin {
                    a.beard = Beard::Geflochten;
                    a.beard_color = a.hair_color;
                }
            }
            Race::Halbling => set!(a; boots: Boots::Barfuss, face: FaceShape::Rund, hair: Hair::Locken),
            Race::Gnom => set!(a; ears: Ears::Spitz, nose: Nose::Knollig, eyes: EyeShape::Gross),
            Race::Halbork => set!(a; ears: Ears::Spitz, teeth: Teeth::KleineHauer, skin: hx(0x71824a), build: Build::Kraeftig, nose: Nose::Breit),
            Race::Ork => set!(a; ears: Ears::Spitz, teeth: Teeth::GrosseHauer, skin: hx(0x55703f), build: Build::Huenenhaft,
                nose: Nose::Breit, face: FaceShape::Breit, brows: Brows::Zornig, eye_color: hx(0xc98a1e), height: 0.7),
            Race::Goblin => set!(a; ears: Ears::Goblin, teeth: Teeth::Faenge, skin: hx(0x8b9a3e), nose: Nose::Haken,
                build: Build::Schmaechtig, eye_color: hx(0xf2c12e), eyes: EyeShape::Gross, face: FaceShape::Herz),
            Race::Echse => set!(a; ears: Ears::Flossen, tail: Tail::Echse, skin: hx(0x4d7a58), skin_detail: SkinDetail::Schuppen,
                eye_style: EyeStyle::Schlitz, eye_color: hx(0xf2c12e), hair: Hair::Glatze, beard: Beard::Keiner, height: 0.6),
            Race::Drachenblut => set!(a; ears: Ears::Keine, horns: Horns::Kranz, tail: Tail::Echse, skin: hx(0xa3582f),
                skin_detail: SkinDetail::Schuppen, eye_style: EyeStyle::Schlitz, eye_color: hx(0xf2c12e), hair: Hair::Glatze,
                beard: Beard::Keiner, build: Build::Kraeftig, height: 0.75),
            Race::Tiefling => set!(a; ears: Ears::Spitz, horns: Horns::Geschwungen, tail: Tail::Teufel, skin: hx(0xa83a32),
                eye_style: EyeStyle::Leuchtend, eye_color: hx(0xf2c12e), horn_color: hx(0x2e282a), teeth: Teeth::Faenge),
            Race::Himmelsblut => set!(a; wings: Wings::Federn, skin: hx(0xf0d2bd), eye_style: EyeStyle::Leuchtend,
                eye_color: hx(0x8fd0ea), wing_color: hx(0xddd9cf), height: 0.6),
            Race::Katzenwesen => set!(a; ears: Ears::Katze, tail: Tail::Katze, skin: hx(0xb8703a), skin_detail: SkinDetail::Fell,
                eye_style: EyeStyle::Schlitz, eye_color: hx(0x4c8a4a), teeth: Teeth::Faenge, beard: Beard::Keiner),
            Race::Feenwesen => set!(a; ears: Ears::Lang, wings: Wings::Fee, skin: hx(0xf0d2bd), eyes: EyeShape::Gross,
                build: Build::Schmaechtig, wing_color: hx(0x20525a), eye_color: hx(0x8a55c0)),
            Race::Waldwesen => set!(a; ears: Ears::Lang, horns: Horns::Zweige, skin: hx(0x7a5c3e), skin_detail: SkinDetail::Rinde,
                eye_style: EyeStyle::Leuchtend, eye_color: hx(0x1fae78), horn_color: hx(0x6e5238), hair_color: hx(0x50693a)),
            Race::Skelett => set!(a; ears: Ears::Keine, skin: hx(0xcfc3a2), eye_style: EyeStyle::Leuchtend, eye_color: hx(0x8fd0ea),
                hair: Hair::Glatze, beard: Beard::Keiner, build: Build::Schmaechtig),
            Race::Untoter => set!(a; skin: hx(0xa9b09a), eye_style: EyeStyle::Blind, eyes: EyeShape::Muede, face: FaceShape::Hager,
                build: Build::Schmaechtig),
            Race::Kraehenvolk => set!(a; ears: Ears::Keine, tail: Tail::Federn, skin: hx(0x343844), skin_detail: SkinDetail::Federn,
                eye_color: hx(0xe0a030), hair: Hair::Glatze, beard: Beard::Keiner, build: Build::Schmaechtig, wing_color: hx(0x23262f),
                height: 0.45),
            Race::Fuchsvolk => set!(a; ears: Ears::Katze, tail: Tail::Fuchs, skin: hx(0xc06a2c), skin_detail: SkinDetail::Fell,
                eye_style: EyeStyle::Schlitz, eye_color: hx(0xe0a030), eyes: EyeShape::Schraeg, hair: Hair::Glatze,
                hair_color: hx(0xc06a2c), beard: Beard::Keiner, build: Build::Schlank),
            Race::Uhrwerk => set!(a; ears: Ears::Keine, skin: hx(0xa8713f), eye_style: EyeStyle::Leuchtend, eye_color: hx(0x6fd8d0),
                hair: Hair::Glatze, beard: Beard::Keiner),
            Race::Moorwesen => {
                set!(a; ears: Ears::Keine, skin: hx(0x66523a), skin_detail: SkinDetail::Rinde, eye_style: EyeStyle::Leuchtend,
                    eye_color: hx(0xc0cc48), hair: Hair::Maehne, hair_color: hx(0x5c6b30), build: Build::Staemmig,
                    nose: Nose::Knollig, boots: Boots::Barfuss, horn_color: hx(0x5a4630), beard: Beard::Keiner);
                if a.figure != Figure::Feminin {
                    set!(a; beard: Beard::Lang, beard_color: hx(0x6a5a38));
                }
            }
        }
    }

    /// Neue Figur eines Volks.
    pub fn for_race(r: Race) -> Appearance {
        let mut a = Appearance::default();
        a.set_race(r);
        a
    }

    /// Kleidung, Ausrüstung und Haltung einer Klasse anlegen; Körper und Gesicht bleiben.
    /// Unbekannte Klassen bekommen Reisekleidung (Rückgabe `false`).
    pub fn dress(&mut self, class: &str) -> bool {
        let a = self;
        let barefoot = matches!(a.race, Race::Halbling | Race::Moorwesen);
        set!(a; shoulders: Shoulders::Passend, gloves: Gloves::Passend, boots: Boots::Passend, belt: Belt::Schlicht,
            headgear: Headgear::Keine, cloak: Cloak::Keiner, jewelry: Jewelry::Keiner, hand_right: Item::Leer, hand_left: Item::Leer,
            aura: Aura::Keine, metal: MetalTone::Stahl, leather: hx(0x6a4428), pose: Pose::Ruhig, wear: 0.35);
        let c = class.trim().to_lowercase();
        let is = |s: &[&str]| s.iter().any(|v| c.starts_with(v));
        let mut known = true;
        if is(&["krieger", "kämpfer", "söldner", "soldat"]) {
            set!(a; outfit: Outfit::Brustpanzer, color1: hx(0x6c1f2a), color2: hx(0xa89070), cloak: Cloak::Lang, cloak_color: hx(0x6c1f2a),
                hand_right: Item::Schwert, hand_left: Item::Rundschild, pose: Pose::Heroisch, background: Background::Gebirge);
        } else if is(&["magier", "zauberer"]) {
            set!(a; outfit: Outfit::Magierrobe, color1: hx(0x27325c), color2: hx(0xcaa040), headgear: Headgear::Zauberhut,
                headgear_color: hx(0x27325c), hand_right: Item::Kristallstab, hand_left: Item::Buch, belt: Belt::Traenke,
                aura: Aura::Arkan, magic_color: hx(0x4aa8ff), background: Background::Turm);
        } else if is(&["schurk", "dieb"]) {
            set!(a; outfit: Outfit::Nietenleder, color1: hx(0x2b2a30), color2: hx(0x4c525a), headgear: Headgear::Kapuze,
                headgear_color: hx(0x4c4238), cloak: Cloak::Kurz, cloak_color: hx(0x4c4238), hand_right: Item::Dolch, hand_left: Item::Dolch,
                belt: Belt::Taschen, pose: Pose::Wachsam, background: Background::Mondnacht);
        } else if is(&["heil", "kleriker", "priester"]) {
            set!(a; outfit: Outfit::Priester, color1: hx(0xddd9cf), color2: hx(0xcaa040), jewelry: Jewelry::Heilig, hand_right: Item::Stab,
                hand_left: Item::Magie, aura: Aura::Licht, magic_color: hx(0xffd060), belt: Belt::Schaerpe, background: Background::Tempel);
        } else if is(&["wald", "jäger", "späher"]) {
            set!(a; outfit: Outfit::Leder, color1: hx(0x3c5535), color2: hx(0x5c6236), cloak: Cloak::Lang, cloak_color: hx(0x3c5535),
                headgear: Headgear::Kapuze, headgear_color: hx(0x3c5535), hand_left: Item::Bogen, belt: Belt::Taschen,
                pose: Pose::Wachsam, background: Background::Wald);
        } else if is(&["bard", "spielm", "gaukler"]) {
            set!(a; outfit: Outfit::Gaukler, color1: hx(0x552c62), color2: hx(0xcaa040), headgear: Headgear::Federhut,
                headgear_color: hx(0x552c62), hand_left: Item::Laute, cloak: Cloak::Kurz, cloak_color: hx(0x6c1f2a),
                pose: Pose::Laessig, background: Background::Taverne);
        } else if is(&["paladin"]) {
            set!(a; outfit: Outfit::Prunk, color1: hx(0xddd9cf), color2: hx(0x2c4f94), metal: MetalTone::Mithril, cloak: Cloak::Lang,
                cloak_color: hx(0x2c4f94), hand_right: Item::Hammer, hand_left: Item::Wappenschild, aura: Aura::Licht,
                magic_color: hx(0xffd060), jewelry: Jewelry::Heilig, belt: Belt::Prunk, pose: Pose::Heroisch, wear: 0.1,
                background: Background::Tempel);
        } else if is(&["hexe"]) {
            set!(a; outfit: Outfit::Hexer, color1: hx(0x1b1a1f), color2: hx(0x552c62), cloak: Cloak::Zerfetzt, cloak_color: hx(0x2b2a30),
                hand_right: Item::Zauberstab, hand_left: Item::Magie, aura: Aura::Schatten, magic_color: hx(0xa860ff),
                jewelry: Jewelry::Amulett, pose: Pose::Zaubernd, background: Background::Friedhof);
        } else if is(&["druid"]) {
            set!(a; outfit: Outfit::Druide, color1: hx(0x5c6236), color2: hx(0x412a1c), headgear: Headgear::Kranz, hand_right: Item::Stab,
                hand_left: Item::Kraeuter, aura: Aura::Natur, magic_color: hx(0x8af040), shoulders: Shoulders::Fell, belt: Belt::Seil,
                boots: Boots::Barfuss, background: Background::Wald);
        } else if is(&["mönch"]) {
            set!(a; outfit: Outfit::Moench, color1: hx(0x91492a), color2: hx(0xb08032), belt: Belt::Schaerpe, gloves: Gloves::Bandagen,
                boots: Boots::Sandalen, jewelry: Jewelry::Perlen, pose: Pose::Kampfbereit, background: Background::Gebirge);
        } else if is(&["barbar", "berserker"]) {
            set!(a; outfit: Outfit::Fell, color1: hx(0x412a1c), color2: hx(0x6a4428), hand_right: Item::Streitaxt, jewelry: Jewelry::Zahnkette,
                boots: Boots::Fellstiefel, shoulders: Shoulders::Fell, pose: Pose::Kampfbereit, paint: FacePaint::Streifen,
                background: Background::Winter);
        } else if is(&["zauberin", "hexenm", "elementar"]) {
            set!(a; outfit: Outfit::Kleid, color1: hx(0x6c1f2a), color2: hx(0xcaa040), hand_right: Item::Magie, hand_left: Item::Magie,
                aura: Aura::Feuer, magic_color: hx(0xff8a30), headgear: Headgear::Reif, pose: Pose::Zaubernd, background: Background::Vulkan);
        } else if is(&["toten", "nekro"]) {
            set!(a; outfit: Outfit::Robe, color1: hx(0x1b1a1f), color2: hx(0x3c5535), headgear: Headgear::Kapuze, headgear_color: hx(0x2b2a30),
                hand_right: Item::Sense, hand_left: Item::Schaedel, aura: Aura::Gift, magic_color: hx(0x50f0a0),
                shoulders: Shoulders::Schaedel, background: Background::Friedhof);
        } else if is(&["ritter"]) {
            set!(a; outfit: Outfit::Platte, color1: hx(0x2c4f94), color2: hx(0xcaa040), hand_right: Item::Langschwert, hand_left: Item::Wappenschild,
                headgear: Headgear::Helm, cloak: Cloak::Lang, cloak_color: hx(0x27325c), pose: Pose::Heroisch, background: Background::Gebirge);
        } else if is(&["assass", "meuchel"]) {
            set!(a; outfit: Outfit::Schatten, color1: hx(0x2b2a30), color2: hx(0x6c1f2a), headgear: Headgear::Kapuze, headgear_color: hx(0x2b2a30),
                cloak: Cloak::Schal, cloak_color: hx(0x6c1f2a), hand_right: Item::Saebel, hand_left: Item::Dolch, metal: MetalTone::Schwarz,
                pose: Pose::Kampfbereit, background: Background::Mondnacht);
        } else if is(&["händler", "wirt", "alchem"]) {
            set!(a; outfit: Outfit::Hemd, color1: hx(0xcdbfa0), color2: hx(0x91492a), belt: Belt::Traenke, headgear: Headgear::Schlapphut,
                headgear_color: hx(0x6a4428), hand_right: Item::Krug, hand_left: Item::Laterne, pose: Pose::Laessig,
                background: Background::Taverne);
        } else if is(&["pirat", "seer", "korsar"]) {
            set!(a; outfit: Outfit::Reise, color1: hx(0xddd9cf), color2: hx(0x27325c), headgear: Headgear::Kopftuch, headgear_color: hx(0x9c2a22),
                hand_right: Item::Saebel, belt: Belt::Schaerpe, boots: Boots::HoheStiefel, jewelry: Jewelry::Ohrringe,
                pose: Pose::Laessig, background: Background::Mondnacht);
        } else if is(&["adlig", "adel", "könig", "fürst"]) {
            set!(a; outfit: Outfit::Adel, color1: hx(0x6c1f2a), color2: hx(0xcaa040), cloak: Cloak::Pelz, cloak_color: hx(0x552c62),
                headgear: Headgear::Krone, hand_right: Item::Rapier, belt: Belt::Prunk, metal: MetalTone::Gold, pose: Pose::Heroisch,
                wear: 0.0, background: Background::Tempel);
        } else if is(&["schmied", "handwerk"]) {
            set!(a; outfit: Outfit::Bauer, color1: hx(0xa89070), color2: hx(0x6a4428), hand_right: Item::Hammer, gloves: Gloves::Leder,
                belt: Belt::Taschen, background: Background::Taverne);
        } else if is(&["scham"]) {
            set!(a; outfit: Outfit::Druide, color1: hx(0x91492a), color2: hx(0x412a1c), shoulders: Shoulders::Federn, hand_right: Item::Kristallstab,
                hand_left: Item::Magie, aura: Aura::Blitz, magic_color: hx(0x3fe0d0), jewelry: Jewelry::Zahnkette, paint: FacePaint::Stamm,
                pose: Pose::Zaubernd, background: Background::Winter);
        } else {
            known = false;
            set!(a; outfit: Outfit::Reise, color1: hx(0xcdbfa0), color2: hx(0x6a4428), cloak: Cloak::Lang, cloak_color: hx(0x4c525a),
                hand_right: Item::Stab, belt: Belt::Taschen, background: Background::Nebel);
        }
        if barefoot {
            a.boots = Boots::Barfuss;
        }
        known
    }

    /// Fertige Figur für eine Klasse (Namen siehe `CLASSES`).
    pub fn for_class(class: &str) -> Appearance {
        let mut a = Appearance::default();
        a.dress(class);
        let i = CLASSES.iter().position(|c| c.eq_ignore_ascii_case(class.trim())).unwrap_or(0);
        // jede Klasse bekommt ein eigenes Gesicht
        a.figure = Figure::Maskulin;
        match i {
            0 => set!(a; build: Build::Kraeftig, hair: Hair::Kriegerzopf, beard: Beard::Kurz, scar: Scar::Wange, face: FaceShape::Kantig),
            1 => set!(a; beard: Beard::Zauberer, hair: Hair::LangGlatt, hair_color: hx(0xb9bbbb), beard_color: hx(0xb9bbbb), age: 0.9),
            2 => set!(a; hair: Hair::Halblang, mouth: Mouth::Schief, face: FaceShape::Schmal, eye_color: hx(0x4c8a4a)),
            3 => set!(a; figure: Figure::Feminin, hair: Hair::Flechtkrone, hair_color: hx(0xcba35a), mouth: Mouth::Laecheln),
            4 => set!(a; hair: Hair::Schulterlang, beard: Beard::Stoppeln, build: Build::Athletisch, eye_color: hx(0x4c8a4a)),
            5 => set!(a; hair: Hair::Locken, beard: Beard::Zwirbel, mouth: Mouth::Grinsen, hair_color: hx(0xa84a20), beard_color: hx(0xa84a20)),
            6 => set!(a; figure: Figure::Feminin, build: Build::Athletisch, hair: Hair::Zoepfe, hair_color: hx(0xe0d2ae), skin: hx(0xbd8455)),
            7 => set!(a; hair: Hair::LangGlatt, hair_color: hx(0x1f1b1e), eye_style: EyeStyle::Leuchtend, eye_color: hx(0x8a55c0), skin: hx(0xf0d2bd), beard: Beard::Ziegenbart, beard_color: hx(0x1f1b1e)),
            8 => set!(a; beard: Beard::Lang, hair: Hair::Maehne, hair_color: hx(0x85582f), beard_color: hx(0x85582f), skin: hx(0xbd8455), age: 0.6),
            9 => set!(a; hair: Hair::Glatze, build: Build::Athletisch, skin: hx(0xa06a40), beard: Beard::Ziegenbart, beard_color: hx(0x1f1b1e), paint: FacePaint::Sonne),
            10 => set!(a; build: Build::Huenenhaft, hair: Hair::Maehne, hair_color: hx(0xa84a20), beard: Beard::Gabel, beard_color: hx(0xa84a20), height: 0.8, brows: Brows::Zornig),
            11 => set!(a; figure: Figure::Feminin, hair: Hair::LangWellig, hair_color: hx(0xb8301c), eye_color: hx(0xf2c12e), mouth: Mouth::Voll),
            12 => set!(a; skin: hx(0xa9b09a), face: FaceShape::Hager, hair: Hair::Glatze, eye_style: EyeStyle::Leuchtend, eye_color: hx(0x1fae78), age: 0.8),
            13 => set!(a; build: Build::Athletisch, beard: Beard::Schnurrbart, hair: Hair::Kurz),
            14 => set!(a; figure: Figure::Feminin, hair: Hair::Undercut, hair_color: hx(0x1f1b1e), eyes: EyeShape::Schmal, skin: hx(0xc39a6b), scar: Scar::Auge),
            15 => set!(a; build: Build::Fuellig, beard: Beard::Voll, face: FaceShape::Rund, mouth: Mouth::Laecheln, age: 0.6, skin: hx(0xdfa285)),
            16 => set!(a; eye_style: EyeStyle::KlappeLinks, hair: Hair::Rastalocken, skin: hx(0x7d4e30), beard: Beard::Kinnbart, beard_color: hx(0x1f1b1e), hair_color: hx(0x1f1b1e), mouth: Mouth::Grinsen),
            17 => set!(a; hair: Hair::Zurueck, beard: Beard::Kinnbart, face: FaceShape::Schmal, brows: Brows::Geschwungen),
            18 => set!(a; build: Build::Staemmig, beard: Beard::Backen, hair: Hair::Stoppeln, skin: hx(0x5a3724), hair_color: hx(0x1f1b1e), beard_color: hx(0x1f1b1e), age: 0.55),
            _ => set!(a; hair: Hair::Rastalocken, skin: hx(0xa06a40), hair_color: hx(0x33241d)),
        }
        a
    }

    /// Stimmige Zufallsfigur; gleicher Wert ergibt immer dieselbe Figur.
    pub fn random(seed: u64) -> Appearance {
        let mut r = Rng::new(seed);
        let mut a = Appearance {
            figure: [Figure::Feminin, Figure::Maskulin, Figure::Neutral][r.below(3)],
            hair: Hair::from_index(r.below(Hair::ALL.len())),
            ..Default::default()
        };
        a.hair_color = if r.chance(0.1) { HAIR[13 + r.below(4)].1 } else { HAIR[r.below(13)].1 };
        a.beard_color = a.hair_color;
        if a.figure != Figure::Feminin && r.chance(0.6) {
            a.beard = Beard::from_index(r.below(Beard::ALL.len()));
        }
        a.build = Build::from_index(r.below(Build::ALL.len()));
        a.face = FaceShape::from_index(r.below(FaceShape::ALL.len()));
        a.nose = Nose::from_index(r.below(Nose::ALL.len()));
        a.eyes = EyeShape::from_index(r.below(EyeShape::ALL.len()));
        a.brows = Brows::from_index(r.below(6));
        a.mouth = Mouth::from_index(r.below(Mouth::ALL.len()));
        a.eye_color = EYES[r.below(10)].1;
        let race = if r.chance(0.25) { Race::Mensch } else { Race::from_index(r.below(Race::ALL.len())) };
        a.set_race(race);
        if matches!(race, Race::Mensch | Race::Halbling | Race::Zwerg | Race::Gnom | Race::Elf) {
            a.skin = SKIN[r.below(9)].1;
        } else if race == Race::Tiefling {
            a.skin = SKIN[14 + r.below(4)].1;
        } else if matches!(race, Race::Echse | Race::Drachenblut) {
            a.skin = SKIN[18 + r.below(4)].1;
        } else if race == Race::Katzenwesen {
            a.skin = SKIN[24 + r.below(3)].1;
        }
        if race == Race::Tiefling {
            a.horns = [Horns::Geschwungen, Horns::Widder, Horns::Teufel, Horns::Kurz][r.below(4)];
        }
        let class = CLASSES[r.below(CLASSES.len())];
        let paint = a.paint;
        a.dress(class);
        if r.chance(0.5) {
            a.paint = paint;
        }
        a.color1 = CLOTH[r.below(CLOTH.len())].1;
        a.color2 = CLOTH[r.below(CLOTH.len())].1;
        if r.chance(0.5) {
            a.cloak_color = a.color2;
            a.headgear_color = a.color1;
        }
        a.leather = [hx(0x6a4428), hx(0x412a1c), hx(0x2b2a30), hx(0x7a4a22)][r.below(4)];
        a.metal = MetalTone::from_index(r.below(MetalTone::ALL.len()));
        a.age = r.f() * r.f();
        a.height = (a.height + r.s() * 0.3).clamp(0.0, 1.0);
        a.wear = r.f();
        if r.chance(0.25) {
            a.scar = Scar::from_index(r.below(Scar::ALL.len()));
        }
        if r.chance(0.2) {
            a.paint = FacePaint::from_index(r.below(FacePaint::ALL.len()));
            a.paint_color = CLOTH[r.below(CLOTH.len())].1;
        }
        if r.chance(0.4) {
            a.headgear = Headgear::Keine;
        }
        if r.chance(0.4) {
            a.background = Background::from_index(r.below(Background::ALL.len()).max(2));
        }
        a
    }
}
