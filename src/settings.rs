//! Changes single values inside a game's settings file and leaves every other byte alone:
//! same encoding, same line endings, same order.
use std::{fs, io, path::{Path, PathBuf}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Valve, Ini, Colon }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Valve => "Valve", Kind::Ini => "Ini", Kind::Colon => "Colon" } }
    pub fn from(s: &str) -> Kind { match s { "Ini" => Kind::Ini, "Colon" => Kind::Colon, _ => Kind::Valve } }
}

#[derive(Clone, Copy)]
enum Enc { Utf8 { bom: bool }, Utf16, Bytes }

pub struct Settings { pub file: PathBuf, kind: Kind, enc: Enc, lines: Vec<String>, pub changed: bool }

/// Which sections of an Unreal settings file hold video settings.
pub fn video_section(s: &str) -> bool {
    let l = s.to_lowercase();
    l == "scalabilitygroups" || l.ends_with("gameusersettings") && !l.contains("audio")
}

impl Settings {
    pub fn open(file: &Path, kind: Kind) -> io::Result<Settings> {
        let b = fs::read(file)?;
        let (enc, text) = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { (Enc::Utf8 { bom: true }, String::from_utf8_lossy(&b[3..]).into_owned()) }
        else if b.starts_with(&[0xFF, 0xFE]) {
            let w: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            (Enc::Utf16, String::from_utf16_lossy(&w))
        } else {
            match String::from_utf8(b) {
                Ok(s) => (Enc::Utf8 { bom: false }, s),
                // Every byte becomes the character with its number, so odd files still come back unchanged.
                Err(e) => (Enc::Bytes, e.into_bytes().iter().map(|&x| x as char).collect()),
            }
        };
        Ok(Settings { file: file.into(), kind, enc, lines: text.split_inclusive('\n').map(String::from).collect(), changed: false })
    }

    /// Where the value sits in a line, if the line is about this key.
    fn find(&self, line: &str, key: &str) -> Option<(usize, usize)> {
        let body = line.trim_end_matches(['\r', '\n']);
        match self.kind {
            Kind::Valve => {
                let start = body.find('"')?;
                if !body[..start].trim().is_empty() { return None; }
                let end = start + 1 + body[start + 1..].find('"')?;
                if !body[start + 1..end].eq_ignore_ascii_case(key) { return None; }
                let v = end + 1 + body[end + 1..].find('"')? + 1;
                if !body[end + 1..v - 1].trim().is_empty() { return None; }
                Some((v, v + body[v..].find('"')?))
            }
            Kind::Colon => body.strip_prefix(key)?.starts_with(':').then_some((key.len() + 1, body.len())),
            Kind::Ini => {
                let eq = body.find('=')?;
                if !body[..eq].trim().eq_ignore_ascii_case(key) { return None; }
                let v = &body[eq + 1..];
                let s = eq + 1 + (v.len() - v.trim_start().len());
                Some((s, s + body[s..].trim_end().len()))
            }
        }
    }

    fn hits(&self, video_only: bool, key: &str) -> Vec<(usize, usize, usize)> {
        let mut at = String::new();
        let mut out = vec![];
        for (i, l) in self.lines.iter().enumerate() {
            if self.kind == Kind::Ini {
                let t = l.trim();
                if t.starts_with('[') && t.ends_with(']') { at = t[1..t.len() - 1].into(); continue; }
                if video_only && !video_section(&at) { continue; }
            }
            if let Some((a, b)) = self.find(l, key) { out.push((i, a, b)); }
        }
        out
    }

    /// Every copy of a setting, in file order. Games do store some twice.
    pub fn all(&self, video_only: bool, key: &str) -> Vec<String> { self.hits(video_only, key).iter().map(|&(i, a, b)| self.lines[i][a..b].to_string()).collect() }
    pub fn get(&self, video_only: bool, key: &str, copy: usize) -> Option<String> { self.all(video_only, key).into_iter().nth(copy) }

    /// Only ever changes a setting the game already wrote. Never adds one.
    pub fn set(&mut self, video_only: bool, key: &str, value: &str, copy: usize) -> bool {
        let Some(&(i, a, b)) = self.hits(video_only, key).get(copy) else { return false };
        if &self.lines[i][a..b] != value { self.lines[i].replace_range(a..b, value); self.changed = true; }
        true
    }

    pub fn save(&mut self) -> io::Result<()> {
        let text = self.lines.concat();
        let bytes = match self.enc {
            Enc::Utf8 { bom } => { let mut v = if bom { vec![0xEF, 0xBB, 0xBF] } else { vec![] }; v.extend(text.as_bytes()); v }
            Enc::Utf16 => { let mut v = vec![0xFF, 0xFE]; for w in text.encode_utf16() { v.extend(w.to_le_bytes()); } v }
            Enc::Bytes => text.chars().map(|c| c as u32 as u8).collect(),
        };
        let mut tmp = self.file.clone().into_os_string();
        tmp.push(".sidewall");
        if let Err(e) = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, &self.file)) { let _ = fs::remove_file(&tmp); return Err(e); }
        self.changed = false;
        Ok(())
    }
}
