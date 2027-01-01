use super::*;

/// A KiCad S-expression: an atom or a list.
#[derive(Clone, Debug, PartialEq)]
pub enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

impl SExpr {
    pub(crate) fn items(&self) -> &[SExpr] {
        match self {
            SExpr::List(items) => items,
            SExpr::Atom(_) => &[],
        }
    }

    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn atom(&self, i: usize) -> Option<&str> {
        match self.items().get(i) {
            Some(SExpr::Atom(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn number(&self, i: usize) -> Option<f64> {
        self.atom(i).and_then(|s| s.parse().ok())
    }

    pub fn child(&self, name: &str) -> Option<&SExpr> {
        self.items().iter().find(|e| e.head() == Some(name))
    }

    pub fn children(&self, name: &str) -> Vec<&SExpr> {
        self.items()
            .iter()
            .filter(|e| e.head() == Some(name))
            .collect()
    }

    pub fn is_hidden(&self) -> bool {
        self.items()
            .iter()
            .any(|e| matches!(e, SExpr::Atom(a) if a == "hide"))
    }
}

/// How deep lists may go in lists. KiCad's own go about ten deep; past some
/// thousands, reading or dropping them would run out of stack.
const MAX_DEPTH: usize = 200;

/// Parse a KiCad file's text into one [`SExpr`] tree.
pub fn parse(text: &str) -> Result<SExpr> {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let value = parse_value(bytes, &mut i, 0)?;
    Ok(value)
}

pub(crate) fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

pub(crate) fn skip_space(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && is_space(bytes[*i]) {
        *i += 1;
    }
}

pub(crate) fn parse_value(bytes: &[u8], i: &mut usize, depth: usize) -> Result<SExpr> {
    skip_space(bytes, i);
    if *i >= bytes.len() {
        bail!("unexpected end of file");
    }
    match bytes[*i] {
        b'(' => {
            if depth >= MAX_DEPTH {
                bail!("lists go more than {MAX_DEPTH} deep");
            }
            *i += 1;
            let mut items = Vec::new();
            loop {
                skip_space(bytes, i);
                if *i >= bytes.len() {
                    bail!("unclosed list");
                }
                if bytes[*i] == b')' {
                    *i += 1;
                    break;
                }
                items.push(parse_value(bytes, i, depth + 1)?);
            }
            Ok(SExpr::List(items))
        }
        b')' => bail!("unexpected ')'"),
        b'"' => {
            *i += 1;
            // Bytes first, decoded once, so UTF-8 (µ, Ω) comes through whole.
            let mut s: Vec<u8> = Vec::new();
            while *i < bytes.len() {
                let c = bytes[*i];
                if c == b'\\' && *i + 1 < bytes.len() {
                    s.push(match bytes[*i + 1] {
                        b'n' => b'\n',
                        b't' => b'\t',
                        other => other,
                    });
                    *i += 2;
                    continue;
                }
                if c == b'"' {
                    *i += 1;
                    break;
                }
                s.push(c);
                *i += 1;
            }
            Ok(SExpr::Atom(String::from_utf8_lossy(&s).into_owned()))
        }
        _ => {
            let start = *i;
            while *i < bytes.len() {
                let c = bytes[*i];
                if is_space(c) || c == b'(' || c == b')' || c == b'"' {
                    break;
                }
                *i += 1;
            }
            Ok(SExpr::Atom(
                String::from_utf8_lossy(&bytes[start..*i]).into_owned(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: usize) -> String {
        format!("{}{}", "(".repeat(depth), ")".repeat(depth))
    }

    #[test]
    fn lists_too_deep_are_refused_not_a_crash() {
        assert!(parse(&nested(MAX_DEPTH)).is_ok());
        for depth in [MAX_DEPTH + 1, 200_000] {
            let error = parse(&nested(depth)).unwrap_err().to_string();
            assert!(error.contains("deep"), "{error}");
        }
    }
}
