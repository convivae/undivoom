//! macOS system metrics sampler.
//!
//! All APIs are unprivileged C calls; no root, no entitlements.
//! Verified on Apple M5 / macOS 27.2.1 by the research sub-agent.

#![allow(deprecated)] // libc::mach_host_self / mach_task_self work fine.

use std::collections::HashMap;
use std::mem;
use std::time::Instant;

/// A snapshot of system metrics.
#[derive(Debug, Clone)]
pub struct Metrics {
    /// CPU busy fraction 0..1 (sum over all cores).
    pub cpu: f32,
    /// Per-core busy fractions 0..1.
    pub cpu_per_core: Vec<f32>,
    /// Memory used, bytes (Activity Monitor formula).
    pub mem_used: u64,
    /// Total physical memory, bytes.
    pub mem_total: u64,
    /// Network bytes/sec in.
    pub net_in: u64,
    /// Network bytes/sec out.
    pub net_out: u64,
    /// Battery discharge power, watts. Zero on AC (battery neither charges
    /// nor discharges, so there is no battery-side power to measure).
    pub power_w: f32,
    /// Battery charge 0-100.
    pub battery: u32,
    /// True when on battery (discharging), false on AC.
    pub on_battery: bool,
}

/// Read CPU ticks via `host_processor_info(PROCESSOR_CPU_LOAD_INFO)`.
fn read_cpu_ticks() -> Option<Vec<[u64; 4]>> {
    unsafe {
        let host = libc::mach_host_self();
        let mut cpu_count: libc::natural_t = 0;
        let mut info: *mut libc::integer_t = std::ptr::null_mut();
        let mut info_count: libc::mach_msg_type_number_t = 0;

        let kr = libc::host_processor_info(
            host,
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut cpu_count,
            &mut info as *mut *mut libc::integer_t,
            &mut info_count,
        );
        if kr != 0 || info.is_null() {
            return None;
        }

        let mut cores = Vec::with_capacity(cpu_count as usize);
        for i in 0..cpu_count as usize {
            let base = i * libc::CPU_STATE_MAX as usize;
            cores.push([
                *info.add(base + libc::CPU_STATE_USER as usize) as u64,
                *info.add(base + libc::CPU_STATE_NICE as usize) as u64,
                *info.add(base + libc::CPU_STATE_SYSTEM as usize) as u64,
                *info.add(base + libc::CPU_STATE_IDLE as usize) as u64,
            ]);
        }

        libc::vm_deallocate(
            libc::mach_task_self(),
            info as libc::vm_address_t,
            (info_count as usize * mem::size_of::<libc::integer_t>()) as libc::vm_size_t,
        );
        Some(cores)
    }
}

/// Memory usage via `host_statistics64(HOST_VM_INFO64)`.
fn read_memory() -> Option<(u64, u64)> {
    unsafe {
        let host = libc::mach_host_self();
        let mut stats: libc::vm_statistics64 = mem::zeroed();
        let mut count = libc::HOST_VM_INFO64_COUNT;

        let kr = libc::host_statistics64(
            host,
            libc::HOST_VM_INFO64,
            &mut stats as *mut libc::vm_statistics64 as *mut i32,
            &mut count,
        );
        if kr != 0 {
            return None;
        }

        let mut page_size: u64 = 0;
        let mut size = mem::size_of::<u64>();
        if libc::sysctlbyname(
            c"hw.pagesize".as_ptr(),
            &mut page_size as *mut u64 as *mut _,
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            page_size = 16384; // Apple Silicon default
        }

        let mut memsize: u64 = 0;
        size = mem::size_of::<u64>();
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            &mut memsize as *mut u64 as *mut _,
            &mut size,
            std::ptr::null_mut(),
            0,
        );

        // Activity Monitor "Memory Used":
        // (internal - purgeable + wired + compressor) * page_size
        let app_memory = stats
            .internal_page_count
            .saturating_sub(stats.purgeable_count);
        let used =
            (app_memory as u64 + stats.wire_count as u64 + stats.compressor_page_count as u64)
                * page_size;
        Some((used, memsize))
    }
}

/// Network counters via `IFMIB_IFDATA` (true 64-bit, unlike getifaddrs).
fn read_network() -> HashMap<String, (u64, u64)> {
    let mut result = HashMap::new();
    unsafe {
        let mut ifcount: u32 = 0;
        let mut size = mem::size_of::<u32>();
        let mib = [
            libc::CTL_NET,
            libc::PF_LINK,
            libc::NETLINK_GENERIC,
            libc::IFMIB_SYSTEM,
            libc::IFMIB_IFCOUNT,
        ];
        if libc::sysctl(
            mib.as_ptr() as *mut i32,
            mib.len() as u32,
            &mut ifcount as *mut u32 as *mut _,
            &mut size,
            std::ptr::null_mut(),
            0,
        ) != 0
        {
            return result;
        }

        for idx in 1..=ifcount {
            let mut data: libc::ifmibdata = mem::zeroed();
            let mut dsize = mem::size_of::<libc::ifmibdata>();
            let mib = [
                libc::CTL_NET,
                libc::PF_LINK,
                libc::NETLINK_GENERIC,
                libc::IFMIB_IFDATA,
                idx as i32,
                libc::IFDATA_GENERAL,
            ];
            if libc::sysctl(
                mib.as_ptr() as *mut i32,
                mib.len() as u32,
                &mut data as *mut libc::ifmibdata as *mut _,
                &mut dsize,
                std::ptr::null_mut(),
                0,
            ) == 0
            {
                let name = std::ffi::CStr::from_ptr(data.ifmd_name.as_ptr())
                    .to_string_lossy()
                    .into_owned();
                // Only include interfaces that are UP and not loopback/tunnel.
                if data.ifmd_flags & libc::IFF_UP as u32 != 0
                    && data.ifmd_flags & libc::IFF_LOOPBACK as u32 == 0
                    && !name.starts_with("utun")
                    && !name.starts_with("awdl")
                    && !name.starts_with("llw")
                    && !name.starts_with("anpi")
                    && !name.starts_with("bridge")
                {
                    result.insert(name, (data.ifmd_data.ifi_ibytes, data.ifmd_data.ifi_obytes));
                }
            }
        }
    }
    result
}

/// Battery voltage/current via `ioreg AppleSmartBattery`.
///
/// On AC the amperage reads 0 (the battery is idle), so power is only
/// meaningful while discharging — that is exactly when it is interesting.
fn read_power() -> (f32, u32, bool) {
    let out = std::process::Command::new("ioreg")
        .args(["-rn", "AppleSmartBattery"])
        .output();
    let Ok(out) = out else { return (0.0, 0, false) };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut voltage_mv = 0i64;
    let mut amperage_ma = 0i64;
    let mut capacity = 0u32;
    let mut on_battery = false;
    for line in text.lines() {
        if let Some(v) = extract_ioreg_int(line, "Voltage") {
            voltage_mv = v;
        } else if let Some(v) = extract_ioreg_int(line, "Amperage") {
            amperage_ma = v;
        } else if let Some(v) = extract_ioreg_int(line, "CurrentCapacity") {
            capacity = v as u32;
        } else if let Some(v) = extract_ioreg_int(line, "IsCharging") {
            on_battery = v == 0;
        }
    }
    let watts = (voltage_mv.unsigned_abs() as f64 * amperage_ma.unsigned_abs() as f64 / 1e6) as f32;
    (watts, capacity, on_battery)
}

fn extract_ioreg_int(line: &str, key: &str) -> Option<i64> {
    if !line.contains(key) {
        return None;
    }
    if line.contains("No") {
        return Some(0);
    }
    if line.contains("Yes") {
        return Some(1);
    }
    line.split('=').nth(1)?.trim().parse().ok()
}

/// Samples metrics by diffing two snapshots over an interval.
pub struct Sampler {
    last_cpu: Option<Vec<[u64; 4]>>,
    #[allow(clippy::type_complexity)]
    last_net: Option<(HashMap<String, (u64, u64)>, Instant)>,
}

impl Sampler {
    /// Create a sampler; the first call to `sample` primes it.
    #[must_use]
    pub fn new() -> Self {
        Self {
            last_cpu: None,
            last_net: None,
        }
    }

    /// Take a sample. The first call after `new` returns zeros for CPU/network
    /// (they need two snapshots to compute a delta).
    #[must_use]
    pub fn sample(&mut self) -> Metrics {
        let cpu_ticks = read_cpu_ticks();
        let (mem_used, mem_total) = read_memory().unwrap_or((0, 0));
        let net = read_network();
        let now = Instant::now();

        // CPU delta.
        let (cpu, cpu_per_core) = match (&self.last_cpu, &cpu_ticks) {
            (Some(prev), Some(curr)) if prev.len() == curr.len() => {
                let mut total_busy = 0u64;
                let mut total_all = 0u64;
                let mut per_core = Vec::with_capacity(curr.len());
                for (p, c) in prev.iter().zip(curr.iter()) {
                    let d_user = c[0].saturating_sub(p[0]);
                    let d_nice = c[1].saturating_sub(p[1]);
                    let d_sys = c[2].saturating_sub(p[2]);
                    let d_idle = c[3].saturating_sub(p[3]);
                    let d_total = d_user + d_nice + d_sys + d_idle;
                    let d_busy = d_user + d_nice + d_sys;
                    if d_total > 0 {
                        per_core.push(d_busy as f32 / d_total as f32);
                        total_busy += d_busy;
                        total_all += d_total;
                    } else {
                        per_core.push(0.0);
                    }
                }
                let avg = if total_all > 0 {
                    total_busy as f32 / total_all as f32
                } else {
                    0.0
                };
                (avg, per_core)
            }
            _ => (0.0, vec![0.0; cpu_ticks.as_ref().map_or(0, Vec::len)]),
        };

        // Network delta.
        let (net_in, net_out) = match (&self.last_net, net.is_empty()) {
            (Some((prev, prev_time)), false) => {
                let dt = now.duration_since(*prev_time).as_secs_f64();
                let mut total_in = 0u64;
                let mut total_out = 0u64;
                for (name, (ibytes, obytes)) in &net {
                    if let Some((prev_i, prev_o)) = prev.get(name) {
                        total_in += ibytes.saturating_sub(*prev_i);
                        total_out += obytes.saturating_sub(*prev_o);
                    }
                }
                (
                    (total_in as f64 / dt) as u64,
                    (total_out as f64 / dt) as u64,
                )
            }
            _ => (0, 0),
        };

        self.last_cpu = cpu_ticks;
        self.last_net = Some((net, now));

        let (power_w, battery, on_battery) = read_power();

        Metrics {
            cpu,
            cpu_per_core,
            mem_used,
            mem_total,
            net_in,
            net_out,
            power_w,
            battery,
            on_battery,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_ticks_are_readable() {
        let ticks = read_cpu_ticks();
        assert!(ticks.is_some());
        let ticks = ticks.unwrap();
        assert!(!ticks.is_empty());
        // Each core should have 4 counters.
        assert!(ticks.iter().all(|c| c.len() == 4));
    }

    #[test]
    fn memory_is_readable() {
        let (used, total) = read_memory().unwrap();
        assert!(total > 0);
        assert!(used <= total);
    }

    #[test]
    fn network_is_readable() {
        let net = read_network();
        // At least one non-loopback interface should exist.
        assert!(!net.is_empty());
    }

    #[test]
    fn sampler_produces_deltas() {
        let mut sampler = Sampler::new();
        let m1 = sampler.sample();
        // First sample: no previous, so CPU/net are zero.
        assert_eq!(m1.cpu, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let m2 = sampler.sample();
        // Second sample: CPU should be computable.
        assert!(m2.cpu >= 0.0 && m2.cpu <= 1.0);
        assert!(m2.mem_total > 0);
    }
}
