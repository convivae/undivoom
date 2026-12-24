//! Independent fast, chaotic mouse controller.
//!
//! The mouse is hyperactive, quick, and scurries unpredictably across the
//! ENTIRE 160x128 screen:
//! - Picks random targets anywhere in the 2D playfield (not just corners),
//!   switches directions erratically with random zig-zag jukes and speed
//!   bursts, and covers both upper and lower halves evenly.
//! - Actively dodges the cat's padded bounding box to keep body overlap near
//!   zero.
//! - Only phases through a wall off-screen when genuinely cornered against a
//!   wall by the cat (or rarely after a long stretch inside), then hides
//!   briefly and pops back out from a random clear edge!

use super::sprites::{Facing, CAT_H, CAT_W, MOUSE_H, MOUSE_W};

/// Playfield interior where the mouse scurries and dodges (full top-to-bottom).
pub const PLAY_MIN_X: f32 = 4.0;
pub const PLAY_MAX_X: f32 = 156.0 - MOUSE_W as f32;
pub const PLAY_MIN_Y: f32 = 12.0;
pub const PLAY_MAX_Y: f32 = 115.0 - MOUSE_H as f32;

/// Screen bounds beyond which the mouse is completely off-screen.
pub const OFFSCREEN_LEFT: f32 = -(MOUSE_W as f32) - 14.0;
pub const OFFSCREEN_RIGHT: f32 = 160.0 + 14.0;
pub const OFFSCREEN_TOP: f32 = -(MOUSE_H as f32) - 6.0;
pub const OFFSCREEN_BOTTOM: f32 = 128.0 + 6.0;

/// Minimum ticks inside the playfield before voluntary (non-cornered) escapes.
const MIN_ROAM_BEFORE_VOLUNTARY_ESCAPE: u32 = 52;

/// Read-only observation of the cat passed to the mouse each tick.
#[derive(Debug, Clone, Copy)]
pub struct CatObservation {
    pub x: f32,
    pub y: f32,
    pub cx: f32,
    pub cy: f32,
    pub vx: f32,
    pub vy: f32,
}

impl CatObservation {
    /// Shortest vector from the cat's bounding box to the mouse's bounding box,
    /// plus signed gap (<= 0 means overlapping).
    #[must_use]
    pub fn box_gap_to_mouse(&self, mx: f32, my: f32) -> (f32, f32, f32) {
        let cat_l = self.x + 6.0;
        let cat_r = self.x + CAT_W as f32 - 6.0;
        let cat_t = self.y + 4.0;
        let cat_b = self.y + CAT_H as f32 - 2.0;

        let m_l = mx;
        let m_r = mx + MOUSE_W as f32;
        let m_t = my;
        let m_b = my + MOUSE_H as f32;

        let gx = if m_r < cat_l {
            m_r - cat_l
        } else if m_l > cat_r {
            m_l - cat_r
        } else {
            0.0
        };
        let gy = if m_b < cat_t {
            m_b - cat_t
        } else if m_t > cat_b {
            m_t - cat_b
        } else {
            0.0
        };
        let gap = gx.hypot(gy);
        (gx, gy, gap)
    }
}

/// Which edge the mouse enters from (or exits toward).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseMode {
    Entering,
    Scurrying,
    Fleeing,
    OffScreen { wait_frames: u32 },
}

/// Self-contained mouse motion & chaotic AI controller.
#[derive(Debug, Clone)]
pub struct MouseController {
    /// Top-left of the mouse's 30x19 body box.
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: Facing,
    pub mode: MouseMode,
    pub anim_phase: usize,
    pub panicked: bool,
    pub last_entry_edge: Edge,
    target: (f32, f32),
    roam_ticks: u32,
    juke_timer: u32,
    burst_ticks: u32,
    dodge_cooldown: u32,
    rng: u64,
}

impl MouseController {
    /// Spawn cleanly in a randomized open spot away from the cat's initial box.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut s = Self {
            x: 118.0,
            y: 86.0,
            vx: -4.2,
            vy: -2.4,
            facing: Facing::Left,
            mode: MouseMode::Scurrying,
            anim_phase: 0,
            panicked: false,
            last_entry_edge: Edge::Right,
            target: (116.0, 20.0),
            roam_ticks: 0,
            juke_timer: 8,
            burst_ticks: 0,
            dodge_cooldown: 0,
            rng: seed ^ 0x9E37_79B9_7F4A_7C15,
        };
        if s.rng == 0 {
            s.rng = 0xD1B5_4A32_D192_ED03;
        }
        // Randomize starting side/height slightly so every launch feels fresh.
        s.y = s.rand_range(PLAY_MIN_Y + 6.0, PLAY_MAX_Y - 6.0);
        s.target = (
            s.rand_range(PLAY_MIN_X + 6.0, PLAY_MAX_X - 6.0),
            s.rand_range(PLAY_MIN_Y + 4.0, PLAY_MAX_Y - 4.0),
        );
        s.juke_timer = 5 + (s.next_u64() % 8) as u32;
        s
    }

    /// Center of the mouse body.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (self.x + MOUSE_W as f32 * 0.5, self.y + MOUSE_H as f32 * 0.5)
    }

    /// Whether the mouse is currently visible inside the 160x128 playfield.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        !matches!(self.mode, MouseMode::OffScreen { .. })
            && self.x + MOUSE_W as f32 > 2.0
            && self.x < 158.0
            && self.y + MOUSE_H as f32 > 11.0
            && self.y < 117.0
    }

    /// Whether the mouse has completely cleared the screen bezel.
    #[must_use]
    pub fn is_fully_offscreen(&self) -> bool {
        self.x <= OFFSCREEN_LEFT
            || self.x >= OFFSCREEN_RIGHT
            || self.y <= OFFSCREEN_TOP
            || self.y >= OFFSCREEN_BOTTOM
    }

    /// Advance the mouse by one animation tick.
    pub fn step(&mut self, cat: CatObservation, speed_scale: f32) {
        self.anim_phase = self.anim_phase.wrapping_add(1);
        self.dodge_cooldown = self.dodge_cooldown.saturating_sub(1);
        self.burst_ticks = self.burst_ticks.saturating_sub(1);

        if let MouseMode::OffScreen { wait_frames } = self.mode {
            self.panicked = false;
            if wait_frames > 0 {
                self.mode = MouseMode::OffScreen {
                    wait_frames: wait_frames - 1,
                };
            } else {
                self.reenter_from_any_edge(cat);
            }
            return;
        }

        let (gx, gy, box_gap) = cat.box_gap_to_mouse(self.x, self.y);
        let (mx, my) = self.center();
        let dx_cat = mx - (cat.cx + cat.vx * 1.5);
        let dy_cat = my - (cat.cy + cat.vy * 1.5);
        let dist_cat = dx_cat.hypot(dy_cat).max(1.0);

        // Occasional random sprint burst so the mouse zips wildly around!
        if self.burst_ticks == 0 && self.chance(1, 14) {
            self.burst_ticks = 4 + (self.next_u64() % 6) as u32;
        }

        // Fast, zippy, chaotic mouse speed (much faster than the goofy cat!).
        let close = box_gap < 22.0;
        let urgent = box_gap < 10.0;
        let burst = if self.burst_ticks > 0 { 1.4 } else { 0.0 };
        let max_speed = match self.mode {
            MouseMode::Fleeing => 9.0 * speed_scale,
            MouseMode::Entering => 7.2 * speed_scale,
            MouseMode::Scurrying if urgent => 9.0 * speed_scale,
            MouseMode::Scurrying if close => (7.8 + burst) * speed_scale,
            MouseMode::Scurrying => (6.8 + burst) * speed_scale,
            MouseMode::OffScreen { .. } => 0.0,
        };

        self.roam_ticks = self.roam_ticks.saturating_add(1);
        self.panicked = close && self.is_visible();

        match self.mode {
            MouseMode::Entering => {
                if self.x >= PLAY_MIN_X + 2.0
                    && self.x <= PLAY_MAX_X - 2.0
                    && self.y >= PLAY_MIN_Y + 2.0
                    && self.y <= PLAY_MAX_Y - 2.0
                {
                    self.mode = MouseMode::Scurrying;
                    self.roam_ticks = 0;
                    self.pick_chaotic_waypoint(cat);
                    self.juke_timer = 5 + (self.next_u64() % 9) as u32;
                } else if urgent {
                    self.mode = MouseMode::Fleeing;
                    self.target = self.nearest_wall_escape();
                }
            }
            MouseMode::Scurrying => {
                let to_target = (self.target.0 - self.x).hypot(self.target.1 - self.y);
                let cornered_wall = self.cornered_escape(cat, box_gap);
                self.juke_timer = self.juke_timer.saturating_sub(1);

                if let Some(escape) = cornered_wall {
                    // Truly boxed into a corner -> phase straight through that wall!
                    self.mode = MouseMode::Fleeing;
                    self.target = escape;
                } else if self.roam_ticks >= MIN_ROAM_BEFORE_VOLUNTARY_ESCAPE
                    && self.is_near_any_wall()
                    && self.chance(1, 14)
                {
                    // Rare spontaneous wall-phase after lots of crazy in-screen running.
                    self.mode = MouseMode::Fleeing;
                    self.target = self.nearest_wall_escape();
                } else if (close && self.dodge_cooldown == 0)
                    || to_target < 16.0
                    || self.juke_timer == 0
                {
                    self.pick_chaotic_waypoint(cat);
                    self.juke_timer = 5 + (self.next_u64() % 10) as u32;
                    self.dodge_cooldown = 4;
                }
            }
            MouseMode::Fleeing => {
                if self.is_fully_offscreen() {
                    let wait = 4 + (self.next_u64() % 6) as u32;
                    self.mode = MouseMode::OffScreen { wait_frames: wait };
                    self.vx = 0.0;
                    self.vy = 0.0;
                    self.panicked = false;
                    return;
                }
            }
            MouseMode::OffScreen { .. } => unreachable!(),
        }

        // Base steering toward random waypoint/exit. If scurrying to the far
        // side of the cat and the straight line crosses the cat's body, detour
        // smoothly through whichever open horizontal lane (top or bottom) has
        // more clearance so the mouse zips cleanly over/under the cat across
        // the whole screen!
        let steer_target = if matches!(self.mode, MouseMode::Scurrying) {
            let mid_x = (self.x + self.target.0) * 0.5;
            let mid_y = (self.y + self.target.1) * 0.5;
            let crossing_cat =
                cat.box_gap_to_mouse(mid_x, mid_y).2 < 4.0 && (self.x - self.target.0).abs() > 36.0;
            if crossing_cat {
                let top_gap = cat
                    .box_gap_to_mouse(cat.cx - MOUSE_W as f32 * 0.5, PLAY_MIN_Y)
                    .2;
                let bot_gap = cat
                    .box_gap_to_mouse(cat.cx - MOUSE_W as f32 * 0.5, PLAY_MAX_Y)
                    .2;
                let lane_y = if top_gap >= bot_gap {
                    PLAY_MIN_Y
                } else {
                    PLAY_MAX_Y
                };
                if (self.y - lane_y).abs() > 12.0 {
                    // First duck into the clear horizontal lane on our side.
                    (self.x, lane_y)
                } else {
                    // Already in the clear lane -> sprint straight past the cat!
                    (self.target.0, lane_y)
                }
            } else {
                self.target
            }
        } else {
            self.target
        };
        let mut desired_x = steer_target.0 - self.x;
        let mut desired_y = steer_target.1 - self.y;
        let dlen = desired_x.hypot(desired_y).max(0.01);
        desired_x = (desired_x / dlen) * max_speed;
        desired_y = (desired_y / dlen) * max_speed;

        // Strong non-overlap repulsion around the cat's padded bounding box.
        if box_gap < 24.0 && !matches!(self.mode, MouseMode::Fleeing) {
            let (rx, ry) = if box_gap > 0.1 {
                (gx / box_gap, gy / box_gap)
            } else {
                (dx_cat / dist_cat, dy_cat / dist_cat)
            };
            let strength = ((24.0 - box_gap) / 24.0) * 9.5 * speed_scale;
            desired_x += rx * strength;
            desired_y += ry * strength;
            let n = desired_x.hypot(desired_y).max(0.01);
            if n > max_speed {
                desired_x = desired_x / n * max_speed;
                desired_y = desired_y / n * max_speed;
            }
        }

        // Snappy, erratic mouse steering + small chaotic jitter!
        let jitter_x = self.rand_range(-0.9, 0.9);
        let jitter_y = self.rand_range(-0.9, 0.9);
        self.vx = self.vx * 0.22 + desired_x * 0.78 + jitter_x * 0.35;
        self.vy = self.vy * 0.22 + desired_y * 0.78 + jitter_y * 0.35;

        let next_x = self.x + self.vx;
        let next_y = self.y + self.vy;

        // Last-line body-overlap guard while scurrying inside: slide cleanly
        // around the cat's box first, and phase through the wall if cornered!
        if matches!(self.mode, MouseMode::Scurrying) {
            let (_, _, next_gap) = cat.box_gap_to_mouse(next_x, next_y);
            if next_gap < 2.0 {
                let (_, _, gx_only) = cat.box_gap_to_mouse(next_x, self.y);
                let (_, _, gy_only) = cat.box_gap_to_mouse(self.x, next_y);
                if gx_only >= gy_only && gx_only > box_gap && gx_only >= 2.0 {
                    self.x = next_x.clamp(PLAY_MIN_X, PLAY_MAX_X);
                } else if gy_only > box_gap && gy_only >= 2.0 {
                    self.y = next_y.clamp(PLAY_MIN_Y, PLAY_MAX_Y);
                } else if self.is_near_any_wall() {
                    self.mode = MouseMode::Fleeing;
                    self.target = self.nearest_wall_escape();
                    self.x = next_x;
                    self.y = next_y;
                } else {
                    self.x = (self.x + (dx_cat / dist_cat) * 5.0).clamp(PLAY_MIN_X, PLAY_MAX_X);
                    self.y = (self.y + (dy_cat / dist_cat) * 5.0).clamp(PLAY_MIN_Y, PLAY_MAX_Y);
                }
            } else {
                self.x = next_x.clamp(PLAY_MIN_X, PLAY_MAX_X);
                self.y = next_y.clamp(PLAY_MIN_Y, PLAY_MAX_Y);
            }
        } else {
            self.x = next_x;
            self.y = next_y;
        }

        if self.vx > 0.5 {
            self.facing = Facing::Right;
        } else if self.vx < -0.5 {
            self.facing = Facing::Left;
        }
    }

    /// Detect when the cat has TRULY cornered the mouse (pinned tightly against
    /// a corner with no wide corridor left, `box_gap <= 5.0`) -> phase straight
    /// through the wall instead of colliding with the cat!
    fn cornered_escape(&self, cat: CatObservation, box_gap: f32) -> Option<(f32, f32)> {
        if box_gap > 5.0 {
            return None;
        }
        let near_l = self.x <= PLAY_MIN_X + 10.0;
        let near_r = self.x >= PLAY_MAX_X - 10.0;
        let near_t = self.y <= PLAY_MIN_Y + 8.0;
        let near_b = self.y >= PLAY_MAX_Y - 8.0;
        let in_corner = (near_l || near_r) && (near_t || near_b);
        if !in_corner {
            return None;
        }
        let (mx, my) = self.center();
        if near_l && cat.cx > mx {
            Some((OFFSCREEN_LEFT - 12.0, self.y))
        } else if near_r && cat.cx < mx {
            Some((OFFSCREEN_RIGHT + 12.0, self.y))
        } else if near_t && cat.cy > my {
            Some((self.x, OFFSCREEN_TOP - 12.0))
        } else if near_b && cat.cy < my {
            Some((self.x, OFFSCREEN_BOTTOM + 12.0))
        } else {
            None
        }
    }

    fn is_near_any_wall(&self) -> bool {
        self.x <= PLAY_MIN_X + 14.0
            || self.x >= PLAY_MAX_X - 14.0
            || self.y <= PLAY_MIN_Y + 10.0
            || self.y >= PLAY_MAX_Y - 10.0
    }

    fn nearest_wall_escape(&self) -> (f32, f32) {
        let d_left = self.x - PLAY_MIN_X;
        let d_right = PLAY_MAX_X - self.x;
        let d_top = self.y - PLAY_MIN_Y;
        let d_bottom = PLAY_MAX_Y - self.y;
        let m = d_left.min(d_right).min(d_top).min(d_bottom);
        if (m - d_left).abs() < 0.01 {
            (OFFSCREEN_LEFT - 12.0, self.y)
        } else if (m - d_right).abs() < 0.01 {
            (OFFSCREEN_RIGHT + 12.0, self.y)
        } else if (m - d_top).abs() < 0.01 {
            (self.x, OFFSCREEN_TOP - 12.0)
        } else {
            (self.x, OFFSCREEN_BOTTOM + 12.0)
        }
    }

    /// Sample random 2D points across the ENTIRE playfield and pick an open,
    /// unpredictable one that sweeps across both vertical and horizontal halves
    /// without cutting straight through the cat's body!
    fn pick_chaotic_waypoint(&mut self, cat: CatObservation) {
        let mid_x = (PLAY_MIN_X + PLAY_MAX_X) * 0.5;
        let mid_y = (PLAY_MIN_Y + PLAY_MAX_Y) * 0.5;
        let currently_upper = self.y < mid_y;
        let currently_left = self.x < mid_x;

        let mut best = (
            self.rand_range(PLAY_MIN_X + 4.0, PLAY_MAX_X - 4.0),
            self.rand_range(PLAY_MIN_Y + 2.0, PLAY_MAX_Y - 2.0),
        );
        let mut best_score = f32::NEG_INFINITY;

        // Sample 10 completely random points anywhere on the 2D screen!
        for _ in 0..10 {
            let tx = self.rand_range(PLAY_MIN_X + 2.0, PLAY_MAX_X - 2.0);
            let ty = self.rand_range(PLAY_MIN_Y + 1.0, PLAY_MAX_Y - 1.0);
            let dist_self = (tx - self.x).hypot(ty - self.y);
            if dist_self < 26.0 {
                continue;
            }
            let (_, _, end_gap) = cat.box_gap_to_mouse(tx, ty);
            if end_gap < 5.0 {
                continue;
            }
            let mid_px = (self.x + tx) * 0.5;
            let mid_py = (self.y + ty) * 0.5;
            let (_, _, mid_gap) = cat.box_gap_to_mouse(mid_px, mid_py);

            // Encourage crisscrossing both top<->bottom AND left<->right across
            // the whole screen! (The lane-detour logic above routes cleanly
            // over/under the cat when switching horizontal sides.)
            let v_flip = if (ty < mid_y) != currently_upper {
                18.0
            } else {
                0.0
            };
            let h_flip = if (tx < mid_x) != currently_left {
                24.0
            } else {
                0.0
            };
            let chaos = self.rand_range(0.0, 30.0);
            let score = end_gap.min(26.0) * 0.9 + mid_gap.min(14.0) * 0.4 + v_flip + h_flip + chaos;
            if score > best_score {
                best_score = score;
                best = (tx, ty);
            }
        }
        self.target = best;
    }

    /// Re-enter from ANY of the four edges (30% Left, 30% Right, 20% Top, 20%
    /// Bottom), choosing a random coordinate along that edge clear of the cat!
    fn reenter_from_any_edge(&mut self, cat: CatObservation) {
        let mut edge = self.pick_weighted_edge();
        if edge == self.last_entry_edge {
            edge = self.pick_weighted_edge();
        }
        self.last_entry_edge = edge;

        match edge {
            Edge::Left => {
                self.x = -(MOUSE_W as f32) - 4.0;
                self.y = self.pick_clear_y(cat, PLAY_MIN_X + 6.0);
                self.vx = 6.8;
                self.vy = self.rand_range(-1.8, 1.8);
                self.facing = Facing::Right;
                self.target = (PLAY_MIN_X + 20.0, self.y);
            }
            Edge::Right => {
                self.x = 160.0 + 4.0;
                self.y = self.pick_clear_y(cat, PLAY_MAX_X - 6.0);
                self.vx = -6.8;
                self.vy = self.rand_range(-1.8, 1.8);
                self.facing = Facing::Left;
                self.target = (PLAY_MAX_X - 20.0, self.y);
            }
            Edge::Top => {
                self.x = self.pick_clear_x(cat, PLAY_MIN_Y + 4.0);
                self.y = -(MOUSE_H as f32) - 2.0;
                self.vx = self.rand_range(-3.6, 3.6);
                self.vy = 6.4;
                self.facing = if self.vx >= 0.0 {
                    Facing::Right
                } else {
                    Facing::Left
                };
                self.target = (self.x, PLAY_MIN_Y + 14.0);
            }
            Edge::Bottom => {
                self.x = self.pick_clear_x(cat, PLAY_MAX_Y - 4.0);
                self.y = 128.0 + 2.0;
                self.vx = self.rand_range(-3.6, 3.6);
                self.vy = -6.4;
                self.facing = if self.vx >= 0.0 {
                    Facing::Right
                } else {
                    Facing::Left
                };
                self.target = (self.x, PLAY_MAX_Y - 14.0);
            }
        }

        self.mode = MouseMode::Entering;
        self.roam_ticks = 0;
        self.juke_timer = 4 + (self.next_u64() % 7) as u32;
        self.panicked = false;
    }

    fn pick_clear_y(&mut self, cat: CatObservation, test_x: f32) -> f32 {
        let mut best_y = self.rand_range(PLAY_MIN_Y + 4.0, PLAY_MAX_Y - 4.0);
        let mut best_gap = cat.box_gap_to_mouse(test_x, best_y).2;
        for _ in 0..6 {
            let y = self.rand_range(PLAY_MIN_Y + 4.0, PLAY_MAX_Y - 4.0);
            let gap = cat.box_gap_to_mouse(test_x, y).2;
            if gap > best_gap {
                best_gap = gap;
                best_y = y;
            }
        }
        best_y
    }

    fn pick_clear_x(&mut self, cat: CatObservation, test_y: f32) -> f32 {
        let mut best_x = self.rand_range(PLAY_MIN_X + 6.0, PLAY_MAX_X - 6.0);
        let mut best_gap = cat.box_gap_to_mouse(best_x, test_y).2;
        for _ in 0..6 {
            let x = self.rand_range(PLAY_MIN_X + 6.0, PLAY_MAX_X - 6.0);
            let gap = cat.box_gap_to_mouse(x, test_y).2;
            if gap > best_gap {
                best_gap = gap;
                best_x = x;
            }
        }
        best_x
    }

    fn pick_weighted_edge(&mut self) -> Edge {
        match self.next_u64() % 10 {
            0..=2 => Edge::Left,
            3..=5 => Edge::Right,
            6..=7 => Edge::Top,
            _ => Edge::Bottom,
        }
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        (self.next_u64() % den) < num
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        let unit = (self.next_u64() & 0xFFFF) as f32 / 65535.0;
        lo + (hi - lo) * unit
    }
}
