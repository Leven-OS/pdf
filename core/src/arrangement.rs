// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! Page positions: stacked pages, height prefix sums, visible ones found by bisection

use crate::most::Rectangle;

pub const SMALLEST: f64 = 0.1;
pub const MAX_ZOOM: f64 = 16.0;
pub const HUNDRED_PERCENT: f64 = 96.0 / 72.0;
const DEGREE: [f64; 20] = [
    0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0,
];
/// Cap on pages drawn at once, even for absurdly small pages
const MAX_VISIBLE: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModeKind {
    Vacant,
    FitWidth,
    WholePage,
}

impl ModeKind {
    pub fn from_number(c: u8) -> Self {
        match c {
            1 => ModeKind::FitWidth,
            2 => ModeKind::WholePage,
            _ => ModeKind::Vacant,
        }
    }
    pub fn number(self) -> u8 {
        match self {
            ModeKind::Vacant => 0,
            ModeKind::FitWidth => 1,
            ModeKind::WholePage => 2,
        }
    }
}

/// Point relative to a page: scales inside it, fixed in the gap around
#[derive(Clone, Copy, Debug)]
enum Spot {
    Inside(f64),
    Pred(f64),
    Za(f64),
}

impl Spot {
    fn z(pt: f64, beginning: f64, len: f64) -> Self {
        if pt < beginning {
            Spot::Pred(beginning - pt)
        } else if pt > beginning + len {
            Spot::Za(pt - beginning - len)
        } else {
            Spot::Inside((pt - beginning) / len)
        }
    }
    fn pt(self, beginning: f64, len: f64) -> f64 {
        match self {
            Spot::Inside(p) => beginning + p * len,
            Spot::Pred(d) => beginning - d,
            Spot::Za(d) => beginning + len + d,
        }
    }
}

struct Anchor {
    side: usize,
    x: Spot,
    y: Spot,
}

pub struct Arrangement {
    sizes: Vec<(f64, f64)>,
    before: Vec<f64>,
    turn_angle: u8,
    mode: ModeKind,
    /// Page used for "fit width" and "whole page"
    reference_page: usize,
    z: f64,
    breadth: f64,
    tallness: f64,
    dpr: f64,
    margin: f64,
    space: f64,
    /// Horizontal offset from center; pages are centered
    x: f64,
    y: f64,
    /// Last jump target, valid until the user moves
    goal: Option<usize>,
    slideshow: bool,
}

fn sane(v: f64, replacement: f64) -> f64 {
    if v.is_finite() && v >= 1.0 {
        v.min(200_000.0)
    } else {
        replacement
    }
}

impl Arrangement {
    pub fn fresh(widths: &[f64], heights: &[f64]) -> Self {
        let mut r = Arrangement {
            sizes: Vec::new(),
            before: vec![0.0],
            turn_angle: 0,
            mode: ModeKind::FitWidth,
            reference_page: 0,
            z: HUNDRED_PERCENT,
            breadth: 1.0,
            tallness: 1.0,
            dpr: 1.0,
            margin: 16.0,
            space: 12.0,
            x: 0.0,
            y: 0.0,
            goal: None,
            slideshow: false,
        };
        r.replace_sizes(widths, heights);
        r
    }

    pub fn replace_sizes(&mut self, widths: &[f64], heights: &[f64]) {
        let anchor = self.anchor(0.0, 0.0);
        self.sizes = widths.iter().zip(heights).map(|(&s, &v)| (sane(s, 595.0), sane(v, 842.0))).collect();
        self.reference_page = self.reference_page.min(self.count().saturating_sub(1));
        self.goal = None;
        self.sum_up();
        self.align();
        if let Some(k) = anchor {
            self.undo(&k, 0.0, 0.0);
        }
    }

    fn sum_up(&mut self) {
        self.before.clear();
        self.before.push(0.0);
        let mut sum = 0.0;
        for i in 0..self.sizes.len() {
            sum += self.extent(i).1;
            self.before.push(sum);
        }
    }

    pub fn count(&self) -> usize {
        self.sizes.len()
    }
    pub fn turn_angle(&self) -> u8 {
        self.turn_angle
    }
    pub fn mode(&self) -> ModeKind {
        self.mode
    }
    pub fn dpr(&self) -> f64 {
        self.dpr
    }
    pub fn window(&self) -> (f64, f64) {
        (self.breadth, self.tallness)
    }
    pub fn offset(&self) -> (f64, f64) {
        (self.x + self.overflow(), self.y)
    }
    pub fn is_presentation(&self) -> bool {
        self.slideshow
    }

    pub fn extent(&self, i: usize) -> (f64, f64) {
        let (s, v) = self.sizes[i];
        if self.turn_angle % 2 == 1 {
            (v, s)
        } else {
            (s, v)
        }
    }
    /// Zoom of a page; in presentation each page has its own to fill the screen
    fn scale_factor(&self, i: usize) -> f64 {
        if self.slideshow {
            let (s, v) = self.extent(i);
            (self.breadth / s).min(self.tallness / v)
        } else {
            self.z
        }
    }
    pub fn zoom_level(&self) -> f64 {
        if self.count() == 0 {
            return 1.0;
        }
        self.scale_factor(self.current()) / HUNDRED_PERCENT
    }

    fn top(&self, i: usize) -> f64 {
        if self.slideshow {
            i as f64 * self.tallness + (self.tallness - self.extent(i).1 * self.scale_factor(i)) / 2.0
        } else {
            self.margin + self.before[i] * self.z + self.space * i as f64
        }
    }
    /// Left edge of the page in the window before horizontal scrolling
    fn to_left(&self, i: usize) -> f64 {
        (self.breadth - self.extent(i).0 * self.scale_factor(i)) / 2.0
    }
    /// How far one can pan from center each way, based on visible pages only
    fn overflow(&self) -> f64 {
        if self.slideshow {
            return 0.0;
        }
        let widest = self.on_screen().map(|i| self.extent(i).0).fold(0.0, f64::max);
        ((widest * self.z + 2.0 * self.margin - self.breadth) / 2.0).max(0.0)
    }
    pub fn content_breadth(&self) -> f64 {
        self.breadth + 2.0 * self.overflow()
    }
    pub fn content_height(&self) -> f64 {
        let n = self.count();
        if n == 0 {
            0.0
        } else if self.slideshow {
            n as f64 * self.tallness
        } else {
            2.0 * self.margin + self.before[n] * self.z + self.space * (n - 1) as f64
        }
    }

    fn page_at(&self, y: f64) -> usize {
        let (mut a, mut b) = (0, self.count());
        while b - a > 1 {
            let p = (a + b) / 2;
            if self.top(p) <= y {
                a = p
            } else {
                b = p
            }
        }
        a
    }

    /// First and last+1 page within the window band extended by `above` and `pod`
    pub fn span(&self, above: f64, pod: f64) -> std::ops::Range<usize> {
        let n = self.count();
        if n == 0 {
            return 0..0;
        }
        let (od, po) = (self.y - above, self.y + self.tallness + pod);
        let mut a = self.page_at(od);
        if self.top(a) + self.extent(a).1 * self.scale_factor(a) <= od && a + 1 < n {
            a += 1
        }
        let b = (self.page_at(po) + 1).max(a + 1);
        a..b.min(a + MAX_VISIBLE)
    }
    pub fn on_screen(&self) -> std::ops::Range<usize> {
        self.span(0.0, 0.0)
    }

    pub fn pixels(&self, i: usize) -> (u32, u32) {
        let (s, v) = self.extent(i);
        let m = self.scale_factor(i) * self.dpr;
        ((s * m).round().max(1.0) as u32, (v * m).round().max(1.0) as u32)
    }

    /// Page position in the window, snapped to physical pixels to keep text sharp
    pub fn in_window(&self, i: usize) -> Rectangle {
        let (pw, ph) = self.pixels(i);
        let na = |v: f64| (v * self.dpr).round() / self.dpr;
        Rectangle {
            x: na(self.to_left(i) - self.x),
            y: na(self.top(i) - self.y),
            w: pw as f64 / self.dpr,
            h: ph as f64 / self.dpr,
        }
    }

    pub fn set_window(&mut self, breadth: f64, tallness: f64, dpr: f64, margin: f64, space: f64) {
        let newer = (breadth.max(1.0), tallness.max(1.0), dpr.clamp(0.5, 8.0), margin.max(0.0), space.max(0.0));
        if newer == (self.breadth, self.tallness, self.dpr, self.margin, self.space) {
            return;
        }
        let (goal, side) = (self.goal, if self.count() > 0 { self.current() } else { 0 });
        let anchor = self.anchor(self.breadth / 2.0, 0.0);
        (self.breadth, self.tallness, self.dpr, self.margin, self.space) = newer;
        self.align();
        if self.slideshow {
            self.to_page_top(side);
        } else if let Some(k) = anchor {
            self.undo(&k, self.breadth / 2.0, 0.0);
            self.goal = goal;
        }
    }

    fn align(&mut self) {
        if self.count() == 0 {
            return;
        }
        let (s, v) = self.extent(self.reference_page);
        let (ms, mv) = ((self.breadth - 2.0 * self.margin).max(1.0) / s, (self.tallness - 2.0 * self.margin).max(1.0) / v);
        self.z = match self.mode {
            ModeKind::Vacant => self.z,
            ModeKind::FitWidth => ms,
            ModeKind::WholePage => ms.min(mv),
        }
        .clamp(SMALLEST * HUNDRED_PERCENT, MAX_ZOOM * HUNDRED_PERCENT);
    }

    fn anchor(&self, px: f64, py: f64) -> Option<Anchor> {
        if self.count() == 0 {
            return None;
        }
        let (x, y) = (px + self.x, self.y + py);
        let i = self.page_at(y);
        let (s, v) = self.extent(i);
        let m = self.scale_factor(i);
        Some(Anchor { side: i, x: Spot::z(x, self.to_left(i), s * m), y: Spot::z(y, self.top(i), v * m) })
    }
    fn undo(&mut self, k: &Anchor, px: f64, py: f64) {
        if self.count() == 0 {
            return;
        }
        let i = k.side.min(self.count() - 1);
        let (s, v) = self.extent(i);
        let m = self.scale_factor(i);
        let (x, y) = (k.x.pt(self.to_left(i), s * m) - px, k.y.pt(self.top(i), v * m) - py);
        self.relocate(x, y);
    }

    /// Scroll to a content position, x measured from the left edge of what is visible
    pub fn shift_to(&mut self, x: f64, y: f64) {
        self.relocate(x - self.overflow(), y)
    }
    fn relocate(&mut self, x: f64, y: f64) {
        let ny = y.clamp(0.0, (self.content_height() - self.tallness).max(0.0));
        if (ny - self.y).abs() > 0.5 {
            self.goal = None;
        }
        self.y = ny;
        let overflow = self.overflow();
        self.x = x.clamp(-overflow, overflow);
    }

    pub fn zoom_in(&mut self, zoom_level: f64, px: f64, py: f64) {
        if self.slideshow || !zoom_level.is_finite() {
            return;
        }
        let anchor = self.anchor(px, py);
        self.mode = ModeKind::Vacant;
        self.z = zoom_level.clamp(SMALLEST, MAX_ZOOM) * HUNDRED_PERCENT;
        if let Some(k) = anchor {
            self.undo(&k, px, py)
        }
    }

    pub fn degree(&self, direction: i32) -> f64 {
        let ted = self.z / HUNDRED_PERCENT;
        if direction > 0 {
            DEGREE.iter().copied().find(|s| *s > ted * 1.005).unwrap_or(MAX_ZOOM)
        } else {
            DEGREE.iter().rev().copied().find(|s| *s < ted * 0.995).unwrap_or(SMALLEST)
        }
    }

    pub fn set_mode(&mut self, mode: ModeKind) {
        if self.slideshow || self.count() == 0 {
            return;
        }
        let side = self.current();
        let anchor = self.anchor(self.breadth / 2.0, 0.0);
        self.mode = mode;
        self.reference_page = side;
        self.align();
        match (mode, anchor) {
            (ModeKind::WholePage, _) => self.to_page_top(side),
            (_, Some(k)) => self.undo(&k, self.breadth / 2.0, 0.0),
            _ => {}
        }
    }

    pub fn turn(&mut self, turn_angle: u8) {
        if self.count() == 0 {
            return;
        }
        let side = self.current();
        self.turn_angle = turn_angle % 4;
        self.sum_up();
        self.align();
        self.to_page_top(side);
    }

    pub fn set_presentation(&mut self, yes: bool) {
        if yes == self.slideshow || self.count() == 0 {
            return;
        }
        let side = self.current();
        self.slideshow = yes;
        self.align();
        self.to_page_top(side);
    }

    pub fn to_page_top(&mut self, i: usize) {
        if self.count() == 0 {
            return;
        }
        let i = i.min(self.count() - 1);
        if self.slideshow {
            self.relocate(0.0, i as f64 * self.tallness)
        } else {
            let y = self.top(i) - self.margin.min(self.space);
            self.relocate(self.x, if i == 0 { 0.0 } else { y })
        }
        self.goal = Some(i);
    }

    /// Go to a spot in a page; `ratio` is the height as in the document (0 = top)
    pub fn to_spot(&mut self, i: usize, ratio: f64) {
        if self.count() == 0 {
            return;
        }
        let i = i.min(self.count() - 1);
        if self.slideshow || self.turn_angle != 0 || !ratio.is_finite() || ratio <= 0.0 {
            return self.to_page_top(i);
        }
        let tallness = self.extent(i).1 * self.z;
        self.relocate(self.x, self.top(i) + ratio.min(1.0) * tallness - self.margin.min(self.space));
        self.goal = Some(i);
    }

    pub fn reveal(&mut self, side: usize, o: &Rectangle) {
        let reserve = (self.tallness * 0.2).min(120.0);
        let (mut x, mut y) = (self.x, self.y);
        if o.y < reserve || o.y + o.h > self.tallness - reserve {
            y += o.y - self.tallness * 0.35
        }
        if o.x < self.margin {
            x += o.x - self.margin * 2.0
        } else if o.x + o.w > self.breadth - self.margin {
            x += (o.x + o.w - self.breadth + self.margin * 2.0).min(o.x - self.margin)
        }
        self.relocate(x, y);
        self.goal = Some(side)
    }

    pub fn current(&self) -> usize {
        if let Some(c) = self.goal {
            return c.min(self.count().saturating_sub(1));
        }
        let mut best = (0, -1.0);
        for i in self.on_screen() {
            let (start_at, tall) = (self.top(i), self.extent(i).1 * self.scale_factor(i));
            let shown = (start_at + tall).min(self.y + self.tallness) - start_at.max(self.y);
            let ratio = shown / tall.min(self.tallness);
            if ratio > best.1 + 1e-6 {
                best = (i, ratio)
            }
        }
        best.0
    }

    pub fn place(&self) -> (usize, f64) {
        if self.count() == 0 {
            return (0, 0.0);
        }
        if let Some(c) = self.goal {
            if self.slideshow || self.turn_angle != 0 {
                return (c, 0.0);
            }
        } else if self.slideshow || self.turn_angle != 0 {
            return (self.current(), 0.0);
        }
        let i = self.current();
        let ratio = (self.y + self.margin.min(self.space) - self.top(i)) / (self.extent(i).1 * self.z);
        // A page that only starts lower in the window is shown from its beginning
        (i, ratio.clamp(0.0, 1.0))
    }

    pub fn to_window(&self, i: usize, o: &Rectangle) -> Rectangle {
        let (s, v) = self.sizes[i];
        let k = self.in_window(i);
        let pt = |x: f64, y: f64| {
            let (u, w) = (x / s, y / v);
            let (a, b) = match self.turn_angle {
                1 => (1.0 - w, u),
                2 => (1.0 - u, 1.0 - w),
                3 => (w, 1.0 - u),
                _ => (u, w),
            };
            (k.x + a * k.w, k.y + b * k.h)
        };
        let ((x1, y1), (x2, y2)) = (pt(o.x, o.y), pt(o.x + o.w, o.y + o.h));
        Rectangle { x: x1.min(x2), y: y1.min(y2), w: (x2 - x1).abs(), h: (y2 - y1).abs() }
    }

    /// Window point to nearest page and point on it; third value: really on the page
    pub fn from_window(&self, px: f64, py: f64) -> Option<(usize, f64, f64, bool)> {
        if self.count() == 0 {
            return None;
        }
        let y = self.y + py;
        let mut i = self.page_at(y);
        // In the gap between pages the closer one wins
        if i + 1 < self.count() {
            let end = self.top(i) + self.extent(i).1 * self.scale_factor(i);
            if y > end && self.top(i + 1) - y < y - end {
                i += 1
            }
        }
        let k = self.in_window(i);
        let (a, b) = ((px - k.x) / k.w, (py - k.y) / k.h);
        let inside = (0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b);
        let (u, w) = match self.turn_angle {
            1 => (b, 1.0 - a),
            2 => (1.0 - a, 1.0 - b),
            3 => (1.0 - b, a),
            _ => (a, b),
        };
        let (s, v) = self.sizes[i];
        Some((i, u * s, w * v, inside))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a4(n: usize) -> Arrangement {
        let mut r = Arrangement::fresh(&vec![595.0; n], &vec![842.0; n]);
        r.set_window(800.0, 600.0, 1.0, 16.0, 12.0);
        r
    }

    #[test]
    fn fit_width_fills_window_and_holds_on_resize() {
        let mut r = a4(5);
        assert_eq!(r.in_window(0).x, 16.0);
        assert_eq!(r.in_window(0).w, 768.0);
        r.to_page_top(3);
        r.set_window(1000.0, 600.0, 1.0, 16.0, 12.0);
        assert_eq!(r.in_window(3).w, 968.0);
        assert_eq!(r.current(), 3);
        assert!((r.in_window(3).y - 12.0).abs() <= 1.0, "{}", r.in_window(3).y);
    }

    #[test]
    fn visible_pages_in_huge_document() {
        let mut r = a4(100_000);
        r.to_page_top(77_777);
        let v = r.on_screen();
        assert!(v.contains(&77_777) && v.len() <= 2, "{v:?}");
        r.shift_to(0.0, f64::MAX);
        assert_eq!(r.on_screen().end, 100_000);
        assert_eq!(r.current(), 99_999);
        let mut r = a4(40);
        for y in (0..30_000).step_by(37) {
            r.shift_to(0.0, y as f64);
            let expected_pixels: Vec<_> = (0..40).filter(|&i| { let o = r.in_window(i); o.y < 599.5 && o.y + o.h > 0.5 }).collect();
            let v: Vec<_> = r.on_screen().collect();
            assert!(expected_pixels.iter().all(|i| v.contains(i)), "{y} {expected_pixels:?} {v:?}");
            assert!(v.len() <= expected_pixels.len() + 1);
        }
    }

    #[test]
    fn zoom_keeps_point_under_pointer() {
        let mut r = a4(50);
        r.zoom_in(1.0, 0.0, 0.0);
        r.to_page_top(20);
        for (px, py) in [(400.0, 300.0), (350.0, 40.0), (500.0, 590.0)] {
            let pred = r.from_window(px, py).unwrap();
            r.zoom_in(r.zoom_level() * 3.0, px, py);
            let po = r.from_window(px, py).unwrap();
            assert_eq!(pred.0, po.0);
            assert!((pred.1 - po.1).abs() < 0.6 && (pred.2 - po.2).abs() < 0.6, "{pred:?} {po:?}");
            r.zoom_in(1.0, px, py);
        }
    }

    #[test]
    fn zoom_has_bounds_and_steps() {
        let mut r = a4(2);
        r.zoom_in(1000.0, 0.0, 0.0);
        assert_eq!(r.zoom_level(), MAX_ZOOM);
        r.zoom_in(0.0, 0.0, 0.0);
        assert_eq!(r.zoom_level(), SMALLEST);
        r.zoom_in(1.0, 0.0, 0.0);
        assert_eq!((r.degree(1), r.degree(-1)), (1.1, 0.9));
        r.zoom_in(f64::NAN, 0.0, 0.0);
        assert_eq!(r.zoom_level(), 1.0);
    }

    #[test]
    fn whole_page_fits() {
        let mut r = Arrangement::fresh(&[595.0, 1191.0], &[842.0, 842.0]);
        r.set_window(800.0, 600.0, 1.0, 16.0, 12.0);
        r.to_page_top(1);
        r.set_mode(ModeKind::WholePage);
        let o = r.in_window(1);
        assert!(o.w <= 768.5 && o.h <= 568.5 && o.y >= 0.0 && o.y + o.h <= 600.0, "{o:?}");
        assert_eq!(r.current(), 1);
    }

    #[test]
    fn rotation_swaps_sides_and_conversions_match() {
        let mut r = a4(3);
        r.to_page_top(1);
        for ot in 0..4 {
            r.turn(ot);
            assert_eq!(r.current(), 1);
            let (pw, ph) = r.pixels(1);
            assert_eq!(pw > ph, ot % 2 == 1);
            let o = r.to_window(1, &Rectangle { x: 100.0, y: 50.0, w: 10.0, h: 20.0 });
            let (i, x, y, inside) = r.from_window(o.x + o.w / 2.0, o.y + o.h / 2.0).unwrap();
            assert!(i == 1 && inside && (x - 105.0).abs() < 0.01 && (y - 60.0).abs() < 0.01, "{ot}: {i} {x} {y}");
        }
    }

    #[test]
    fn jump_to_last_small_page_reports_it() {
        let mut r = Arrangement::fresh(&[595.0; 6], &[100.0; 6]);
        r.set_window(620.0, 600.0, 1.0, 16.0, 12.0);
        r.to_page_top(5);
        assert_eq!(r.current(), 5);
        r.shift_to(0.0, 0.0);
        assert_eq!(r.current(), 0);
    }

    #[test]
    fn position_returns_to_same_spot() {
        let mut r = a4(30);
        r.shift_to(0.0, 9_000.0);
        let (i, ratio) = r.place();
        let mut d = a4(30);
        d.to_spot(i, ratio);
        assert!((d.offset().1 - 9_000.0).abs() < 1.0);
        assert_eq!(d.current(), r.current());
    }

    #[test]
    fn presentation_has_page_per_screen_and_returns() {
        let mut r = Arrangement::fresh(&[595.0, 1191.0, 300.0], &[842.0, 842.0, 300.0]);
        r.set_window(1600.0, 900.0, 1.0, 16.0, 12.0);
        r.zoom_in(1.5, 0.0, 0.0);
        r.to_page_top(1);
        r.set_presentation(true);
        for i in 0..3 {
            r.to_page_top(i);
            assert_eq!(r.on_screen().next(), Some(i));
            let o = r.in_window(i);
            assert!((o.w - 1600.0).abs() < 1.0 || (o.h - 900.0).abs() < 1.0);
            assert!(o.x >= -0.5 && o.y >= -0.5);
        }
        r.set_presentation(false);
        assert_eq!((r.current(), r.zoom_level()), (2, 1.5));
    }

    #[test]
    fn nonsense_sizes_and_blank_document_survive() {
        let mut r = Arrangement::fresh(&[f64::NAN, -5.0, 0.0], &[0.0, f64::INFINITY, 3.0]);
        r.set_window(0.0, 0.0, 0.0, -1.0, -1.0);
        r.set_window(500.0, 500.0, 1.0, 16.0, 12.0);
        assert!(r.in_window(0).w > 0.0);
        let mut p = Arrangement::fresh(&[], &[]);
        p.set_window(500.0, 500.0, 1.0, 16.0, 12.0);
        p.to_page_top(3);
        p.zoom_in(2.0, 1.0, 1.0);
        p.turn(1);
        assert_eq!((p.on_screen(), p.current()), (0..0, 0));
        assert!(p.from_window(1.0, 1.0).is_none());
    }

    #[test]
    fn one_wide_page_keeps_others() {
        let mut r = Arrangement::fresh(&[595.0, 595.0, 2000.0, 595.0], &[842.0; 4]);
        r.set_window(800.0, 600.0, 1.0, 16.0, 12.0);
        assert_eq!((r.in_window(0).x, r.content_breadth()), (16.0, 800.0));
        r.to_page_top(2);
        assert!(r.content_breadth() > 2000.0);
        assert!((r.in_window(2).x + r.in_window(2).w / 2.0 - 400.0).abs() <= 1.0, "a wide one starts in the middle");
        r.shift_to(0.0, r.offset().1);
        assert_eq!((r.in_window(2).x, r.offset().0), (16.0, 0.0));
        r.shift_to(1e9, r.offset().1);
        assert!((r.in_window(2).x + r.in_window(2).w - 784.0).abs() <= 1.0);
        r.to_page_top(0);
        assert_eq!(r.in_window(0).x, 16.0);
    }

    #[test]
    fn size_swap_keeps_spot() {
        let mut r = a4(10);
        r.to_page_top(8);
        r.replace_sizes(&[595.0; 12], &[842.0; 12]);
        assert_eq!(r.current(), 8);
        r.replace_sizes(&[595.0; 3], &[842.0; 3]);
        assert_eq!(r.current(), 2);
    }
}
