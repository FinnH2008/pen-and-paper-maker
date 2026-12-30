//! Regelsystem von Pen & Paper Maker: drei Aktionen, Erfolgsgrade, Stufen 1–20, Zauberschmiede,
//! Charaktererstellung als reine Schritt-Logik und Genehmigung von Vorschlägen. Ohne GUI; siehe README.md.

pub mod approval;
pub mod bogen;
pub mod catalog;
pub mod consume;
pub mod character;
pub mod core_map;
pub mod creation;
pub mod fight;
pub mod monsters;
pub mod forge;
pub mod guard;
pub mod model;
pub mod play;
pub mod pool;
pub mod power;
pub mod probe;
pub mod rng;
pub mod shop;
pub mod talent;
mod talent_run;
pub use talent_run::reach;
pub mod trade;
mod trap;
pub mod usable;
mod wish;

pub use bogen::Bogen;
pub use approval::{assess, weaken, Assessment, Content, Proposal, Status, Verdict};
pub use catalog::{Catalog, Homebrew};
pub use character::{Draft, InvItem, LevelChoice, PlayState, Sheet, Stats};
pub use creation::{autobuild, validate, Problem, Slot, Step};
pub use forge::{forge, random_spec, Spell, SpellEffect, SpellSpec, VOICES};
pub use model::*;
pub use play::{degree, Degree, Turn};
