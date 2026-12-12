//! Remote samplers: Wuying cloud PC via SSH, Android phone via ADB.
//!
//! Both are subprocess-based and take 70-250ms per call, so they run on a
//! background thread at a slower cadence (5s) than the local sampler (1 Hz).
//! The main loop only ever reads a cached snapshot.

use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Wuying cloud PC metrics.
#[derive(Debug, Clone, Default)]
pub struct WuyingMetrics {
    /// 1-minute load average.
    pub load: f32,
    /// Number of CPU cores.
    pub cores: u32,
    /// Memory used, bytes.
    pub mem_used: u64,
    /// Total memory, bytes.
    pub mem_total: u64,
    /// Uptime, seconds.
    pub uptime_secs: u64,
    /// Whether the last fetch succeeded.
    pub online: bool,
}

/// Android phone metrics.
#[derive(Debug, Clone, Default)]
pub struct PhoneMetrics {
    /// Battery level 0-100.
    pub battery: u32,
    /// Battery temperature, degrees C.
    pub temp: f32,
    /// Discharge power, watts (current_now x voltage_now). Zero when charging.
    pub power_w: f32,
    /// CPU busy fraction 0..1.
    pub cpu: f32,
    /// Memory used, bytes.
    pub mem_used: u64,
    /// Total memory, bytes.
    pub mem_total: u64,
    /// Music playback state: "PLAYING", "PAUSED", or empty.
    pub music_state: String,
    /// Music app display name.
    pub music_app: String,
    /// Track title (ASCII only; CJK titles are dropped by the renderer).
    pub music_track: String,
    /// Whether the last fetch succeeded.
    pub online: bool,
}

/// Combined remote snapshot.
#[derive(Debug, Clone, Default)]
pub struct RemoteMetrics {
    /// Wuying cloud PC.
    pub wuying: WuyingMetrics,
    /// Android phone.
    pub phone: PhoneMetrics,
    /// When this snapshot was taken.
    #[allow(dead_code)]
    pub at: Option<Instant>,
}

fn run(cmd: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().ok()?;
                return Some(String::from_utf8_lossy(&out.stdout).into_owned());
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
}

/// Fetch Wuying metrics in one SSH call.
pub fn fetch_wuying() -> WuyingMetrics {
    // One round trip: load, cores, meminfo, uptime.
    let script = "cat /proc/loadavg; nproc; grep -E 'MemTotal|MemAvailable' /proc/meminfo; cut -d' ' -f1 /proc/uptime";
    let Some(out) = run(
        "ssh",
        &[
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=8",
            "wuying",
            script,
        ],
        Duration::from_secs(15),
    ) else {
        return WuyingMetrics::default();
    };

    let mut m = WuyingMetrics {
        online: true,
        ..Default::default()
    };
    for line in out.lines() {
        if line.contains('/') && line.contains(' ') && line.split(' ').count() >= 5 {
            // loadavg: "1.77 1.12 1.15 1/2479 1464361"
            if let Some(first) = line.split_whitespace().next() {
                m.load = first.parse().unwrap_or(0.0);
            }
        } else if line.starts_with("MemTotal:") {
            m.mem_total = parse_meminfo_kb(line) * 1024;
        } else if line.starts_with("MemAvailable:") {
            let avail = parse_meminfo_kb(line) * 1024;
            m.mem_used = m.mem_total.saturating_sub(avail);
        } else if let Ok(n) = line.trim().parse::<u32>() {
            m.cores = n;
        } else if let Ok(up) = line.trim().parse::<f64>() {
            m.uptime_secs = up as u64;
        }
    }
    m
}

fn parse_meminfo_kb(line: &str) -> u64 {
    line.split_whitespace()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Fetch phone metrics via ADB.
pub fn fetch_phone(prev_cpu: Option<&[u64; 4]>) -> (PhoneMetrics, Option<[u64; 4]>) {
    let mut m = PhoneMetrics {
        online: true,
        ..Default::default()
    };

    // Battery + power (current_now in uA, voltage_now in uV).
    if let Some(out) = run(
        "adb",
        &["shell", "dumpsys battery | grep -E 'level|temperature'; cat /sys/class/power_supply/battery/current_now /sys/class/power_supply/battery/voltage_now"],
        Duration::from_secs(8),
    ) {
        for line in out.lines() {
            if line.contains("level:") {
                m.battery = line
                    .split(':')
                    .nth(1)
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
            } else if line.contains("temperature:") {
                let t: f32 = line
                    .split(':')
                    .nth(1)
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .unwrap_or(0.0);
                m.temp = t / 10.0;
            }
        }
        // The last two bare numeric lines are current_now then voltage_now.
        let nums: Vec<i64> = out
            .lines()
            .filter(|l| !l.contains(':'))
            .filter_map(|l| l.trim().parse::<i64>().ok())
            .collect();
        if nums.len() >= 2 {
            let ua = nums[nums.len() - 2].unsigned_abs() as f64;
            let uv = nums[nums.len() - 1].unsigned_abs() as f64;
            m.power_w = (ua * uv / 1e12) as f32;
        }
    }

    // Memory + CPU in one call.
    let mut cpu_ticks: Option<[u64; 4]> = None;
    if let Some(out) = run(
        "adb",
        &[
            "shell",
            "grep -E 'MemTotal|MemAvailable' /proc/meminfo; head -1 /proc/stat",
        ],
        Duration::from_secs(8),
    ) {
        for line in out.lines() {
            if line.starts_with("MemTotal:") {
                m.mem_total = parse_meminfo_kb(line) * 1024;
            } else if line.starts_with("MemAvailable:") {
                let avail = parse_meminfo_kb(line) * 1024;
                m.mem_used = m.mem_total.saturating_sub(avail);
            } else if line.starts_with("cpu ") {
                // user nice system idle — fields 1..4
                let v: Vec<u64> = line
                    .split_whitespace()
                    .skip(1)
                    .take(4)
                    .filter_map(|s| s.parse().ok())
                    .collect();
                if v.len() == 4 {
                    let curr = [v[0], v[1], v[2], v[3]];
                    if let Some(prev) = prev_cpu {
                        let d: Vec<u64> = (0..4).map(|i| curr[i].saturating_sub(prev[i])).collect();
                        let total: u64 = d.iter().sum();
                        if total > 0 {
                            let busy = d[0] + d[1] + d[2];
                            m.cpu = busy as f32 / total as f32;
                        }
                    }
                    cpu_ticks = Some(curr);
                }
            }
        }
    }

    // Music playback state.
    if let Some(out) = run(
        "adb",
        &[
            "shell",
            "dumpsys media_session | grep -E 'state=PlaybackState|metadata:|package='",
        ],
        Duration::from_secs(8),
    ) {
        let mut current_pkg = String::new();
        let mut found_playing = false;
        for line in out.lines() {
            let line = line.trim();
            if let Some(pkg) = line.strip_prefix("package=") {
                current_pkg = pkg.to_string();
            } else if line.contains("state=PLAYING") && !found_playing {
                found_playing = true;
                m.music_state = "PLAYING".to_string();
                m.music_app = app_display_name(&current_pkg).to_string();
            } else if found_playing && line.starts_with("metadata:") {
                // "metadata: size=20, description=天际, 洋澜一, 天际"
                if let Some(desc) = line.split("description=").nth(1) {
                    let title = desc.split(',').next().unwrap_or("").trim();
                    m.music_track = title.to_string();
                }
                break;
            }
        }
        if m.music_state.is_empty() {
            m.music_state = "IDLE".to_string();
        }
    }

    (m, cpu_ticks)
}

fn app_display_name(pkg: &str) -> &str {
    match pkg {
        "com.tencent.qqmusic" => "QQMUSIC",
        "com.netease.cloudmusic" => "NETEASE",
        "cmccwm.mobilemusic" => "MIGU",
        "com.spotify.music" => "SPOTIFY",
        "com.apple.android.music" => "APPLE",
        other => other.rsplit('.').next().unwrap_or(other),
    }
}

/// Background remote sampler: refreshes every `interval`, main loop reads cache.
pub struct RemoteSampler {
    cache: Arc<Mutex<RemoteMetrics>>,
}

impl RemoteSampler {
    /// Spawn the background thread.
    #[must_use]
    pub fn start(interval: Duration) -> Self {
        let cache = Arc::new(Mutex::new(RemoteMetrics::default()));
        let cache2 = Arc::clone(&cache);
        std::thread::spawn(move || {
            let mut prev_phone_cpu: Option<[u64; 4]> = None;
            loop {
                let wuying = fetch_wuying();
                let (phone, cpu) = fetch_phone(prev_phone_cpu.as_ref());
                if let Some(c) = cpu {
                    prev_phone_cpu = Some(c);
                }
                if let Ok(mut guard) = cache2.lock() {
                    *guard = RemoteMetrics {
                        wuying,
                        phone,
                        at: Some(Instant::now()),
                    };
                }
                std::thread::sleep(interval);
            }
        });
        Self { cache }
    }

    /// Latest snapshot (may be default/empty before the first fetch completes).
    #[must_use]
    pub fn snapshot(&self) -> RemoteMetrics {
        self.cache.lock().map(|g| g.clone()).unwrap_or_default()
    }
}
