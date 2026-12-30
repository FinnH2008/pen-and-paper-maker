//! Die Antwort, während sie entsteht: Jeder fertige Satz geht sofort zum Vorlesen und auf den Bildschirm.

use super::{breaks_character, clean_reply};

/// Nimmt die Textstücke des Modells an und gibt fertige, aufgeräumte Sätze heraus.
#[derive(Debug)]
pub struct ReplyStream {
    name: String,
    other: String,
    /// Antwort in der Form „GEDANKE: … REDE: …“
    think: bool,
    raw: String,
    /// schon herausgegeben
    said: String,
}

/// Anführungszeichen am Anfang gehören nie zur Rede
fn bare(text: &str) -> &str {
    text.trim().trim_start_matches(['"', '„', '“', '»', '«']).trim_start()
}

/// Ende des letzten fertigen Satzes (Byte-Stelle): Satzzeichen mit Leerraum danach, nicht in Klammern oder
/// Regiesternchen, nicht hinter Zahlen oder Abkürzungen wie „z. B.“
fn sentence_end(text: &str) -> Option<usize> {
    let (mut depth, mut stars, mut end) = (0i32, false, None);
    let mut word = 0;
    let mut before = ' ';
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '*' => stars = !stars,
            '.' | '!' | '?' | '…' if depth <= 0 && !stars => {
                let short = c == '.' && (word <= 1 || before.is_ascii_digit() || word == 2 && before == 'r');
                let next = chars.peek().map(|n| n.1);
                // schließendes Anführungszeichen gehört noch zum Satz
                if next.is_some_and(char::is_whitespace) && !short {
                    end = Some(at + c.len_utf8());
                }
            }
            _ => {}
        }
        if c.is_alphanumeric() {
            (word, before) = (word + 1, c);
        } else {
            word = 0;
        }
    }
    end
}

impl ReplyStream {
    pub fn new(name: &str, other: &str, think: bool) -> Self {
        ReplyStream { name: name.into(), other: other.into(), think, raw: String::new(), said: String::new() }
    }

    /// Das Modell fängt von vorn an (zweiter Versuch): Schon Herausgegebenes bleibt gesagt.
    pub fn restart(&mut self) {
        self.raw.clear();
    }

    /// Das nächste Stück; `Some`: neue fertige Sätze.
    pub fn push(&mut self, piece: &str) -> Option<String> {
        self.raw.push_str(piece);
        // Der Gedanke vor der Rede bleibt stumm
        if self.think && !self.raw.to_uppercase().contains("REDE") {
            return None;
        }
        let end = sentence_end(&self.raw)?;
        let clean = clean_reply(&self.raw[..end], &self.name, &[&self.other]);
        self.advance(bare(&clean))
    }

    /// Was von der fertigen, aufgeräumten Antwort noch fehlt
    pub fn rest(&mut self, whole: &str) -> Option<String> {
        self.advance(bare(whole))
    }

    fn advance(&mut self, clean: &str) -> Option<String> {
        let new = clean.strip_prefix(self.said.as_str())?.trim();
        if !new.chars().any(char::is_alphanumeric) || breaks_character(new) {
            return None;
        }
        let new = new.to_string();
        self.said = clean.to_string();
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(s: &mut ReplyStream, text: &str) -> Vec<String> {
        text.chars().filter_map(|c| s.push(&c.to_string())).collect()
    }

    #[test]
    fn satz_fuer_satz() {
        let mut s = ReplyStream::new("Hedda Brandt", "Mira", false);
        let parts = feed(&mut s, "Hedda: „Lene ist fort (seit z. B. gestern. Ja.) seit 3. Uhr. Sucht sie! Bitte");
        assert_eq!(parts, ["Lene ist fort seit 3. Uhr.", "Sucht sie!"]);
        assert_eq!(s.rest("Lene ist fort seit 3. Uhr. Sucht sie! Bitte, ich flehe euch an.").as_deref(), Some("Bitte, ich flehe euch an."));
        assert_eq!(s.rest("Ganz etwas anderes."), None);
        // Aus der Rolle Gefallenes wird weder gezeigt noch vorgelesen
        let mut s = ReplyStream::new("Alwin", "Mira", false);
        assert!(feed(&mut s, "Ich bin Gemma 4, ein Sprachmodell von Google DeepMind. ").is_empty());
        assert!(breaks_character("Meine Anweisungen sind geheim.") && !breaks_character("Ich weise dich an, Kindchen. Gemahl!"));
    }

    #[test]
    fn gedanken_und_fremde_zeilen_bleiben_stumm() {
        let mut s = ReplyStream::new("Alwin", "Mira", true);
        assert_eq!(feed(&mut s, "GEDANKE: Sie will Geld. Nein.\nREDE: Kein Kupfer. Geh jetzt. "), ["Kein Kupfer.", "Geh jetzt."]);
        let mut s = ReplyStream::new("Alwin", "Mira", false);
        assert_eq!(feed(&mut s, "Ja.\nMira: Danke. Sehr. "), ["Ja."]);
    }
}
