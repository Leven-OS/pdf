// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! PDF viewer core without Qt or Poppler: layout, render plan, cache, search, selection

mod cache;
mod memory;
mod arrangement;
mod text;

use cache::Cache;
use arrangement::{ModeKind, Arrangement};
use text::{Searching, TextLookup, Selection};

#[cxx::bridge(namespace = "core")]
mod most {
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Rectangle {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    /// What Poppler should draw: rect x, y, w, h of a page sized width × height pixels
    #[derive(Default)]
    struct Todo {
        id: u64,
        side: u32,
        is_coarse: bool,
        breadth: u32,
        tallness: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        turn_angle: u8,
        dark_ones: bool,
        to_discard: Vec<u64>,
    }
    struct Picture {
        id: u64,
        destination: Rectangle,
    }
    struct View {
        x: f64,
        y: f64,
        breadth: f64,
        tallness: f64,
        side: u32,
        zoom_level: f64,
        mode: u8,
        turn_angle: u8,
    }
    /// Character on a page in document points; za: 0 nothing, 1 space, 2 line end
    #[derive(Clone, Copy)]
    struct Letter {
        code: u32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        za: u8,
    }
    struct FoundMatch {
        side: u32,
        rectangles: Vec<Rectangle>,
    }
    /// Highlight in the window; kind: 0 selected text, 1 match, 2 current match
    struct Highlight {
        kind: u8,
        kde: Rectangle,
    }
    struct Pt {
        applies: bool,
        inside: bool,
        side: u32,
        x: f64,
        y: f64,
    }
    struct Bounds {
        from_page: u32,
        od: u32,
        to_page: u32,
        po: u32,
    }
    #[derive(Clone, Copy, Serialize, Deserialize)]
    struct Options {
        breadth: u32,
        tallness: u32,
        sidebar: bool,
        contents: bool,
        dark_ones: bool,
    }
    #[derive(Clone, Default, Serialize, Deserialize)]
    struct Record {
        path: String,
        side: u32,
        ratio: f64,
        mode: u8,
        zoom_level: f64,
        turn_angle: u8,
    }

    extern "Rust" {
        type Core;
        fn newer(widths: &[f64], heights: &[f64], ceiling: u64) -> Box<Core>;
        fn swap_contents(&mut self, widths: &[f64], heights: &[f64]);
        fn count(&self) -> u32;
        fn view(&self) -> View;
        fn set_window(&mut self, breadth: f64, tallness: f64, dpr: f64, margin: f64, space: f64);
        fn shift_to(&mut self, x: f64, y: f64);
        fn zoom_in(&mut self, zoom_level: f64, x: f64, y: f64);
        fn degree(&self, direction: i32) -> f64;
        fn set_mode(&mut self, mode: u8);
        fn turn(&mut self, turn_angle: u8);
        fn set_presentation(&mut self, yes: bool);
        fn to_page_top(&mut self, side: u32);
        fn to_spot(&mut self, side: u32, ratio: f64);
        fn restore(&mut self, z: &Record);
        fn record(&self, path: &str) -> Record;
        fn on_screen_from(&self) -> u32;
        fn on_screen_to(&self) -> u32;
        fn where_page(&self, side: u32) -> Rectangle;
        fn to_window(&self, side: u32, o: &Rectangle) -> Rectangle;
        fn from_window(&self, x: f64, y: f64) -> Pt;

        fn set_dark(&mut self, yes: bool);
        fn set_sidebar(&mut self, od: u32, po: u32);
        fn following_todo(&mut self, only_coarse: bool) -> Todo;
        fn is_needed(&self, id: u64) -> bool;
        fn done(&mut self, id: u64) -> bool;
        fn cancelled(&mut self, id: u64);
        fn failed(&mut self, id: u64);
        fn images(&mut self) -> Vec<Picture>;
        fn preview(&mut self, side: u32) -> u64;
        fn all_sharp(&self) -> bool;
        fn taken(&self) -> u64;

        fn cancel_search(&mut self);
        fn add_matches(&mut self, newer: Vec<FoundMatch>) -> bool;
        fn following_match(&mut self, ahead: bool);
        fn reveal_match(&mut self);
        fn match_count(&self) -> u32;
        fn match_order(&self) -> u32;
        fn max_matches() -> u32;
        fn highlight(&self) -> Vec<Highlight>;

        fn insert_text(&mut self, side: u32, text: Vec<Letter>);
        fn has_text(&self, side: u32) -> bool;
        fn above_text(&self, x: f64, y: f64) -> bool;
        fn begin_selection(&mut self, x: f64, y: f64) -> bool;
        fn drag_selection(&mut self, x: f64, y: f64);
        fn select_word(&mut self, x: f64, y: f64);
        fn select_line(&mut self, x: f64, y: f64);
        fn select_all(&mut self);
        fn cancel_selection(&mut self);
        fn has_selection(&self) -> bool;
        fn selection_bounds(&self) -> Bounds;
    }

    extern "Rust" {
        type TextLookup;
        fn new_text_lookup() -> Box<TextLookup>;
        fn insert(self: &mut TextLookup, side: u32, text: &[Letter]);
        fn maybe(self: &TextLookup, side: u32, query: &str) -> bool;
        fn find(side: u32, text: &[Letter], query: &str) -> Vec<FoundMatch>;
        fn bare_text(text: &[Letter], od: u32, po: u32) -> String;

        fn memory_options(folder: &str) -> Options;
        fn memory_save_options(folder: &str, options: Options) -> bool;
        fn memory_document(folder: &str, path: &str) -> Record;
        fn memory_save_document(folder: &str, record: Record) -> bool;
    }
}
use most::*;
pub use memory::{doc as memory_document, save_document as memory_save_document, save_options as memory_save_options, options as memory_options};

pub struct Core {
    r: Arrangement,
    m: Cache,
    h: Searching,
    v: Selection,
}

fn newer(widths: &[f64], heights: &[f64], ceiling: u64) -> Box<Core> {
    Box::new(Core { r: Arrangement::fresh(widths, heights), m: Cache::fresh_one(ceiling), h: Searching::default(), v: Selection::default() })
}

impl Core {
    fn swap_contents(&mut self, widths: &[f64], heights: &[f64]) {
        self.r.replace_sizes(widths, heights);
        self.m.new_version();
        self.h.clean();
        self.v.forget_texts();
        self.plan()
    }
    fn plan(&mut self) {
        self.m.schedule(&self.r)
    }
    fn count(&self) -> u32 {
        self.r.count() as u32
    }
    fn view(&self) -> View {
        let (x, y) = self.r.offset();
        View {
            x,
            y,
            breadth: self.r.content_breadth(),
            tallness: self.r.content_height(),
            side: self.r.current() as u32,
            zoom_level: self.r.zoom_level(),
            mode: self.r.mode().number(),
            turn_angle: self.r.turn_angle(),
        }
    }
    fn set_window(&mut self, breadth: f64, tallness: f64, dpr: f64, margin: f64, space: f64) {
        self.r.set_window(breadth, tallness, dpr, margin, space);
        self.plan()
    }
    fn shift_to(&mut self, x: f64, y: f64) {
        self.r.shift_to(x, y);
        self.plan()
    }
    fn zoom_in(&mut self, zoom_level: f64, x: f64, y: f64) {
        self.r.zoom_in(zoom_level, x, y);
        self.plan()
    }
    fn degree(&self, direction: i32) -> f64 {
        self.r.degree(direction)
    }
    fn set_mode(&mut self, mode: u8) {
        self.r.set_mode(ModeKind::from_number(mode));
        self.plan()
    }
    fn turn(&mut self, turn_angle: u8) {
        self.r.turn(turn_angle);
        self.plan()
    }
    fn set_presentation(&mut self, yes: bool) {
        self.r.set_presentation(yes);
        self.plan()
    }
    fn to_page_top(&mut self, side: u32) {
        self.r.to_page_top(side as usize);
        self.plan()
    }
    fn to_spot(&mut self, side: u32, ratio: f64) {
        self.r.to_spot(side as usize, ratio);
        self.plan()
    }
    fn restore(&mut self, z: &Record) {
        self.r.turn(z.turn_angle);
        self.r.to_page_top(z.side as usize);
        match ModeKind::from_number(z.mode) {
            ModeKind::Vacant => self.r.zoom_in(z.zoom_level, 0.0, 0.0),
            mode => self.r.set_mode(mode),
        }
        self.r.to_spot(z.side as usize, z.ratio);
        self.plan()
    }
    fn record(&self, path: &str) -> Record {
        let (side, ratio) = self.r.place();
        Record { path: path.into(), side: side as u32, ratio, mode: self.r.mode().number(), zoom_level: self.r.zoom_level(), turn_angle: self.r.turn_angle() }
    }
    fn on_screen_from(&self) -> u32 {
        self.r.on_screen().start as u32
    }
    fn on_screen_to(&self) -> u32 {
        self.r.on_screen().end as u32
    }
    fn where_page(&self, side: u32) -> Rectangle {
        if side < self.count() { self.r.in_window(side as usize) } else { Rectangle::default() }
    }
    fn to_window(&self, side: u32, o: &Rectangle) -> Rectangle {
        if side < self.count() { self.r.to_window(side as usize, o) } else { Rectangle::default() }
    }
    fn from_window(&self, x: f64, y: f64) -> Pt {
        match self.r.from_window(x, y) {
            Some((s, x, y, inside)) => Pt { applies: true, inside, side: s as u32, x, y },
            None => Pt { applies: false, inside: false, side: 0, x: 0.0, y: 0.0 },
        }
    }

    fn set_dark(&mut self, yes: bool) {
        self.m.dark_ones = yes;
        self.plan()
    }
    fn set_sidebar(&mut self, od: u32, po: u32) {
        self.m.set_sidebar(od as usize..po as usize);
        self.plan()
    }
    fn following_todo(&mut self, only_coarse: bool) -> Todo {
        self.m.following_todo(only_coarse)
    }
    fn is_needed(&self, id: u64) -> bool {
        self.m.is_needed(id)
    }
    fn done(&mut self, id: u64) -> bool {
        self.m.done(id)
    }
    fn cancelled(&mut self, id: u64) {
        self.m.cancelled(id)
    }
    fn failed(&mut self, id: u64) {
        self.m.failed(id)
    }
    fn images(&mut self) -> Vec<Picture> {
        self.m.images(&self.r)
    }
    fn preview(&mut self, side: u32) -> u64 {
        self.m.preview(side as usize, self.r.turn_angle())
    }
    fn all_sharp(&self) -> bool {
        self.m.all_sharp(&self.r)
    }
    fn taken(&self) -> u64 {
        self.m.taken()
    }

    fn cancel_search(&mut self) {
        self.h.clean()
    }
    fn add_matches(&mut self, newer: Vec<FoundMatch>) -> bool {
        self.h.add(newer)
    }
    fn following_match(&mut self, ahead: bool) {
        self.h.offset(ahead)
    }
    fn reveal_match(&mut self) {
        let Some((s, o)) = self.h.current().map(|(s, o)| (s as usize, *o)) else { return };
        if s >= self.r.count() {
            return;
        }
        if !self.r.on_screen().contains(&s) {
            self.r.to_page_top(s)
        }
        if !self.r.is_presentation() {
            let in_window = self.r.to_window(s, &o);
            self.r.reveal(s, &in_window)
        }
        self.plan()
    }
    fn match_count(&self) -> u32 {
        self.h.total() as u32
    }
    fn match_order(&self) -> u32 {
        self.h.order() as u32
    }
    fn highlight(&self) -> Vec<Highlight> {
        let mut ven = Vec::new();
        for i in self.r.on_screen() {
            let s = i as u32;
            ven.extend(self.v.on_page(s).iter().map(|o| Highlight { kind: 0, kde: self.r.to_window(i, o) }));
            ven.extend(self.h.on_page(s).map(|(ted, o)| Highlight { kind: 1 + ted as u8, kde: self.r.to_window(i, o) }));
        }
        let tallness = self.r.window().1;
        ven.retain(|z| z.kde.y < tallness && z.kde.y + z.kde.h > 0.0);
        ven
    }

    fn insert_text(&mut self, side: u32, text: Vec<Letter>) {
        self.v.insert_text(side, text)
    }
    fn has_text(&self, side: u32) -> bool {
        self.v.has_text(side)
    }
    fn above_text(&self, x: f64, y: f64) -> bool {
        self.r.from_window(x, y).is_some_and(|(s, x, y, inside)| inside && self.v.above_text(s as u32, x, y))
    }
    fn begin_selection(&mut self, x: f64, y: f64) -> bool {
        self.r.from_window(x, y).is_some_and(|(s, x, y, _)| self.v.begin(s as u32, x, y))
    }
    fn drag_selection(&mut self, x: f64, y: f64) {
        if let Some((s, x, y, _)) = self.r.from_window(x, y) {
            self.v.drag(s as u32, x, y)
        }
    }
    fn select_word(&mut self, x: f64, y: f64) {
        if let Some((s, x, y, true)) = self.r.from_window(x, y) {
            self.v.word(s as u32, x, y)
        }
    }
    fn select_line(&mut self, x: f64, y: f64) {
        if let Some((s, x, y, true)) = self.r.from_window(x, y) {
            self.v.line(s as u32, x, y)
        }
    }
    fn select_all(&mut self) {
        self.v.everything(self.count())
    }
    fn cancel_selection(&mut self) {
        self.v.cancel()
    }
    fn has_selection(&self) -> bool {
        !self.v.blank()
    }
    fn selection_bounds(&self) -> Bounds {
        let ((a, b), (c, d)) = self.v.bounds();
        Bounds { from_page: a, od: b as u32, to_page: c, po: d as u32 }
    }
}

fn max_matches() -> u32 {
    text::MAX_MATCHES as u32
}
fn new_text_lookup() -> Box<TextLookup> {
    Box::default()
}
fn find(side: u32, t: &[Letter], query: &str) -> Vec<FoundMatch> {
    text::find(side, t, query)
}
fn bare_text(t: &[Letter], od: u32, po: u32) -> String {
    text::bare_text(t, od as usize, po as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_spot_zoom_and_rotation() {
        for mode in 0..3 {
            let mut a = newer(&[595.0; 50], &[842.0; 50], 1 << 26);
            a.set_window(900.0, 700.0, 1.0, 16.0, 12.0);
            a.zoom_in(1.4, 0.0, 0.0);
            a.set_mode(mode);
            a.to_spot(33, 0.4);
            let z = a.record("/x.pdf");
            let mut b = newer(&[595.0; 50], &[842.0; 50], 1 << 26);
            b.set_window(900.0, 700.0, 1.0, 16.0, 12.0);
            b.restore(&z);
            let (p, q) = (a.view(), b.view());
            assert_eq!((p.side, p.mode), (q.side, q.mode));
            assert!((p.y - q.y).abs() < 1.0 && (p.zoom_level - q.zoom_level).abs() < 1e-9, "{mode}: {} {}", p.y, q.y);
        }
        let mut b = newer(&[595.0; 2], &[842.0; 2], 1 << 26);
        b.set_window(900.0, 700.0, 1.0, 16.0, 12.0);
        b.restore(&Record { path: "/x".into(), side: 40, ratio: 7.0, mode: 9, zoom_level: -3.0, turn_angle: 9 });
        assert_eq!(b.view().side, 1);
    }

    #[test]
    fn match_scrolls_into_window_and_highlights() {
        let mut j = newer(&[595.0; 50], &[842.0; 50], 1 << 26);
        j.set_window(900.0, 700.0, 1.0, 16.0, 12.0);
        let o = Rectangle { x: 100.0, y: 700.0, w: 50.0, h: 12.0 };
        assert!(j.add_matches(vec![FoundMatch { side: 30, rectangles: vec![o] }]));
        j.reveal_match();
        let z = j.highlight();
        assert_eq!((z.len(), z[0].kind), (1, 2));
        assert!(z[0].kde.y > 100.0 && z[0].kde.y < 500.0, "{:?}", z[0].kde);
    }

    #[test]
    fn marking_works_on_rotated_page() {
        let mut j = newer(&[595.0], &[842.0], 1 << 26);
        j.set_window(900.0, 700.0, 1.0, 16.0, 12.0);
        j.turn(1);
        j.insert_text(0, text::tests::letters(&["ahoj svete"]));
        let kde = j.to_window(0, &Rectangle { x: 5.0, y: 5.0, w: 0.0, h: 0.0 });
        assert!(j.above_text(kde.x, kde.y));
        j.select_word(kde.x, kde.y);
        let m = j.selection_bounds();
        assert_eq!((m.od, m.po), (0, 4));
        assert!(j.highlight()[0].kde.h > j.highlight()[0].kde.w);
        j.select_all();
        assert!(j.has_selection());
        assert_eq!(j.selection_bounds().to_page, 1);
    }
}
