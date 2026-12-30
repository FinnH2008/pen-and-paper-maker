//! Gegner: mitgelieferte Liste (`data/monsters.json`) und selbst angelegte.
use crate::forge::SpellSpec;
use indexmap::IndexMap;
use pnp_core::util::is_art;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonsterAttack {
    pub name: String,
    pub bonus: i32,
    pub damage: String,
    pub dtype: String,
    /// Reichweite in Feldern; 0 oder 1 = Nahkampf
    pub range: u16,
    pub agile: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonsterSpell {
    pub spec: SpellSpec,
    /// wie oft je Kampf; 0 = beliebig oft
    pub uses: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monster {
    pub id: String,
    pub name: String,
    pub level: i32,
    pub art: String,
    pub color: String,
    /// Kantenlänge in Feldern (0 = 1)
    pub size: f64,
    pub hp: i32,
    pub ac: i32,
    pub fort: i32,
    pub reflex: i32,
    pub will: i32,
    pub perception: i32,
    pub speed: i32,
    /// RK-Bonus beim „Schild heben“; 0 = kein Schild
    pub shield: i32,
    pub attacks: Vec<MonsterAttack>,
    pub spells: Vec<MonsterSpell>,
    pub spell_attack: i32,
    pub spell_dc: i32,
    /// Schadensart -> Abzug
    pub resist: IndexMap<String, i32>,
    pub text: String,
}

impl Monster {
    /// Zahlen in vernünftige Grenzen, unbrauchbare Angriffe raus.
    pub fn clean(mut self) -> Result<Monster, String> {
        self.name = self.name.trim().chars().take(40).collect();
        if self.name.is_empty() {
            return Err("Der Gegner braucht einen Namen.".into());
        }
        if !is_art(&self.art) || self.art.is_empty() {
            self.art = "gi:evil-minion".into();
        }
        if !pnp_core::util::is_color(&self.color) {
            self.color = "#a33b3b".into();
        }
        self.size = if self.size.is_finite() && self.size > 0.0 { self.size.clamp(0.5, 4.0) } else { 1.0 };
        self.level = self.level.clamp(-1, 20);
        self.hp = self.hp.clamp(1, 5000);
        self.ac = self.ac.clamp(5, 60);
        for v in [&mut self.fort, &mut self.reflex, &mut self.will, &mut self.perception, &mut self.spell_attack] {
            *v = (*v).clamp(-5, 50);
        }
        self.spell_dc = self.spell_dc.clamp(0, 60);
        self.speed = self.speed.clamp(1, 40);
        self.shield = self.shield.clamp(0, 5);
        self.attacks.truncate(5);
        for a in &mut self.attacks {
            a.name = a.name.trim().chars().take(30).collect();
            a.damage = a.damage.trim().chars().take(40).collect();
            a.dtype = a.dtype.trim().chars().take(20).collect();
            a.bonus = a.bonus.clamp(-5, 60);
            a.range = a.range.min(100);
            if pnp_core::dice::roll(&a.damage, &mut |_| 0.0, &mut || 0.5).is_err() {
                return Err(format!("Den Schaden „{}“ kann ich nicht würfeln.", a.damage));
            }
        }
        self.attacks.retain(|a| !a.name.is_empty());
        self.spells.truncate(6);
        self.text = self.text.chars().take(200).collect();
        Ok(self)
    }
}

pub fn builtin() -> &'static [Monster] {
    static LIST: std::sync::LazyLock<Vec<Monster>> = std::sync::LazyLock::new(|| {
        let list: Vec<Monster> = serde_json::from_str(include_str!("../data/monsters.json")).expect("data/monsters.json");
        list.into_iter().map(|m| m.clean().expect("data/monsters.json")).collect()
    });
    &LIST
}
