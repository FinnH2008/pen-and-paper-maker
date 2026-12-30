//! Oberfläche zum Update: beim Start von selbst, sonst über „Einstellungen → Über“. Nie während einer Runde.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::theme::{self, body};
use crate::update::{self, State};
use egui::{vec2, Context, Ui};

const LICENSES: &str = include_str!("../../../../../LIZENZEN.md");

/// Beim Programmstart, wenn noch keine Runde läuft.
pub fn start(shell: &mut Shell) {
    if update::possible() && !shell.prefs.update.off {
        shell.update.go = true;
        shell.update.check(shell.wake());
    }
    // die zuletzt eingespielte Version läuft: Merker zurücksetzen
    if update::build() >= shell.prefs.update.installed {
        shell.prefs.update.installed = 0;
    }
}

/// Je Bild. `round`: am Tisch; `busy`: die Einführung läuft.
pub fn tick(ctx: &Context, shell: &mut Shell, round: bool, busy: bool) {
    if round {
        shell.update.stop();
    }
    if let Some(e) = shell.update.take_error() {
        shell.toasts.error(format!("Update nicht möglich: {e}"));
    }
    if !shell.update.go || busy {
        return;
    }
    match shell.update.state() {
        State::Available(r) if r.build == shell.prefs.update.installed => {
            // schon einmal eingespielt und trotzdem alt: nicht endlos wiederholen
            shell.update.go = false;
            shell.toasts.info(format!("{} wartet unter Einstellungen → Über.", update::name(r.build)));
        }
        State::Available(_) => shell.update.download(shell.wake()),
        State::Loading { release, done } => {
            let (part, text) = update::progress(&release, done);
            let mut later = false;
            // Ein Klick daneben soll das Update nicht abbrechen, nur der Knopf
            widgets::window(ctx, "update", 420.0, "Neue Version", |ui| {
                ui.add(egui::Label::new(format!("{} wird geladen. Danach startet die App neu.", update::name(release.build))).wrap());
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::hover());
                widgets::bar(ui, egui::Id::unique("updatebalken"), r, part, &text);
                ui.add_space(10.0);
                later = btn("Später").wide().show(ui, &mut shell.art).clicked();
            });
            if later {
                shell.update.stop();
            }
        }
        State::Ready { build, file } => {
            shell.update.go = false;
            // vor dem Neustart speichern: die neue App liest die Einstellungen sofort
            shell.prefs.update.installed = build;
            shell.save_prefs();
            match update::install(&file) {
                Ok(()) => std::process::exit(0),
                Err(e) => {
                    let _ = std::fs::remove_file(file);
                    shell.prefs.update.installed = 0;
                    shell.save_prefs();
                    shell.toasts.error(e);
                }
            }
        }
        State::Current | State::Nothing | State::Failed(_) => shell.update.go = false,
        State::Idle | State::Checking => {}
    }
}

fn text(ui: &mut Ui, text: String) {
    ui.add(egui::Label::new(egui::RichText::new(text).font(body(15.0)).color(theme::INK)).wrap());
}

/// Die Seite „Über“ in den Einstellungen.
pub fn about(ui: &mut Ui, shell: &mut Shell, round: bool) {
    widgets::section(ui, "Pen & Paper Maker");
    text(ui, update::version());
    ui.add_space(4.0);
    let possible = update::possible();
    if possible {
        let mut auto = !shell.prefs.update.off;
        if widgets::toggle(ui, &mut auto, "Beim Start automatisch aktualisieren") {
            shell.prefs.update.off = !auto;
            shell.save_prefs();
        }
    } else {
        widgets::hint(ui, "Diese Fassung aktualisiert sich nicht selbst (Entwicklerbuild oder nicht Windows).");
    }
    let state = shell.update.state();
    if btn("Jetzt prüfen").icon("return-arrow").wide().enabled(possible && state != State::Checking).show(ui, &mut shell.art).clicked() {
        shell.update.go = false;
        shell.update.check(shell.wake());
    }
    match state {
        State::Checking => text(ui, "Suche nach einer neuen Version …".into()),
        State::Current => text(ui, "Du hast die neueste Version.".into()),
        State::Nothing => text(ui, "Zurzeit ist keine Version zum Laden veröffentlicht.".into()),
        State::Failed(e) => text(ui, e),
        State::Available(r) if round => text(ui, format!("{} ist da. Sie wird nach der Runde beim nächsten Start installiert.", update::name(r.build))),
        State::Available(r) => {
            if btn(&format!("Auf {} aktualisieren", update::name(r.build))).icon("cloud-download").wide().primary().show(ui, &mut shell.art).clicked() {
                shell.prefs.update.installed = 0;
                shell.update.go = true;
                shell.settings_open = false;
            }
        }
        State::Idle | State::Loading { .. } | State::Ready { .. } => {}
    }
    ui.add_space(8.0);
    widgets::section(ui, "Lizenzen");
    for (heading, line) in licenses(LICENSES) {
        if !heading {
            widgets::hint(ui, line);
        }
    }
}

/// Markdown schlicht lesbar machen: (Überschrift?, Text); Fortsetzungszeilen anhängen.
fn licenses(md: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for raw in md.lines() {
        let line = raw.trim().replace("**", "");
        if line.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if raw.starts_with(' ') && !line.starts_with("- ") => {
                last.1.push(' ');
                last.1.push_str(&line);
            }
            _ if line.starts_with('#') => out.push((true, line.trim_start_matches(['#', ' ']).into())),
            _ => out.push((false, line.strip_prefix("- ").map_or_else(|| line.clone(), |l| format!("• {l}")))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn lizenzen_werden_lesbar() {
        let l = super::licenses("# Titel\n\n- **A**, B\n  weiter\n- C");
        assert_eq!(l, [(true, "Titel".to_string()), (false, "• A, B weiter".into()), (false, "• C".into())]);
        assert!(super::licenses(super::LICENSES).len() > 3);
    }
}
