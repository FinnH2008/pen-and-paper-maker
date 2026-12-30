//! Alle Einstellungen des Avatars samt deutscher Auswahllisten für die Oberfläche.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

/// Farbe, in JSON als `"#rrggbb"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
    pub fn parse(s: &str) -> Option<Rgb> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let v = u32::from_str_radix(s, 16).ok()?;
        Some(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}
impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}
impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s).ok_or_else(|| de::Error::custom(format!("ungültige Farbe: {s}")))
    }
}

macro_rules! choices {
    ($($(#[$m:meta])* $T:ident { $($V:ident = $n:literal),+ $(,)? })+) => {$(
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $T { $($V),+ }
        impl $T {
            pub const ALL: &'static [$T] = &[$($T::$V),+];
            /// Deutsche Bezeichnungen, gleiche Reihenfolge wie `ALL`.
            pub const NAMES: &'static [&'static str] = &[$($n),+];
            /// Kennung, wie sie gespeichert wird.
            pub const IDS: &'static [&'static str] = &[$(stringify!($V)),+];
            pub fn index(self) -> usize { self as usize }
            pub fn label(self) -> &'static str { Self::NAMES[self as usize] }
            pub fn from_index(i: usize) -> Self { Self::ALL[i.min(Self::ALL.len() - 1)] }
            /// Sucht nach Kennung oder deutschem Namen (Groß-/Kleinschreibung egal).
            pub fn parse(s: &str) -> Option<Self> {
                let s = s.trim().to_lowercase();
                Self::IDS.iter().position(|v| v.to_lowercase() == s)
                    .or_else(|| Self::NAMES.iter().position(|v| v.to_lowercase() == s))
                    .map(Self::from_index)
            }
        }
        impl Default for $T { fn default() -> Self { Self::ALL[0] } }
        impl Serialize for $T {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(Self::IDS[*self as usize])
            }
        }
        /// Unbekannte Werte (z. B. aus neueren Versionen) werden zum ersten Eintrag.
        impl<'de> Deserialize<'de> for $T {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Ok(Self::parse(&String::deserialize(d)?).unwrap_or_default())
            }
        }
    )+};
}

choices! {
    /// Volk
    Race { Mensch = "Mensch", Elf = "Elf", Zwerg = "Zwerg", Halbling = "Halbling", Gnom = "Gnom",
        Halbork = "Halbork", Ork = "Ork", Goblin = "Goblin", Echse = "Echsenwesen",
        Drachenblut = "Drachenblütiger", Tiefling = "Tiefling", Himmelsblut = "Himmelsgeborener",
        Katzenwesen = "Katzenwesen", Feenwesen = "Feenwesen", Waldwesen = "Waldwesen",
        Skelett = "Skelett", Untoter = "Untoter",
        Kraehenvolk = "Krähenvolk", Fuchsvolk = "Fuchsvolk", Uhrwerk = "Uhrwerkwesen", Moorwesen = "Moorwesen" }
    Figure { Neutral = "Neutral", Feminin = "Feminin", Maskulin = "Maskulin" }
    Build { Schlank = "Schlank", Schmaechtig = "Schmächtig", Athletisch = "Athletisch",
        Kraeftig = "Kräftig", Staemmig = "Stämmig", Fuellig = "Füllig", Huenenhaft = "Hünenhaft" }
    Pose { Ruhig = "Ruhig stehend", Heroisch = "Heroisch", Kampfbereit = "Kampfbereit",
        Zaubernd = "Zaubernd", Laessig = "Lässig", Wachsam = "Wachsam" }
    SkinDetail { Glatt = "Glatt", Sommersprossen = "Sommersprossen", Wettergegerbt = "Wettergegerbt",
        Schuppen = "Schuppen", Fell = "Fell", Rinde = "Rinde", Adern = "Leuchtende Adern", Federn = "Gefieder" }
    FaceShape { Oval = "Oval", Rund = "Rund", Kantig = "Kantig", Herz = "Herzförmig",
        Schmal = "Schmal", Breit = "Breit", Hager = "Hager" }
    EyeShape { Mandel = "Mandelförmig", Rund = "Rund", Schmal = "Schmal", Muede = "Müde",
        Stechend = "Stechend", Gross = "Groß", Schraeg = "Schräg" }
    EyeStyle { Normal = "Normal", Schlitz = "Schlitzpupille", Leuchtend = "Leuchtend",
        Blind = "Blind", Schwarz = "Ganz schwarz", KlappeLinks = "Augenklappe links",
        KlappeRechts = "Augenklappe rechts", Geschlossen = "Geschlossen" }
    Brows { Gerade = "Gerade", Geschwungen = "Geschwungen", Duenn = "Dünn", Buschig = "Buschig",
        Zornig = "Zornig", Besorgt = "Besorgt", Geteilt = "Mit Narbe geteilt", Keine = "Keine" }
    Nose { Gerade = "Gerade", Stups = "Stupsnase", Haken = "Hakennase", Breit = "Breit",
        Schmal = "Schmal", Knollig = "Knollig", Gebrochen = "Gebrochen" }
    Mouth { Neutral = "Neutral", Laecheln = "Lächeln", Grinsen = "Breites Grinsen", Ernst = "Ernst",
        Voll = "Volle Lippen", Schmal = "Schmale Lippen", Schief = "Schiefes Lächeln", Schrei = "Kampfschrei" }
    Teeth { Keine = "Unauffällig", Faenge = "Spitze Eckzähne", KleineHauer = "Kleine Hauer", GrosseHauer = "Große Hauer" }
    Scar { Keine = "Keine", Wange = "Wange", Auge = "Über dem Auge", Lippe = "Lippe", Kreuz = "Kreuznarbe",
        Kralle = "Krallenspuren", Brand = "Brandnarbe" }
    FacePaint { Keine = "Keine", Streifen = "Kriegsstreifen", Augenband = "Augenband", Runen = "Runen",
        Traenen = "Tränenspuren", Sonne = "Stirnmal", Stamm = "Stammeslinien", Haelfte = "Halbes Gesicht",
        Punkte = "Punkte", Schminke = "Schminke" }
    Ears { Rund = "Rund", Spitz = "Spitz", Lang = "Lang und spitz", Goblin = "Groß abstehend",
        Flossen = "Flossen", Katze = "Katzenohren", Keine = "Keine" }
    Horns { Keine = "Keine", Kurz = "Kurz", Widder = "Widderhörner", Geschwungen = "Lang geschwungen",
        Teufel = "Teufelshörner", Geweih = "Geweih", Einhorn = "Einzelnes Horn", Kranz = "Hornkranz", Zweige = "Zweige" }
    Tail { Keiner = "Keiner", Teufel = "Teufelsschwanz", Echse = "Echsenschwanz", Katze = "Katzenschwanz", Fuchs = "Fuchsschwanz", Federn = "Schwanzfedern" }
    Wings { Keine = "Keine", Federn = "Federflügel", Drache = "Drachenflügel", Fledermaus = "Fledermausflügel",
        Fee = "Feenflügel", Knochen = "Knochenflügel", Licht = "Lichtschwingen" }
    Hair { Kurz = "Kurz", Glatze = "Glatze", Stoppeln = "Stoppeln", Wuschelig = "Wuschelig",
        Zurueck = "Zurückgekämmt", Scheitel = "Seitenscheitel", Pony = "Pagenkopf", Schulterlang = "Schulterlang",
        LangGlatt = "Lang und glatt", LangWellig = "Lang und wellig", Locken = "Locken", Krause = "Krauser Schopf",
        Pferdeschwanz = "Pferdeschwanz", Dutt = "Dutt", Zoepfe = "Zwei Zöpfe", Kriegerzopf = "Kriegerzopf",
        Flechtkrone = "Flechtkrone", Irokese = "Irokese", Undercut = "Undercut", Rastalocken = "Rastalocken",
        Tonsur = "Tonsur", Maehne = "Wilde Mähne", Halblang = "Strähnig ins Gesicht" }
    Beard { Keiner = "Keiner", Stoppeln = "Stoppeln", Schnurrbart = "Schnurrbart", Zwirbel = "Zwirbelbart",
        Kinnbart = "Kinnbart", Ziegenbart = "Ziegenbart", Kurz = "Kurzer Vollbart", Voll = "Vollbart",
        Lang = "Langer Bart", Zauberer = "Zaubererbart", Geflochten = "Geflochtener Bart", Gabel = "Gabelbart",
        Backen = "Backenbart" }
    /// Kleidung und Rüstung, grob nach Schutz geordnet
    Outfit { Tunika = "Tunika", Lumpen = "Lumpen", Bauer = "Bauernkleidung", Reise = "Reisekleidung",
        Hemd = "Hemd und Weste", Kleid = "Langes Kleid", Adel = "Adelsgewand", Gaukler = "Gauklergewand",
        Robe = "Schlichte Robe", Magierrobe = "Magierrobe", Priester = "Priestergewand", Hexer = "Hexergewand",
        Druide = "Blättergewand", Moench = "Mönchsgewand", Fell = "Fellkleidung", Leder = "Lederwams",
        Nietenleder = "Nietenleder", Schatten = "Schattenkluft", Kette = "Kettenhemd", Schuppe = "Schuppenpanzer",
        Brustpanzer = "Brustpanzer", Platte = "Plattenrüstung", Prunk = "Prunkrüstung", Dunkel = "Dornenrüstung" }
    MetalTone { Stahl = "Stahl", Eisen = "Dunkles Eisen", Schwarz = "Schwarzstahl", Bronze = "Bronze",
        Gold = "Gold", Mithril = "Mithril", Kupfer = "Kupfer", Rost = "Rostig" }
    Shoulders { Passend = "Passend zur Kleidung", Keine = "Keine", Leder = "Lederschultern", Platte = "Plattenschultern",
        Stacheln = "Stachelschultern", Fell = "Fellschultern", Federn = "Federschultern", Schaedel = "Schädelschulter" }
    Gloves { Passend = "Passend zur Kleidung", Keine = "Keine", Leder = "Lederhandschuhe", Platte = "Panzerhandschuhe",
        Armschienen = "Armschienen", Bandagen = "Bandagen" }
    Boots { Passend = "Passend zur Kleidung", Barfuss = "Barfuß", Sandalen = "Sandalen", Stiefel = "Stiefel",
        HoheStiefel = "Hohe Stiefel", Plattenstiefel = "Plattenstiefel", Fellstiefel = "Fellstiefel" }
    Belt { Schlicht = "Schlichter Gürtel", Keiner = "Keiner", Taschen = "Mit Taschen", Traenke = "Mit Tränken",
        Schaerpe = "Schärpe", Prunk = "Prunkschnalle", Seil = "Seil" }
    Jewelry { Keiner = "Keiner", Amulett = "Amulett", Ohrringe = "Ohrringe", Nasenring = "Nasenring",
        Zahnkette = "Zahnkette", Heilig = "Heiliges Symbol", Perlen = "Perlenkette" }
    Headgear { Keine = "Keine", Kapuze = "Kapuze", Zauberhut = "Zauberhut", Schlapphut = "Schlapphut",
        Federhut = "Federhut", Stirnband = "Stirnband", Reif = "Stirnreif", Krone = "Krone", Kranz = "Blätterkranz",
        Kopftuch = "Kopftuch", Helm = "Offener Helm", Vollhelm = "Topfhelm", Fluegelhelm = "Flügelhelm",
        Hoernerhelm = "Hörnerhelm", Maske = "Halbmaske", Heiligenschein = "Heiligenschein" }
    Cloak { Keiner = "Keiner", Lang = "Langer Umhang", Kurz = "Kurzer Umhang", Zerfetzt = "Zerfetzter Umhang",
        Pelz = "Umhang mit Pelzkragen", Federn = "Federumhang", Schal = "Schal" }
    Item { Leer = "Leer", Schwert = "Schwert", Langschwert = "Langschwert", Saebel = "Krummsäbel", Rapier = "Rapier",
        Dolch = "Dolch", Axt = "Axt", Streitaxt = "Streitaxt", Hammer = "Kriegshammer", Kolben = "Streitkolben",
        Speer = "Speer", Hellebarde = "Hellebarde", Sense = "Sense", Bogen = "Bogen", Armbrust = "Armbrust",
        Stab = "Wanderstab", Kristallstab = "Kristallstab", Zauberstab = "Zauberstab", Rundschild = "Rundschild",
        Wappenschild = "Wappenschild", Turmschild = "Turmschild", Buch = "Zauberbuch", Schriftrolle = "Schriftrolle",
        Laterne = "Laterne", Fackel = "Fackel", Trank = "Trank", Kugel = "Kristallkugel", Magie = "Magie in der Hand",
        Laute = "Laute", Krug = "Bierkrug", Schaedel = "Totenschädel", Kraeuter = "Kräuterbund" }
    Aura { Keine = "Keine", Feuer = "Feuer", Eis = "Eis", Blitz = "Blitz", Gift = "Gift", Licht = "Heiliges Licht",
        Schatten = "Schatten", Natur = "Natur", Arkan = "Arkan", Blut = "Blut", Wind = "Wind", Sterne = "Sternenstaub" }
    Background { Nebel = "Nebelschleier", Keine = "Durchsichtig", Kerker = "Kerker", Wald = "Dunkler Wald",
        Taverne = "Taverne", Gebirge = "Gebirge", Vulkan = "Vulkan", Mondnacht = "Mondnacht", Turm = "Magierturm",
        Friedhof = "Friedhof", Tempel = "Tempel", Winter = "Winterland", Pergament = "Pergament" }
}

pub type Swatch = (&'static str, Rgb);
macro_rules! palette { ($N:ident: $($n:literal $h:literal),+ $(,)?) => {
    pub const $N: &[Swatch] = &[$(($n, Rgb(($h >> 16) as u8, ($h >> 8 & 255) as u8, ($h & 255) as u8))),+];
} }
palette!(SKIN: "Porzellan" 0xf0d2bd, "Hell" 0xe4b796, "Rosig" 0xdfa285, "Oliv" 0xc39a6b, "Gebräunt" 0xbd8455,
    "Bronze" 0xa06a40, "Braun" 0x7d4e30, "Dunkel" 0x5a3724, "Ebenholz" 0x3f2820, "Aschgrau" 0x9a9a96,
    "Leichenblass" 0xa9b09a, "Orkgrün" 0x71824a, "Moosgrün" 0x55703f, "Goblingrün" 0x8b9a3e, "Teufelsrot" 0xa83a32,
    "Purpur" 0x7d4a78, "Nachtblau" 0x4a5a8a, "Eisblau" 0x8fb4c8, "Schuppengrün" 0x4d7a58, "Sandschuppe" 0xb09a5e,
    "Kupferschuppe" 0xa3582f, "Goldschuppe" 0xc0963a, "Rinde" 0x7a5c3e, "Knochen" 0xcfc3a2, "Fell orange" 0xb8703a,
    "Fell grau" 0x7f7c78, "Fell schwarz" 0x3a3638);
palette!(HAIR: "Schwarz" 0x1f1b1e, "Schwarzbraun" 0x33241d, "Dunkelbraun" 0x4a2f1f, "Kastanie" 0x6b3b22, "Haselnuss" 0x85582f,
    "Dunkelblond" 0xa37b45, "Blond" 0xcba35a, "Platin" 0xe0d2ae, "Kupfer" 0xa84a20, "Feuerrot" 0xb8301c, "Grau" 0x82807c,
    "Silber" 0xb9bbbb, "Weiß" 0xe6e2d8, "Mitternachtsblau" 0x2d3c70, "Violett" 0x6c3d80, "Moosgrün" 0x50693a, "Rosa" 0xb86c84);
palette!(EYES: "Braun" 0x6b3f1e, "Dunkelbraun" 0x3a2415, "Haselnuss" 0x8c6a2c, "Bernstein" 0xc98a1e, "Grün" 0x4c8a4a,
    "Smaragd" 0x1fae78, "Blau" 0x3f78b0, "Eisblau" 0x8fd0ea, "Grau" 0x7e8c94, "Violett" 0x8a55c0, "Rot" 0xd0281c,
    "Gold" 0xf2c12e, "Weiß" 0xe8eef0);
palette!(CLOTH: "Waldgrün" 0x3c5535, "Moos" 0x5c6236, "Petrol" 0x20525a, "Mitternacht" 0x27325c, "Königsblau" 0x2c4f94,
    "Purpur" 0x552c62, "Weinrot" 0x6c1f2a, "Scharlach" 0x9c2a22, "Rost" 0x91492a, "Ocker" 0xb08032, "Gold" 0xcaa040,
    "Sand" 0xa89070, "Leinen" 0xcdbfa0, "Weiß" 0xddd9cf, "Hellgrau" 0x908f8d, "Schiefer" 0x4c525a, "Kohle" 0x2b2a30,
    "Schwarz" 0x1b1a1f, "Lederbraun" 0x6a4428, "Dunkelbraun" 0x412a1c);
palette!(MAGIC: "Arkanblau" 0x4aa8ff, "Türkis" 0x3fe0d0, "Violett" 0xa860ff, "Feuer" 0xff8a30, "Glut" 0xff4a28, "Gold" 0xffd060,
    "Giftgrün" 0x8af040, "Geistergrün" 0x50f0a0, "Eis" 0xa8e8ff, "Blutrot" 0xe02040, "Rosa" 0xff70b8, "Weiß" 0xf4f4ff);
palette!(HORN: "Elfenbein" 0xc8b48c, "Hornbraun" 0x6e5238, "Schwarz" 0x2e282a, "Blutrot" 0x70251f, "Gold" 0xc79a40, "Grau" 0x77736e);

/// Art eines Einstellfelds.
#[derive(Clone, Copy, Debug)]
pub enum FieldKind {
    /// Auswahlliste mit deutschen Namen
    Choice(&'static [&'static str]),
    /// Farbvorschläge; jede andere Farbe ist ebenfalls erlaubt
    Color(&'static [Swatch]),
    /// Regler 0..1
    Slider,
}
/// Beschreibung eines Einstellfelds, damit die Oberfläche sich selbst aufbauen kann.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
}

macro_rules! appearance {
    (choices { $($c:ident: $T:ident, $cg:ident, $cl:literal;)+ }
     colors { $($k:ident: $pal:ident, $kd:literal, $kg:ident, $kl:literal;)+ }
     sliders { $($s:ident: $sd:literal, $sg:ident, $sl:literal;)+ }) => {
        /// Vollständiges Aussehen einer Figur.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct Appearance {
            $(#[doc = $cl] pub $c: $T,)+
            $(#[doc = $kl] pub $k: Rgb,)+
            $(#[doc = $sl] pub $s: f32,)+
        }
        impl Default for Appearance {
            fn default() -> Self {
                Appearance {
                    $($c: $T::default(),)+
                    $($k: Rgb(($kd >> 16) as u8, ($kd >> 8 & 255) as u8, ($kd & 255) as u8),)+
                    $($s: $sd,)+
                }
            }
        }
        const RAW_FIELDS: &[Field] = &[
            $(Field { key: stringify!($c), group: $cg, label: $cl, kind: FieldKind::Choice($T::NAMES) },)+
            $(Field { key: stringify!($k), group: $kg, label: $kl, kind: FieldKind::Color($pal) },)+
            $(Field { key: stringify!($s), group: $sg, label: $sl, kind: FieldKind::Slider },)+
        ];
        impl Appearance {
            /// Index der Auswahl zu einem Feldschlüssel.
            pub fn choice(&self, key: &str) -> Option<usize> {
                match key { $(stringify!($c) => Some(self.$c.index()),)+ _ => None }
            }
            /// Setzt eine Auswahl; `false`, wenn Schlüssel oder Index ungültig sind.
            pub fn set_choice(&mut self, key: &str, i: usize) -> bool {
                match key {
                    // ein neues Volk bringt Haut, Ohren, Hörner … mit
                    "race" if i < Race::ALL.len() => self.set_race(Race::from_index(i)),
                    $(stringify!($c) if i < $T::ALL.len() => self.$c = $T::from_index(i),)+
                    _ => return false,
                }
                true
            }
            pub fn color(&self, key: &str) -> Option<Rgb> {
                match key { $(stringify!($k) => Some(self.$k),)+ _ => None }
            }
            pub fn set_color(&mut self, key: &str, c: Rgb) -> bool {
                match key { $(stringify!($k) => self.$k = c,)+ _ => return false }
                true
            }
            pub fn slider(&self, key: &str) -> Option<f32> {
                match key { $(stringify!($s) => Some(self.$s),)+ _ => None }
            }
            pub fn set_slider(&mut self, key: &str, v: f32) -> bool {
                let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
                match key { $(stringify!($s) => self.$s = v,)+ _ => return false }
                true
            }
            /// Regler in den gültigen Bereich bringen (Schutz vor fremden Daten).
            pub(crate) fn sane(&self) -> Appearance {
                let mut a = self.clone();
                $(let v = a.$s; a.set_slider(stringify!($s), v);)+
                a
            }
        }
    };
}

const G_BODY: &str = "Volk & Körper";
const G_FACE: &str = "Gesicht";
const G_HAIR: &str = "Haare & Bart";
const G_SPEC: &str = "Besonderheiten";
const G_CLOTH: &str = "Kleidung";
const G_EXTRA: &str = "Kopf & Umhang";
const G_HAND: &str = "Hände";
const G_MOOD: &str = "Stimmung";
/// Reiter in sinnvoller Reihenfolge.
pub const GROUPS: &[&str] = &[G_BODY, G_FACE, G_HAIR, G_SPEC, G_CLOTH, G_EXTRA, G_HAND, G_MOOD];

appearance! {
    choices {
        race: Race, G_BODY, "Volk";
        figure: Figure, G_BODY, "Figur";
        build: Build, G_BODY, "Körperbau";
        pose: Pose, G_BODY, "Haltung";
        skin_detail: SkinDetail, G_BODY, "Hautbeschaffenheit";
        face: FaceShape, G_FACE, "Gesichtsform";
        eyes: EyeShape, G_FACE, "Augenform";
        eye_style: EyeStyle, G_FACE, "Augenart";
        brows: Brows, G_FACE, "Augenbrauen";
        nose: Nose, G_FACE, "Nase";
        mouth: Mouth, G_FACE, "Mund";
        teeth: Teeth, G_FACE, "Zähne";
        ears: Ears, G_FACE, "Ohren";
        scar: Scar, G_FACE, "Narben";
        paint: FacePaint, G_FACE, "Bemalung";
        hair: Hair, G_HAIR, "Frisur";
        beard: Beard, G_HAIR, "Bart";
        horns: Horns, G_SPEC, "Hörner";
        tail: Tail, G_SPEC, "Schwanz";
        wings: Wings, G_SPEC, "Flügel";
        outfit: Outfit, G_CLOTH, "Kleidung/Rüstung";
        metal: MetalTone, G_CLOTH, "Metall";
        shoulders: Shoulders, G_CLOTH, "Schultern";
        gloves: Gloves, G_CLOTH, "Hände/Arme";
        boots: Boots, G_CLOTH, "Schuhwerk";
        belt: Belt, G_CLOTH, "Gürtel";
        headgear: Headgear, G_EXTRA, "Kopfbedeckung";
        cloak: Cloak, G_EXTRA, "Umhang";
        jewelry: Jewelry, G_EXTRA, "Schmuck";
        hand_right: Item, G_HAND, "Rechte Hand";
        hand_left: Item, G_HAND, "Linke Hand";
        aura: Aura, G_MOOD, "Aura";
        background: Background, G_MOOD, "Hintergrund";
    }
    colors {
        skin: SKIN, 0xe4b796, G_BODY, "Hautfarbe";
        eye_color: EYES, 0x3f78b0, G_FACE, "Augenfarbe";
        paint_color: CLOTH, 0x9c2a22, G_FACE, "Farbe der Bemalung";
        hair_color: HAIR, 0x4a2f1f, G_HAIR, "Haarfarbe";
        beard_color: HAIR, 0x4a2f1f, G_HAIR, "Bartfarbe";
        horn_color: HORN, 0x6e5238, G_SPEC, "Hornfarbe";
        wing_color: CLOTH, 0xddd9cf, G_SPEC, "Flügelfarbe";
        color1: CLOTH, 0x20525a, G_CLOTH, "Hauptfarbe";
        color2: CLOTH, 0xb08032, G_CLOTH, "Zweitfarbe";
        leather: CLOTH, 0x6a4428, G_CLOTH, "Lederfarbe";
        headgear_color: CLOTH, 0x4c525a, G_EXTRA, "Farbe der Kopfbedeckung";
        cloak_color: CLOTH, 0x6c1f2a, G_EXTRA, "Farbe des Umhangs";
        magic_color: MAGIC, 0x4aa8ff, G_HAND, "Magiefarbe";
    }
    sliders {
        height: 0.5, G_BODY, "Größe";
        age: 0.2, G_BODY, "Alter";
        aura_strength: 0.6, G_MOOD, "Stärke der Aura";
        wear: 0.35, G_CLOTH, "Abnutzung";
    }
}

/// Alle Einstellfelder, nach Reitern geordnet.
pub fn fields() -> Vec<Field> {
    GROUPS.iter().flat_map(|g| RAW_FIELDS.iter().filter(move |f| f.group == *g)).copied().collect()
}
