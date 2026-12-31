//! Automatic undo/redo history budget calculation based on host memory and canvas size.
//!
//! When `history_limit == 0` (`HISTORY_LIMIT_AUTO`), undo/redo stacks are bounded by BOTH:
//! - a step ceiling (`AUTO_HISTORY_MAX_STEPS`, default 200) so micro-edits do not grow forever, and
//! - a real byte budget derived from detected system/app memory so heavy full-layer operations
//!   (filters, large-brush washes, merges on 4K/8K canvases) evict old snapshots before causing OOM.
//!
//! A small safety floor (`min_steps`, 5..=15 depending on canvas size vs budget) guarantees that
//! even on huge canvases the user can always undo recent steps.

use std::sync::OnceLock;

use misa_rin_formats::preferences::{MAX_HISTORY_LIMIT, MIN_HISTORY_LIMIT};

/// Upper step ceiling in automatic mode.
pub const AUTO_HISTORY_MAX_STEPS: usize = MAX_HISTORY_LIMIT as usize;
/// Absolute minimum guaranteed undo steps even on huge canvases.
pub const AUTO_HISTORY_FLOOR_MIN_STEPS: usize = MIN_HISTORY_LIMIT as usize;
/// Typical minimum guaranteed undo steps when budget comfortably exceeds a single full layer.
pub const AUTO_HISTORY_DEFAULT_MIN_STEPS: usize = 15;

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;

/// Desktop per-document / global history memory budget bounds.
const DESKTOP_MIN_BUDGET_BYTES: u64 = 256 * MIB;
const DESKTOP_MAX_BUDGET_BYTES: u64 = 2 * GIB;

/// Mobile (iOS / Android) history memory budget bounds (stricter due to OS jetsam / LMK limits).
const MOBILE_MIN_BUDGET_BYTES: u64 = 128 * MIB;
const MOBILE_MAX_BUDGET_BYTES: u64 = 512 * MIB;

/// WASM linear-memory history budget.
const WASM_BUDGET_BYTES: u64 = 128 * MIB;

/// Platform memory class used to translate detected RAM into a safe history byte budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryProfile {
    Desktop,
    MobileTotalRam,
    /// iOS `os_proc_available_memory()` reports per-process headroom directly rather than device RAM.
    MobileAvailableHeadroom,
    Wasm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemMemoryInfo {
    pub bytes: u64,
    pub profile: MemoryProfile,
}

/// Resolved dual-gate history budget for a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoHistoryBudget {
    pub max_steps: usize,
    pub min_steps: usize,
    pub max_bytes: usize,
}

static CACHED_SYSTEM_MEMORY: OnceLock<SystemMemoryInfo> = OnceLock::new();

/// Detect and cache host memory information once per process.
pub fn detected_system_memory() -> SystemMemoryInfo {
    *CACHED_SYSTEM_MEMORY.get_or_init(query_system_memory)
}

/// Compute the global history byte budget across all open documents for a given memory profile.
pub fn compute_base_history_budget_bytes(info: SystemMemoryInfo) -> u64 {
    match info.profile {
        MemoryProfile::Desktop => {
            // 12.5% (1/8) of physical RAM, clamped to [256 MiB, 2 GiB].
            // 4 GB -> 512 MiB, 8 GB -> 1 GiB, 16 GB+ -> 2 GiB.
            (info.bytes / 8).clamp(DESKTOP_MIN_BUDGET_BYTES, DESKTOP_MAX_BUDGET_BYTES)
        }
        MemoryProfile::MobileAvailableHeadroom => {
            // 25% of process jetsam headroom, clamped to [128 MiB, 512 MiB].
            (info.bytes / 4).clamp(MOBILE_MIN_BUDGET_BYTES, MOBILE_MAX_BUDGET_BYTES)
        }
        MemoryProfile::MobileTotalRam => {
            // 8% of device RAM, clamped to [128 MiB, 512 MiB].
            (info.bytes.saturating_mul(8) / 100)
                .clamp(MOBILE_MIN_BUDGET_BYTES, MOBILE_MAX_BUDGET_BYTES)
        }
        MemoryProfile::Wasm => WASM_BUDGET_BYTES,
    }
}

/// Compute the dual-gate automatic history budget for a canvas of dimensions `canvas_w × canvas_h`.
pub fn compute_auto_history_budget(
    info: SystemMemoryInfo,
    canvas_w: u32,
    canvas_h: u32,
) -> AutoHistoryBudget {
    let base_bytes = compute_base_history_budget_bytes(info);
    compute_auto_history_budget_with_bytes(base_bytes, canvas_w, canvas_h)
}

/// Compute the dual-gate automatic history budget using an explicit byte ceiling.
pub fn compute_auto_history_budget_with_bytes(
    budget_bytes: u64,
    canvas_w: u32,
    canvas_h: u32,
) -> AutoHistoryBudget {
    let layer_bytes = (canvas_w as u64)
        .saturating_mul(canvas_h as u64)
        .saturating_mul(4)
        .max(1);
    let min_steps = (budget_bytes / layer_bytes).clamp(
        AUTO_HISTORY_FLOOR_MIN_STEPS as u64,
        AUTO_HISTORY_DEFAULT_MIN_STEPS as u64,
    ) as usize;
    let max_bytes = usize::try_from(budget_bytes).unwrap_or(usize::MAX);
    AutoHistoryBudget {
        max_steps: AUTO_HISTORY_MAX_STEPS,
        min_steps,
        max_bytes,
    }
}

/// Return the active automatic history budget for a document on the current host.
pub fn auto_history_budget_for_canvas(canvas_w: u32, canvas_h: u32) -> AutoHistoryBudget {
    compute_auto_history_budget(detected_system_memory(), canvas_w, canvas_h)
}

/// Return the global history byte budget shared across all open documents on the current host.
pub fn global_auto_history_budget_bytes() -> usize {
    let bytes = compute_base_history_budget_bytes(detected_system_memory());
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

#[cfg(target_os = "macos")]
fn query_system_memory() -> SystemMemoryInfo {
    let bytes = sysctl_hw_memsize().unwrap_or(8 * GIB);
    SystemMemoryInfo {
        bytes,
        profile: MemoryProfile::Desktop,
    }
}

#[cfg(target_os = "ios")]
fn query_system_memory() -> SystemMemoryInfo {
    unsafe extern "C" {
        fn os_proc_available_memory() -> usize;
    }
    let avail = unsafe { os_proc_available_memory() } as u64;
    if avail >= 64 * MIB {
        return SystemMemoryInfo {
            bytes: avail,
            profile: MemoryProfile::MobileAvailableHeadroom,
        };
    }
    let bytes = sysctl_hw_memsize().unwrap_or(4 * GIB);
    SystemMemoryInfo {
        bytes,
        profile: MemoryProfile::MobileTotalRam,
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn sysctl_hw_memsize() -> Option<u64> {
    let mut memsize: u64 = 0;
    let mut size = std::mem::size_of::<u64>();
    let name = c"hw.memsize";
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut memsize as *mut u64).cast::<libc::c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc == 0 && memsize > 0 {
        Some(memsize)
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn query_system_memory() -> SystemMemoryInfo {
    let bytes = read_proc_meminfo_total_bytes().unwrap_or({
        if cfg!(target_os = "android") {
            4 * GIB
        } else {
            8 * GIB
        }
    });
    SystemMemoryInfo {
        bytes,
        profile: if cfg!(target_os = "android") {
            MemoryProfile::MobileTotalRam
        } else {
            MemoryProfile::Desktop
        },
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn read_proc_meminfo_total_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb_str = rest.split_whitespace().next()?;
            let kb: u64 = kb_str.parse().ok()?;
            return kb.checked_mul(1024);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn query_system_memory() -> SystemMemoryInfo {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut status = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    let bytes = if ok != 0 && status.ull_total_phys > 0 {
        status.ull_total_phys
    } else {
        8 * GIB
    };
    SystemMemoryInfo {
        bytes,
        profile: MemoryProfile::Desktop,
    }
}

#[cfg(target_family = "wasm")]
fn query_system_memory() -> SystemMemoryInfo {
    SystemMemoryInfo {
        bytes: 2 * GIB,
        profile: MemoryProfile::Wasm,
    }
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "linux",
    target_os = "android",
    target_os = "windows",
    target_family = "wasm"
)))]
fn query_system_memory() -> SystemMemoryInfo {
    SystemMemoryInfo {
        bytes: 8 * GIB,
        profile: MemoryProfile::Desktop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_budget_scales_with_ram_and_clamps() {
        let low = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 1 * GIB,
                profile: MemoryProfile::Desktop,
            },
            1920,
            1080,
        );
        assert_eq!(low.max_bytes, 256 * MIB as usize);
        assert_eq!(low.max_steps, 200);
        assert_eq!(low.min_steps, 15);

        let mid = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 8 * GIB,
                profile: MemoryProfile::Desktop,
            },
            3840,
            2160,
        );
        assert_eq!(mid.max_bytes, GIB as usize);
        assert_eq!(mid.min_steps, 15);

        let high = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 64 * GIB,
                profile: MemoryProfile::Desktop,
            },
            3840,
            2160,
        );
        assert_eq!(high.max_bytes, (2 * GIB) as usize);
    }

    #[test]
    fn huge_canvas_lowers_min_steps_floor_to_avoid_oom() {
        // 8000x8000 ARGB = ~244 MiB per full layer; on a 512 MiB budget min_steps drops to floor 5.
        let huge = compute_auto_history_budget_with_bytes(512 * MIB, 8000, 8000);
        assert_eq!(huge.min_steps, 5);
        assert_eq!(huge.max_steps, 200);
    }

    #[test]
    fn mobile_and_wasm_budgets_stay_conservative() {
        let ios = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 2 * GIB,
                profile: MemoryProfile::MobileAvailableHeadroom,
            },
            2048,
            2048,
        );
        assert_eq!(ios.max_bytes, 512 * MIB as usize);

        let android_low = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 3 * GIB,
                profile: MemoryProfile::MobileTotalRam,
            },
            2048,
            2048,
        );
        assert!(android_low.max_bytes >= 128 * MIB as usize);
        assert!(android_low.max_bytes <= 512 * MIB as usize);

        let wasm = compute_auto_history_budget(
            SystemMemoryInfo {
                bytes: 4 * GIB,
                profile: MemoryProfile::Wasm,
            },
            1920,
            1080,
        );
        assert_eq!(wasm.max_bytes, 128 * MIB as usize);
    }

    #[test]
    fn host_memory_detection_returns_sane_value() {
        let info = detected_system_memory();
        assert!(info.bytes >= 256 * MIB);
    }
}
