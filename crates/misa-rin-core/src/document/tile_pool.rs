//! Reuse the short-lived preview, Wash and expired undo allocations. Never
//! share mutable buffers with snapshots or live history entries.
use super::{SavedTile, UNDO_TILE_SIZE};
use std::cell::RefCell;

#[derive(Default)]
struct Pool {
    pixels: Vec<Vec<u32>>,
    alpha: Vec<Vec<u16>>,
    mask: Vec<Vec<u8>>,
}
thread_local! {static POOL:RefCell<Pool>=RefCell::new(Pool::default());}
const LEN: usize = (UNDO_TILE_SIZE * UNDO_TILE_SIZE) as usize;
// Bound the thread-local high-water mark to 896 KiB.
const COUNT: usize = 32;

fn take<T: Default + Copy>(n: usize, f: impl FnOnce(&mut Pool) -> &mut Vec<Vec<T>>) -> Vec<T> {
    let mut v = POOL
        .with(|p| f(&mut p.borrow_mut()).pop())
        .unwrap_or_default();
    v.clear();
    v.resize(n, T::default());
    v
}
pub(super) fn pixels(n: usize) -> Vec<u32> {
    take(n, |p| &mut p.pixels)
}
pub(super) fn alpha(n: usize) -> Vec<u16> {
    take(n, |p| &mut p.alpha)
}
pub(super) fn mask(n: usize) -> Vec<u8> {
    take(n, |p| &mut p.mask)
}
fn put<T>(list: &mut Vec<Vec<T>>, v: Vec<T>) {
    if list.len() < COUNT && v.capacity() == LEN {
        list.push(v);
    }
}
pub(super) fn recycle(cov: &mut Vec<Vec<u8>>, a: &mut Vec<Vec<u16>>) {
    POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        for v in cov.drain(..) {
            put(&mut pool.mask, v);
        }
        for v in a.drain(..) {
            put(&mut pool.alpha, v);
        }
    });
}
impl Drop for SavedTile {
    fn drop(&mut self) {
        if self.pixels.capacity() == LEN {
            let _ = POOL.try_with(|p| {
                if let Ok(mut p) = p.try_borrow_mut() {
                    put(&mut p.pixels, std::mem::take(&mut self.pixels));
                }
            });
        }
    }
}
impl SavedTile {
    pub(super) fn preview_copy(&self) -> Self {
        let mut data = pixels(self.pixels.len());
        data.copy_from_slice(&self.pixels);
        Self {
            tx: self.tx,
            ty: self.ty,
            w: self.w,
            h: self.h,
            pixels: data,
        }
    }
}
