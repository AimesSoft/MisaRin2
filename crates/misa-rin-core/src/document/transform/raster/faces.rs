//! A one-pixel contour can move to the other side of a pixel centre
//! during snapping. If the contour separates two fills, the old colour
//! at that centre no longer determines which face the sample belongs to.
//! Resolve just the ambiguous strip against the *new* four-connected
//! faces. A dot, a second contour or an existing soft edge is never painted
//! over. A strip with competing colour samples keeps its own surface data.

use super::Target;

pub(super) const BAND: u8 = 1;
pub(super) const WALL: u8 = 2;
const SEEN: u8 = 3;

pub(super) fn resolve(target: &mut Target<'_>, state: &mut [u8]) {
    let (left, top, right, _) = target.rect;
    let width = (right - left) as usize;
    let stride = target.w;
    let offset = top as usize * stride + left as usize;
    let page = |i: usize| offset + (i / width) * stride + i % width;
    let mut queue = Vec::new();
    let len = state.len();
    for start in 0..len {
        if state[start] != BAND {
            continue;
        }
        queue.clear();
        queue.push(start as u32);
        state[start] = SEEN;
        let mut anchor = None;
        let mut multiple = false;
        let mut cursor = 0;
        while cursor < queue.len() {
            let i = queue[cursor] as usize;
            cursor += 1;
            let x = i % width;
            let mut visit = |j: usize| match state[j] {
                BAND => {
                    queue.push(j as u32);
                    state[j] = SEEN;
                }
                0 if !multiple => {
                    let c = target.pixels[page(j)];
                    let c = if c >> 24 == 0 { 0 } else { c };
                    multiple = anchor.is_some_and(|v| v != c);
                    anchor = Some(c);
                }
                _ => {}
            };
            if i >= width {
                visit(i - width);
            }
            if i + width < len {
                visit(i + width);
            }
            if x != 0 {
                visit(i - 1);
            }
            if x + 1 < width {
                visit(i + 1);
            }
        }
        if let Some(color) = anchor.filter(|_| !multiple) {
            for &i in &queue {
                target.pixels[page(i as usize)] = color;
            }
        }
    }
}
