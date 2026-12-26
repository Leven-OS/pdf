// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! Page text: simplification for search (no diacritics or case), matches and selection

use crate::most::{FoundMatch, Rectangle, Letter};
use std::collections::{BTreeMap, HashMap, VecDeque};
use unicode_normalization::char::{decompose_compatible, is_combining_mark};

pub const SPACE: u8 = 1;
pub const LINE_END: u8 = 2;

pub const MAX_MATCHES: usize = 20_000;
/// Cap on simplified text in memory, beyond it text is reread from the document
const TEXT_CAP: usize = 48 << 20;
const TEXT_PAGES: usize = 24;

/// Character without diacritics and case; ligatures are decomposed
fn base(z: char, mut ven: impl FnMut(char)) {
    decompose_compatible(z, |c| {
        if is_combining_mark(c) || c == '\u{ad}' {
            return;
        }
        for m in c.to_lowercase() {
            match m {
                'ł' => ven('l'),
                'đ' | 'ð' => ven('d'),
                'ø' => ven('o'),
                'ı' => ven('i'),
                'ß' => {
                    ven('s');
                    ven('s')
                }
                '’' | '‘' | 'ʼ' => ven('\''),
                '“' | '”' | '„' | '«' | '»' => ven('"'),
                '–' | '—' | '‐' | '‑' | '−' => ven('-'),
                // A lowercase letter may carry a mark again after decomposition (İ)
                m if is_combining_mark(m) => {}
                m => ven(m),
            }
        }
    })
}

pub fn simplify_query(query: &str) -> String {
    let mut ven = String::new();
    for word in query.split_whitespace() {
        if !ven.is_empty() {
            ven.push(' ')
        }
        word.chars().for_each(|z| base(z, |c| ven.push(c)))
    }
    ven
}

/// Simplified page text plus the original char index of each byte; split words are joined
fn simplify(text: &[Letter]) -> (String, Vec<u32>) {
    let (mut s, mut origin) = (String::with_capacity(text.len()), Vec::with_capacity(text.len()));
    for (i, p) in text.iter().enumerate() {
        let z = char::from_u32(p.code).unwrap_or('\u{fffd}');
        let hyphenation = p.za == LINE_END
            && matches!(z, '-' | '\u{2010}' | '\u{ad}')
            && i > 0
            && text[i - 1].za == 0
            && char::from_u32(text[i - 1].code).is_some_and(char::is_alphabetic)
            && text.get(i + 1).and_then(|n| char::from_u32(n.code)).is_some_and(char::is_lowercase);
        if hyphenation {
            continue;
        }
        let mut add = |c: char| {
            if c.is_whitespace() && (s.is_empty() || s.ends_with(' ')) {
                return;
            }
            s.push(if c.is_whitespace() { ' ' } else { c });
            origin.resize(s.len(), i as u32);
        };
        base(z, &mut add);
        if p.za != 0 {
            add(' ')
        }
    }
    (s, origin)
}

pub fn rectangles(text: &[Letter], od: usize, po: usize) -> Vec<Rectangle> {
    let mut ven: Vec<Rectangle> = Vec::new();
    let mut fresh = true;
    for p in &text[od.min(text.len())..po.min(text.len())] {
        let (x1, y1, x2, y2) = (p.x as f64, p.y as f64, (p.x + p.w) as f64, (p.y + p.h) as f64);
        match ven.last_mut() {
            Some(o) if !fresh => {
                let (px, py) = (o.x.min(x1), o.y.min(y1));
                *o = Rectangle { x: px, y: py, w: (o.x + o.w).max(x2) - px, h: (o.y + o.h).max(y2) - py };
            }
            _ => ven.push(Rectangle { x: x1, y: y1, w: x2 - x1, h: y2 - y1 }),
        }
        fresh = p.za == LINE_END;
    }
    ven
}

pub fn find(side: u32, text: &[Letter], query: &str) -> Vec<FoundMatch> {
    let wanted = simplify_query(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    let (s, origin) = simplify(text);
    s.match_indices(&wanted)
        .map(|(b, _)| {
            let (od, po) = (origin[b] as usize, origin[b + wanted.len() - 1] as usize + 1);
            FoundMatch { side, rectangles: rectangles(text, od, po) }
        })
        .collect()
}

pub fn bare_text(text: &[Letter], od: usize, po: usize) -> String {
    let po = po.min(text.len());
    let mut s = String::new();
    for (i, p) in text[od.min(po)..po].iter().enumerate() {
        s.push(char::from_u32(p.code).unwrap_or('\u{fffd}'));
        if od + i + 1 < po {
            match p.za {
                SPACE => s.push(' '),
                LINE_END => s.push('\n'),
                _ => {}
            }
        }
    }
    s
}

/// Simplified texts of read pages, so later searches can skip pages without a match
#[derive(Default)]
pub struct TextLookup {
    texts: HashMap<u32, String>,
    extent: usize,
}

impl TextLookup {
    pub fn insert(&mut self, side: u32, text: &[Letter]) {
        if self.texts.contains_key(&side) {
            return;
        }
        let s = simplify(text).0;
        if self.extent + s.len() <= TEXT_CAP {
            self.extent += s.len();
            self.texts.insert(side, s);
        }
    }
    /// Can the page contain the query? Unread pages count as yes
    pub fn maybe(&self, side: u32, query: &str) -> bool {
        self.texts.get(&side).is_none_or(|t| t.contains(&simplify_query(query)))
    }
}

#[derive(Default)]
pub struct Searching {
    matches: BTreeMap<u32, Vec<Vec<Rectangle>>>,
    total: usize,
    current: Option<(u32, usize)>,
}

impl Searching {
    pub fn clean(&mut self) {
        *self = Searching::default()
    }
    pub fn add(&mut self, newer: Vec<FoundMatch>) -> bool {
        let mut first = false;
        for n in newer {
            if self.total >= MAX_MATCHES {
                break;
            }
            self.matches.entry(n.side).or_default().push(n.rectangles);
            self.total += 1;
            if self.current.is_none() {
                self.current = Some((n.side, 0));
                first = true
            }
        }
        first
    }
    pub fn total(&self) -> usize {
        self.total
    }
    pub fn order(&self) -> usize {
        self.current.map_or(0, |(s, i)| self.matches.range(..s).map(|(_, v)| v.len()).sum::<usize>() + i + 1)
    }
    pub fn offset(&mut self, ahead: bool) {
        let Some((s, i)) = self.current else { return };
        self.current = if ahead {
            if i + 1 < self.matches[&s].len() {
                Some((s, i + 1))
            } else {
                self.matches.range(s + 1..).next().or(self.matches.iter().next()).map(|(s, _)| (*s, 0))
            }
        } else if i > 0 {
            Some((s, i - 1))
        } else {
            self.matches.range(..s).next_back().or(self.matches.iter().next_back()).map(|(s, v)| (*s, v.len() - 1))
        }
    }
    pub fn current(&self) -> Option<(u32, &Rectangle)> {
        let (s, i) = self.current?;
        Some((s, self.matches[&s][i].first()?))
    }
    /// Rectangles on a page, each flagged if it belongs to the current match
    pub fn on_page(&self, side: u32) -> impl Iterator<Item = (bool, &Rectangle)> {
        let ted = self.current.filter(|(s, _)| *s == side).map(|(_, i)| i);
        self.matches.get(&side).into_iter().flatten().enumerate().flat_map(move |(i, v)| v.iter().map(move |o| (ted == Some(i), o)))
    }
}

pub type Spot = (u32, usize);

#[derive(Default)]
pub struct Selection {
    texts: HashMap<u32, Vec<Letter>>,
    order: VecDeque<u32>,
    od: Spot,
    po: Spot,
}

fn lines(text: &[Letter]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut start_at = 0;
    (0..text.len()).filter_map(move |i| {
        (text[i].za == LINE_END || i + 1 == text.len()).then(|| {
            let r = (start_at, i + 1);
            start_at = i + 1;
            r
        })
    })
}

impl Selection {
    pub fn forget_texts(&mut self) {
        *self = Selection::default()
    }
    pub fn insert_text(&mut self, side: u32, text: Vec<Letter>) {
        if self.texts.insert(side, text).is_none() {
            self.order.push_back(side)
        }
        while self.order.len() > TEXT_PAGES {
            if let Some(s) = self.order.pop_front() {
                self.texts.remove(&s);
            }
        }
    }
    pub fn has_text(&self, side: u32) -> bool {
        self.texts.contains_key(&side)
    }

    fn spot(&self, side: u32, x: f64, y: f64) -> Option<usize> {
        let t = self.texts.get(&side)?;
        let is_external = |v: f64, a: f64, b: f64| (a - v).max(v - b).max(0.0);
        let (od, po) = lines(t).min_by(|a, b| {
            let d = |r: &(usize, usize)| {
                let o = &rectangles(t, r.0, r.1)[0];
                // Vertical distance weighs more so dragging past a line end stays in its column
                is_external(x, o.x, o.x + o.w) + 4.0 * is_external(y, o.y, o.y + o.h)
            };
            d(a).total_cmp(&d(b))
        })?;
        Some((od..po).find(|&i| x < (t[i].x + t[i].w / 2.0) as f64).unwrap_or(po))
    }

    pub fn begin(&mut self, side: u32, x: f64, y: f64) -> bool {
        let m = self.spot(side, x, y).map(|i| (side, i));
        (self.od, self.po) = (m.unwrap_or_default(), m.unwrap_or_default());
        m.is_some()
    }
    pub fn drag(&mut self, side: u32, x: f64, y: f64) {
        if let Some(i) = self.spot(side, x, y) {
            self.po = (side, i)
        }
    }
    pub fn word(&mut self, side: u32, x: f64, y: f64) {
        self.around(side, x, y, |t, i, ahead| {
            let belongs = |i: usize| char::from_u32(t[i].code).is_some_and(|c| c.is_alphanumeric() || c == '_');
            if ahead { t[i].za == 0 && belongs(i) && i + 1 < t.len() && belongs(i + 1) } else { t[i - 1].za == 0 && belongs(i) && belongs(i - 1) }
        })
    }
    pub fn line(&mut self, side: u32, x: f64, y: f64) {
        self.around(side, x, y, |t, i, ahead| if ahead { t[i].za != LINE_END } else { t[i - 1].za != LINE_END })
    }
    fn around(&mut self, side: u32, x: f64, y: f64, further: impl Fn(&[Letter], usize, bool) -> bool) {
        if !self.above_text(side, x, y) {
            return;
        }
        let Some(t) = self.texts.get(&side) else { return };
        let Some(i) = t.iter().position(|p| x <= (p.x + p.w) as f64 && x >= p.x as f64 && y >= p.y as f64 && y <= (p.y + p.h) as f64) else { return };
        let (mut a, mut b) = (i, i);
        while a > 0 && further(t, a, false) {
            a -= 1
        }
        while b + 1 < t.len() && further(t, b, true) {
            b += 1
        }
        (self.od, self.po) = ((side, a), (side, b + 1));
    }
    pub fn everything(&mut self, page_count: u32) {
        (self.od, self.po) = ((0, 0), (page_count, 0))
    }
    pub fn cancel(&mut self) {
        (self.od, self.po) = Default::default()
    }
    pub fn bounds(&self) -> (Spot, Spot) {
        (self.od.min(self.po), self.od.max(self.po))
    }
    pub fn blank(&self) -> bool {
        self.od == self.po
    }
    pub fn above_text(&self, side: u32, x: f64, y: f64) -> bool {
        self.texts.get(&side).is_some_and(|t| {
            t.iter().any(|p| x >= p.x as f64 - 2.0 && x <= (p.x + p.w) as f64 + 2.0 && y >= p.y as f64 && y <= (p.y + p.h) as f64)
        })
    }
    pub fn on_page(&self, side: u32) -> Vec<Rectangle> {
        let (od, po) = self.bounds();
        if od == po || side < od.0 || side > po.0 {
            return Vec::new();
        }
        let Some(t) = self.texts.get(&side) else { return Vec::new() };
        rectangles(t, if side == od.0 { od.1 } else { 0 }, if side == po.0 { po.1 } else { t.len() })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// 10×12 chars in lines 20 points apart
    pub fn letters(lines: &[&str]) -> Vec<Letter> {
        let mut ven: Vec<Letter> = vec![];
        for (r, line) in lines.iter().enumerate() {
            for (i, z) in line.chars().enumerate() {
                if z == ' ' {
                    ven.last_mut().unwrap().za = SPACE;
                    continue;
                }
                ven.push(Letter { code: z as u32, x: i as f32 * 10.0, y: r as f32 * 20.0, w: 10.0, h: 12.0, za: 0 })
            }
            ven.last_mut().unwrap().za = LINE_END
        }
        ven
    }

    #[test]
    fn search_ignores_diacritics_and_case_both_ways() {
        let t = letters(&["Příliš žluťoučký KŮŇ", "úpěl ďábelské ódy"]);
        for d in ["prilis", "PŘÍLIŠ", "kun", "Kůň", "ďabelske", "zlutoucky kun"] {
            assert_eq!(find(0, &t, d).len(), 1, "{d}");
        }
        assert!(find(0, &t, "kocka").is_empty() && find(0, &t, "  ").is_empty());
    }

    #[test]
    fn finds_across_line_end_and_split_word() {
        let t = letters(&["smlouva o ná-", "jmu bytu"]);
        let n = find(4, &t, "o nájmu");
        assert_eq!((n.len(), n[0].side, n[0].rectangles.len()), (1, 4, 2));
        assert_eq!(n[0].rectangles[1].x, 0.0);
        assert_eq!(n[0].rectangles[1].w, 30.0);
        assert_eq!(find(0, &t, "najmu bytu").len(), 1);
    }

    #[test]
    fn ligatures_and_quotes() {
        let t = letters(&["ﬁnance „Straße“"]);
        assert_eq!(find(0, &t, "finance").len(), 1);
        assert_eq!(find(0, &t, "\"strasse\"").len(), 1);
    }

    #[test]
    fn index_excludes_pages() {
        let mut r = TextLookup::default();
        r.insert(1, &letters(&["Nájemní smlouva"]));
        assert!(r.maybe(1, "NAJEMNI") && !r.maybe(1, "kupni") && r.maybe(2, "kupni"));
    }

    fn found_match(side: u32) -> FoundMatch {
        FoundMatch { side, rectangles: vec![Rectangle { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }] }
    }

    #[test]
    fn following_and_previous_wrap_around() {
        let mut h = Searching::default();
        assert!(h.add(vec![found_match(5), found_match(5), found_match(9)]));
        assert!(!h.add(vec![found_match(1)]));
        assert_eq!((h.total(), h.order()), (4, 2));
        let mut p = vec![];
        for _ in 0..4 {
            h.offset(true);
            p.push(h.order())
        }
        assert_eq!(p, [3, 4, 1, 2]);
        for _ in 0..4 {
            h.offset(false);
            p.push(h.order())
        }
        assert_eq!(p[4..], [1, 4, 3, 2]);
        assert_eq!(h.on_page(5).filter(|(a, _)| *a).count(), 1);
    }

    #[test]
    fn match_count_is_limited() {
        let mut h = Searching::default();
        h.add((0..MAX_MATCHES as u32 + 50).map(found_match).collect());
        assert_eq!(h.total(), MAX_MATCHES);
        Searching::default().offset(true);
    }

    #[test]
    fn marking_both_directions_across_pages() {
        let mut v = Selection::default();
        v.insert_text(0, letters(&["prvni radek", "druhy radek"]));
        v.insert_text(1, letters(&["dalsi strana"]));
        v.begin(0, 61.0, 5.0);
        v.drag(0, 49.0, 25.0);
        let (a, b) = v.bounds();
        assert_eq!(bare_text(&v.texts[&0], a.1, b.1), "radek\ndruhy");
        assert_eq!(v.on_page(0).len(), 2);
        v.begin(0, 61.0, 25.0);
        v.drag(0, 61.0, 5.0);
        assert!(!v.blank());
        v.begin(1, 49.0, 5.0);
        v.drag(0, 60.0, 25.0);
        assert_eq!((v.on_page(0)[0].x, v.on_page(1)[0].w), (60.0, 50.0));
        v.cancel();
        assert!(v.blank() && v.on_page(0).is_empty());
    }

    #[test]
    fn double_and_triple_click() {
        let mut v = Selection::default();
        v.insert_text(0, letters(&["ahoj, svete", "further"]));
        v.word(0, 15.0, 5.0);
        assert_eq!(v.bounds(), ((0, 0), (0, 4)));
        v.line(0, 15.0, 5.0);
        assert_eq!(v.bounds(), ((0, 0), (0, 10)));
        v.cancel();
        v.word(0, 500.0, 500.0);
        assert!(v.blank());
    }

    #[test]
    fn blank_page_and_text_bound() {
        let mut v = Selection::default();
        v.insert_text(0, vec![]);
        assert!(!v.begin(0, 1.0, 1.0));
        for i in 0..100 {
            v.insert_text(i, letters(&["a"]))
        }
        assert!(v.texts.len() <= TEXT_PAGES && v.has_text(99) && !v.has_text(0));
    }
}
