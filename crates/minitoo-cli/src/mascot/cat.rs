//! Independent goofy, VERY slow-on-the-uptake cat controller.
//!
//! The cat stays STRICTLY inside the 160x128 screen bounds and has a comically
//! delayed reaction chain with randomized timings:
//!
//! 0. `Oblivious` (10–18 frames): the cat doesn't even notice yet while the
//!    speedy little mouse is already scurrying all over the screen.
//! 1. `Huh` (`?`, 6–9 frames): freezes still facing the wrong way with `?`.
//! 2. `Turn` (4–6 frames): slowly swivels around to check.
//! 3. `Spot` (`!`, 5–7 frames): startled `!` mini-hop upon seeing the mouse.
//! 4. `Chase`: lumbers after the mouse slowly (`2.6 px/frame`) with heavy
//!    inertia and naive prediction — easily juked by the zippy mouse.

use super::sprites::{CatPose, Facing, CAT_ALERT, CAT_GALLOP, CAT_H, CAT_W, MOUSE_H, MOUSE_W};

/// Strict interior bounds for the cat's top-left corner so its whole body
/// remains inside the screen between the top and bottom HUD strips.
pub const CAT_MIN_X: f32 = 2.0;
pub const CAT_MAX_X: f32 = 158.0 - CAT_W as f32;
pub const CAT_MIN_Y: f32 = 14.0;
pub const CAT_MAX_Y: f32 = 115.0 - CAT_H as f32;

/// Read-only sighting of the mouse when it is visible inside the screen.
#[derive(Debug, Clone, Copy)]
pub struct MouseSighting {
    pub x: f32,
    pub y: f32,
    pub cx: f32,
    pub cy: f32,
    pub vx: f32,
    pub vy: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatMode {
    /// Lumbering chase, predicting slightly naively ahead of the mouse.
    Chase,
    /// Mouse is ALREADY on-screen, but the oblivious cat hasn't noticed yet!
    /// Keeps strolling/staring innocently for a good beat before `?` triggers.
    Oblivious { frames: u32 },
    /// Just got a hunch something is around: pauses STILL facing the old way with `?`.
    Huh { frames: u32, turn_to: Facing },
    /// Slowly turning around to check.
    Turn { frames: u32 },
    /// Finally sees the mouse! Startled `!` beat before launching.
    Spot { frames: u32 },
    /// Mouse phased off-screen: looking around (`?`) and prowling calmly.
    Search { ticks: u32 },
}

/// Fading paw-dust mote left behind during turns or clumsy braking.
#[derive(Debug, Clone, Copy)]
pub struct DustMote {
    pub x: i32,
    pub y: i32,
    pub age: u8,
}

/// Self-contained goofy cat motion, prediction, and delayed-reaction controller.
#[derive(Debug, Clone)]
pub struct CatController {
    /// Top-left of the cat's 90x49 box.
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing: Facing,
    pub mode: CatMode,
    pub gait_phase: f32,
    pub predicted: Option<(f32, f32)>,
    pub dust: Vec<DustMote>,
    last_seen: Option<(f32, f32)>,
    wander_target: (f32, f32),
    behind_ticks: u32,
    behind_threshold: u32,
    tick: u32,
    rng: u64,
}

impl CatController {
    #[cfg(test)]
    #[must_use]
    pub fn new() -> Self {
        Self::with_seed(0xC475_CAFE_2026_0415)
    }

    #[must_use]
    pub fn with_seed(seed: u64) -> Self {
        let mut s = Self {
            x: 8.0,
            y: 42.0,
            vx: 1.0,
            vy: 0.0,
            facing: Facing::Right,
            // Start oblivious briefly so even the opening frame shows the mouse
            // zipping around before the goofy cat notices it!
            mode: CatMode::Oblivious { frames: 10 },
            gait_phase: 0.0,
            predicted: None,
            dust: Vec::new(),
            last_seen: None,
            wander_target: (34.0, 40.0),
            behind_ticks: 0,
            behind_threshold: 7,
            tick: 0,
            rng: seed ^ 0xA24B_AED4_963E_E407,
        };
        if s.rng == 0 {
            s.rng = 0x517C_C1B7_2722_0A95;
        }
        s.mode = CatMode::Oblivious {
            frames: s.rand_u32(8, 15),
        };
        s.behind_threshold = s.rand_u32(6, 10);
        s
    }

    /// Center of the cat's body.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (self.x + CAT_W as f32 * 0.5, self.y + CAT_H as f32 * 0.5)
    }

    #[must_use]
    fn is_behind(&self, mx: f32) -> bool {
        let (cx, _) = self.center();
        match self.facing {
            Facing::Right => mx < cx - 8.0,
            Facing::Left => mx > cx + 8.0,
        }
    }

    #[must_use]
    fn facing_toward(&self, mx: f32) -> Facing {
        let (cx, _) = self.center();
        if mx >= cx {
            Facing::Right
        } else {
            Facing::Left
        }
    }

    /// Whether placing the cat at `(nx, ny)` would overlap the mouse's box
    /// (with a small 4-px visual breathing margin).
    #[must_use]
    fn would_overlap_mouse(nx: f32, ny: f32, m: MouseSighting) -> bool {
        let cat_l = nx + 6.0;
        let cat_r = nx + CAT_W as f32 - 6.0;
        let cat_t = ny + 4.0;
        let cat_b = ny + CAT_H as f32 - 2.0;

        let m_l = m.x - 4.0;
        let m_r = m.x + MOUSE_W as f32 + 4.0;
        let m_t = m.y - 4.0;
        let m_b = m.y + MOUSE_H as f32 + 4.0;

        cat_l < m_r && cat_r > m_l && cat_t < m_b && cat_b > m_t
    }

    /// Advance the cat by one animation tick using ONLY the current sighting.
    pub fn step(&mut self, sighting: Option<MouseSighting>, speed_scale: f32) {
        self.tick = self.tick.wrapping_add(1);

        for mote in &mut self.dust {
            mote.age = mote.age.saturating_add(1);
        }
        self.dust.retain(|m| m.age < 5);

        // Intentionally slow & clumsy compared to the hyperactive mouse!
        let max_speed = 2.6 * speed_scale;
        let prev_facing = self.facing;

        match sighting {
            Some(m) => {
                self.last_seen = Some((m.cx, m.cy));
                let behind = self.is_behind(m.cx);
                let desired_face = self.facing_toward(m.cx);

                match self.mode {
                    CatMode::Search { .. } => {
                        // Mouse just popped back on-screen! Don't notice
                        // immediately — stay comically oblivious for a long
                        // stretch while the mouse zips around the screen!
                        self.behind_ticks = 0;
                        let delay = if behind {
                            self.rand_u32(12, 20)
                        } else {
                            self.rand_u32(8, 15)
                        };
                        self.mode = CatMode::Oblivious { frames: delay };
                        self.wander_target = (
                            self.rand_range(CAT_MIN_X + 6.0, CAT_MAX_X - 6.0),
                            self.rand_range(CAT_MIN_Y + 4.0, CAT_MAX_Y - 4.0),
                        );
                        self.brake();
                    }
                    CatMode::Oblivious { frames } => {
                        // Happily strolling/staring without realizing the mouse
                        // is right there darting around!
                        self.predicted = None;
                        self.steer_toward(
                            self.wander_target.0,
                            self.wander_target.1,
                            0.9 * speed_scale,
                            0.12,
                        );
                        if frames > 1 {
                            self.mode = CatMode::Oblivious { frames: frames - 1 };
                        } else {
                            // 1) Brain finally wakes up -> freezes with `?`!
                            self.mode = CatMode::Huh {
                                frames: self.rand_u32(6, 9),
                                turn_to: desired_face,
                            };
                            self.brake();
                        }
                    }
                    CatMode::Huh { frames, turn_to } => {
                        // Freezes STILL facing the old way with `?`!
                        self.predicted = None;
                        self.brake();
                        if frames > 1 {
                            self.mode = CatMode::Huh {
                                frames: frames - 1,
                                turn_to,
                            };
                        } else {
                            // 2) Slowly turns toward where the mouse is!
                            self.facing = desired_face;
                            self.mode = CatMode::Turn {
                                frames: self.rand_u32(4, 6),
                            };
                        }
                    }
                    CatMode::Turn { frames } => {
                        self.predicted = None;
                        self.brake();
                        if frames > 1 {
                            self.mode = CatMode::Turn { frames: frames - 1 };
                        } else {
                            // 3) Sees the mouse -> startled `!` hop!
                            self.facing = desired_face;
                            self.mode = CatMode::Spot {
                                frames: self.rand_u32(5, 7),
                            };
                        }
                    }
                    CatMode::Spot { frames } => {
                        self.predicted = Some((m.cx, m.cy));
                        self.facing = desired_face;
                        self.brake();
                        if frames > 1 {
                            self.mode = CatMode::Spot { frames: frames - 1 };
                        } else {
                            // 4) Finally lumbers off into Chase!
                            self.mode = CatMode::Chase;
                            self.behind_threshold = self.rand_u32(6, 10);
                        }
                    }
                    CatMode::Chase => {
                        let (cx, cy) = self.center();
                        let dist = (m.cx - cx).hypot(m.cy - cy);
                        if behind && dist > 18.0 {
                            self.behind_ticks += 1;
                        } else {
                            self.behind_ticks = 0;
                        }

                        // Clumsy overshoot: keeps lumbering forward for 6–10
                        // frames before realizing the speedy mouse zoomed
                        // behind its back, then does the full `? -> Turn -> !`!
                        if self.behind_ticks >= self.behind_threshold {
                            self.behind_ticks = 0;
                            self.predicted = None;
                            self.mode = CatMode::Huh {
                                frames: self.rand_u32(6, 9),
                                turn_to: desired_face,
                            };
                            self.brake();
                        } else {
                            // Naive prediction across the full 2D playfield;
                            // heavy sluggish inertia (0.15) makes the goofy
                            // cat constantly overshoot when the mouse jukes!
                            let lead_t = (dist / (max_speed * 1.4)).clamp(0.0, 5.5);
                            let pred_cx = (m.cx + m.vx * lead_t).clamp(16.0, 144.0);
                            let pred_cy = (m.cy + m.vy * lead_t).clamp(18.0, 108.0);
                            self.predicted = Some((pred_cx, pred_cy));

                            let target_x =
                                (pred_cx - CAT_W as f32 * 0.5).clamp(CAT_MIN_X, CAT_MAX_X);
                            let target_y =
                                (pred_cy - CAT_H as f32 * 0.5).clamp(CAT_MIN_Y, CAT_MAX_Y);

                            self.steer_toward(target_x, target_y, max_speed, 0.15);

                            if self.vx > 0.7 {
                                self.facing = Facing::Right;
                            } else if self.vx < -0.7 {
                                self.facing = Facing::Left;
                            }
                        }
                    }
                }
            }
            None => {
                self.predicted = None;
                self.behind_ticks = 0;
                let ticks = match self.mode {
                    CatMode::Search { ticks } => ticks + 1,
                    _ => {
                        self.wander_target = (
                            self.rand_range(CAT_MIN_X + 6.0, CAT_MAX_X - 6.0),
                            self.rand_range(CAT_MIN_Y + 4.0, CAT_MAX_Y - 4.0),
                        );
                        0
                    }
                };
                self.mode = CatMode::Search { ticks };

                // Coasts clumsily toward last-seen spot, then meanders randomly
                // glancing left and right with `?`.
                let (tx, ty, speed) = if ticks < 6 {
                    if let Some((lx, ly)) = self.last_seen {
                        (
                            (lx - CAT_W as f32 * 0.5).clamp(CAT_MIN_X, CAT_MAX_X),
                            (ly - CAT_H as f32 * 0.5).clamp(CAT_MIN_Y, CAT_MAX_Y),
                            max_speed * 0.4,
                        )
                    } else {
                        (self.wander_target.0, self.wander_target.1, 1.1)
                    }
                } else {
                    (
                        self.wander_target.0,
                        self.wander_target.1,
                        1.2 * speed_scale,
                    )
                };

                self.steer_toward(tx, ty, speed, 0.15);

                if ticks >= 5 && ticks % 10 == 0 {
                    self.facing = match self.facing {
                        Facing::Right => Facing::Left,
                        Facing::Left => Facing::Right,
                    };
                } else if self.vx.abs() > 0.8 {
                    self.facing = if self.vx >= 0.0 {
                        Facing::Right
                    } else {
                        Facing::Left
                    };
                }
            }
        }

        // Integrate, enforce STRICT screen containment, and prevent stepping
        // directly onto the mouse's body!
        let next_x = (self.x + self.vx).clamp(CAT_MIN_X, CAT_MAX_X);
        let next_y = (self.y + self.vy).clamp(CAT_MIN_Y, CAT_MAX_Y);
        if let Some(m) = sighting {
            if Self::would_overlap_mouse(next_x, next_y, m)
                && !Self::would_overlap_mouse(self.x, self.y, m)
            {
                self.brake();
            } else {
                self.x = next_x;
                self.y = next_y;
            }
        } else {
            self.x = next_x;
            self.y = next_y;
        }

        if self.x <= CAT_MIN_X || self.x >= CAT_MAX_X {
            self.vx *= 0.25;
        }
        if self.y <= CAT_MIN_Y || self.y >= CAT_MAX_Y {
            self.vy *= 0.25;
        }

        // Advance gallop cycle proportional to actual ground speed.
        let speed = self.vx.hypot(self.vy);
        if speed > 0.75
            && matches!(
                self.mode,
                CatMode::Chase | CatMode::Search { .. } | CatMode::Oblivious { .. }
            )
        {
            let step = (0.5 + speed * 0.16).clamp(0.55, 1.05);
            self.gait_phase = (self.gait_phase + step) % 8.0;
        }

        // Emit paw dust on hind-drive frames or sudden turning.
        let hind_drive = (self.gait_phase as usize) == 6 && speed > 1.7;
        let sharp_turn = prev_facing != self.facing && speed > 1.0;
        if hind_drive || sharp_turn {
            let foot_x = match self.facing {
                Facing::Right => self.x as i32 + 18,
                Facing::Left => self.x as i32 + CAT_W - 18,
            };
            let foot_y = self.y as i32 + CAT_H - 6;
            self.dust.push(DustMote {
                x: foot_x,
                y: foot_y,
                age: 0,
            });
        }
    }

    /// Active sprite pose based on motion speed and reaction phase.
    #[must_use]
    pub fn pose(&self) -> &'static CatPose {
        let speed = self.vx.hypot(self.vy);
        match self.mode {
            CatMode::Huh { .. } | CatMode::Turn { .. } => {
                &CAT_ALERT[((self.tick / 3) % 2) as usize]
            }
            CatMode::Spot { frames } => {
                if frames >= 3 {
                    &CAT_GALLOP[3]
                } else {
                    &CAT_ALERT[0]
                }
            }
            CatMode::Oblivious { .. } | CatMode::Chase | CatMode::Search { .. } => {
                if speed < 0.85 {
                    &CAT_ALERT[((self.tick / 4) % 2) as usize]
                } else {
                    &CAT_GALLOP[(self.gait_phase as usize) % 8]
                }
            }
        }
    }

    /// Extra vertical offset for the startled `!` mini-hop on `Spot`.
    #[must_use]
    pub fn reaction_dy(&self) -> i32 {
        match self.mode {
            CatMode::Spot { frames } if frames >= 3 => -2,
            _ => 0,
        }
    }

    /// Status symbol above the cat's head:
    /// - `Oblivious` -> none (still clueless!)
    /// - `Huh` -> `?` (finally suspects something, still facing wrong way!)
    /// - `Turn` -> none (slowly turning around)
    /// - `Spot` -> `!` (saw the mouse, startled!)
    /// - `Search` -> `?` (mouse vanished through a wall)
    #[must_use]
    pub fn emote(&self) -> Option<char> {
        match self.mode {
            CatMode::Huh { .. } => Some('?'),
            CatMode::Spot { .. } => Some('!'),
            CatMode::Search { ticks } if ticks >= 3 => Some('?'),
            CatMode::Oblivious { .. }
            | CatMode::Search { .. }
            | CatMode::Turn { .. }
            | CatMode::Chase => None,
        }
    }

    #[must_use]
    pub fn whisker_twitch(&self) -> bool {
        matches!(self.mode, CatMode::Chase) && self.tick % 4 < 2
    }

    fn brake(&mut self) {
        self.vx *= 0.45;
        self.vy *= 0.45;
        if self.vx.abs() < 0.2 {
            self.vx = 0.0;
        }
        if self.vy.abs() < 0.2 {
            self.vy = 0.0;
        }
    }

    fn steer_toward(&mut self, tx: f32, ty: f32, max_speed: f32, responsiveness: f32) {
        let dx = tx - self.x;
        let dy = ty - self.y;
        let dist = dx.hypot(dy);
        if dist < 2.5 {
            self.brake();
            return;
        }
        let speed = max_speed.min(dist * 0.45);
        let desired_vx = dx / dist * speed;
        let desired_vy = dy / dist * speed;
        self.vx += (desired_vx - self.vx) * responsiveness;
        self.vy += (desired_vy - self.vy) * responsiveness;
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn rand_u32(&mut self, lo: u32, hi_inclusive: u32) -> u32 {
        let span = (hi_inclusive - lo + 1) as u64;
        lo + (self.next_u64() % span) as u32
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        let unit = (self.next_u64() & 0xFFFF) as f32 / 65535.0;
        lo + (hi - lo) * unit
    }
}
