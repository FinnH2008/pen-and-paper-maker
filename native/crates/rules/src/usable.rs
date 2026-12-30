//! Wer darf was benutzen oder anlegen? Besitzen und Weitergeben darf jeder.
use crate::bogen::Bogen;
use crate::character::{derive, PlayState};
use crate::model::Attr;
use crate::Catalog;
use pnp_core::state::{Char, Item, Need};
use pnp_core::Campaign;
use serde_json::Value;

/// Spielregel (`settings`): "streng" (Standard) | "hinweis" | "aus".
pub const RULE_KEY: &str = "itemRules";
/// Feld der Figur: Namen der Gegenstände, die die Spielleitung ihr ausnahmsweise erlaubt.
pub const ALLOW_KEY: &str = "darf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Strict,
    Hint,
    Off,
}

pub fn rule(state: &Campaign) -> Rule {
    match state.settings.extra.get(RULE_KEY).and_then(Value::as_str) {
        Some("hinweis") => Rule::Hint,
        Some("aus") => Rule::Off,
        _ => Rule::Strict,
    }
}

pub fn excepted(ch: &Char, item: &str) -> bool {
    ch.extra.get(ALLOW_KEY).and_then(Value::as_array).is_some_and(|l| l.iter().any(|v| v.as_str() == Some(item)))
}

fn need_of(item: &Item) -> Option<&Need> {
    item.props.as_ref()?.need.as_ref().filter(|n| !n.classes.is_empty() || !n.ancestries.is_empty() || n.level > 1 || !n.attr.is_empty())
}

fn names<'a>(ids: &[String], find: impl Fn(&str) -> Option<&'a str>) -> String {
    ids.iter().map(|id| find(id).unwrap_or(id).to_string()).collect::<Vec<_>>().join(", ")
}

/// Kurze Beschreibung der Bedingung ("Nur Klingenmeister · ab Stufe 3").
pub fn describe(item: &Item, cat: &Catalog) -> Option<String> {
    let n = need_of(item)?;
    let mut parts = Vec::new();
    if !n.classes.is_empty() {
        parts.push(format!("nur {}", names(&n.classes, |id| cat.classes.get(id).map(|c| c.name.as_str()))));
    }
    if !n.ancestries.is_empty() {
        parts.push(format!("nur Volk {}", names(&n.ancestries, |id| cat.ancestries.get(id).map(|a| a.name.as_str()))));
    }
    if n.level > 1 {
        parts.push(format!("ab Stufe {}", n.level));
    }
    if !n.attr.is_empty() {
        let name = Attr::ALL.iter().find(|a| a.key() == n.attr).map_or(n.attr.as_str(), |a| a.name());
        parts.push(format!("{name} mindestens {:+}", n.min));
    }
    Some(parts.join(" · "))
}

/// Warum diese Figur die Bedingung nicht erfüllt (ohne Spielregel und Ausnahmen).
pub fn lacks(ch: &Char, item: &Item) -> Option<String> {
    let need = need_of(item)?;
    if ch.kind != "pc" {
        return None;
    }
    let Some(bogen) = Bogen::parse(&ch.sheet) else {
        return Some(format!("{} ist {} – {} hat keinen Charakterbogen.", item.name, describe(item, &Catalog::builtin())?, ch.name));
    };
    let cat = bogen.catalog();
    let d = &bogen.build;
    let why = if !need.classes.is_empty() && !need.classes.contains(&d.class) {
        format!("nur für {}", names(&need.classes, |id| cat.classes.get(id).map(|c| c.name.as_str())))
    } else if !need.ancestries.is_empty() && !need.ancestries.contains(&d.ancestry) {
        format!("nur für das Volk {}", names(&need.ancestries, |id| cat.ancestries.get(id).map(|a| a.name.as_str())))
    } else if u32::from(d.level) < need.level {
        format!("erst ab Stufe {}", need.level)
    } else {
        let at = Attr::ALL.iter().position(|a| a.key() == need.attr)?;
        if derive(d, &cat, &PlayState::default()).attrs[at] >= need.min {
            return None;
        }
        format!("braucht {} {:+}", Attr::ALL[at].name(), need.min)
    };
    Some(format!("{}: {why}.", item.name))
}

/// Grund, warum die Figur den Gegenstand gerade nicht benutzen darf (nur bei strenger Regel).
pub fn blocked(state: &Campaign, ch: &Char, item: &Item) -> Option<String> {
    if rule(state) != Rule::Strict || excepted(ch, &item.name) {
        return None;
    }
    lacks(ch, item)
}

/// Die Figur ohne die Sachen, die sie nicht benutzen darf: daraus werden die Werte berechnet.
pub fn worn(state: &Campaign, ch: &Char) -> Char {
    let mut out = ch.clone();
    out.items.retain(|_, i| blocked(state, ch, i).is_none());
    out
}
