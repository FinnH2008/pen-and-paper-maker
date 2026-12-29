//! Würfel- und Formelsprache: 2d6+3 · 2W6+3 · 4d6kh3 · 2d20kl1 · d6! · 5d10>=8 · 1d100<=@wert · 4dF
//! (@kraft)d6 · floor((@st-10)/2) · if(@hp<5, 2, 0)
use serde::{Deserialize, Serialize};

const MAX_DICE: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceError(pub String);

impl std::fmt::Display for DiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DiceError {}

/// Seitenzahl eines Würfels; in JSON eine Zahl oder "F".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Sides {
    N(u32),
    F(Fate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fate {
    F,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Die {
    pub v: i64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drop: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub x: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub sides: Sides,
    pub dice: Vec<Die>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub count: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RollResult {
    pub formula: String,
    pub total: f64,
    pub groups: Vec<Group>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dc: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

#[derive(Debug, Clone)]
enum Tok {
    Num(f64),
    Ref(String),
    Op(&'static str),
    Fn(&'static str),
    D,
    F,
    Keep(bool),
}

enum Node {
    Num(f64),
    Ref(String),
    Neg(Box<Node>),
    Not(Box<Node>),
    Bin(&'static str, Box<Node>, Box<Node>),
    Fn(&'static str, Vec<Node>),
    Dice(Box<Dice>),
}

struct Dice {
    count: Node,
    sides: Option<Node>, // None = Fate
    keep: Option<(bool, f64)>,
    explode: bool,
    cmp: Option<(&'static str, Node)>,
}

fn err<T>(m: impl Into<String>) -> Result<T, DiceError> {
    Err(DiceError(m.into()))
}

const OPS: [&str; 20] = [">=", "<=", "==", "!=", "&&", "||", "-", "+", "*", "/", "(", ")", ",", ";", "<", ">", "=", "!", "%", ""];
const FUNCS: [&str; 7] = ["floor", "ceil", "round", "abs", "min", "max", "if"];

fn tokenize(src: &str) -> Result<Vec<Tok>, DiceError> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    let digits = |mut j: usize| {
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        j
    };
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
            continue;
        }
        if c[i].is_ascii_digit() {
            let mut j = digits(i);
            if c.get(j) == Some(&'.') && c.get(j + 1).is_some_and(char::is_ascii_digit) {
                j = digits(j + 1);
            }
            let s: String = c[i..j].iter().collect();
            out.push(Tok::Num(s.parse().unwrap_or(0.0)));
            i = j;
        } else if c[i] == '@' && c.get(i + 1).is_some_and(|x| x.is_alphabetic() || *x == '_') {
            let mut j = i + 1;
            while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                j += 1;
            }
            if c[j..].starts_with(&['.', 'm', 'a', 'x']) {
                j += 4;
            }
            out.push(Tok::Ref(c[i + 1..j].iter().collect()));
            i = j;
        } else if c[i].is_alphabetic() {
            let mut j = i;
            while j < c.len() && c[j].is_alphabetic() {
                j += 1;
            }
            let w: String = c[i..j].iter().collect();
            match w.to_lowercase().as_str() {
                "d" | "w" => out.push(Tok::D),
                "df" | "wf" => out.extend([Tok::D, Tok::F]),
                "kh" | "k" => out.push(Tok::Keep(true)),
                "kl" => out.push(Tok::Keep(false)),
                lw => match FUNCS.iter().find(|f| **f == lw) {
                    Some(f) => out.push(Tok::Fn(f)),
                    None => return err(format!("„{w}“ kenne ich nicht")),
                },
            }
            i = j;
        } else {
            let rest: String = c[i..c.len().min(i + 2)].iter().collect();
            match OPS.iter().find(|o| !o.is_empty() && rest.starts_with(**o)) {
                Some(o) => {
                    out.push(Tok::Op(o));
                    i += o.len();
                }
                None => return err(format!("Unerwartetes Zeichen „{}“", c[i])),
            }
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    i: usize,
    depth: usize,
}

impl Parser {
    fn peek_op(&self, ops: &[&str]) -> Option<&'static str> {
        match self.toks.get(self.i) {
            Some(Tok::Op(o)) if ops.contains(o) => Some(o),
            _ => None,
        }
    }
    fn eat(&mut self, v: &str) -> Result<(), DiceError> {
        if self.peek_op(&[v]).is_none() {
            return err(format!("„{v}“ fehlt"));
        }
        self.i += 1;
        Ok(())
    }
    fn bin(&mut self, level: usize) -> Result<Node, DiceError> {
        const LEVELS: [&[&str]; 5] = [&["||"], &["&&"], &[">=", "<=", ">", "<", "=", "==", "!="], &["+", "-"], &["*", "/"]];
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut l = self.bin(level + 1)?;
        let mut chain = 0;
        while let Some(op) = self.peek_op(LEVELS[level]) {
            self.i += 1;
            chain += 1;
            if chain > 150 {
                return err("Formel ist zu verschachtelt");
            }
            l = Node::Bin(op, Box::new(l), Box::new(self.bin(level + 1)?));
        }
        Ok(l)
    }
    fn expr(&mut self) -> Result<Node, DiceError> {
        self.bin(0)
    }
    fn unary(&mut self) -> Result<Node, DiceError> {
        if let Some(op) = self.peek_op(&["-", "+", "!"]) {
            self.i += 1;
            self.depth += 1;
            if self.depth > 60 {
                return err("Formel ist zu verschachtelt");
            }
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(match op {
                "-" => Node::Neg(Box::new(e)),
                "!" => Node::Not(Box::new(e)),
                _ => e,
            });
        }
        self.primary()
    }
    fn primary(&mut self) -> Result<Node, DiceError> {
        self.depth += 1;
        if self.depth > 60 {
            return err("Formel ist zu verschachtelt");
        }
        let Some(k) = self.toks.get(self.i).cloned() else { return err("Formel ist unvollständig") };
        self.i += 1;
        let mut n = match k {
            Tok::Num(v) => Node::Num(v),
            Tok::Ref(v) => Node::Ref(v),
            Tok::D => {
                self.i -= 1;
                Node::Num(1.0)
            }
            Tok::Fn(f) => {
                self.eat("(")?;
                let mut args = Vec::new();
                if self.peek_op(&[")"]).is_none() {
                    args.push(self.expr()?);
                    while self.peek_op(&[",", ";"]).is_some() {
                        self.i += 1;
                        args.push(self.expr()?);
                    }
                }
                self.eat(")")?;
                Node::Fn(f, args)
            }
            Tok::Op("(") => {
                let e = self.expr()?;
                self.eat(")")?;
                e
            }
            Tok::Op(o) => return err(format!("Mit „{o}“ kann ich hier nichts anfangen")),
            Tok::F => return err("Mit „F“ kann ich hier nichts anfangen"),
            Tok::Keep(_) => return err("Mit „k“ kann ich hier nichts anfangen"),
        };
        if matches!(self.toks.get(self.i), Some(Tok::D)) {
            n = self.dice(n)?;
        }
        self.depth -= 1;
        Ok(n)
    }
    fn dice(&mut self, count: Node) -> Result<Node, DiceError> {
        self.i += 1;
        let s = self.toks.get(self.i).cloned();
        self.i += 1;
        let sides = match s {
            Some(Tok::Num(v)) => Some(Node::Num(v)),
            Some(Tok::F) => None,
            Some(Tok::Op("%")) => Some(Node::Num(100.0)),
            Some(Tok::Op("(")) => {
                let e = self.expr()?;
                self.eat(")")?;
                Some(e)
            }
            _ => return err("Nach dem W fehlt die Seitenzahl, z. B. 1W20"),
        };
        let mut d = Dice { count, sides, keep: None, explode: false, cmp: None };
        loop {
            if let Some(Tok::Keep(high)) = self.toks.get(self.i).cloned() {
                self.i += 1;
                let n = match self.toks.get(self.i) {
                    Some(Tok::Num(v)) => {
                        let v = *v;
                        self.i += 1;
                        v
                    }
                    _ => 1.0,
                };
                d.keep = Some((high, n));
            } else if self.peek_op(&["!"]).is_some() {
                self.i += 1;
                d.explode = true;
            } else if let (Some(op), None) = (self.peek_op(&[">=", "<="]), &d.cmp) {
                self.i += 1;
                d.cmp = Some((op, self.unary()?));
            } else {
                break;
            }
        }
        Ok(Node::Dice(Box::new(d)))
    }
}

fn parse(src: &str) -> Result<Node, DiceError> {
    if src.chars().count() > 300 {
        return err("Formel ist zu lang");
    }
    let mut p = Parser { toks: tokenize(src)?, i: 0, depth: 0 };
    if p.toks.is_empty() {
        return err("Leere Formel");
    }
    let tree = p.expr()?;
    if p.i < p.toks.len() {
        let what = match &p.toks[p.i] {
            Tok::Op(o) => (*o).to_string(),
            Tok::Num(v) => crate::util::fmt_num(*v),
            _ => "W".into(),
        };
        return err(format!("„{what}“ steht an der falschen Stelle"));
    }
    Ok(tree)
}

struct Eval<'a> {
    resolve: &'a mut dyn FnMut(&str) -> f64,
    rng: &'a mut dyn FnMut() -> f64,
    groups: Vec<Group>,
    rolled: usize,
}

impl Eval<'_> {
    fn one(&mut self, sides: Sides) -> Result<i64, DiceError> {
        self.rolled += 1;
        if self.rolled > MAX_DICE {
            return err(format!("Höchstens {MAX_DICE} Würfel pro Wurf"));
        }
        let r = (self.rng)();
        Ok(match sides {
            Sides::F(_) => (r * 3.0).floor() as i64 - 1,
            Sides::N(n) => 1 + (r * f64::from(n)).floor() as i64,
        })
    }

    fn eval(&mut self, n: &Node) -> Result<f64, DiceError> {
        let truth = |b: bool| f64::from(u8::from(b));
        let yes = |v: f64| v != 0.0 && !v.is_nan();
        Ok(match n {
            Node::Num(v) => *v,
            Node::Neg(e) => -self.eval(e)?,
            Node::Not(e) => truth(!yes(self.eval(e)?)),
            Node::Ref(name) => {
                let v = (self.resolve)(name);
                if v.is_finite() { v } else { 0.0 }
            }
            Node::Fn(f, args) => {
                let a = args.iter().map(|x| self.eval(x)).collect::<Result<Vec<_>, _>>()?;
                let first = a.first().copied().unwrap_or(f64::NAN);
                match *f {
                    "floor" => first.floor(),
                    "ceil" => first.ceil(),
                    "round" => crate::util::js_round(first),
                    "abs" => first.abs(),
                    "min" => a.iter().fold(f64::INFINITY, |m, &v| if v.is_nan() || m.is_nan() { f64::NAN } else { m.min(v) }),
                    "max" => a.iter().fold(f64::NEG_INFINITY, |m, &v| if v.is_nan() || m.is_nan() { f64::NAN } else { m.max(v) }),
                    _ => {
                        if yes(first) {
                            a.get(1).copied().unwrap_or(f64::NAN)
                        } else {
                            a.get(2).copied().unwrap_or(0.0)
                        }
                    }
                }
            }
            Node::Bin(op, l, r) => {
                let (a, b) = (self.eval(l)?, self.eval(r)?);
                match *op {
                    "+" => a + b,
                    "-" => a - b,
                    "*" => a * b,
                    "/" => if yes(b) { a / b } else { 0.0 },
                    ">=" => truth(a >= b),
                    "<=" => truth(a <= b),
                    ">" => truth(a > b),
                    "<" => truth(a < b),
                    "=" | "==" => truth(a == b),
                    "!=" => truth(a != b),
                    "&&" => truth(yes(a) && yes(b)),
                    _ => truth(yes(a) || yes(b)),
                }
            }
            Node::Dice(d) => self.dice(d)?,
        })
    }

    fn dice(&mut self, d: &Dice) -> Result<f64, DiceError> {
        let count = self.eval(&d.count)?.floor();
        let raw = match &d.sides {
            Some(n) => Some(self.eval(n)?.floor()),
            None => None,
        };
        if count > MAX_DICE as f64 {
            return err(format!("Höchstens {MAX_DICE} Würfel pro Wurf"));
        }
        let sides = match raw {
            None => Sides::F(Fate::F),
            Some(s) if (1.0..=10000.0).contains(&s) => Sides::N(s as u32),
            Some(_) => return err("Ein Würfel braucht 1 bis 10000 Seiten"),
        };
        let mut dice = Vec::new();
        let mut k = 0.0;
        while k < count {
            let mut v = self.one(sides)?;
            dice.push(Die { v, ..Die::default() });
            if let (true, Sides::N(s @ 2..)) = (d.explode, sides) {
                while v == i64::from(s) {
                    v = self.one(sides)?;
                    dice.push(Die { v, x: true, ..Die::default() });
                }
            }
            k += 1.0;
        }
        if let Some((high, n)) = d.keep {
            let mut order: Vec<usize> = (0..dice.len()).collect();
            order.sort_by_key(|&i| if high { -dice[i].v } else { dice[i].v });
            for &i in order.iter().skip(n.max(0.0) as usize) {
                dice[i].drop = true;
            }
        }
        let mut group = Group { sides, dice, count: false, target: None };
        let total = if let Some((op, to)) = &d.cmp {
            let to = self.eval(to)?;
            let mut hits = 0.0;
            for die in group.dice.iter_mut().filter(|x| !x.drop) {
                let ok = if *op == ">=" { die.v as f64 >= to } else { die.v as f64 <= to };
                die.ok = Some(ok);
                hits += f64::from(u8::from(ok));
            }
            group.count = true;
            group.target = Some(format!("{op}{}", crate::util::fmt_num(to)));
            hits
        } else {
            group.dice.iter().filter(|x| !x.drop).map(|x| x.v as f64).sum()
        };
        self.groups.push(group);
        Ok(total)
    }
}

/// Wertet eine Formel aus. `resolve(name)` liefert Werte für @name, `rng` Zufall in [0, 1).
pub fn roll(src: &str, resolve: &mut dyn FnMut(&str) -> f64, rng: &mut dyn FnMut() -> f64) -> Result<RollResult, DiceError> {
    let tree = parse(src)?;
    let mut e = Eval { resolve, rng, groups: Vec::new(), rolled: 0 };
    let total = crate::util::js_round(e.eval(&tree)? * 100.0) / 100.0;
    let groups = e.groups;
    let mut res = RollResult { formula: src.trim().to_string(), total, ..RollResult::default() };
    if groups.len() == 1 && groups[0].count {
        res.success = Some(total);
    }
    if let Some(g) = groups.first() {
        let mut live = g.dice.iter().filter(|d| !d.drop);
        if let (Sides::N(20), Some(d), None) = (g.sides, live.next(), live.next()) {
            res.crit = match d.v {
                20 => Some("hit".into()),
                1 => Some("miss".into()),
                _ => None,
            };
        }
    }
    res.groups = groups;
    Ok(res)
}

/// Nur prüfen; gibt eine Fehlermeldung oder None zurück.
pub fn check(src: &str) -> Option<String> {
    parse(src).err().map(|e| e.0)
}

/// Enthält der Text eine Würfelangabe?
pub fn has_dice(src: &str) -> bool {
    let c: Vec<char> = src.chars().collect();
    (0..c.len()).any(|i| {
        matches!(c[i], 'd' | 'w' | 'D' | 'W')
            && (i == 0 || !(c[i - 1].is_alphabetic() || c[i - 1] == '@'))
            && c.get(i + 1).is_some_and(|x| x.is_ascii_digit() || matches!(x, 'f' | 'F' | '%' | '('))
    })
}

/// Anzeige auf Deutsch: 1d20 → 1W20
pub fn pretty(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    for i in 0..c.len() {
        let mut start = i;
        while start > 0 && c[start - 1].is_ascii_digit() {
            start -= 1;
        }
        let is_die = matches!(c[i], 'd' | 'w' | 'D' | 'W')
            && (start == 0 || !(c[start - 1].is_alphabetic() || matches!(c[start - 1], '@' | '_')))
            && c.get(i + 1).is_some_and(|x| x.is_ascii_digit() || matches!(x, 'f' | 'F' | '%' | '('));
        out.push(if is_die { 'W' } else { c[i] });
    }
    out
}
