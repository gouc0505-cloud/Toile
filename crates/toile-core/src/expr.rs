//! Simple formulas for dimensions, Fusion-style: `length`, `length + 2`, `tshirt.width / 2`,
//! `hip * 0.25 + 1.5 in`, `(bust - waist) / 4`.
//!
//! Names are variables (lengths, in cm). Numbers may carry a unit (`cm`, `mm`, `m`, `in` or `"`);
//! a bare number added to or subtracted from a length, or standing alone as the result, is a
//! length in centimetres, while a bare number that multiplies or divides is just a factor. So
//! `width / 2` halves the width and `length + 2` adds 2 cm. Results are in cm.

#[derive(Clone, Debug, PartialEq)]
enum Node {
    /// A number and the cm it stands for per unit when it has one (None: bare).
    Num(f64, Option<(f64, &'static str)>),
    Var(String),
    Neg(Box<Node>),
    Bin(char, Box<Node>, Box<Node>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}

fn unit_of(word: &str) -> Option<(f64, &'static str)> {
    match word {
        "cm" => Some((1.0, "cm")),
        "mm" => Some((0.1, "mm")),
        "m" => Some((100.0, "m")),
        "in" | "inch" | "inches" | "\"" => Some((2.54, "in")),
        _ => None,
    }
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || (c == '.' && cs.get(i + 1).map_or(false, |d| d.is_ascii_digit())) {
            // a decimal comma works too: 1,5
            let s = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == ',') {
                i += 1;
            }
            let t: String = cs[s..i].iter().collect::<String>().replace(',', ".");
            out.push(Tok::Num(t.parse::<f64>().map_err(|_| format!("“{t}” isn't a number"))?));
        } else if c.is_alphabetic() || c == '_' {
            let s = i;
            while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_' || (cs[i] == '.' && cs.get(i + 1).map_or(false, |d| d.is_alphabetic() || *d == '_'))) {
                i += 1;
            }
            out.push(Tok::Name(cs[s..i].iter().collect()));
        } else if "+-*/()\"×÷".contains(c) {
            out.push(match c {
                '"' => Tok::Name("\"".into()),
                '×' => Tok::Op('*'),
                '÷' => Tok::Op('/'),
                c => Tok::Op(c),
            });
            i += 1;
        } else {
            return Err(format!("unexpected “{c}”"));
        }
    }
    Ok(out)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn expr(&mut self) -> Result<Node, String> {
        let mut a = self.term()?;
        while let Some(Tok::Op(o @ ('+' | '-'))) = self.peek().cloned() {
            self.i += 1;
            let b = self.term()?;
            a = Node::Bin(o, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn term(&mut self) -> Result<Node, String> {
        let mut a = self.unary()?;
        while let Some(Tok::Op(o @ ('*' | '/'))) = self.peek().cloned() {
            self.i += 1;
            let b = self.unary()?;
            a = Node::Bin(o, Box::new(a), Box::new(b));
        }
        Ok(a)
    }
    fn unary(&mut self) -> Result<Node, String> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.i += 1;
                Ok(Node::Neg(Box::new(self.unary()?)))
            }
            Some(Tok::Op('+')) => {
                self.i += 1;
                self.unary()
            }
            _ => self.atom(),
        }
    }
    fn atom(&mut self) -> Result<Node, String> {
        match self.peek().cloned() {
            Some(Tok::Num(v)) => {
                self.i += 1;
                // an optional unit right after the number
                if let Some(Tok::Name(w)) = self.peek() {
                    if let Some(u) = unit_of(w) {
                        self.i += 1;
                        return Ok(Node::Num(v, Some(u)));
                    }
                }
                Ok(Node::Num(v, None))
            }
            Some(Tok::Name(n)) if n != "\"" => {
                self.i += 1;
                Ok(Node::Var(n))
            }
            Some(Tok::Op('(')) => {
                self.i += 1;
                let e = self.expr()?;
                match self.peek() {
                    Some(Tok::Op(')')) => {
                        self.i += 1;
                        Ok(e)
                    }
                    _ => Err("a “(” is never closed".into()),
                }
            }
            Some(Tok::Op(c)) => Err(format!("unexpected “{c}”")),
            Some(Tok::Name(_)) => Err("a unit needs a number in front".into()),
            None => Err("the formula ends too soon".into()),
        }
    }
}

fn parse(src: &str) -> Result<Node, String> {
    let t = lex(src)?;
    if t.is_empty() {
        return Err("empty formula".into());
    }
    let mut p = Parser { t, i: 0 };
    let n = p.expr()?;
    if p.i < p.t.len() {
        return Err(match &p.t[p.i] {
            Tok::Op(')') => "a “)” has no “(”".into(),
            Tok::Name(n) => format!("“{n}” isn't expected here (a + − × or ÷ is missing?)"),
            Tok::Num(v) => format!("“{v}” isn't expected here (a + − × or ÷ is missing?)"),
            Tok::Op(c) => format!("unexpected “{c}”"),
        });
    }
    Ok(n)
}

/// A value and whether it is a length (rather than a plain factor).
fn ev(n: &Node, look: &dyn Fn(&str) -> Option<f64>) -> Result<(f64, bool), String> {
    Ok(match n {
        Node::Num(v, None) => (*v, false),
        Node::Num(v, Some((k, _))) => (v * k, true),
        Node::Var(name) => (look(name).ok_or_else(|| format!("there's no variable called “{name}”"))?, true),
        Node::Neg(a) => {
            let (v, l) = ev(a, look)?;
            (-v, l)
        }
        Node::Bin(o, a, b) => {
            let (x, lx) = ev(a, look)?;
            let (y, ly) = ev(b, look)?;
            match o {
                // a bare number next to a length is in cm
                '+' => (x + y, lx || ly),
                '-' => (x - y, lx || ly),
                '*' => (x * y, lx || ly),
                _ => {
                    if y.abs() < 1e-12 {
                        return Err("division by zero".into());
                    }
                    (x / y, lx && !ly)
                }
            }
        }
    })
}

/// Evaluate a formula to a length in cm. `look` finds a variable's value (cm) by name.
pub fn eval(src: &str, look: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
    let (v, _) = ev(&parse(src)?, look)?;
    if !v.is_finite() {
        return Err("the result isn't a number".into());
    }
    Ok(v)
}

/// Whether the text is a formula (it names a variable) rather than a plain number with an
/// optional unit.
pub fn is_formula(src: &str) -> bool {
    parse(src).map_or(false, |n| has_var(&n))
}

fn has_var(n: &Node) -> bool {
    match n {
        Node::Var(_) => true,
        Node::Num(..) => false,
        Node::Neg(a) => has_var(a),
        Node::Bin(_, a, b) => has_var(a) || has_var(b),
    }
}

/// The variable names a formula uses.
pub fn names(src: &str) -> Vec<String> {
    fn walk(n: &Node, out: &mut Vec<String>) {
        match n {
            Node::Var(v) => {
                if !out.contains(v) {
                    out.push(v.clone())
                }
            }
            Node::Num(..) => {}
            Node::Neg(a) => walk(a, out),
            Node::Bin(_, a, b) => {
                walk(a, out);
                walk(b, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(n) = parse(src) {
        walk(&n, &mut out);
    }
    out
}

fn fmt_num(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".into() } else { s.to_string() }
}

/// Print a formula back tidily. Bare numbers that stand for lengths get `unit` written after
/// them (`Some("in")` when it was typed in inches, so it means the same later in any units;
/// `None` leaves them bare, i.e. cm). Factors stay bare.
fn print(n: &Node, ctx_len: bool, unit: Option<(&str, f64)>, out: &mut String, prec: u8) {
    match n {
        Node::Num(v, Some((_, u))) => out.push_str(&format!("{} {u}", fmt_num(*v))),
        Node::Num(v, None) => match unit.filter(|_| ctx_len) {
            Some((u, k)) => out.push_str(&format!("{} {u}", fmt_num(v * k))),
            None => out.push_str(&fmt_num(*v)),
        },
        Node::Var(s) => out.push_str(s),
        Node::Neg(a) => {
            out.push('-');
            print(a, ctx_len, unit, out, 3);
        }
        Node::Bin(o, a, b) => {
            let p = if matches!(o, '+' | '-') { 1 } else { 2 };
            if p < prec {
                out.push('(');
            }
            let (la, lb) = (is_len(a), is_len(b));
            match o {
                '+' | '-' => {
                    // either side of a sum is a length when the sum is one
                    print(a, ctx_len || lb, unit, out, p);
                    out.push_str(&format!(" {o} "));
                    print(b, ctx_len || la, unit, out, p + 1);
                }
                _ => {
                    print(a, false, unit, out, p);
                    out.push_str(&format!(" {o} "));
                    print(b, false, unit, out, p + 1);
                }
            }
            if p < prec {
                out.push(')');
            }
        }
    }
}

fn is_len(n: &Node) -> bool {
    match n {
        Node::Num(_, u) => u.is_some(),
        Node::Var(_) => true,
        Node::Neg(a) => is_len(a),
        Node::Bin(o, a, b) => match o {
            '/' => is_len(a) && !is_len(b),
            _ => is_len(a) || is_len(b),
        },
    }
}

/// Tidy a formula as typed and pin down its bare lengths: typed while working in inches,
/// `length + 1` is stored as `length + 1 in`; in cm it stays `length + 1`.
pub fn normalize(src: &str, imperial: bool) -> Result<String, String> {
    let n = parse(src)?;
    let mut out = String::new();
    print(&n, true, if imperial { Some(("in", 1.0)) } else { None }, &mut out, 0);
    Ok(out)
}

/// A formula as shown on the table: like stored, but when working in inches, bare (cm)
/// lengths are labelled `cm` so nothing is ambiguous.
pub fn display(src: &str, imperial: bool) -> String {
    match parse(src) {
        Ok(n) => {
            let mut out = String::new();
            print(&n, true, if imperial { Some(("cm", 1.0)) } else { None }, &mut out, 0);
            out
        }
        Err(_) => src.to_string(),
    }
}

/// The formula with variable `old` renamed to `new`.
pub fn rename(src: &str, old: &str, new: &str) -> String {
    fn walk(n: &mut Node, old: &str, new: &str) {
        match n {
            Node::Var(v) if v == old => *v = new.to_string(),
            Node::Neg(a) => walk(a, old, new),
            Node::Bin(_, a, b) => {
                walk(a, old, new);
                walk(b, old, new);
            }
            _ => {}
        }
    }
    match parse(src) {
        Ok(mut n) => {
            walk(&mut n, old, new);
            let mut out = String::new();
            print(&n, true, None, &mut out, 0);
            out
        }
        Err(_) => src.to_string(),
    }
}

/// A valid variable name: a letter or _ first, then letters, digits or _ (a dot separates a
/// garment's name from its variable: `jeans.length`).
pub fn valid_name(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !s.ends_with('.') && !s.contains("..") && unit_of(s).is_none()
}

/// Turn a label into a name usable in formulas: "T-shirt 2" → "tshirt2".
pub fn slug(s: &str) -> String {
    let mut out: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == '_' || *c == ' ').collect::<String>().replace(' ', "_");
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    let out = out.replace('_', "");
    if out.chars().next().map_or(true, |c| c.is_ascii_digit()) { format!("v{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(n: &str) -> Option<f64> {
        match n {
            "length" => Some(60.0),
            "tshirt.width" => Some(50.0),
            "hip" => Some(96.0),
            _ => None,
        }
    }

    #[test]
    fn formulas_evaluate() {
        let e = |s: &str| eval(s, &look).unwrap();
        assert_eq!(e("length"), 60.0);
        assert_eq!(e("length + 2"), 62.0);
        assert_eq!(e("tshirt.width / 2"), 25.0);
        assert_eq!(e("hip * 0.25"), 24.0);
        assert!((e("length + 1 in") - 62.54).abs() < 1e-9);
        assert!((e("length - 1\"") - 57.46).abs() < 1e-9);
        assert_eq!(e("(hip - length) / 4 + 1"), 10.0);
        assert_eq!(e("-length + 100"), 40.0);
        assert_eq!(e("12"), 12.0);
        assert_eq!(e("15 mm"), 1.5);
        assert!(eval("length +", &look).is_err());
        assert!(eval("nope * 2", &look).unwrap_err().contains("nope"));
        assert!(eval("length / 0", &look).is_err());
        assert!(eval("(length", &look).is_err());
        assert!(is_formula("length+2") && !is_formula("12 cm"));
        assert_eq!(names("tshirt.width / 2 + length - tshirt.width"), vec!["tshirt.width".to_string(), "length".to_string()]);
    }

    #[test]
    fn formulas_normalize_and_display() {
        assert_eq!(normalize("length+2", false).unwrap(), "length + 2");
        assert_eq!(normalize("length+1", true).unwrap(), "length + 1 in");
        assert_eq!(normalize("tshirt.width/2", true).unwrap(), "tshirt.width / 2");
        assert_eq!(normalize("(hip-length)*0.5", false).unwrap(), "(hip - length) * 0.5");
        assert_eq!(normalize("hip*0.25+1", true).unwrap(), "hip * 0.25 + 1 in");
        assert_eq!(display("length + 2", true), "length + 2 cm");
        assert_eq!(display("length / 2", true), "length / 2");
        // what's stored means the same in either units
        let s = normalize("length + 1", true).unwrap();
        assert!((eval(&s, &look).unwrap() - 62.54).abs() < 1e-9);
        assert_eq!(slug("T-shirt 2"), "tshirt2");
        assert_eq!(slug("A-line skirt"), "alineskirt");
        assert!(valid_name("length") && valid_name("jeans.length") && !valid_name("2x") && !valid_name("in") && !valid_name("a b"));
    }
}
