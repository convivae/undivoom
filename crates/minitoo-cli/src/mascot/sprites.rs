//! ASCII sprites, directional mirroring, and calm terminal-green palette for
//! the full-screen 2D cat-and-mouse chase.

use divoom_core::render::{Color, Framebuffer};

pub const CELL_W: i32 = 6;
pub const CELL_H: i32 = 7;

/// Horizontal sprite facing. All canonical sprites are authored facing right
/// and mirrored horizontally when facing left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    Right,
    Left,
}

/// Calm terminal-green brightness hierarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Eye,
    Fur,
    Accent,
    Far,
    Dim,
    Bg,
}

impl Tone {
    #[must_use]
    pub fn color(self) -> Color {
        match self {
            Self::Eye => Color(156, 214, 174),
            Self::Fur => Color(74, 168, 106),
            Self::Accent => Color(52, 134, 82),
            Self::Far => Color(38, 108, 66),
            Self::Dim => Color(24, 78, 46),
            Self::Bg => Color(9, 32, 19),
        }
    }
}

pub fn glyph(fb: &mut Framebuffer, x: i32, y: i32, ch: char, tone: Tone) {
    fb.draw_char(x, y, ch, tone.color());
}

pub fn text(fb: &mut Framebuffer, x: i32, y: i32, value: &str, tone: Tone) {
    fb.draw_text(x, y, value, tone.color());
}

/// Horizontally mirror one row of ASCII art so right-facing sprites flip
/// cleanly to left-facing sprites.
#[must_use]
pub fn mirror_ascii(row: &str) -> String {
    row.chars()
        .rev()
        .map(|ch| match ch {
            '/' => '\\',
            '\\' => '/',
            '(' => ')',
            ')' => '(',
            '<' => '>',
            '>' => '<',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '`' => '\'',
            '\'' => '`',
            other => other,
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct SpriteOpts {
    pub row_h: i32,
    pub facing: Facing,
    pub opaque: bool,
    pub base: Tone,
}

/// Draw a multi-row ASCII sprite with custom vertical row spacing and optional
/// horizontal mirroring + opaque background mask.
///
/// The opaque clear pass always runs BEFORE any glyph is drawn so row `r + 1`
/// never clips the bottom pixels of row `r`.
pub fn draw_sprite(fb: &mut Framebuffer, x: i32, y: i32, rows: &[&str], opts: SpriteOpts) {
    let owned: Vec<String> = rows
        .iter()
        .map(|r| match opts.facing {
            Facing::Right => (*r).to_string(),
            Facing::Left => mirror_ascii(r),
        })
        .collect();

    if opts.opaque {
        for (r, row) in owned.iter().enumerate() {
            if let (Some(first), Some(last)) = (row.find(|c| c != ' '), row.rfind(|c| c != ' ')) {
                let sy = y + r as i32 * opts.row_h;
                fb.fill_rect(
                    x + first as i32 * CELL_W - 1,
                    sy,
                    (last - first + 1) as i32 * CELL_W + 1,
                    CELL_H,
                    Color::BLACK,
                );
            }
        }
    }

    for (r, row) in owned.iter().enumerate() {
        let sy = y + r as i32 * opts.row_h;
        for (c, ch) in row.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let tone = match opts.base {
                Tone::Fur => match ch {
                    'o' | 'O' | '@' => Tone::Eye,
                    ':' | '"' | '~' | '=' | ',' | '-' if r == 2 && ch == '-' => Tone::Fur,
                    ':' | '"' | '~' | '=' | ',' => Tone::Accent,
                    _ => Tone::Fur,
                },
                other => other,
            };
            glyph(fb, x + c as i32 * CELL_W, sy, ch, tone);
        }
    }
}

// ------------------------------------------------------------------ cat art

/// Logical sprite box of the chubby short-legged cat: 15 cols x 7 rows
/// (90 x 49 px), leaving ample room to sprint freely across the 160x128 arena.
pub const CAT_COLS: i32 = 15;
pub const CAT_ROWS: i32 = 7;
pub const CAT_W: i32 = CAT_COLS * CELL_W;
pub const CAT_H: i32 = CAT_ROWS * CELL_H;

pub struct CatPose {
    pub dy: i32,
    pub far_legs: [&'static str; 7],
    pub body: [&'static str; 7],
}

/// 8-phase rotary gallop of the chubby short-legged tabby cat (facing right).
/// Compact 15x7 box: plump round cheeks, single side eye, tabby `))`, bouncy
/// tail, and short chunky double-lined legs with rounded paws (`(_/` `\_)`).
pub const CAT_GALLOP: [CatPose; 8] = [
    // 0: Extended flight — stretched & airborne, chunky paws reaching out!
    CatPose {
        dy: -2,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "  / /     \\ \\  ",
            " (_/       \\_) ",
        ],
        body: [
            "         /\\_\\  ",
            "        /   o\\ ",
            "___ --/    _)= ",
            "(  \\/ ))   _/  ",
            "   (      /    ",
            "   / /___\\ \\   ",
            "  (_/     \\_)  ",
        ],
    },
    // 1: Front strike — front chunky paws reach down, hind folding in.
    CatPose {
        dy: -1,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "   / /   | |   ",
            "  (_/    \\_)   ",
        ],
        body: [
            "        /\\_^   ",
            "       /   o\\  ",
            " __ -/    _)=  ",
            "(  \\/ ))  _/   ",
            "   (     /     ",
            "   / /__| |    ",
            "  (_/   \\_)    ",
        ],
    },
    // 2: Front support — front paws planted, hind legs swinging forward.
    CatPose {
        dy: 0,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "    \\ \\ | |    ",
            "     \\_) (_)   ",
        ],
        body: [
            " _     /\\_^    ",
            "/ \\   /   o\\   ",
            "(  --/    _)=  ",
            " \\/  ))   _/   ",
            "  (      /     ",
            "  | |___| |    ",
            "  (_/   (_)    ",
        ],
    },
    // 3: Coiling — back rounds up, chunky paws tucking toward center.
    CatPose {
        dy: -1,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "     \\ \\ / /   ",
            "      \\_)(_/   ",
        ],
        body: [
            " __    /\\_^    ",
            "/  \\  /   o\\   ",
            "(  --/   _)=   ",
            " \\/ ))   _/    ",
            "  \\     /      ",
            "   \\ \\_/ /     ",
            "    \\_) (_/    ",
        ],
    },
    // 4: Gathered flight — peak loaf-cat arch! Paws tucked tight, tail curled!
    CatPose {
        dy: -3,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "     \\ \\/ /    ",
            "      \\__/     ",
        ],
        body: [
            "  __   /\\_^    ",
            " /  \\ /   o\\   ",
            " ( --/   _)=   ",
            "  \\/ ))  _/    ",
            "   \\    /      ",
            "    \\ \\/ /     ",
            "     \\_)(_/    ",
        ],
    },
    // 5: Hind strike — hind chunky paws drop down, front paws lift forward.
    CatPose {
        dy: -1,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "    | |  \\ \\   ",
            "    (_)   \\_)  ",
        ],
        body: [
            " _     /\\_^    ",
            "/ \\   /   o\\   ",
            "(  --/   _)=   ",
            " \\/ ))   _/    ",
            "  (     /      ",
            "  | |___\\ \\    ",
            "  (_)    \\_)   ",
        ],
    },
    // 6: Hind drive — hind paws push off hard, front paws shooting forward!
    CatPose {
        dy: 0,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "   / /    \\ \\  ",
            "  (_/      \\_) ",
        ],
        body: [
            "        /\\_\\   ",
            "       /   o\\  ",
            " __ -/    _)=  ",
            "(  \\/ ))  _/   ",
            "   (     /     ",
            "   / /___\\ \\   ",
            "  (_/     \\_)  ",
        ],
    },
    // 7: Launch — stretching into full leap!
    CatPose {
        dy: -2,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "  / /     \\ \\  ",
            " (_/       \\_) ",
        ],
        body: [
            "         /\\_\\  ",
            "        /   o\\ ",
            "___ --/    _)= ",
            "(  \\/ ))   _/  ",
            "   (      /    ",
            "   / /___\\ \\   ",
            "  (_/     \\_)  ",
        ],
    },
];

/// Alert search / scan poses when the mouse has escaped off-screen: ears
/// perked upright, all four stubby paws planted neatly, tail swishing gently.
pub const CAT_ALERT: [CatPose; 2] = [
    CatPose {
        dy: 0,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "   | |   | |   ",
            "   (_)   (_)   ",
        ],
        body: [
            "  _    /\\_^    ",
            " / \\  /   o\\   ",
            " ( --/    _)=  ",
            "  \\/ ))   _/   ",
            "   (     /     ",
            "   | |__| |    ",
            "   (_)  (_)    ",
        ],
    },
    CatPose {
        dy: 0,
        far_legs: [
            "               ",
            "               ",
            "               ",
            "               ",
            "               ",
            "   | |   | |   ",
            "   (_)   (_)   ",
        ],
        body: [
            "   _   /\\_^    ",
            "  / \\ /   o\\   ",
            "  (--/    _)=  ",
            "  \\/ ))   _/   ",
            "   (     /     ",
            "   | |__| |    ",
            "   (_)  (_)    ",
        ],
    },
];

// ----------------------------------------------------------------- mouse art

/// Petite, detailed mouse (5 cols x 3 tight rows = 30 x 19 px, plus animated
/// 2-char tail trailing behind). Clearly smaller & nimbler than the cat.
pub const MOUSE_W: i32 = 5 * CELL_W;
pub const MOUSE_H: i32 = 19;

/// Four animated scurry phases (facing right):
/// - Row 0: neat round ear `()` slightly tucked back on the head
/// - Row 1: rounded back, bright eye `o`, pointed snout `>`, twitching whisker
/// - Row 2: plump belly + alternating rapid little paws
pub const MOUSE_SCURRY: [[&str; 3]; 4] = [
    [r" ()  ", r"/ o>-", r"(\_/)"],
    [r" ()  ", r"/ o> ", r"(_\/)"],
    [r" ()  ", r"/ o>-", r"(\/_)"],
    [r" ()  ", r"/ o> ", r"(_/\)"],
];

/// Panicked / glancing-back mouse when the cat gets close: ear perked, eye
/// darting back toward the pursuer, feet scrambling fast!
pub const MOUSE_PANIC: [[&str; 3]; 2] = [
    [r" ()  ", r"/o >-", r"(\/\)"],
    [r" ()  ", r"/o > ", r"(/\/)"],
];

/// Draw the refined petite mouse at `(x, y)` (top-left of its 30x19 body box),
/// with an expressive 2-segment wavy tail that tilts subtly with vertical
/// velocity `vy` and a `!` when startled.
pub fn draw_mouse(
    fb: &mut Framebuffer,
    x: i32,
    y: i32,
    facing: Facing,
    phase: usize,
    vy: f32,
    panicked: bool,
) {
    // Subtle 1-px scurry hop so the mouse looks nimble and bouncy.
    let hop = match phase % 4 {
        1 => -1,
        2 => -2,
        _ => 0,
    };
    let my = y + hop;

    // Expressive trailing tail (2 segments, waving smoothly + trailing opposite `vy`).
    let tail_dy = (-vy * 0.6).round().clamp(-3.0, 3.0) as i32;
    let tail_str = match phase % 4 {
        0 => "~-",
        1 => "-~",
        2 => "~_",
        _ => "_~",
    };
    match facing {
        Facing::Right => {
            text(fb, x - 11, my + 8 + tail_dy, tail_str, Tone::Accent);
        }
        Facing::Left => {
            let flipped = mirror_ascii(tail_str);
            text(
                fb,
                x + MOUSE_W - 1,
                my + 8 + tail_dy,
                &flipped,
                Tone::Accent,
            );
        }
    }

    let sprite_rows: &[&str; 3] = if panicked {
        &MOUSE_PANIC[phase % 2]
    } else {
        &MOUSE_SCURRY[phase % 4]
    };

    // Tight 6-px row pitch keeps the petite mouse compact & crisp.
    draw_sprite(
        fb,
        x,
        my,
        sprite_rows,
        SpriteOpts {
            row_h: 6,
            facing,
            opaque: true,
            base: Tone::Fur,
        },
    );

    if panicked {
        let ex = match facing {
            Facing::Right => x + 14,
            Facing::Left => x + 10,
        };
        glyph(fb, ex, (my - 8).max(11), '!', Tone::Eye);
    }
}

/// Draw the chubby cat at `(x, y)` (top-left of its 90x49 box), including far
/// legs, opaque body, whisker twitch, and optional status emote (`!` or `?`).
pub fn draw_cat(
    fb: &mut Framebuffer,
    x: i32,
    y: i32,
    facing: Facing,
    pose: &CatPose,
    whisker_twitch: bool,
    emote: Option<char>,
) {
    let cy = y + pose.dy;
    draw_sprite(
        fb,
        x,
        cy,
        &pose.far_legs,
        SpriteOpts {
            row_h: CELL_H,
            facing,
            opaque: false,
            base: Tone::Far,
        },
    );
    draw_sprite(
        fb,
        x,
        cy,
        &pose.body,
        SpriteOpts {
            row_h: CELL_H,
            facing,
            opaque: true,
            base: Tone::Fur,
        },
    );

    if whisker_twitch {
        let (wx, wy) = match facing {
            Facing::Right => (x + CAT_W - 2, cy + 2 * CELL_H),
            Facing::Left => (x - 4, cy + 2 * CELL_H),
        };
        glyph(fb, wx, wy, '-', Tone::Accent);
    }

    if let Some(ch) = emote {
        let ex = match facing {
            Facing::Right => x + 11 * CELL_W,
            Facing::Left => x + 3 * CELL_W,
        };
        glyph(fb, ex, (cy - 8).max(11), ch, Tone::Eye);
    }
}
