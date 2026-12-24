//! Full-screen 2D ASCII chase driven by two independent controllers:
//! - [`mouse::MouseController`]: roams the full 2D screen, flees when the cat
//!   closes in, escapes off ANY edge, and re-enters from ANY direction.
//! - [`cat::CatController`]: strictly confined inside the screen, predicts the
//!   mouse's future position when visible, chases with an 8-phase short-legged
//!   gallop, and pauses/scans (`?`) when the mouse slips off-screen.

pub mod cat;
pub mod mouse;
pub mod sprites;

use divoom_core::panel::Panel;
use divoom_core::render::{Color, Framebuffer};

use cat::{CatController, MouseSighting};
use mouse::{CatObservation, MouseController};
use sprites::{draw_cat, draw_mouse, glyph, text, Tone, CELL_H, CELL_W};

/// Frames generated per batch / preview (48 frames x 90 ms ~= 4.3 s of live
/// chase: enough to show pursuit, off-screen escape, search, and re-entry).
pub const FRAME_COUNT: u32 = 48;
/// Default frame delay (~9 fps so every reaction beat and stride is easy to read).
pub const FRAME_MS: u16 = 110;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Night,
    Focus,
    Chill,
    Sleep,
}

#[derive(Debug, Clone, Copy)]
pub struct Snapshot {
    pub hour: u32,
    pub minute: u32,
    /// 0..=1
    pub cpu: f32,
    /// 0..=100, `None` when the battery could not be read.
    pub battery: Option<u8>,
    pub charging: bool,
    /// Two-letter weekday, ASCII (e.g. "FR").
    pub weekday: &'static str,
    pub day: u32,
}

impl Snapshot {
    #[must_use]
    pub fn mood(&self) -> Mood {
        if !(6..21).contains(&self.hour) {
            Mood::Night
        } else if self.charging && self.battery.is_some_and(|b| b < 25) {
            Mood::Sleep
        } else if self.cpu >= 0.45 {
            Mood::Focus
        } else if self.cpu >= 0.12 {
            Mood::Chill
        } else {
            Mood::Sleep
        }
    }

    #[must_use]
    pub fn mood_label(&self) -> &'static str {
        match self.mood() {
            Mood::Night => "NIGHT",
            Mood::Focus => "CHASE!",
            Mood::Chill => "TROT",
            Mood::Sleep => "PROWL",
        }
    }

    /// Busier machine, livelier chase; kept unhurried so every reaction beat is readable.
    #[must_use]
    pub fn frame_ms(&self) -> u32 {
        match self.mood() {
            Mood::Focus => 100,
            Mood::Chill => u32::from(FRAME_MS),
            Mood::Sleep | Mood::Night => 130,
        }
    }

    /// Slight movement speed scaling by mood so the whole arena stays lively.
    #[must_use]
    pub fn speed_scale(&self) -> f32 {
        match self.mood() {
            Mood::Focus => 1.15,
            Mood::Chill => 1.0,
            Mood::Sleep | Mood::Night => 0.85,
        }
    }
}

/// Live 2D arena pairing the independent [`CatController`] and
/// [`MouseController`]. Neither controller touches the other's internals; they
/// exchange only read-only observations each tick.
#[derive(Debug, Clone)]
pub struct World {
    pub cat: CatController,
    pub mouse: MouseController,
    pub tick: u32,
}

impl World {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cat: CatController::with_seed(seed ^ 0x55AA_55AA_1357_2468),
            mouse: MouseController::new(seed),
            tick: 0,
        }
    }

    /// Advance both independent controllers by one tick.
    pub fn step(&mut self, snap: &Snapshot) {
        let scale = snap.speed_scale();

        // Snapshot read-only observations BEFORE either agent mutates.
        let (cat_cx, cat_cy) = self.cat.center();
        let cat_obs = CatObservation {
            x: self.cat.x,
            y: self.cat.y,
            cx: cat_cx,
            cy: cat_cy,
            vx: self.cat.vx,
            vy: self.cat.vy,
        };

        let mouse_sighting = if self.mouse.is_visible() {
            let (mx, my) = self.mouse.center();
            Some(MouseSighting {
                x: self.mouse.x,
                y: self.mouse.y,
                cx: mx,
                cy: my,
                vx: self.mouse.vx,
                vy: self.mouse.vy,
            })
        } else {
            None
        };

        // Step each controller independently.
        self.mouse.step(cat_obs, scale);
        self.cat.step(mouse_sighting, scale);
        self.tick = self.tick.wrapping_add(1);
    }

    /// Render the current world state onto a 160x128 framebuffer.
    pub fn render(&self, fb: &mut Framebuffer, snap: &Snapshot) {
        fb.fill(Color::BLACK);
        arena_background(fb, snap, self.tick);

        // Paw-dust trail behind the cat.
        for mote in &self.cat.dust {
            let (ch, tone) = match mote.age {
                0..=1 => ('*', Tone::Accent),
                2..=3 => (':', Tone::Dim),
                _ => ('.', Tone::Bg),
            };
            glyph(fb, mote.x, mote.y, ch, tone);
        }

        // Draw the cat first, then the mouse (clipped cleanly at screen edges
        // as it darts in and out).
        draw_cat(
            fb,
            self.cat.x.round() as i32,
            self.cat.y.round() as i32 + self.cat.reaction_dy(),
            self.cat.facing,
            self.cat.pose(),
            self.cat.whisker_twitch(),
            self.cat.emote(),
        );

        if !matches!(self.mouse.mode, mouse::MouseMode::OffScreen { .. }) {
            draw_mouse(
                fb,
                self.mouse.x.round() as i32,
                self.mouse.y.round() as i32,
                self.mouse.facing,
                self.mouse.anim_phase,
                self.mouse.vy,
                self.mouse.panicked,
            );
        }

        hud(fb, snap);
    }

    /// Advance the world for `count` frames and return the raw RGB888 frames
    /// ready for `DisplayFile::build`.
    pub fn next_batch(&mut self, snap: &Snapshot, count: u32) -> Vec<Vec<u8>> {
        let panel = Panel::MINITOO;
        let mut out = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let mut fb = Framebuffer::new(panel);
            self.render(&mut fb, snap);
            out.push(fb.into_bytes());
            self.step(snap);
        }
        out
    }
}

/// Subtle 2D Matrix-arena backdrop: faint code rain, soft floor grid dots,
/// and corner ticks framing the playfield without ever competing with the cat
/// or mouse.
fn arena_background(fb: &mut Framebuffer, snap: &Snapshot, tick: u32) {
    // Sparse slow-falling Matrix characters in the background.
    const COLS: [i32; 6] = [10, 38, 66, 94, 122, 148];
    const GLYPHS: [char; 8] = ['0', '1', ':', '/', '1', '0', '|', '.'];
    for (i, &x) in COLS.iter().enumerate() {
        let head = 14 + (((tick / 2 + i as u32 * 7) % 32) as i32 * 3);
        for k in 0..2 {
            let y = head - k * CELL_H;
            if (14..108).contains(&y) {
                let ch = GLYPHS[(i + k as usize + (tick as usize / 4)) % GLYPHS.len()];
                glyph(fb, x, y, ch, Tone::Bg);
            }
        }
    }

    // Subtle 2D room floor markers so diagonal movement reads with clear depth.
    for row in [38, 66, 94] {
        for col in [24, 62, 100, 138] {
            glyph(fb, col, row, '.', Tone::Bg);
        }
    }

    // Top/bottom playfield hairline brackets & optional moon/star in corner.
    text(fb, 2, 11, "+                        +", Tone::Bg);
    text(fb, 2, 111, "+                        +", Tone::Bg);

    if !(6..21).contains(&snap.hour) {
        text(fb, 134, 14, "(c)", Tone::Dim);
    }
}

fn hud(fb: &mut Framebuffer, snap: &Snapshot) {
    // Clear thin top & bottom HUD bands so an edge-entering mouse never
    // scribbles over the clock or status line.
    fb.fill_rect(0, 0, 160, 10, Color::BLACK);
    fb.fill_rect(0, 117, 160, 11, Color::BLACK);

    text(
        fb,
        3,
        2,
        &format!("{:02}:{:02}", snap.hour, snap.minute),
        Tone::Accent,
    );
    let label = snap.mood_label();
    text(fb, 157 - label.len() as i32 * CELL_W, 2, label, Tone::Dim);

    text(
        fb,
        3,
        119,
        &format!("{} {:02}", snap.weekday, snap.day),
        Tone::Dim,
    );
    if let Some(battery) = snap.battery {
        text(
            fb,
            44,
            119,
            &format!("{battery:3}%{}", if snap.charging { '+' } else { ' ' }),
            Tone::Dim,
        );
    }
    let filled = (snap.cpu.clamp(0.0, 1.0) * 10.0).round() as usize;
    text(
        fb,
        86,
        119,
        &format!("[{}{}]", "=".repeat(filled), " ".repeat(10 - filled)),
        Tone::Dim,
    );
}

/// Deterministic preview seed that showcases pursuit, escape, search, and
/// multi-edge re-entry inside [`FRAME_COUNT`] frames.
pub const DEFAULT_SEED: u64 = 0xCAFE_BEEF_2026_0415;

/// Build one batch of RGB888 frames from a freshly seeded [`World`].
#[must_use]
pub fn frames(snap: &Snapshot) -> Vec<Vec<u8>> {
    let mut world = World::new(DEFAULT_SEED);
    world.next_batch(snap, FRAME_COUNT)
}

/// Write one batch as 24-bit BMPs so the chase can be reviewed without the device.
pub fn write_preview_dir(
    dir: &std::path::Path,
    snap: &Snapshot,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut paths = Vec::new();
    for (i, rgb) in frames(snap).into_iter().enumerate() {
        let path = dir.join(format!("frame{i:02}.bmp"));
        std::fs::write(&path, to_bmp(160, 128, &rgb))?;
        paths.push(path);
    }
    Ok(paths)
}

/// Minimal 24-bit BMP writer (bottom-up, 3 bytes per pixel).
fn to_bmp(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = (width * 3) as usize;
    let image_size = row * height as usize;
    let mut out = Vec::with_capacity(54 + image_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + image_size) as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for y in (0..height as usize).rev() {
        for x in 0..width as usize {
            let i = (y * width as usize + x) * 3;
            out.push(rgb[i + 2]);
            out.push(rgb[i + 1]);
            out.push(rgb[i]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat::{CatMode, CAT_MAX_X, CAT_MAX_Y, CAT_MIN_X, CAT_MIN_Y};
    use mouse::{Edge, MouseMode};
    use sprites::{mirror_ascii, CAT_ALERT, CAT_GALLOP, MOUSE_PANIC, MOUSE_SCURRY};
    use std::collections::HashSet;

    fn snap(hour: u32, cpu: f32) -> Snapshot {
        Snapshot {
            hour,
            minute: 30,
            cpu,
            battery: Some(80),
            charging: false,
            weekday: "FR",
            day: 12,
        }
    }

    #[test]
    fn mood_follows_clock_then_load() {
        assert_eq!(snap(3, 0.9).mood(), Mood::Night);
        assert_eq!(snap(10, 0.9).mood(), Mood::Focus);
        assert_eq!(snap(10, 0.3).mood(), Mood::Chill);
        assert_eq!(snap(10, 0.0).mood(), Mood::Sleep);
    }

    #[test]
    fn sprites_are_side_profiles_and_mirror_cleanly() {
        for pose in CAT_GALLOP.iter().chain(CAT_ALERT.iter()) {
            let eyes: usize = pose
                .body
                .iter()
                .flat_map(|s| s.chars())
                .filter(|&c| c == 'o')
                .count();
            assert_eq!(eyes, 1);
            for row in pose.body {
                assert_eq!(mirror_ascii(&mirror_ascii(row)), row);
            }
        }
        for sprite in MOUSE_SCURRY.iter().chain(MOUSE_PANIC.iter()) {
            let eyes: usize = sprite
                .iter()
                .flat_map(|s| s.chars())
                .filter(|&c| c == 'o')
                .count();
            assert_eq!(eyes, 1);
            for row in sprite {
                assert_eq!(mirror_ascii(&mirror_ascii(row)), *row);
            }
        }
    }

    #[test]
    fn cat_does_slow_double_take_when_mouse_appears_behind_it() {
        let mut cat = CatController::new();
        cat.x = 60.0;
        cat.y = 50.0;
        cat.vx = 0.0;
        cat.vy = 0.0;
        cat.facing = sprites::Facing::Right;
        cat.mode = CatMode::Search { ticks: 10 };

        // Mouse pops up behind the cat (on the left while cat faces right).
        let behind = MouseSighting {
            x: 5.0,
            y: 50.0,
            cx: 20.0,
            cy: 60.0,
            vx: 2.0,
            vy: 0.0,
        };

        // 0) First: cat does NOT notice right away — stays Oblivious for >= 12 frames!
        cat.step(Some(behind), 1.0);
        assert!(matches!(cat.mode, CatMode::Oblivious { .. }));
        assert_eq!(cat.facing, sprites::Facing::Right);
        assert_eq!(cat.emote(), None);

        let mut oblivious_ticks = 1u32;
        while matches!(cat.mode, CatMode::Oblivious { .. }) {
            cat.step(Some(behind), 1.0);
            oblivious_ticks += 1;
            assert!(oblivious_ticks < 30, "oblivious phase should terminate");
        }
        assert!(
            oblivious_ticks >= 12,
            "cat should stay clueless for a readable beat, got {oblivious_ticks}"
        );

        // 1) Next: Huh with `?`, STILL facing Right!
        assert!(matches!(cat.mode, CatMode::Huh { .. }));
        assert_eq!(cat.facing, sprites::Facing::Right);
        assert_eq!(cat.emote(), Some('?'));

        while matches!(cat.mode, CatMode::Huh { .. }) {
            cat.step(Some(behind), 1.0);
        }

        // 2) Next: Turn (facing flips Left, no emote)!
        assert!(matches!(cat.mode, CatMode::Turn { .. }));
        assert_eq!(cat.facing, sprites::Facing::Left);
        assert_eq!(cat.emote(), None);

        while matches!(cat.mode, CatMode::Turn { .. }) {
            cat.step(Some(behind), 1.0);
        }

        // 3) Next: Spot with `!`!
        assert!(matches!(cat.mode, CatMode::Spot { .. }));
        assert_eq!(cat.emote(), Some('!'));

        while matches!(cat.mode, CatMode::Spot { .. }) {
            cat.step(Some(behind), 1.0);
        }

        // 4) Finally launches into Chase!
        assert_eq!(cat.mode, CatMode::Chase);
    }

    #[test]
    fn cat_stays_inside_while_mouse_mostly_roams_inside_with_rare_multi_edge_escapes() {
        let s = snap(10, 0.8);
        let mut world = World::new(DEFAULT_SEED);
        let mut visible_frames = 0u32;
        let mut upper_half_frames = 0u32;
        let mut lower_half_frames = 0u32;
        let mut left_half_frames = 0u32;
        let mut right_half_frames = 0u32;
        let mut overlap_frames = 0u32;
        let mut saw_offscreen = false;
        let mut saw_oblivious = false;
        let mut saw_huh = false;
        let mut saw_turn = false;
        let mut saw_spot = false;
        let mut saw_chase_left = false;
        let mut saw_chase_right = false;
        let mut entry_edges: HashSet<Edge> = HashSet::new();

        for _ in 0..1200 {
            world.step(&s);
            assert!(
                (CAT_MIN_X..=CAT_MAX_X).contains(&world.cat.x),
                "cat escaped horizontally: {}",
                world.cat.x
            );
            assert!(
                (CAT_MIN_Y..=CAT_MAX_Y).contains(&world.cat.y),
                "cat escaped vertically: {}",
                world.cat.y
            );
            if world.mouse.is_visible() {
                visible_frames += 1;
                let (mx, my) = world.mouse.center();
                if my < 64.0 {
                    upper_half_frames += 1;
                } else {
                    lower_half_frames += 1;
                }
                if mx < 80.0 {
                    left_half_frames += 1;
                } else {
                    right_half_frames += 1;
                }
                let (cat_cx, cat_cy) = world.cat.center();
                let obs = CatObservation {
                    x: world.cat.x,
                    y: world.cat.y,
                    cx: cat_cx,
                    cy: cat_cy,
                    vx: world.cat.vx,
                    vy: world.cat.vy,
                };
                if obs.box_gap_to_mouse(world.mouse.x, world.mouse.y).2 <= 0.0 {
                    overlap_frames += 1;
                }
            }
            if matches!(world.mouse.mode, MouseMode::OffScreen { .. }) {
                saw_offscreen = true;
            }
            if matches!(world.mouse.mode, MouseMode::Entering) {
                entry_edges.insert(world.mouse.last_entry_edge);
            }
            match world.cat.mode {
                CatMode::Oblivious { .. } => saw_oblivious = true,
                CatMode::Huh { .. } => saw_huh = true,
                CatMode::Turn { .. } => saw_turn = true,
                CatMode::Spot { .. } => saw_spot = true,
                CatMode::Search { .. } => {}
                CatMode::Chase => match world.cat.facing {
                    sprites::Facing::Left => saw_chase_left = true,
                    sprites::Facing::Right => saw_chase_right = true,
                },
            }
        }

        assert!(
            visible_frames >= 780,
            "mouse should spend most time inside screen (>=65%), got {visible_frames}/1200"
        );
        assert!(
            upper_half_frames * 10 >= visible_frames * 3
                && lower_half_frames * 10 >= visible_frames * 3,
            "mouse should use BOTH upper and lower halves (>=30% each), got upper={upper_half_frames} lower={lower_half_frames} total={visible_frames}"
        );
        assert!(
            left_half_frames * 10 >= visible_frames * 3
                && right_half_frames * 10 >= visible_frames * 3,
            "mouse should use BOTH left and right halves (>=30% each), got left={left_half_frames} right={right_half_frames} total={visible_frames}"
        );
        assert!(
            overlap_frames * 20 <= visible_frames,
            "bodies should rarely overlap (<=5%), got {overlap_frames}/{visible_frames}"
        );
        assert!(
            saw_offscreen,
            "mouse should still occasionally escape off-screen"
        );
        assert!(
            saw_oblivious && saw_huh && saw_turn && saw_spot,
            "cat should perform Oblivious -> Huh -> Turn -> Spot reaction"
        );
        assert!(
            saw_chase_left && saw_chase_right,
            "cat should chase in both directions"
        );
        assert!(
            entry_edges.len() >= 3,
            "mouse should re-enter from multiple edges (not always top), got {entry_edges:?}"
        );
    }

    #[test]
    fn cat_predicts_ahead_of_moving_mouse() {
        let mut cat = CatController::new();
        cat.mode = CatMode::Chase;
        let sighting = MouseSighting {
            x: 85.0,
            y: 50.0,
            cx: 100.0,
            cy: 60.0,
            vx: 6.0,
            vy: -4.0,
        };
        cat.step(Some(sighting), 1.0);
        let (px, py) = cat.predicted.expect("cat should predict intercept point");
        assert!(px > sighting.cx, "prediction should lead positive vx");
        assert!(py < sighting.cy, "prediction should lead negative vy");
    }

    #[test]
    fn batch_frames_fit_device_budget() {
        use divoom_core::display::{DisplayFile, ZstdCompressor};
        let s = snap(10, 0.8);
        let f = frames(&s);
        assert_eq!(f.len() as u32, FRAME_COUNT);
        let refs: Vec<_> = f.iter().map(Vec::as_slice).collect();
        let file = DisplayFile::build(
            &refs,
            s.frame_ms(),
            Panel::MINITOO,
            &ZstdCompressor::with_level(3),
        )
        .unwrap();
        assert!(
            file.as_bytes().len() < 307_200,
            "display file too large: {} bytes",
            file.as_bytes().len()
        );
    }
}
