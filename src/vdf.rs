//! Reader for Valve's text KeyValues format (.acf / .vdf).
use std::collections::HashMap;

#[derive(Default, Debug)]
pub struct Vdf { pub value: Option<String>, pub kids: HashMap<String, Vdf> }

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> { self.kids.get(&key.to_lowercase()) }
    pub fn str(&self, key: &str) -> Option<&str> { self.get(key)?.value.as_deref() }
    pub fn num(&self, key: &str) -> i64 { self.str(key).and_then(|s| s.trim().parse().ok()).unwrap_or(0) }
    pub fn path(&self, keys: &[&str]) -> Option<&Vdf> { keys.iter().try_fold(self, |at, k| at.get(k)) }

    pub fn parse(text: &str) -> Vdf {
        let c: Vec<char> = text.chars().collect();
        let mut i = 0;
        block(&c, &mut i, 0)
    }
}

fn block(c: &[char], i: &mut usize, depth: usize) -> Vdf {
    let mut out = Vdf::default();
    let mut key: Option<String> = None;
    while *i < c.len() {
        match c[*i] {
            ch if ch.is_whitespace() || ch == '\u{feff}' => *i += 1,
            '/' if c.get(*i + 1) == Some(&'/') => while *i < c.len() && c[*i] != '\n' { *i += 1 },
            '[' => { while *i < c.len() && c[*i] != ']' && c[*i] != '\n' { *i += 1 } *i += 1 } // [$WIN32]
            '{' => {
                *i += 1;
                if depth > 60 { return out; }
                let kid = block(c, i, depth + 1);
                if let Some(k) = key.take() { out.kids.insert(k.to_lowercase(), kid); }
            }
            '}' => { *i += 1; if depth > 0 { return out; } }
            _ => {
                let t = token(c, i);
                match key.take() {
                    None => key = Some(t),
                    Some(k) => { out.kids.insert(k.to_lowercase(), Vdf { value: Some(t), ..Default::default() }); }
                }
            }
        }
    }
    out
}

fn token(c: &[char], i: &mut usize) -> String {
    let mut s = String::new();
    if c[*i] == '"' {
        *i += 1;
        while *i < c.len() && c[*i] != '"' {
            if c[*i] == '\\' {
                match c.get(*i + 1) {
                    Some(n @ ('\\' | '"')) => { s.push(*n); *i += 2; continue }
                    Some('n') => { s.push('\n'); *i += 2; continue }
                    Some('t') => { s.push('\t'); *i += 2; continue }
                    _ => {}
                }
            }
            s.push(c[*i]);
            *i += 1;
        }
        *i += 1;
    } else {
        while *i < c.len() && !c[*i].is_whitespace() && !matches!(c[*i], '{' | '}' | '"') { s.push(c[*i]); *i += 1; }
        if s.is_empty() { *i += 1; }
    }
    s
}
