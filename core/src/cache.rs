// SPDX-FileCopyrightText: 2026 Leven OS contributors
// SPDX-License-Identifier: GPL-3.0-or-later
//! What to render in what order, keep or drop; pages being rendered count to the limit

use crate::most::{Rectangle, Picture, Todo};
use crate::arrangement::Arrangement;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

/// Ids never repeat across documents, so a late image cannot be confused
static FOLLOWING_ID: AtomicU64 = AtomicU64::new(1);

/// Up to this size a page is one image, larger is tiled
const WHOLE_UP_TO: u32 = 2048;
pub const TILE: u32 = 1024;
const IS_COARSE: f64 = 320.0;
const SURROUNDINGS_RATIO: f64 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Key {
    side: u32,
    is_coarse: bool,
    pw: u32,
    ph: u32,
    dx: u32,
    dy: u32,
    turn_angle: u8,
    dark_ones: bool,
    version: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Drawing,
    Done,
    Failed,
}

struct Record {
    key: Key,
    bytes: u64,
    used: u64,
    status: Status,
}

pub struct Cache {
    ceiling: u64,
    taken: u64,
    records: HashMap<u64, Record>,
    by_key: HashMap<Key, u64>,
    wanted: Vec<Key>,
    wanted_set: HashSet<Key>,
    on_screen: Range<usize>,
    sidebar: Range<usize>,
    clock: u64,
    version: u32,
    pub dark_ones: bool,
    latest_y: f64,
    down: bool,
}

fn cutout(k: &Key) -> (u32, u32, u32, u32) {
    if k.is_coarse || (k.pw <= WHOLE_UP_TO && k.ph <= WHOLE_UP_TO) {
        return (0, 0, k.pw, k.ph);
    }
    let (x, y) = (k.dx * TILE, k.dy * TILE);
    (x, y, TILE.min(k.pw - x), TILE.min(k.ph - y))
}
fn bytes(k: &Key) -> u64 {
    let (_, _, w, h) = cutout(k);
    w as u64 * h as u64 * 4
}

impl Cache {
    pub fn fresh_one(ceiling: u64) -> Self {
        Cache {
            ceiling,
            taken: 0,
            records: HashMap::new(),
            by_key: HashMap::new(),
            wanted: Vec::new(),
            wanted_set: HashSet::new(),
            on_screen: 0..0,
            sidebar: 0..0,
            clock: 0,
            version: 0,
            dark_ones: false,
            latest_y: 0.0,
            down: true,
        }
    }

    pub fn taken(&self) -> u64 {
        self.taken
    }
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.records.len()
    }
    pub fn set_sidebar(&mut self, r: Range<usize>) {
        self.sidebar = r
    }
    /// File changed: old images stay visible until new ones exist
    pub fn new_version(&mut self) {
        self.version += 1
    }

    fn coarse_key(&self, r: &Arrangement, i: usize) -> Key {
        let (s, v) = r.extent(i);
        let m = IS_COARSE * r.dpr().max(1.0) / s.max(v);
        Key {
            side: i as u32,
            is_coarse: true,
            pw: (s * m).round().max(1.0) as u32,
            ph: (v * m).round().max(1.0) as u32,
            dx: 0,
            dy: 0,
            turn_angle: r.turn_angle(),
            dark_ones: self.dark_ones,
            version: self.version,
        }
    }

    /// Sharp tiles of a page within the window band, with distance from window center
    fn sharp(&self, r: &Arrangement, i: usize, above: f64, pod: f64, destination: &mut Vec<(f64, Key)>) {
        let (pw, ph) = r.pixels(i);
        let o = r.in_window(i);
        let (breadth, tallness) = r.window();
        let d = r.dpr();
        let k = Key { side: i as u32, is_coarse: false, pw, ph, dx: 0, dy: 0, turn_angle: r.turn_angle(), dark_ones: self.dark_ones, version: self.version };
        let (x1, x2) = ((-o.x * d).max(0.0), ((breadth - o.x) * d).min(pw as f64));
        let (y1, y2) = (((-above - o.y) * d).max(0.0), ((tallness + pod - o.y) * d).min(ph as f64));
        if x2 <= x1 || y2 <= y1 {
            return;
        }
        let (sx, sy) = ((breadth / 2.0 - o.x) * d, (tallness / 2.0 - o.y) * d);
        if pw <= WHOLE_UP_TO && ph <= WHOLE_UP_TO {
            return destination.push(((ph as f64 / 2.0 - sy).abs(), k));
        }
        let t = TILE as f64;
        for dy in (y1 / t) as u32..(y2 / t).ceil() as u32 {
            for dx in (x1 / t) as u32..(x2 / t).ceil() as u32 {
                let dist = ((dx as f64 + 0.5) * t - sx).hypot((dy as f64 + 0.5) * t - sy);
                destination.push((dist, Key { dx, dy, ..k }))
            }
        }
    }

    fn je(&self, k: &Key) -> bool {
        self.by_key.get(k).is_some_and(|id| self.records[id].status != Status::Drawing)
    }

    /// Rebuilds the wanted list by priority, called after every view change
    pub fn schedule(&mut self, r: &Arrangement) {
        let y = r.offset().1;
        if (y - self.latest_y).abs() > 0.5 {
            self.down = y > self.latest_y;
            self.latest_y = y;
        }
        self.on_screen = r.on_screen();
        let n = r.count();
        let mut plan = Vec::new();

        // 1. Coarse previews of visible pages that have nothing yet
        let mut with_image = HashSet::new();
        for z in self.records.values() {
            if z.status == Status::Done && z.key.turn_angle == r.turn_angle() {
                with_image.insert(z.key.side as usize);
            }
        }
        plan.extend(self.on_screen.clone().filter(|i| !with_image.contains(i)).map(|i| self.coarse_key(r, i)));

        // 2. Sharp visible parts, from the window center
        let mut sharp = Vec::new();
        for i in self.on_screen.clone() {
            self.sharp(r, i, 0.0, 0.0, &mut sharp)
        }
        sharp.sort_by(|a, b| a.0.total_cmp(&b.0));
        plan.extend(sharp.into_iter().map(|(_, k)| k));
        let important_count = plan.len();

        // 3. Sidebar previews, 4. coarse previews of neighbors
        plan.extend((self.sidebar.start.min(n)..self.sidebar.end.min(n)).map(|i| self.coarse_key(r, i)));
        let neighbors = self.on_screen.start.saturating_sub(2)..(self.on_screen.end + 2).min(n);
        plan.extend(neighbors.map(|i| self.coarse_key(r, i)));

        // 5. Sharp surroundings, more in the reading direction
        let v = r.window().1;
        let (above, pod) = if self.down { (v * 0.5, v) } else { (v, v * 0.5) };
        let mut surroundings = Vec::new();
        for i in r.span(above, pod) {
            self.sharp(r, i, above, pod, &mut surroundings)
        }
        surroundings.sort_by(|a, b| a.0.total_cmp(&b.0));
        plan.extend(surroundings.into_iter().map(|(_, k)| k));

        self.wanted.clear();
        self.wanted_set.clear();
        let mut sum = 0;
        for (order, k) in plan.into_iter().enumerate() {
            let clamp = if order < important_count { self.ceiling } else { (self.ceiling as f64 * SURROUNDINGS_RATIO) as u64 };
            if sum + bytes(&k) > clamp || !self.wanted_set.insert(k) {
                continue;
            }
            sum += bytes(&k);
            self.wanted.push(k);
        }
    }

    /// Frees space for an image of given priority, unneeded and least recently used first
    fn release(&mut self, how_many: u64, order: usize, discarded: &mut Vec<u64>) -> bool {
        while self.taken + how_many > self.ceiling {
            let mut victim: Option<((u8, u64), u64)> = None;
            for (id, z) in &self.records {
                if z.status != Status::Done || self.wanted_set.contains(&z.key) {
                    continue;
                }
                let shown = self.on_screen.contains(&(z.key.side as usize));
                let cost = (shown as u8, z.used);
                if victim.is_none_or(|(c, _)| cost < c) {
                    victim = Some((cost, *id))
                }
            }
            // All remaining are wanted: the least important yields only to a more important one
            let id = victim.map(|(_, id)| id).or_else(|| {
                self.wanted.iter().skip(order + 1).rev().find_map(|k| {
                    self.by_key.get(k).copied().filter(|id| self.records[id].status == Status::Done)
                })
            });
            match id {
                Some(id) => {
                    self.remove(id);
                    discarded.push(id)
                }
                None => return false,
            }
        }
        true
    }

    fn remove(&mut self, id: u64) {
        if let Some(z) = self.records.remove(&id) {
            self.taken -= z.bytes;
            self.by_key.remove(&z.key);
        }
    }

    /// Most important missing image, id 0 = nothing; `only_coarse` skips sharp ones
    pub fn following_todo(&mut self, only_coarse: bool) -> Todo {
        let mut u = Todo::default();
        for order in 0..self.wanted.len() {
            let k = self.wanted[order];
            if self.by_key.contains_key(&k) || (only_coarse && !k.is_coarse) {
                continue;
            }
            if !self.release(bytes(&k), order, &mut u.to_discard) {
                break;
            }
            let id = FOLLOWING_ID.fetch_add(1, Ordering::Relaxed);
            self.taken += bytes(&k);
            self.clock += 1;
            self.records.insert(id, Record { key: k, bytes: bytes(&k), used: self.clock, status: Status::Drawing });
            self.by_key.insert(k, id);
            let (x, y, w, h) = cutout(&k);
            u.id = id;
            (u.side, u.is_coarse, u.turn_angle, u.dark_ones) = (k.side, k.is_coarse, k.turn_angle, k.dark_ones);
            (u.breadth, u.tallness, u.x, u.y, u.w, u.h) = (k.pw, k.ph, x, y, w, h);
            break;
        }
        u
    }

    /// Is the image being rendered still needed? Otherwise it is cancelled
    pub fn is_needed(&self, id: u64) -> bool {
        self.records.get(&id).is_some_and(|z| self.wanted_set.contains(&z.key))
    }
    pub fn done(&mut self, id: u64) -> bool {
        self.clock += 1;
        let h = self.clock;
        self.records.get_mut(&id).is_some_and(|z| {
            z.status = Status::Done;
            z.used = h;
            true
        })
    }
    pub fn cancelled(&mut self, id: u64) {
        self.remove(id)
    }
    /// Page failed to render, remembered so it is not retried forever
    pub fn failed(&mut self, id: u64) {
        if let Some(z) = self.records.get_mut(&id) {
            self.taken -= z.bytes;
            z.bytes = 0;
            z.status = Status::Failed;
        }
    }
    pub fn all_sharp(&self, r: &Arrangement) -> bool {
        let mut o = Vec::new();
        self.on_screen.clone().for_each(|i| self.sharp(r, i, 0.0, 0.0, &mut o));
        o.iter().all(|(_, k)| self.je(k))
    }

    /// What to draw, bottom up: coarse, stretched old, sharp
    pub fn images(&mut self, r: &Arrangement) -> Vec<Picture> {
        self.clock += 1;
        let clock = self.clock;
        let mut by_pages: HashMap<usize, Vec<u64>> = HashMap::new();
        for (id, z) in &self.records {
            let i = z.key.side as usize;
            if z.status == Status::Done && z.key.turn_angle == r.turn_angle() && self.on_screen.contains(&i) {
                by_pages.entry(i).or_default().push(*id)
            }
        }
        let mut ven = Vec::new();
        for i in self.on_screen.clone() {
            let Some(mut ids) = by_pages.remove(&i) else { continue };
            let (pw, ph) = r.pixels(i);
            let mut required = Vec::new();
            self.sharp(r, i, 0.0, 0.0, &mut required);
            let is_done = required.iter().all(|(_, k)| self.by_key.get(k).is_some_and(|id| self.records[id].status == Status::Done));
            let is_current = |k: &Key| !k.is_coarse && k.pw == pw && k.ph == ph && k.dark_ones == self.dark_ones && k.version == self.version;
            if is_done {
                ids.retain(|id| is_current(&self.records[id].key))
            }
            ids.sort_by_key(|id| {
                let k = &self.records[id].key;
                (is_current(k), !k.is_coarse, k.version, k.dark_ones == self.dark_ones, u32::MAX - k.pw.abs_diff(pw), k.dy, k.dx)
            });
            let o = r.in_window(i);
            let (breadth, tallness) = r.window();
            for id in ids {
                let z = self.records.get_mut(&id).unwrap();
                let (x, y, w, h) = cutout(&z.key);
                let (mx, my) = (o.w / z.key.pw as f64, o.h / z.key.ph as f64);
                let destination = Rectangle { x: o.x + x as f64 * mx, y: o.y + y as f64 * my, w: w as f64 * mx, h: h as f64 * my };
                if destination.x < breadth && destination.y < tallness && destination.x + destination.w > 0.0 && destination.y + destination.h > 0.0 {
                    z.used = clock;
                    ven.push(Picture { id, destination })
                }
            }
        }
        ven
    }

    pub fn preview(&mut self, side: usize, turn_angle: u8) -> u64 {
        self.clock += 1;
        let h = self.clock;
        let dark_ones = self.dark_ones;
        let best = self
            .records
            .iter_mut()
            .filter(|(_, z)| z.key.is_coarse && z.key.side as usize == side && z.status == Status::Done && z.key.turn_angle == turn_angle)
            .max_by_key(|(_, z)| (z.key.version, z.key.dark_ones == dark_ones));
        best.map_or(0, |(id, z)| {
            z.used = h;
            *id
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MB: u64 = 1 << 20;

    fn r(n: usize) -> Arrangement {
        let mut r = Arrangement::fresh(&vec![595.0; n], &vec![842.0; n]);
        r.set_window(1000.0, 800.0, 1.0, 16.0, 12.0);
        r
    }
    /// Renders everything planned and checks the limit
    fn finish_drawing(m: &mut Cache) -> Vec<Todo> {
        let mut ven = vec![];
        loop {
            let u = m.following_todo(false);
            assert!(m.taken() <= m.ceiling, "limit exceeded: {}", m.taken());
            if u.id == 0 {
                return ven;
            }
            assert!(m.done(u.id));
            ven.push(u);
            assert!(ven.len() < 5000);
        }
    }

    #[test]
    fn coarse_then_sharp_then_surroundings() {
        let (mut m, r) = (Cache::fresh_one(200 * MB), r(20));
        m.schedule(&r);
        let u = finish_drawing(&mut m);
        assert!(u[0].is_coarse && u[0].side == 0);
        assert!(!u[1].is_coarse && u[1].side == 0);
        assert!(u.iter().any(|u| !u.is_coarse && u.side == 1), "pre-renders the next page");
        assert!(m.all_sharp(&r));
        assert_eq!(m.images(&r).len(), 1, "a finished page is drawn with one image");
    }

    #[test]
    fn cap_holds_across_thousands_of_pages() {
        let (mut m, mut r) = (Cache::fresh_one(40 * MB), r(2000));
        for y in 0..600 {
            r.shift_to(0.0, y as f64 * 4001.0);
            m.schedule(&r);
            finish_drawing(&mut m);
            assert!(m.all_sharp(&r), "visible ones must always be sharp");
        }
        assert!(m.count() < 200);
    }

    #[test]
    fn zoom_keeps_stretched_old_version() {
        let (mut m, mut r) = (Cache::fresh_one(200 * MB), r(3));
        m.schedule(&r);
        finish_drawing(&mut m);
        r.zoom_in(1.7, 500.0, 400.0);
        m.schedule(&r);
        let o = m.images(&r);
        assert!(o.len() >= 2);
        let side = r.in_window(0);
        assert!(o.iter().filter(|o| (o.destination.w - side.w).abs() < 0.01).count() >= 2, "old images fill the whole page");
        assert!(!m.all_sharp(&r));
        finish_drawing(&mut m);
        assert_eq!(m.images(&r).len(), r.on_screen().len());
    }

    #[test]
    fn large_zoom_uses_tiles() {
        let (mut m, mut r) = (Cache::fresh_one(160 * MB), r(3));
        r.zoom_in(16.0, 500.0, 400.0);
        m.schedule(&r);
        let u = finish_drawing(&mut m);
        assert!(u.iter().filter(|u| !u.is_coarse).all(|u| u.w <= TILE && u.h <= TILE));
        assert!(u.iter().filter(|u| !u.is_coarse).count() < 20);
        assert!(m.all_sharp(&r));
        let area: f64 = m.images(&r).iter().map(|o| {
            let (x1, x2) = (o.destination.x.max(0.0), (o.destination.x + o.destination.w).min(1000.0));
            let (y1, y2) = (o.destination.y.max(0.0), (o.destination.y + o.destination.h).min(800.0));
            (x2 - x1).max(0.0) * (y2 - y1).max(0.0)
        }).sum();
        assert!((area - 800_000.0).abs() < 1.0, "{area}");
    }

    #[test]
    fn unneeded_drawing_is_detected() {
        let (mut m, mut r) = (Cache::fresh_one(100 * MB), r(500));
        m.schedule(&r);
        let u = m.following_todo(false);
        assert!(m.is_needed(u.id));
        r.to_page_top(400);
        m.schedule(&r);
        assert!(!m.is_needed(u.id));
        let pred = m.taken();
        m.cancelled(u.id);
        assert!(m.taken() < pred && !m.is_needed(u.id));
    }

    #[test]
    fn failed_page_is_not_retried() {
        let (mut m, r) = (Cache::fresh_one(100 * MB), r(1));
        m.schedule(&r);
        for _ in 0..2 {
            let u = m.following_todo(false);
            assert!(u.id != 0);
            m.failed(u.id);
        }
        assert_eq!(m.following_todo(false).id, 0);
        assert_eq!(m.taken(), 0);
        assert!(m.all_sharp(&r));
    }

    #[test]
    fn dark_pages_redraw_and_sidebar_previews() {
        let (mut m, r) = (Cache::fresh_one(100 * MB), r(50));
        m.set_sidebar(30..36);
        m.schedule(&r);
        finish_drawing(&mut m);
        assert!((30..36).all(|i| m.preview(i, 0) != 0) && m.preview(45, 0) == 0);
        m.dark_ones = true;
        m.schedule(&r);
        assert!(!m.all_sharp(&r) && !m.images(&r).is_empty());
        assert!(finish_drawing(&mut m).iter().all(|u| u.dark_ones));
    }

    #[test]
    fn small_cap_does_not_loop() {
        let (mut m, mut r) = (Cache::fresh_one(2 * MB), r(10));
        r.zoom_in(2.0, 0.0, 0.0);
        m.schedule(&r);
        finish_drawing(&mut m);
        assert!(m.taken() <= 2 * MB);
    }
}
