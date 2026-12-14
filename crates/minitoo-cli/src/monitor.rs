//! The monitor: three rotating pages (Mac / Wuying / Phone), each with a live
//! clock in the header, pushed at ~1 Hz.
//!
//! Layout is 160x128 with a 5x7 font: a header row (time + page tag), a
//! separator, then per-device metric rows with progress bars.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use divoom_core::device;
use divoom_core::display::{DisplayFile, ZstdCompressor};
use divoom_core::panel::Panel;
use divoom_core::render::{Color, Framebuffer};
use divoom_core::session::Session;
use divoom_core::tools::Tool;

use crate::bridge::BridgeTransport;
use crate::remote::{PhoneMetrics, RemoteMetrics, RemoteSampler, WuyingMetrics};
use crate::sampler::{Metrics, Sampler};

static STOP: AtomicBool = AtomicBool::new(false);

/// A monitor page. Only pages whose data source is reachable are rotated in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    /// This Mac (always present).
    Mac,
    /// Wuying cloud PC (SSH).
    Wuying,
    /// Android phone (ADB).
    Phone,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Page::Mac => "MAC",
            Page::Wuying => "WY",
            Page::Phone => "PH",
        }
    }
}

extern "C" fn on_signal(_: i32) {
    STOP.store(true, Ordering::SeqCst);
}

/// Local wall-clock time as (h, m, s).
fn local_hms() -> (i32, i32, i32) {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

/// Draw the header: `HH:MM:SS` on the left, page tag on the right.
fn header(fb: &mut Framebuffer, tag: &str) {
    let (h, m, _s) = local_hms();
    // HH:MM only: a seconds field would change every frame and defeat the
    // unchanged-frame skip below. With HH:MM a quiet page may not need a
    // single push for a whole minute.
    fb.draw_text(4, 3, &format!("{:02}:{:02}", h, m), Color::WHITE);
    fb.draw_text(104, 3, tag, Color::CYAN);
    for x in 0..160 {
        fb.set_pixel(x, 12, Color(40, 40, 40));
    }
}

fn bar_row(fb: &mut Framebuffer, y: i32, label: &str, frac: f32, color: Color) {
    fb.draw_text(4, y, label, Color::WHITE);
    fb.draw_bar(4, y + 10, 152, 9, frac, color);
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / 1_073_741_824.0
}

fn render_mac(fb: &mut Framebuffer, m: &Metrics, tag: &str) {
    header(fb, tag);
    bar_row(
        fb,
        18,
        &format!("CPU {:2}%", (m.cpu * 100.0) as u32),
        m.cpu,
        Color::GREEN,
    );
    bar_row(
        fb,
        44,
        &format!("RAM {:.1}/{:.0}G", gib(m.mem_used), gib(m.mem_total)),
        m.mem_used as f32 / m.mem_total.max(1) as f32,
        Color::MAGENTA,
    );
    fb.draw_text(
        4,
        72,
        &format!("NET v{}K ^{}K", m.net_in / 1024, m.net_out / 1024),
        Color::CYAN,
    );
    // Simple network activity bar: log-scaled, 1 MB/s = full.
    let net_frac = ((m.net_in + m.net_out) as f32 / 1_048_576.0).min(1.0);
    fb.draw_bar(4, 82, 152, 9, net_frac, Color::CYAN);
    // Power: real battery discharge watts, or "AC" when plugged in.
    if m.on_battery {
        fb.draw_text(
            4,
            98,
            &format!("PWR {:.1}W  BAT {}%", m.power_w, m.battery),
            Color::YELLOW,
        );
    } else {
        fb.draw_text(
            4,
            98,
            &format!("AC POWER  BAT {}%", m.battery),
            Color::YELLOW,
        );
    }
    fb.draw_text(
        4,
        112,
        &format!("M5  {} cores", m.cpu_per_core.len()),
        Color(120, 120, 120),
    );
}

fn render_wuying(fb: &mut Framebuffer, w: &WuyingMetrics, tag: &str) {
    header(fb, tag);
    if !w.online {
        fb.draw_text(4, 40, "OFFLINE", Color::RED);
        return;
    }
    // Load normalised against core count: load == cores means fully busy.
    let load_frac = if w.cores > 0 {
        w.load / w.cores as f32
    } else {
        0.0
    };
    bar_row(
        fb,
        18,
        &format!("LOAD {:.2} ({}c)", w.load, w.cores),
        load_frac,
        Color::GREEN,
    );
    bar_row(
        fb,
        44,
        &format!("RAM {:.1}/{:.0}G", gib(w.mem_used), gib(w.mem_total)),
        w.mem_used as f32 / w.mem_total.max(1) as f32,
        Color::MAGENTA,
    );
    let days = w.uptime_secs / 86400;
    let hours = (w.uptime_secs % 86400) / 3600;
    fb.draw_text(4, 72, &format!("UP {}d {}h", days, hours), Color::CYAN);
    fb.draw_text(4, 100, "Ubuntu 32 cores", Color(120, 120, 120));
}

/// Keep only ASCII-printable characters; a CJK track title cannot be drawn
/// with the 5x7 bitmap font, so fall back to the app name alone.
fn ascii_or_empty(text: &str) -> String {
    if text.chars().all(|c| (32..=126).contains(&(c as u32))) {
        text.to_string()
    } else {
        String::new()
    }
}

fn render_phone(fb: &mut Framebuffer, p: &PhoneMetrics, tag: &str) {
    header(fb, tag);
    if !p.online {
        fb.draw_text(4, 40, "OFFLINE", Color::RED);
        return;
    }
    bar_row(
        fb,
        18,
        &format!(
            "CPU {:2}% RAM {:.0}G",
            (p.cpu * 100.0) as u32,
            gib(p.mem_used)
        ),
        p.cpu,
        Color::GREEN,
    );
    bar_row(
        fb,
        44,
        &format!(
            "RAM {:.1}/{:.0}G  {:.0}C",
            gib(p.mem_used),
            gib(p.mem_total),
            p.temp
        ),
        p.mem_used as f32 / p.mem_total.max(1) as f32,
        Color::MAGENTA,
    );
    if p.music_state == "PLAYING" {
        fb.draw_text(4, 72, &format!("> PLAYING {}", p.music_app), Color::CYAN);
        let track = ascii_or_empty(&p.music_track);
        if !track.is_empty() {
            // Truncate to fit 26 columns.
            let short: String = track.chars().take(26).collect();
            fb.draw_text(4, 82, &short, Color::YELLOW);
        }
    } else {
        fb.draw_text(4, 72, "NO MUSIC", Color(120, 120, 120));
    }
    fb.draw_text(4, 100, "PZ261A 8 cores", Color(120, 120, 120));
}

/// Render the three pages with the current metrics and write raw RGB files.
/// Used by `render-test` to inspect the layout without a device.
pub fn render_test_pages(out_dir: &str) {
    let panel = Panel::MINITOO;
    let mut sampler = Sampler::new();
    let _ = sampler.sample();
    std::thread::sleep(Duration::from_millis(300));
    let m = sampler.sample();
    let r = crate::remote::RemoteMetrics {
        wuying: crate::remote::fetch_wuying(),
        phone: crate::remote::fetch_phone(None).0,
        at: None,
    };
    for page in 0..3 {
        let mut fb = Framebuffer::new(panel);
        fb.fill(Color::BLACK);
        match page {
            0 => render_mac(&mut fb, &m, "MAC 1/3"),
            1 => render_wuying(&mut fb, &r.wuying, "WY 2/3"),
            _ => render_phone(&mut fb, &r.phone, "PH 3/3"),
        }
        std::fs::write(format!("{out_dir}/page{page}.rgb"), fb.as_bytes()).expect("write");
    }
}

const RECONNECT_INITIAL: Duration = Duration::from_secs(2);
const RECONNECT_MAX: Duration = Duration::from_secs(30);
/// How long a reconnect attempt waits for the RFCOMM channel.
///
/// Much shorter than the 20 s first-connect budget: the wait happens inside
/// IOBluetooth, so a long one both delays recovery and makes Ctrl-C feel stuck
/// while the link is down.
const RECONNECT_READY_TIMEOUT: Duration = Duration::from_secs(6);

/// Sleep without delaying Ctrl-C for more than 100 ms.
fn sleep_interruptible(duration: Duration) -> bool {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if STOP.load(Ordering::SeqCst) {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(Duration::from_millis(100)));
    }
    !STOP.load(Ordering::SeqCst)
}

fn stop_tools(session: &mut Session<BridgeTransport>, timeout: Duration) {
    for tool in Tool::ALL {
        let _ = session.request(&tool.stop_frame(), timeout);
    }
}

/// Connect with exponential backoff until success or Ctrl-C.
///
/// `first_timeout` is the budget for the first attempt only. Startup passes the
/// generous 20 s default; a reconnect passes the short budget so a dead link is
/// retried quickly and Ctrl-C is not swallowed by one long IOBluetooth wait.
fn connect_with_retry(
    bridge: &std::path::Path,
    target: &str,
    first_timeout: Duration,
) -> divoom_core::Result<Option<Session<BridgeTransport>>> {
    let mut backoff = RECONNECT_INITIAL;
    let mut first = true;
    loop {
        if STOP.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let ready_timeout = if first {
            first_timeout
        } else {
            RECONNECT_READY_TIMEOUT
        };
        first = false;
        match BridgeTransport::connect_with_ready_timeout(bridge, target, Some(1), ready_timeout) {
            Ok(transport) => {
                println!(
                    "connected: {} ({})",
                    transport.info().name,
                    transport.info().address
                );
                return Ok(Some(Session::new(transport)));
            }
            Err(e) => {
                eprintln!("connect failed: {e}; retrying in {}s", backoff.as_secs());
                if !sleep_interruptible(backoff) {
                    return Ok(None);
                }
                backoff = (backoff * 2).min(RECONNECT_MAX);
            }
        }
    }
}

/// Stop anything that could own the panel and return to a known clock face.
fn resync_after_reconnect(
    session: &mut Session<BridgeTransport>,
    timeout: Duration,
) -> divoom_core::Result<()> {
    eprintln!("resyncing: stopping tools and restoring the clock face");
    stop_tools(session, timeout);
    session.recover_clock(
        device::DEFAULT_CLOCK_ID,
        true,
        &device::KNOWN_CLOCK_IDS,
        timeout,
    )
}

/// Run the monitor until SIGINT/SIGTERM, reconnecting after link failures.
///
/// The metric samplers keep running while Bluetooth is down. On reconnect the
/// client stops tools and restores the clock before resuming display pushes.
/// The user's volume is deliberately left unchanged.
pub fn run(
    bridge: &std::path::Path,
    target: &str,
    reply_timeout: Duration,
) -> divoom_core::Result<()> {
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }

    let Some(mut session) = connect_with_retry(bridge, target, Duration::from_secs(20))? else {
        return Ok(());
    };

    // Safety: stop any tool that could own the display or make noise. Do not
    // change the user's volume; the monitor only needs the tool slots stopped.
    println!("stopping tools...");
    stop_tools(&mut session, reply_timeout);

    let panel = Panel::MINITOO;
    let compressor = ZstdCompressor::with_level(3);
    let mut sampler = Sampler::new();
    let _ = sampler.sample(); // prime CPU/network deltas
    let remote = RemoteSampler::start(Duration::from_secs(5));

    println!(
        "monitor: pages rotate every 8s, offline sources are dropped. \
         Auto-reconnect is on; Ctrl-C to stop.\n"
    );
    let start = Instant::now();
    let mut frames: u64 = 0;
    let mut skipped: u64 = 0;
    let mut reconnects: u64 = 0;
    let mut last_sent: Option<Vec<u8>> = None;

    while !STOP.load(Ordering::SeqCst) {
        let loop_start = Instant::now();
        let m = sampler.sample();
        let r: RemoteMetrics = remote.snapshot();

        // Only rotate through pages whose source is reachable. A source that
        // drops out mid-run is removed on the next frame; one that comes back
        // is added again. The Mac page is always present.
        let mut pages = vec![Page::Mac];
        if r.wuying.online {
            pages.push(Page::Wuying);
        }
        if r.phone.online {
            pages.push(Page::Phone);
        }
        let idx = (start.elapsed().as_secs() / 8) as usize % pages.len();
        let page = pages[idx];
        let tag = format!("{} {}/{}", page.name(), idx + 1, pages.len());

        let mut fb = Framebuffer::new(panel);
        fb.fill(Color::BLACK);
        match page {
            Page::Mac => render_mac(&mut fb, &m, &tag),
            Page::Wuying => render_wuying(&mut fb, &r.wuying, &tag),
            Page::Phone => render_phone(&mut fb, &r.phone, &tag),
        }

        let raw = fb.into_bytes();
        // The device holds the last frame (it does not revert to the clock),
        // so an identical frame is pure re-transmission: skip it.
        if last_sent.as_deref() == Some(raw.as_slice()) {
            skipped += 1;
            eprintln!(
                "\r[{:4}s] {} unchanged, skipped {}   ",
                start.elapsed().as_secs(),
                page.name(),
                skipped
            );
            let dt = loop_start.elapsed();
            if dt < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_secs(2) - dt);
            }
            continue;
        }
        let file = DisplayFile::build(&[&raw], 1000, panel, &compressor)?;
        match session.send_display(&file, Duration::from_secs(5)) {
            Ok(_) => {
                last_sent = Some(raw);
                frames += 1;
                eprintln!(
                    "\r[{:4}s] {} {}/{} frame {} ({}ms)   ",
                    start.elapsed().as_secs(),
                    page.name(),
                    idx + 1,
                    pages.len(),
                    frames,
                    loop_start.elapsed().as_millis()
                );
            }
            Err(e) => {
                eprintln!("\nsend failed: {e}; reconnecting");
                session.close();
                last_sent = None;

                let Some(mut fresh) = connect_with_retry(bridge, target, RECONNECT_READY_TIMEOUT)?
                else {
                    return Ok(());
                };
                // A reconnect is not complete until tools are stopped and the
                // clock is known-good. If this fails, keep retrying the link.
                loop {
                    match resync_after_reconnect(&mut fresh, reply_timeout) {
                        Ok(()) => break,
                        Err(sync_error) => {
                            eprintln!("resync failed: {sync_error}; reconnecting");
                            fresh.close();
                            let Some(next) =
                                connect_with_retry(bridge, target, RECONNECT_READY_TIMEOUT)?
                            else {
                                return Ok(());
                            };
                            fresh = next;
                        }
                    }
                }
                session = fresh;
                reconnects += 1;
                eprintln!("reconnected ({} total); resuming monitor", reconnects);
                continue;
            }
        }

        let dt = loop_start.elapsed();
        if dt < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_secs(2) - dt);
        }
    }

    // Restore: stop tools first (a stopped tool can still own the display),
    // then hot-pause and reselect the clock.
    println!("\nrestoring the clock face...");
    stop_tools(&mut session, reply_timeout);
    let _ = session.recover_clock(
        device::DEFAULT_CLOCK_ID,
        true,
        &device::KNOWN_CLOCK_IDS,
        reply_timeout,
    );
    println!(
        "monitor stopped: {} pushed, {} skipped (unchanged), {} reconnects",
        frames, skipped, reconnects
    );
    Ok(())
}
