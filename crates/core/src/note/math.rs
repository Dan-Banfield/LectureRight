//! Recursive-descent LaTeX-subset parser for native GPUI 2D math rendering
//! plus crisp Unicode inline rendering for `StyledText`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathNode {
    Row(Vec<MathNode>),
    Text(String),
    Identifier(String),
    Operator(String),
    Number(String),
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
    },
    SupSub {
        base: Box<MathNode>,
        sup: Option<Box<MathNode>>,
        sub: Option<Box<MathNode>>,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        body: Box<MathNode>,
    },
    BigOp {
        symbol: String,
        lower: Option<Box<MathNode>>,
        upper: Option<Box<MathNode>>,
    },
    Matrix {
        left: String,
        right: String,
        rows: Vec<Vec<MathNode>>,
    },
    Delim {
        left: String,
        right: String,
        body: Box<MathNode>,
    },
}

pub fn parse_math(input: &str) -> MathNode {
    let mut parser = Parser::new(input);
    let nodes = parser.parse_sequence(None);
    collapse_row(nodes)
}

fn collapse_row(mut nodes: Vec<MathNode>) -> MathNode {
    if nodes.len() == 1 {
        nodes.remove(0)
    } else {
        MathNode::Row(nodes)
    }
}

/// Convert inline LaTeX into a clean Unicode math string suitable for GPUI `StyledText`.
pub fn render_inline_math(latex: &str) -> String {
    let node = parse_math(latex);
    node_to_unicode(&node)
}

fn node_to_unicode(node: &MathNode) -> String {
    match node {
        MathNode::Row(items) => items.iter().map(node_to_unicode).collect::<String>(),
        MathNode::Text(s) | MathNode::Identifier(s) | MathNode::Number(s) => s.clone(),
        MathNode::Operator(op) => match op.as_str() {
            "=" | "+" | "−" | "≤" | "≥" | "≠" | "≈" | "∈" | "∉" | "⊂" | "⊆" | "∪" | "∩" | "→"
            | "⇒" | "↔" | "⇔" | "×" | "·" | "±" | "↦" | "⇝" | "<" | ">" => {
                format!(" {op} ")
            }
            "," | ";" => format!("{op} "),
            _ => op.clone(),
        },
        MathNode::Frac { num, den } => {
            let n = node_to_unicode(num);
            let d = node_to_unicode(den);
            format!("({n})/({d})")
        }
        MathNode::SupSub { base, sup, sub } => {
            let mut out = node_to_unicode(base);
            if let Some(sub) = sub {
                let s = node_to_unicode(sub);
                if let Some(u) = to_unicode_sub(&s) {
                    out.push_str(&u);
                } else {
                    out.push_str(&format!("_{s}"));
                }
            }
            if let Some(sup) = sup {
                let s = node_to_unicode(sup);
                if let Some(u) = to_unicode_sup(&s) {
                    out.push_str(&u);
                } else {
                    out.push_str(&format!("^{s}"));
                }
            }
            out
        }
        MathNode::Sqrt { index, body } => {
            let b = node_to_unicode(body);
            match index {
                Some(idx) => {
                    let i = node_to_unicode(idx);
                    let sup = to_unicode_sup(&i).unwrap_or(i);
                    format!("{sup}√({b})")
                }
                None => format!("√({b})"),
            }
        }
        MathNode::BigOp {
            symbol,
            lower,
            upper,
        } => {
            let mut out = symbol.clone();
            if let Some(lo) = lower {
                out.push_str(&format!("_{{{}}}", node_to_unicode(lo)));
            }
            if let Some(hi) = upper {
                out.push_str(&format!("^{{{}}}", node_to_unicode(hi)));
            }
            out
        }
        MathNode::Matrix { left, right, rows } => {
            let body = rows
                .iter()
                .map(|r| r.iter().map(node_to_unicode).collect::<Vec<_>>().join(", "))
                .collect::<Vec<_>>()
                .join("; ");
            format!("{left}{body}{right}")
        }
        MathNode::Delim { left, right, body } => {
            format!("{left}{}{right}", node_to_unicode(body))
        }
    }
}

fn to_unicode_sup(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' | '−' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            'k' => 'ᵏ',
            'x' => 'ˣ',
            'T' => 'ᵀ',
            '*' => '⁎',
            ' ' => continue,
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

fn to_unicode_sub(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        let mapped = match ch {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' | '−' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'h' => 'ₕ',
            'i' => 'ᵢ',
            'j' => 'ⱼ',
            'k' => 'ₖ',
            'l' => 'ₗ',
            'm' => 'ₘ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'p' => 'ₚ',
            'r' => 'ᵣ',
            's' => 'ₛ',
            't' => 'ₜ',
            'u' => 'ᵤ',
            'v' => 'ᵥ',
            'x' => 'ₓ',
            ' ' => continue,
            _ => return None,
        };
        out.push(mapped);
    }
    Some(out)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.trim(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.next_char();
            } else {
                break;
            }
        }
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.src[self.pos..].starts_with(prefix)
    }

    fn consume_str(&mut self, prefix: &str) -> bool {
        if self.starts_with(prefix) {
            self.pos += prefix.len();
            true
        } else {
            false
        }
    }

    fn parse_sequence(&mut self, stop: Option<&str>) -> Vec<MathNode> {
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.pos >= self.src.len() {
                break;
            }
            if let Some(s) = stop {
                if self.starts_with(s) {
                    break;
                }
            }
            if matches!(self.peek(), Some('}')) && stop.is_none() {
                break;
            }
            if let Some(atom) = self.parse_atom_with_scripts() {
                out.push(atom);
            } else {
                break;
            }
        }
        out
    }

    fn parse_atom_with_scripts(&mut self) -> Option<MathNode> {
        let base = self.parse_atom()?;
        let mut sup: Option<Box<MathNode>> = None;
        let mut sub: Option<Box<MathNode>> = None;

        loop {
            self.skip_ws();
            match self.peek() {
                Some('^') => {
                    self.next_char();
                    if let Some(arg) = self.parse_script_arg() {
                        sup = Some(Box::new(arg));
                    }
                }
                Some('_') => {
                    self.next_char();
                    if let Some(arg) = self.parse_script_arg() {
                        sub = Some(Box::new(arg));
                    }
                }
                _ => break,
            }
        }

        if sup.is_none() && sub.is_none() {
            return Some(base);
        }

        if let MathNode::BigOp {
            symbol,
            lower,
            upper,
        } = base
        {
            return Some(MathNode::BigOp {
                symbol,
                lower: sub.or(lower),
                upper: sup.or(upper),
            });
        }

        Some(MathNode::SupSub {
            base: Box::new(base),
            sup,
            sub,
        })
    }

    fn parse_script_arg(&mut self) -> Option<MathNode> {
        self.skip_ws();
        if self.peek() == Some('{') {
            self.parse_braced_group()
        } else {
            self.parse_atom()
        }
    }

    fn parse_braced_group(&mut self) -> Option<MathNode> {
        self.skip_ws();
        if self.peek() != Some('{') {
            return self.parse_atom();
        }
        self.next_char(); // '{'
        let nodes = self.parse_sequence(Some("}"));
        if self.peek() == Some('}') {
            self.next_char();
        }
        Some(collapse_row(nodes))
    }

    fn parse_raw_braced(&mut self) -> String {
        self.skip_ws();
        if self.peek() != Some('{') {
            return self.next_char().map(|c| c.to_string()).unwrap_or_default();
        }
        self.next_char();
        let start = self.pos;
        let mut depth = 1usize;
        while let Some(c) = self.next_char() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return self.src[start..self.pos - 1].to_string();
                    }
                }
                _ => {}
            }
        }
        self.src[start..].to_string()
    }

    fn parse_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let ch = self.peek()?;
        match ch {
            '{' => self.parse_braced_group(),
            '\\' => self.parse_command(),
            '0'..='9' => {
                let start = self.pos;
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() || c == '.' {
                        self.next_char();
                    } else {
                        break;
                    }
                }
                Some(MathNode::Number(self.src[start..self.pos].to_string()))
            }
            'a'..='z' | 'A'..='Z' => {
                self.next_char();
                Some(MathNode::Identifier(ch.to_string()))
            }
            '-' => {
                self.next_char();
                Some(MathNode::Operator("−".to_string()))
            }
            '+' | '=' | '<' | '>' | ',' | ';' | ':' | '|' | '!' | '/' | '*' => {
                self.next_char();
                Some(MathNode::Operator(ch.to_string()))
            }
            '(' | ')' | '[' | ']' => {
                self.next_char();
                Some(MathNode::Text(ch.to_string()))
            }
            _ => {
                self.next_char();
                Some(MathNode::Text(ch.to_string()))
            }
        }
    }

    fn parse_command(&mut self) -> Option<MathNode> {
        self.next_char(); // '\\'
        let next = self.peek()?;
        if !next.is_ascii_alphabetic() {
            self.next_char();
            let sym = match next {
                ',' | ';' | ':' | ' ' => " ".to_string(),
                '{' => "{".to_string(),
                '}' => "}".to_string(),
                '|' => "‖".to_string(),
                '\\' => " ".to_string(),
                other => other.to_string(),
            };
            return Some(MathNode::Text(sym));
        }

        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                self.next_char();
            } else {
                break;
            }
        }
        let cmd = &self.src[start..self.pos];

        match cmd {
            "frac" | "dfrac" | "tfrac" => {
                let num = self
                    .parse_braced_group()
                    .unwrap_or(MathNode::Text(String::new()));
                let den = self
                    .parse_braced_group()
                    .unwrap_or(MathNode::Text(String::new()));
                Some(MathNode::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                })
            }
            "sqrt" => {
                self.skip_ws();
                let index = if self.peek() == Some('[') {
                    self.next_char();
                    let nodes = self.parse_sequence(Some("]"));
                    if self.peek() == Some(']') {
                        self.next_char();
                    }
                    Some(Box::new(collapse_row(nodes)))
                } else {
                    None
                };
                let body = self
                    .parse_braced_group()
                    .unwrap_or(MathNode::Text(String::new()));
                Some(MathNode::Sqrt {
                    index,
                    body: Box::new(body),
                })
            }
            "text" | "textrm" | "mathrm" | "operatorname" | "mathbf" | "textbf" => {
                let raw = self.parse_raw_braced();
                Some(MathNode::Text(raw))
            }
            "mathbb" => {
                let raw = self.parse_raw_braced();
                let mapped: String = raw.chars().map(blackboard_char).collect();
                Some(MathNode::Identifier(mapped))
            }
            "mathcal" => {
                let raw = self.parse_raw_braced();
                let mapped: String = raw.chars().map(calligraphic_char).collect();
                Some(MathNode::Identifier(mapped))
            }
            "left" => {
                let left = self.parse_delim_token();
                let body = self.parse_sequence(Some("\\right"));
                let right = if self.consume_str("\\right") {
                    self.parse_delim_token()
                } else {
                    String::new()
                };
                Some(MathNode::Delim {
                    left,
                    right,
                    body: Box::new(collapse_row(body)),
                })
            }
            "begin" => {
                let env = self.parse_raw_braced();
                self.parse_matrix_env(&env)
            }
            "sum" => Some(MathNode::BigOp {
                symbol: "∑".into(),
                lower: None,
                upper: None,
            }),
            "prod" => Some(MathNode::BigOp {
                symbol: "∏".into(),
                lower: None,
                upper: None,
            }),
            "int" => Some(MathNode::BigOp {
                symbol: "∫".into(),
                lower: None,
                upper: None,
            }),
            "iint" => Some(MathNode::BigOp {
                symbol: "∬".into(),
                lower: None,
                upper: None,
            }),
            "oint" => Some(MathNode::BigOp {
                symbol: "∮".into(),
                lower: None,
                upper: None,
            }),
            "lim" => Some(MathNode::BigOp {
                symbol: "lim".into(),
                lower: None,
                upper: None,
            }),
            "min" | "max" | "arg" | "log" | "ln" | "exp" | "sin" | "cos" | "tan" | "det"
            | "gcd" | "mod" | "Pr" => Some(MathNode::Text(cmd.to_string())),
            "quad" => Some(MathNode::Text("  ".into())),
            "qquad" => Some(MathNode::Text("    ".into())),
            "hat" => {
                let arg = self.parse_raw_braced();
                Some(MathNode::Identifier(format!("{arg}\u{0302}")))
            }
            "bar" | "overline" => {
                let arg = self.parse_raw_braced();
                Some(MathNode::Identifier(format!("{arg}\u{0304}")))
            }
            "vec" => {
                let arg = self.parse_raw_braced();
                Some(MathNode::Identifier(format!("{arg}\u{20D7}")))
            }
            other => {
                if let Some((sym, is_op)) = lookup_latex_symbol(other) {
                    if is_op {
                        Some(MathNode::Operator(sym.to_string()))
                    } else {
                        Some(MathNode::Identifier(sym.to_string()))
                    }
                } else {
                    Some(MathNode::Text(other.to_string()))
                }
            }
        }
    }

    fn parse_delim_token(&mut self) -> String {
        self.skip_ws();
        if self.peek() == Some('\\') {
            self.next_char();
            if self.peek() == Some('{') {
                self.next_char();
                return "{".into();
            }
            if self.peek() == Some('}') {
                self.next_char();
                return "}".into();
            }
            if self.peek() == Some('|') {
                self.next_char();
                return "‖".into();
            }
            let start = self.pos;
            while let Some(c) = self.peek() {
                if c.is_ascii_alphabetic() {
                    self.next_char();
                } else {
                    break;
                }
            }
            match &self.src[start..self.pos] {
                "langle" => "⟨".into(),
                "rangle" => "⟩".into(),
                "lfloor" => "⌊".into(),
                "rfloor" => "⌋".into(),
                "lceil" => "⌈".into(),
                "rceil" => "⌉".into(),
                other => other.to_string(),
            }
        } else {
            match self.next_char() {
                Some('.') | None => String::new(),
                Some(c) => c.to_string(),
            }
        }
    }

    fn parse_matrix_env(&mut self, env: &str) -> Option<MathNode> {
        let end_tag = format!("\\end{{{env}}}");
        let end_idx = self.src[self.pos..]
            .find(&end_tag)
            .map(|rel| self.pos + rel)
            .unwrap_or(self.src.len());
        let body = self.src[self.pos..end_idx].trim();
        self.pos = (end_idx + end_tag.len()).min(self.src.len());

        let (left, right) = match env {
            "pmatrix" => ("(".into(), ")".into()),
            "bmatrix" => ("[".into(), "]".into()),
            "Bmatrix" => ("{".into(), "}".into()),
            "vmatrix" => ("|".into(), "|".into()),
            "Vmatrix" => ("‖".into(), "‖".into()),
            "cases" => ("{".into(), "".into()),
            _ => ("(".into(), ")".into()),
        };

        let rows: Vec<Vec<MathNode>> = body
            .split("\\\\")
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(|row| row.split('&').map(|cell| parse_math(cell.trim())).collect())
            .collect();

        Some(MathNode::Matrix { left, right, rows })
    }
}

fn blackboard_char(c: char) -> char {
    match c {
        'R' => 'ℝ',
        'N' => 'ℕ',
        'Z' => 'ℤ',
        'Q' => 'ℚ',
        'C' => 'ℂ',
        'E' => '𝔼',
        'P' => 'ℙ',
        'F' => '𝔽',
        other => other,
    }
}

fn calligraphic_char(c: char) -> char {
    match c {
        'O' => '𝒪',
        'L' => 'ℒ',
        'F' => 'ℱ',
        'N' => '𝒩',
        'P' => '𝒫',
        'S' => '𝒮',
        'T' => '𝒯',
        other => other,
    }
}

fn lookup_latex_symbol(cmd: &str) -> Option<(&'static str, bool)> {
    Some(match cmd {
        // Greek lowercase
        "alpha" => ("α", false),
        "beta" => ("β", false),
        "gamma" => ("γ", false),
        "delta" => ("δ", false),
        "epsilon" | "varepsilon" => ("ε", false),
        "zeta" => ("ζ", false),
        "eta" => ("η", false),
        "theta" | "vartheta" => ("θ", false),
        "iota" => ("ι", false),
        "kappa" => ("κ", false),
        "lambda" => ("λ", false),
        "mu" => ("μ", false),
        "nu" => ("ν", false),
        "xi" => ("ξ", false),
        "pi" => ("π", false),
        "rho" => ("ρ", false),
        "sigma" => ("σ", false),
        "tau" => ("τ", false),
        "upsilon" => ("υ", false),
        "phi" | "varphi" => ("φ", false),
        "chi" => ("χ", false),
        "psi" => ("ψ", false),
        "omega" => ("ω", false),
        // Greek uppercase
        "Gamma" => ("Γ", false),
        "Delta" => ("Δ", false),
        "Theta" => ("Θ", false),
        "Lambda" => ("Λ", false),
        "Xi" => ("Ξ", false),
        "Pi" => ("Π", false),
        "Sigma" => ("Σ", false),
        "Phi" => ("Φ", false),
        "Psi" => ("Ψ", false),
        "Omega" => ("Ω", false),
        // Relations & operators
        "leq" | "le" => ("≤", true),
        "geq" | "ge" => ("≥", true),
        "neq" | "ne" => ("≠", true),
        "approx" => ("≈", true),
        "equiv" => ("≡", true),
        "sim" => ("∼", true),
        "propto" => ("∝", true),
        "in" => ("∈", true),
        "notin" => ("∉", true),
        "subset" => ("⊂", true),
        "subseteq" => ("⊆", true),
        "supset" => ("⊃", true),
        "supseteq" => ("⊇", true),
        "cup" => ("∪", true),
        "cap" => ("∩", true),
        "emptyset" | "varnothing" => ("∅", false),
        "forall" => ("∀", false),
        "exists" => ("∃", false),
        "neg" | "lnot" => ("¬", false),
        "land" | "wedge" => ("∧", true),
        "lor" | "vee" => ("∨", true),
        "to" | "rightarrow" => ("→", true),
        "leftarrow" => ("←", true),
        "Rightarrow" | "implies" => ("⇒", true),
        "Leftarrow" => ("⇐", true),
        "leftrightarrow" => ("↔", true),
        "Leftrightarrow" | "iff" => ("⇔", true),
        "mapsto" => ("↦", true),
        "leadsto" => ("⇝", true),
        "times" => ("×", true),
        "cdot" => ("·", true),
        "div" => ("÷", true),
        "pm" => ("±", true),
        "mp" => ("∓", true),
        "oplus" => ("⊕", true),
        "otimes" => ("⊗", true),
        "circ" => ("∘", true),
        "infty" => ("∞", false),
        "partial" => ("∂", false),
        "nabla" => ("∇", false),
        "dots" | "ldots" => ("…", false),
        "cdots" => ("⋯", false),
        "angle" => ("∠", false),
        "perp" => ("⊥", true),
        "parallel" => ("∥", true),
        "lfloor" => ("⌊", false),
        "rfloor" => ("⌋", false),
        "lceil" => ("⌈", false),
        "rceil" => ("⌉", false),
        "langle" => ("⟨", false),
        "rangle" => ("⟩", false),
        "ell" => ("ℓ", false),
        "hbar" => ("ℏ", false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fraction_and_scripts() {
        let ast = parse_math(r"\frac{x^2 + 1}{n_i}");
        assert!(matches!(ast, MathNode::Frac { .. }));
    }

    #[test]
    fn parses_big_op_and_matrix() {
        let sum = parse_math(r"\sum_{i=1}^{n} i^2");
        assert!(matches!(sum, MathNode::Row(_)));

        let mat = parse_math(r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}");
        match mat {
            MathNode::Matrix { left, right, rows } => {
                assert_eq!(left, "[");
                assert_eq!(right, "]");
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
            }
            other => panic!("expected Matrix, got {other:?}"),
        }
    }

    #[test]
    fn renders_inline_unicode_math() {
        let out = render_inline_math(r"x^2 + \alpha_i \leq \mathbb{R}");
        assert!(out.contains("x²"));
        assert!(out.contains("αᵢ"));
        assert!(out.contains("≤"));
        assert!(out.contains("ℝ"));
    }
}
