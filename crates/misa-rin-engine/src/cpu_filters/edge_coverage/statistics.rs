// Symmetry classes of a 3x3 neighbourhood (centre omitted) and a cross
// with four arms of length two. Quotient out quarter turns and reflections.
const fn normalize(x: usize, cross: bool) -> usize {
    let mut mirrored = 0;
    let mut i = 0;
    while i < 8 {
        let dest = if cross {
            2 * (3 - i / 2) + (i & 1)
        } else {
            (8 - i) % 8
        };
        mirrored |= ((x >> i) & 1) << dest;
        i += 1;
    }
    let mut best = x;
    i = 0;
    while i < 8 {
        let a = (x as u8).rotate_left(i) as usize;
        let b = (mirrored as u8).rotate_left(i) as usize;
        if a < best {
            best = a;
        }
        if b < best {
            best = b;
        }
        i += 2;
    }
    best
}
const fn orbits(cross: bool) -> [usize; 256] {
    let mut lut = [0; 256];
    let (mut n, mut i) = (0, 0);
    while i < 256 {
        let repr = normalize(i, cross);
        if repr == i {
            lut[i] = n;
            n += 1;
        } else {
            lut[i] = lut[repr];
        }
        i += 1;
    }
    assert!(n == if cross { 55 } else { 51 });
    lut
}
const RING: [usize; 256] = orbits(false);
const CROSS: [usize; 256] = orbits(true);
const EDGES: usize = 104;
const MORE: usize = EDGES + 136;
pub(super) const SIZE: usize = MORE + 136;

pub(super) struct Stats(pub [u64; SIZE]);
impl Default for Stats {
    fn default() -> Self {
        Self([0; SIZE])
    }
}

// Clockwise starting at north. The even bits are the four neighbours
// sharing a full edge with the centre pixel.
#[inline]
pub(super) fn ring(i: usize, w: usize, ink: impl Fn(usize) -> bool) -> usize {
    let at = |j| ink(j) as usize;
    at(i - w)
        | at(i - w + 1) << 1
        | at(i + 1) << 2
        | at(i + w + 1) << 3
        | at(i + w) << 4
        | at(i + w - 1) << 5
        | at(i - 1) << 6
        | at(i - w - 1) << 7
}

impl Stats {
    pub(super) fn add(&mut self, index: usize, w: usize, ring: usize, ink: impl Fn(usize) -> bool) {
        let i = index as isize;
        let w = w as isize;
        let at = |k: isize| ink((i + k) as usize) as usize;
        let cross = (ring & 0x55) | at(-2 * w) << 1 | at(2) << 3 | at(2 * w) << 5 | at(-2) << 7;
        self.0[RING[ring]] += 1;
        if cross != 255 {
            self.0[50 + CROSS[cross]] += 1;
        }
        for (u, v) in [(1, w), (-1, w), (w, 1), (-w, 1)] {
            if at(u) != 0 {
                continue;
            }
            let face = |t| at(t) + 2 * at(t + u) + 4 * at(2 * t) + 8 * at(2 * t + u);
            let width = |t| at(t) + 2 * at(t - u) + 4 * at(2 * t) + 8 * at(2 * t - u);
            let bucket = |a: usize, b: usize| a.max(b) * (a.max(b) + 1) / 2 + a.min(b);
            self.0[EDGES + bucket(face(-v), face(v))] += 1;
            self.0[MORE + bucket(width(-v), width(v))] += 1;
        }
    }
}
