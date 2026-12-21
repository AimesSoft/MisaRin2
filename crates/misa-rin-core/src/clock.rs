//! Cross-platform monotonic clock wrapper.
//!
//! `std::time::Instant::now()` panics on `wasm32-unknown-unknown`. On native targets
//! this wraps `std::time::Instant` with zero overhead; on `target_family = "wasm"` it
//! derives monotonic-safe timestamps from `js_sys::Date::now()`.

use std::ops::{Add, Sub};
use std::time::Duration;

// Date.now() has whole-millisecond precision, too coarse for brush input.
#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    pub(crate) fn performance_now_ms() -> f64;
}

/// Cross-platform monotonic milliseconds since an arbitrary epoch (never panics on wasm or native).
#[inline]
pub(crate) fn now_monotonic_ms() -> f64 {
    #[cfg(target_family = "wasm")]
    {
        performance_now_ms()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
            * 1000.0
    }
}

#[cfg(not(target_family = "wasm"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonotonicInstant {
    inner: std::time::Instant,
}

#[cfg(not(target_family = "wasm"))]
impl MonotonicInstant {
    #[inline]
    pub fn now() -> Self {
        Self {
            inner: std::time::Instant::now(),
        }
    }

    #[inline]
    pub fn elapsed(&self) -> Duration {
        self.inner.elapsed()
    }

    #[inline]
    pub fn duration_since(&self, earlier: Self) -> Duration {
        self.inner.duration_since(earlier.inner)
    }

    #[inline]
    pub fn checked_duration_since(&self, earlier: Self) -> Option<Duration> {
        self.inner.checked_duration_since(earlier.inner)
    }

    #[inline]
    pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
        self.inner.saturating_duration_since(earlier.inner)
    }

    #[inline]
    pub fn checked_add(&self, duration: Duration) -> Option<Self> {
        self.inner.checked_add(duration).map(|inner| Self { inner })
    }

    #[inline]
    pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
        self.inner.checked_sub(duration).map(|inner| Self { inner })
    }
}

#[cfg(not(target_family = "wasm"))]
impl Add<Duration> for MonotonicInstant {
    type Output = Self;

    #[inline]
    fn add(self, rhs: Duration) -> Self::Output {
        Self {
            inner: self.inner + rhs,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
impl Sub<Duration> for MonotonicInstant {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Duration) -> Self::Output {
        Self {
            inner: self.inner - rhs,
        }
    }
}

#[cfg(target_family = "wasm")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonotonicInstant {
    elapsed_from_epoch: Duration,
}

#[cfg(target_family = "wasm")]
impl MonotonicInstant {
    #[inline]
    pub fn now() -> Self {
        let ms = js_sys::Date::now();
        let micros = if ms.is_finite() && ms > 0.0 {
            (ms * 1000.0) as u64
        } else {
            0
        };
        Self {
            elapsed_from_epoch: Duration::from_micros(micros),
        }
    }

    #[inline]
    pub fn elapsed(&self) -> Duration {
        Self::now().saturating_duration_since(*self)
    }

    #[inline]
    pub fn duration_since(&self, earlier: Self) -> Duration {
        self.saturating_duration_since(earlier)
    }

    #[inline]
    pub fn checked_duration_since(&self, earlier: Self) -> Option<Duration> {
        self.elapsed_from_epoch
            .checked_sub(earlier.elapsed_from_epoch)
    }

    #[inline]
    pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
        self.elapsed_from_epoch
            .saturating_sub(earlier.elapsed_from_epoch)
    }

    #[inline]
    pub fn checked_add(&self, duration: Duration) -> Option<Self> {
        self.elapsed_from_epoch
            .checked_add(duration)
            .map(|elapsed_from_epoch| Self { elapsed_from_epoch })
    }

    #[inline]
    pub fn checked_sub(&self, duration: Duration) -> Option<Self> {
        self.elapsed_from_epoch
            .checked_sub(duration)
            .map(|elapsed_from_epoch| Self { elapsed_from_epoch })
    }
}

#[cfg(target_family = "wasm")]
impl Add<Duration> for MonotonicInstant {
    type Output = Self;

    #[inline]
    fn add(self, rhs: Duration) -> Self::Output {
        Self {
            elapsed_from_epoch: self.elapsed_from_epoch.saturating_add(rhs),
        }
    }
}

#[cfg(target_family = "wasm")]
impl Sub<Duration> for MonotonicInstant {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Duration) -> Self::Output {
        Self {
            elapsed_from_epoch: self.elapsed_from_epoch.saturating_sub(rhs),
        }
    }
}
