//! Research Board: a built-in screen with the competitor flows by stage, the
//! pros and cons notes, and the recommended flow. The board is data: the
//! bundled `research_board.json`, or a `data.json` in the research-board
//! folder of the user's Documents when one is there. No network, no
//! dependencies: a small JSON reader, a PNG writer, a link opener.

use std::path::PathBuf;

/// The board holds this many stages, competitors and link slots. A data file
/// with more is cut to fit, one with fewer is padded with empty cells.
pub const STAGES: usize = 5;
pub const COMPETITORS: usize = 5;
pub const LINK_SLOTS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Json::Str(s) => s.clone(),
            Json::Num(n) => n.to_string(),
            Json::Bool(b) => b.to_string(),
            _ => String::new(),
        }
    }
    pub fn items(&self) -> &[Json] {
        match self {
            Json::Arr(v) => v,
            _ => &[],
        }
    }
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn expect(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", c as char, self.i))
        }
    }
    fn lit(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.s[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(value)
        } else {
            Err(format!("unexpected text at byte {}", self.i))
        }
    }
    fn value(&mut self) -> Result<Json, String> {
        self.ws();
        match self.peek() {
            None => Err("unexpected end of file".to_string()),
            Some(b'{') => {
                self.i += 1;
                let mut out = Vec::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.i += 1;
                    return Ok(Json::Obj(out));
                }
                loop {
                    let key = self.string()?;
                    self.expect(b':')?;
                    let val = self.value()?;
                    out.push((key, val));
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(format!("bad object at byte {}", self.i)),
                    }
                }
                Ok(Json::Obj(out))
            }
            Some(b'[') => {
                self.i += 1;
                let mut out = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.i += 1;
                    return Ok(Json::Arr(out));
                }
                loop {
                    out.push(self.value()?);
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(format!("bad list at byte {}", self.i)),
                    }
                }
                Ok(Json::Arr(out))
            }
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.lit("true", Json::Bool(true)),
            Some(b'f') => self.lit("false", Json::Bool(false)),
            Some(b'n') => self.lit("null", Json::Null),
            Some(_) => {
                let start = self.i;
                while self.i < self.s.len() && matches!(self.s[self.i], b'+' | b'-' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let t = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                t.parse::<f64>().map(Json::Num).map_err(|_| format!("bad value at byte {start}"))
            }
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let h = self.s.get(self.i..self.i + 4).ok_or_else(|| "short \\u escape".to_string())?;
        let t = std::str::from_utf8(h).map_err(|_| "bad \\u escape".to_string())?;
        self.i += 4;
        u32::from_str_radix(t, 16).map_err(|_| "bad \\u escape".to_string())
    }
    fn string(&mut self) -> Result<String, String> {
        self.ws();
        if self.peek() != Some(b'"') {
            return Err(format!("expected a string at byte {}", self.i));
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.s.get(self.i).ok_or_else(|| "unterminated string".to_string())?;
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or_else(|| "bad escape".to_string())?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'/' => out.push(b'/'),
                        b'\\' => out.push(b'\\'),
                        b'"' => out.push(b'"'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let mut cp = hi;
                            if (0xD800..0xDC00).contains(&hi)
                                && self.s.get(self.i) == Some(&b'\\')
                                && self.s.get(self.i + 1) == Some(&b'u')
                            {
                                self.i += 2;
                                let lo = self.hex4()?;
                                cp = 0x10000 + ((hi - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
                            let mut b = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut b).as_bytes());
                        }
                        _ => return Err("bad escape".to_string()),
                    }
                }
                _ => out.push(c),
            }
        }
        String::from_utf8(out).map_err(|_| "invalid text".to_string())
    }
}

pub fn parse_json(text: &str) -> Result<Json, String> {
    let mut r = Reader { s: text.as_bytes(), i: 0 };
    let v = r.value()?;
    r.ws();
    if r.i != r.s.len() {
        return Err(format!("extra text at byte {}", r.i));
    }
    Ok(v)
}

/// The board as flat lists of text, the shape the window takes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    /// title, scope, why (one line each, joined), note
    pub head: Vec<String>,
    pub stages: Vec<String>,
    /// name, kind per competitor
    pub rows: Vec<String>,
    /// competitor by stage
    pub cells: Vec<String>,
    /// name, pros, cons per competitor
    pub notes: Vec<String>,
    pub link_labels: Vec<String>,
    pub link_urls: Vec<String>,
    /// title, text per recommended step
    pub rec: Vec<String>,
}

fn fit(mut v: Vec<String>, n: usize) -> Vec<String> {
    v.truncate(n);
    while v.len() < n {
        v.push(String::new());
    }
    v
}

pub fn flatten(text: &str) -> Result<Flat, String> {
    let root = parse_json(text)?;
    let field = |k: &str| root.get(k).map(|j| j.text()).unwrap_or_default();
    let stages: Vec<String> = root.get("stages").map(|s| s.items().iter().map(|j| j.text()).collect()).unwrap_or_default();
    if stages.is_empty() {
        return Err("the file has no stages".to_string());
    }
    let comps: Vec<&Json> = root.get("competitors").map(|c| c.items().iter().collect()).unwrap_or_default();
    if comps.is_empty() {
        return Err("the file has no competitors".to_string());
    }
    let mut flat = Flat::default();
    let stages = fit(stages, STAGES);
    for c in comps.iter().take(COMPETITORS) {
        flat.rows.push(c.get("name").map(|j| j.text()).unwrap_or_default());
        flat.rows.push(c.get("kind").map(|j| j.text()).unwrap_or_default());
        for s in &stages {
            let cell = c.get("flow").and_then(|f| f.get(s)).map(|j| j.text()).unwrap_or_default();
            flat.cells.push(cell);
        }
        let list = |k: &str, mark: &str| -> String {
            c.get(k)
                .map(|p| p.items().iter().map(|j| format!("{mark} {}", j.text())).collect::<Vec<_>>().join("\n"))
                .unwrap_or_default()
        };
        flat.notes.push(c.get("name").map(|j| j.text()).unwrap_or_default());
        flat.notes.push(list("pros", "+"));
        flat.notes.push(list("cons", "-"));
        let links: Vec<&Json> = c.get("links").map(|l| l.items().iter().collect()).unwrap_or_default();
        for slot in 0..LINK_SLOTS {
            match links.get(slot) {
                Some(l) => {
                    let pair = l.items();
                    flat.link_labels.push(pair.first().map(|j| j.text()).unwrap_or_default());
                    flat.link_urls.push(pair.get(1).map(|j| j.text()).unwrap_or_default());
                }
                None => {
                    flat.link_labels.push(String::new());
                    flat.link_urls.push(String::new());
                }
            }
        }
    }
    flat.rows = fit(flat.rows, COMPETITORS * 2);
    flat.cells = fit(flat.cells, COMPETITORS * STAGES);
    flat.notes = fit(flat.notes, COMPETITORS * 3);
    flat.link_labels = fit(flat.link_labels, COMPETITORS * LINK_SLOTS);
    flat.link_urls = fit(flat.link_urls, COMPETITORS * LINK_SLOTS);
    flat.stages = stages;
    let rec = root.get("recommended");
    let mut steps = Vec::new();
    if let Some(r) = rec {
        for (i, step) in r.get("flow").map(|f| f.items()).unwrap_or(&[]).iter().take(STAGES).enumerate() {
            let pair = step.items();
            let name = pair.first().map(|j| j.text()).unwrap_or_default();
            steps.push(format!("{}. {}", i + 1, name));
            steps.push(pair.get(1).map(|j| j.text()).unwrap_or_default());
        }
    }
    flat.rec = fit(steps, STAGES * 2);
    let why = rec
        .and_then(|r| r.get("why"))
        .map(|w| w.items().iter().map(|j| format!("- {}", j.text())).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    let note = rec.and_then(|r| r.get("note")).map(|j| j.text()).unwrap_or_default();
    flat.head = vec![field("title"), field("scope"), why, note];
    Ok(flat)
}

pub const BUNDLED: &str = include_str!("research_board.json");

/// Where the board's own files live: Documents, in a folder of its own.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    home.join("Documents").join("Elmohamdy Studio").join("research-board")
}

/// The board to show and a line saying where it came from.
pub fn load() -> (Flat, String) {
    let user = folder().join("data.json");
    let mut note = String::from("Showing the built-in board. Put a data.json in the research-board folder to replace it.");
    if user.is_file() {
        match std::fs::read_to_string(&user).map_err(|e| e.to_string()).and_then(|t| flatten(&t)) {
            Ok(flat) => return (flat, format!("Showing {}", user.display())),
            Err(e) => note = format!("Could not read {} ({e}). Showing the built-in board.", user.display()),
        }
    }
    match flatten(BUNDLED) {
        Ok(flat) => (flat, note),
        Err(e) => (Flat::default(), format!("The built-in board is damaged: {e}")),
    }
}

/// Only web pages open from the board.
pub fn link_ok(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(char::is_whitespace)
}

pub fn open_link(url: &str) -> Result<(), String> {
    if !link_ok(url) {
        return Err("the link is not a web address".to_string());
    }
    opener::open_browser(url).map_err(|e| e.to_string())
}

/// The part of a window snapshot the board covers: the dialog is centred and
/// at most `sw` by `sh` logical pixels, less a margin from the window's edge.
pub fn crop_rect(w: usize, h: usize, scale: f32, sw: f32, sh: f32) -> (usize, usize, usize, usize) {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let lw = w as f32 / scale;
    let lh = h as f32 / scale;
    let cw = sw.min(lw - 24.0).max(1.0);
    let ch = sh.min(lh - 24.0).max(1.0);
    let x = ((lw - cw) / 2.0 * scale).round().max(0.0) as usize;
    let y = ((lh - ch) / 2.0 * scale).round().max(0.0) as usize;
    let cwp = ((cw * scale).round() as usize).min(w.saturating_sub(x)).max(1);
    let chp = ((ch * scale).round() as usize).min(h.saturating_sub(y)).max(1);
    (x, y, cwp, chp)
}

pub fn crop_rgba(src: &[u8], w: usize, x: usize, y: usize, cw: usize, ch: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(cw * ch * 4);
    for row in y..y + ch {
        let start = (row * w + x) * 4;
        out.extend_from_slice(&src[start..start + cw * 4]);
    }
    out
}

fn crc_update(mut c: u32, data: &[u8]) -> u32 {
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    c
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = !crc_update(crc_update(0xFFFF_FFFF, kind), data);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// A PNG of RGBA pixels, written without compression: larger, always valid.
pub fn encode_png(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgba[row * w * 4..(row + 1) * w * 4]);
    }
    let mut z = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    if blocks.peek().is_none() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(block) = blocks.next() {
        z.push(if blocks.peek().is_none() { 1 } else { 0 });
        z.extend_from_slice(&(block.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        z.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// Save the board picture in the research-board folder.
pub fn save_png(rgba: &[u8], w: usize, h: usize) -> Result<PathBuf, String> {
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("research-board.png");
    std::fs::write(&path, encode_png(rgba, w, h)).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_board_is_full() {
        let f = flatten(BUNDLED).unwrap();
        assert_eq!(f.stages.len(), STAGES);
        assert_eq!(f.cells.len(), 25);
        assert!(f.cells.iter().all(|c| !c.is_empty()), "every one of the 25 cells is filled");
        assert_eq!(f.rows.len(), 10);
        assert_eq!(f.rec.len(), 10);
        assert!(f.link_urls.iter().filter(|u| link_ok(u)).count() >= 15);
        assert!(f.head[2].contains("hidden .concat-working folder"));
    }

    #[test]
    fn json_escapes() {
        let j = parse_json(r#"{"a":"x\ny\u0041\ud83d\ude00","b":[1,true,null]}"#).unwrap();
        assert_eq!(j.get("a").unwrap().text(), "x\nyA\u{1F600}");
        assert!(parse_json("{\"a\":}").is_err());
    }

    #[test]
    fn links_are_web_only() {
        assert!(link_ok("https://www.capcut.com/help"));
        assert!(!link_ok("file:///C:/Windows/notepad.exe"));
        assert!(!link_ok("https://a b"));
    }

    #[test]
    fn png_is_valid() {
        let rgba: Vec<u8> = (0..4 * 3 * 2).map(|i| i as u8).collect();
        let png = encode_png(&rgba, 3, 2);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }

    #[test]
    fn crop_stays_inside() {
        let (x, y, w, h) = crop_rect(1400, 900, 1.0, 1280.0, 876.0);
        assert!(x + w <= 1400 && y + h <= 900);
        assert_eq!((w, h), (1280, 876));
        let (x, y, w, h) = crop_rect(2800, 1800, 2.0, 1280.0, 876.0);
        assert!(x + w <= 2800 && y + h <= 1800);
    }

    /// Writes the flat lists as Slint array literals when BOARD_DUMP names a file:
    /// the preview of the window is drawn from the very lists the program builds.
    #[test]
    fn dump_for_preview() {
        let Ok(path) = std::env::var("BOARD_DUMP") else { return };
        let f = flatten(BUNDLED).unwrap();
        let lit = |name: &str, v: &[String]| {
            let items: Vec<String> = v
                .iter()
                .map(|s| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")))
                .collect();
            format!("{name}: [{}];\n", items.join(", "))
        };
        let mut out = String::new();
        out += &lit("head", &f.head);
        out += &lit("stages", &f.stages);
        out += &lit("rows", &f.rows);
        out += &lit("cells", &f.cells);
        out += &lit("notes", &f.notes);
        out += &lit("link-labels", &f.link_labels);
        out += &lit("link-urls", &f.link_urls);
        out += &lit("rec", &f.rec);
        out += "status: \"Showing the built-in board.\";\n";
        std::fs::write(path, out).unwrap();
    }
}
