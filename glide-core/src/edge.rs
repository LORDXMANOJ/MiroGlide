//! Edge detection (PC side) and phone-cursor tracking (phone side). Pure logic, unit-tested.
//!
//! `edge` is the PC screen edge where the phone "sits" (or every edge, with `all_edges`).
//! Deliberately pushing the PC cursor into it enters the phone at the facing phone edge
//! (PC right -> phone left, PC top -> phone bottom, ...). On the phone, pushing past an exit
//! edge by `overshoot_px` comes back to the PC.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];

    pub fn opposite(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }

    fn idx(self) -> usize {
        match self {
            Edge::Left => 0,
            Edge::Right => 1,
            Edge::Top => 2,
            Edge::Bottom => 3,
        }
    }

    /// This edge's bit in `GlideSettings::edges`.
    pub fn bit(self) -> u8 {
        1 << self.idx()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    /// Exclusive.
    pub right: i32,
    /// Exclusive.
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GlideSettings {
    /// The main PC edge (used when `edges` is empty).
    pub edge: Edge,
    /// Every PC edge leads to the phone (same as `edges` = all four).
    #[serde(default)]
    pub all_edges: bool,
    /// Any combination of PC edges that lead to the phone, as a bit mask (`Edge::bit`).
    /// 0 = just `edge`. Each entry edge comes out at the facing phone edge.
    #[serde(default)]
    pub edges: u8,
    pub dwell_ms: u64,
    /// Multiplier from PC mouse counts to phone HID counts.
    pub speed: f32,
    /// Accumulated overshoot (phone px) past an exit edge that triggers release.
    pub overshoot_px: f32,
    /// Phone px per HID count. `None` = measure the phone on start (see `calibrate`).
    #[serde(default)]
    pub px_per_count: Option<f32>,
    /// Clipboard follows the cursor: PC text goes to the phone on entry, phone text comes back
    /// on return. On by default.
    #[serde(default = "default_true")]
    pub sync_clipboard: bool,
}

fn default_true() -> bool {
    true
}

impl Default for GlideSettings {
    fn default() -> Self {
        Self {
            edge: Edge::Right,
            all_edges: false,
            edges: 0,
            dwell_ms: 150,
            speed: 1.0,
            overshoot_px: 40.0,
            px_per_count: None,
            sync_clipboard: true,
        }
    }
}

impl GlideSettings {
    /// PC edges that lead to the phone.
    pub fn entry_edges(&self) -> Vec<Edge> {
        if self.all_edges {
            return Edge::ALL.to_vec();
        }
        let picked: Vec<Edge> = Edge::ALL.into_iter().filter(|e| self.edges & e.bit() != 0).collect();
        if picked.is_empty() { vec![self.edge] } else { picked }
    }

    pub fn is_entry(&self, e: Edge) -> bool {
        self.entry_edges().contains(&e)
    }

    /// Phone edges that lead back to the PC: for each entry edge, the phone edge facing it and
    /// the far edge on the same side (so with the phone on the right, both its left and right
    /// edges come back).
    pub fn exit_edges(&self) -> [bool; 4] {
        let mut exits = [false; 4];
        for e in self.entry_edges() {
            exits[e.opposite().idx()] = true; // the phone edge facing that PC edge
        }
        exits
    }

    /// PC edge to come back to after leaving the phone through `phone_edge`: the PC edge facing
    /// it when that is an entry edge, otherwise the entry edge on the same side.
    pub fn return_edge_for(&self, phone_edge: Edge) -> Edge {
        if self.is_entry(phone_edge.opposite()) {
            phone_edge.opposite()
        } else if self.is_entry(phone_edge) {
            phone_edge
        } else {
            self.entry_edges()[0]
        }
    }

    /// Bit mask for a set of edges (for `edges`).
    pub fn mask(edges: &[Edge]) -> u8 {
        edges.iter().fold(0, |m, e| m | e.bit())
    }
}

/// Mouse counts the user must push "into" the edge before entering the phone.
pub const MIN_PUSH: i32 = 60;
/// Pixels at each end of the edge that never trigger entry.
pub const CORNER_PX: i32 = 40;

fn along_on(edge: Edge, p: (i32, i32), rect: &Rect) -> f32 {
    let (v, lo, len) = match edge {
        Edge::Left | Edge::Right => (p.1, rect.top, rect.height()),
        Edge::Top | Edge::Bottom => (p.0, rect.left, rect.width()),
    };
    ((v - lo) as f32 / len.max(1) as f32).clamp(0.0, 1.0)
}

/// Decides when the PC cursor has been pushed into an entry edge deliberately.
pub struct EdgeDetector {
    edges: Vec<Edge>,
    rect: Rect,
    dwell_ms: u64,
    /// The edge currently being pushed, with when the push started.
    active: Option<Edge>,
    since: Option<u64>,
    last_push: u64,
    pushed: i32,
}

impl EdgeDetector {
    /// Single entry edge.
    pub fn new(edge: Edge, rect: Rect, dwell_ms: u64) -> Self {
        Self::with_edges(vec![edge], rect, dwell_ms)
    }

    pub fn with_edges(edges: Vec<Edge>, rect: Rect, dwell_ms: u64) -> Self {
        Self { edges, rect, dwell_ms, active: None, since: None, last_push: 0, pushed: 0 }
    }

    /// The configured entry edges (one, some, or all four).
    pub fn from_settings(s: &GlideSettings, rect: Rect) -> Self {
        Self::with_edges(s.entry_edges(), rect, s.dwell_ms)
    }

    fn at_edge(&self, edge: Edge, p: (i32, i32)) -> bool {
        match edge {
            Edge::Left => p.0 <= self.rect.left,
            Edge::Right => p.0 >= self.rect.right - 1,
            Edge::Top => p.1 <= self.rect.top,
            Edge::Bottom => p.1 >= self.rect.bottom - 1,
        }
    }

    fn outward(edge: Edge, dx: i32, dy: i32) -> Option<i32> {
        let v = match edge {
            Edge::Left => -dx,
            Edge::Right => dx,
            Edge::Top => -dy,
            Edge::Bottom => dy,
        };
        (v > 0).then_some(v)
    }

    /// True if the cursor is within `CORNER_PX` of either end of the edge. Corners hold things
    /// people aim for (close buttons, the clock, scrollbar arrows), so they never enter the phone.
    fn in_corner(&self, edge: Edge, p: (i32, i32)) -> bool {
        let (v, lo, hi) = match edge {
            Edge::Left | Edge::Right => (p.1, self.rect.top, self.rect.bottom),
            Edge::Top | Edge::Bottom => (p.0, self.rect.left, self.rect.right),
        };
        v < lo + CORNER_PX || v >= hi - CORNER_PX
    }

    /// Fraction (0..1) along the (first) configured edge where the cursor is.
    pub fn along(&self, p: (i32, i32)) -> f32 {
        along_on(self.edges[0], p, &self.rect)
    }

    fn reset(&mut self) {
        self.active = None;
        self.since = None;
        self.pushed = 0;
    }

    /// Feed one raw mouse delta with the current cursor position and a millisecond clock.
    /// Returns the PC edge and the fraction along it when the user has deliberately pushed into
    /// an entry edge: for at least `dwell_ms` AND by at least `MIN_PUSH` mouse counts, away from
    /// the corners. Merely reaching the edge (to click a scrollbar, say) never enters the phone.
    pub fn on_raw_edge(&mut self, dx: i32, dy: i32, cursor: (i32, i32), now_ms: u64) -> Option<(Edge, f32)> {
        let edge = self
            .edges
            .iter()
            .copied()
            .find(|&e| self.at_edge(e, cursor) && !self.in_corner(e, cursor));
        let Some(edge) = edge else {
            self.reset();
            return None;
        };
        if self.active != Some(edge) {
            self.reset();
            self.active = Some(edge);
        }
        if let Some(v) = Self::outward(edge, dx, dy) {
            self.last_push = now_ms;
            self.pushed += v;
            let start = *self.since.get_or_insert(now_ms);
            if now_ms - start >= self.dwell_ms && self.pushed >= MIN_PUSH {
                self.reset();
                return Some((edge, along_on(edge, cursor, &self.rect)));
            }
        } else if now_ms.saturating_sub(self.last_push) > 300 {
            // Backed off or idle: restart.
            self.since = None;
            self.pushed = 0;
        }
        None
    }

    /// Like `on_raw_edge`, returning only the fraction along the edge.
    pub fn on_raw(&mut self, dx: i32, dy: i32, cursor: (i32, i32), now_ms: u64) -> Option<f32> {
        self.on_raw_edge(dx, dy, cursor, now_ms).map(|(_, a)| a)
    }

    /// PC cursor position just inside the (first) configured edge, at `along`.
    pub fn return_position(&self, along: f32) -> (i32, i32) {
        self.return_position_on(self.edges[0], along)
    }

    /// PC cursor position just inside `edge`, at `along` (used on release).
    pub fn return_position_on(&self, edge: Edge, along: f32) -> (i32, i32) {
        let a = along.clamp(0.0, 1.0);
        let x = self.rect.left + (a * (self.rect.width() - 1) as f32) as i32;
        let y = self.rect.top + (a * (self.rect.height() - 1) as f32) as i32;
        match edge {
            Edge::Left => (self.rect.left + 2, y),
            Edge::Right => (self.rect.right - 3, y),
            Edge::Top => (x, self.rect.top + 2),
            Edge::Bottom => (x, self.rect.bottom - 3),
        }
    }
}

/// The phone cursor (exact in overlay mode, an estimate in Android-pointer mode).
pub struct PhonePointer {
    /// Phone edge the cursor entered from (the one facing the PC).
    return_edge: Edge,
    w: f32,
    h: f32,
    x: f32,
    y: f32,
    /// Which phone edges lead back to the PC.
    exits: [bool; 4],
    overshoot: [f32; 4],
    limit: f32,
    last_exit: Option<Edge>,
}

impl PhonePointer {
    /// Enter from `pc_edge`: the cursor appears at the facing phone edge. By default both the
    /// facing side and the far side lead back to the PC.
    pub fn enter(pc_edge: Edge, along: f32, w: u32, h: u32, overshoot_px: f32) -> Self {
        let (w, h) = (w as f32, h as f32);
        let a = along.clamp(0.0, 1.0);
        let (x, y) = match pc_edge {
            Edge::Right => (0.0, a * h),
            Edge::Left => (w, a * h),
            Edge::Bottom => (a * w, 0.0),
            Edge::Top => (a * w, h),
        };
        let entry = pc_edge.opposite();
        let mut exits = [false; 4];
        exits[entry.idx()] = true;
        Self { return_edge: entry, w, h, x, y, exits, overshoot: [0.0; 4], limit: overshoot_px, last_exit: None }
    }

    /// Every phone edge leads back to the PC (for "all edges" mode).
    pub fn with_all_exits(mut self) -> Self {
        self.exits = [true; 4];
        self
    }

    /// The phone edges that lead back to the PC for these settings.
    pub fn with_exits_for(mut self, s: &GlideSettings) -> Self {
        self.exits = s.exit_edges();
        self
    }

    pub fn position(&self) -> (f32, f32) {
        (self.x, self.y)
    }

    /// The phone edge the cursor last left through (after `apply` returned true).
    pub fn exit_edge(&self) -> Edge {
        self.last_exit.unwrap_or(self.return_edge)
    }

    /// Fraction along the exit edge, for placing the PC cursor on release.
    pub fn along(&self) -> f32 {
        match self.exit_edge() {
            Edge::Left | Edge::Right => (self.y / self.h).clamp(0.0, 1.0),
            Edge::Top | Edge::Bottom => (self.x / self.w).clamp(0.0, 1.0),
        }
    }

    /// The phone rotated or resized: keep the cursor at the same relative spot.
    pub fn set_size(&mut self, w: u32, h: u32) {
        let (w, h) = (w as f32, h as f32);
        if w > 0.0 && h > 0.0 && (w != self.w || h != self.h) {
            self.x = (self.x / self.w * w).clamp(0.0, w);
            self.y = (self.y / self.h * h).clamp(0.0, h);
            self.w = w;
            self.h = h;
        }
    }

    pub fn size(&self) -> (f32, f32) {
        (self.w, self.h)
    }

    fn gap(&self, edge: Edge) -> f32 {
        match edge {
            Edge::Left => self.x,
            Edge::Right => self.w - self.x,
            Edge::Top => self.y,
            Edge::Bottom => self.h - self.y,
        }
    }

    /// Replace the estimate with a measured position (live re-sync). Overshoot toward any edge
    /// the cursor turns out not to be touching is discarded.
    pub fn resync(&mut self, x: f32, y: f32) {
        self.x = x.clamp(0.0, self.w);
        self.y = y.clamp(0.0, self.h);
        for e in Edge::ALL {
            if self.gap(e) > 1.0 {
                self.overshoot[e.idx()] = 0.0;
            }
        }
    }

    /// Move without ever leaving the phone (used while a mouse button is held, so a drag or a
    /// long-press near the edge never throws the user back to the PC).
    pub fn move_within(&mut self, dx: f32, dy: f32) {
        self.x = (self.x + dx).clamp(0.0, self.w);
        self.y = (self.y + dy).clamp(0.0, self.h);
        self.overshoot = [0.0; 4];
    }

    /// Apply a phone-space delta. Returns true when the user has pushed past an exit edge far
    /// enough to go back to the PC; `exit_edge()` then says which one.
    pub fn apply(&mut self, dx: f32, dy: f32) -> bool {
        let (nx, ny) = (self.x + dx, self.y + dy);
        self.x = nx.clamp(0.0, self.w);
        self.y = ny.clamp(0.0, self.h);
        let (w, h, limit) = (self.w, self.h, self.limit);
        for e in Edge::ALL {
            if !self.exits[e.idx()] {
                continue;
            }
            // Overshoot = how far the user tried to go past the edge, counting only the part
            // beyond it; moving back away from that edge resets it.
            let (past, toward) = match e {
                Edge::Left => ((-nx).max(0.0), -dx),
                Edge::Right => ((nx - w).max(0.0), dx),
                Edge::Top => ((-ny).max(0.0), -dy),
                Edge::Bottom => ((ny - h).max(0.0), dy),
            };
            let acc = &mut self.overshoot[e.idx()];
            if past > 0.0 && toward > 0.0 {
                *acc += toward.min(past);
            } else if toward < 0.0 {
                *acc = 0.0;
            }
            if *acc >= limit {
                self.last_exit = Some(e);
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn dwell_required_at_edge() {
        let mut d = EdgeDetector::new(Edge::Right, R, 150);
        assert_eq!(d.on_raw(30, 0, (1919, 540), 0), None);
        assert_eq!(d.on_raw(30, 0, (1919, 540), 100), None);
        let a = d.on_raw(30, 0, (1919, 540), 160).unwrap();
        assert!((a - 0.5).abs() < 0.01);
    }

    #[test]
    fn a_light_touch_of_the_edge_does_not_enter() {
        // Reaching the edge to click a scrollbar: long enough, but only a small push.
        let mut d = EdgeDetector::new(Edge::Right, R, 150);
        for t in (0..400).step_by(50) {
            assert_eq!(d.on_raw(2, 0, (1919, 540), t), None);
        }
        // A strong flick that is too short also doesn't enter.
        let mut d = EdgeDetector::new(Edge::Right, R, 150);
        assert_eq!(d.on_raw(200, 0, (1919, 540), 0), None);
        assert_eq!(d.on_raw(200, 0, (1919, 540), 40), None);
    }

    #[test]
    fn corners_never_enter() {
        let mut d = EdgeDetector::new(Edge::Right, R, 0);
        for y in [0, 10, 39, 1041, 1079] {
            for t in 0..5 {
                assert_eq!(d.on_raw(100, 0, (1919, y), t * 100), None, "y={y}");
            }
        }
        assert!(d.on_raw(100, 0, (1919, 40), 600).is_some(), "just outside the corner zone");
    }

    #[test]
    fn not_at_edge_or_wrong_direction_never_enters() {
        let mut d = EdgeDetector::new(Edge::Right, R, 150);
        for t in (0..1000).step_by(20) {
            assert_eq!(d.on_raw(5, 0, (1000, 500), t), None);
            assert_eq!(d.on_raw(-5, 0, (1919, 500), t), None);
        }
    }

    #[test]
    fn backing_off_resets_dwell() {
        let mut d = EdgeDetector::new(Edge::Right, R, 150);
        d.on_raw(40, 0, (1919, 500), 0);
        d.on_raw(-5, 0, (1919, 500), 100);
        d.on_raw(-5, 0, (1919, 500), 450); // idle > 300ms since last push
        assert_eq!(d.on_raw(40, 0, (1919, 500), 460), None, "dwell restarted");
        assert!(d.on_raw(40, 0, (1919, 500), 620).is_some());
    }

    #[test]
    fn all_edges_detect() {
        for (e, p, dx, dy) in [
            (Edge::Left, (0, 300), -60, 0),
            (Edge::Top, (300, 0), 0, -60),
            (Edge::Bottom, (300, 1079), 0, 60),
        ] {
            let mut d = EdgeDetector::new(e, R, 0);
            assert!(d.on_raw(dx, dy, p, 1).is_some(), "{e:?}");
        }
    }

    #[test]
    fn return_position_is_inside_the_edge() {
        let d = EdgeDetector::new(Edge::Right, R, 150);
        let (x, y) = d.return_position(0.25);
        assert!(x < 1919 && x > 1900);
        assert!((y - 270).abs() <= 1);
    }

    #[test]
    fn phone_pointer_enters_opposite_edge() {
        let p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        assert_eq!(p.position(), (0.0, 1400.0));
        let p = PhonePointer::enter(Edge::Left, 0.25, 1272, 2800, 40.0);
        assert_eq!(p.position(), (1272.0, 700.0));
    }

    #[test]
    fn overshoot_releases_after_limit() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        // Pushing back toward the left (return) edge at x=0.
        assert!(!p.apply(-20.0, 0.0), "overshoot 20 < 40");
        assert!(p.apply(-20.0, 0.0), "overshoot 40 >= 40");
    }

    #[test]
    fn moving_into_phone_does_not_release_and_resets_overshoot() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        assert!(!p.apply(-30.0, 0.0)); // overshoot 30
        assert!(!p.apply(200.0, 0.0)); // away from edge resets
        assert!(!p.apply(-150.0, 0.0)); // back to ~50, not past edge
        assert!(!p.apply(-30.0, 0.0)); // overshoot only 0..: pos 50 -> 20, no overshoot
        assert!(!p.apply(-30.0, 0.0)); // 20 -> -10: overshoot 10
        assert!(p.apply(-35.0, 0.0)); // 45 total >= 40
    }

    #[test]
    fn resync_moves_estimate_and_clears_overshoot_off_edge() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        assert!(!p.apply(-30.0, 0.0)); // overshoot 30 at x=0
        p.resync(500.0, 900.0); // actually far from the edge
        assert_eq!(p.position(), (500.0, 900.0));
        assert!(!p.apply(-20.0, 0.0), "overshoot was reset, no release");
        p.resync(-50.0, 99999.0);
        assert_eq!(p.position(), (0.0, 2800.0), "clamped to the screen");
    }

    #[test]
    fn set_size_keeps_relative_position_on_rotation() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        p.apply(636.0, 0.0); // (636, 1400) = centre
        p.set_size(2800, 1272);
        assert_eq!(p.position(), (1400.0, 636.0));
        assert_eq!(p.size(), (2800.0, 1272.0));
    }

    #[test]
    fn far_edge_is_a_wall() {
        // Phone to the right of the PC: only the phone's left edge (facing the PC) leads back.
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        assert!(!p.apply(5000.0, 0.0), "pushing far past the right edge does not leave the phone");
        assert_eq!(p.position().0, 1272.0, "the cursor stops at the edge");
        assert!(!p.apply(-1272.0, 0.0));
        assert!(p.apply(-40.0, 0.0), "the facing edge still returns to the PC");
    }

    #[test]
    fn all_edges_mode_enters_from_every_pc_edge() {
        let s = GlideSettings { all_edges: true, dwell_ms: 0, ..GlideSettings::default() };
        for (cursor, dx, dy, want) in [
            ((960, 0), 0, -80, Edge::Top),
            ((1919, 540), 80, 0, Edge::Right),
            ((960, 1079), 0, 80, Edge::Bottom),
            ((0, 540), -80, 0, Edge::Left),
        ] {
            let mut d = EdgeDetector::from_settings(&s, R);
            let (edge, _) = d.on_raw_edge(dx, dy, cursor, 1).expect("enters");
            assert_eq!(edge, want);
        }
        // Single-edge mode ignores the other edges.
        let mut d = EdgeDetector::from_settings(&GlideSettings { dwell_ms: 0, ..GlideSettings::default() }, R);
        assert_eq!(d.on_raw_edge(0, -80, (960, 0), 1), None);
    }

    #[test]
    fn pc_top_enters_phone_bottom_and_phone_bottom_leads_back() {
        let mut p = PhonePointer::enter(Edge::Top, 0.5, 1272, 2800, 40.0).with_all_exits();
        assert_eq!(p.position(), (636.0, 2800.0), "PC top -> phone bottom");
        assert!(!p.apply(0.0, -500.0));
        assert!(!p.apply(0.0, 520.0)); // back at the bottom edge, 20 past
        assert!(p.apply(0.0, 20.0));
        assert_eq!(p.exit_edge(), Edge::Bottom);
        assert!((p.along() - 0.5).abs() < 0.001);
    }

    #[test]
    fn all_exits_include_top_and_bottom() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0).with_all_exits();
        assert!(!p.apply(0.0, -1400.0));
        assert!(p.apply(0.0, -40.0));
        assert_eq!(p.exit_edge(), Edge::Top);
        // Without all exits, top/bottom are walls.
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        assert!(!p.apply(0.0, -2000.0));
    }

    #[test]
    fn move_within_never_leaves_the_phone() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        p.move_within(-500.0, 0.0);
        assert_eq!(p.position(), (0.0, 1400.0));
        assert!(!p.apply(-30.0, 0.0), "overshoot was cleared while holding");
    }

    #[test]
    fn any_combination_of_edges() {
        // Right + Top only.
        let s = GlideSettings {
            edges: GlideSettings::mask(&[Edge::Right, Edge::Top]),
            dwell_ms: 0,
            ..GlideSettings::default()
        };
        assert_eq!(s.entry_edges(), vec![Edge::Right, Edge::Top]);
        let mut d = EdgeDetector::from_settings(&s, R);
        assert!(d.on_raw_edge(0, -80, (960, 0), 1).is_some(), "top enters");
        let mut d = EdgeDetector::from_settings(&s, R);
        assert_eq!(d.on_raw_edge(-80, 0, (0, 540), 1), None, "left does not");
        let mut d = EdgeDetector::from_settings(&s, R);
        assert_eq!(d.on_raw_edge(0, 80, (960, 1079), 1), None, "bottom does not");
        // Returns: leave the phone's left edge -> PC right; its bottom edge -> PC top;
        // its right edge (far side of the right-hand phone) -> PC right; its top -> PC top.
        assert_eq!(s.return_edge_for(Edge::Left), Edge::Right);
        assert_eq!(s.return_edge_for(Edge::Bottom), Edge::Top);
        assert_eq!(s.return_edge_for(Edge::Right), Edge::Right);
        assert_eq!(s.return_edge_for(Edge::Top), Edge::Top);
    }

    #[test]
    fn single_edge_returns_only_through_the_facing_side() {
        let s = GlideSettings::default(); // right only
        assert_eq!(s.exit_edges(), [true, false, false, false]); // phone's left edge only
        assert_eq!(s.return_edge_for(Edge::Left), Edge::Right);
        assert_eq!(s.return_edge_for(Edge::Right), Edge::Right);
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0).with_exits_for(&s);
        assert!(!p.apply(0.0, -5000.0), "top is a wall");
    }

    #[test]
    fn empty_mask_falls_back_to_main_edge() {
        let s = GlideSettings { edge: Edge::Left, edges: 0, ..GlideSettings::default() };
        assert_eq!(s.entry_edges(), vec![Edge::Left]);
    }

    #[test]
    fn along_maps_back_to_pc() {
        let mut p = PhonePointer::enter(Edge::Right, 0.5, 1272, 2800, 40.0);
        p.apply(0.0, 700.0); // y = 2100
        assert!((p.along() - 0.75).abs() < 0.001);
    }
}
