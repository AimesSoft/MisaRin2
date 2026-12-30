//! Onboarding Step 3 (Default Brush & Feel) and MD/LG/XL live stroke previews.

use super::{
    onboarding_brush_reticle,
    onboarding_brush_reticle_props,
    onboarding_darkroom_dot_backdrop,
    onboarding_darkroom_dot_backdrop_props,
    onboarding_stroke_raw_guide,
    onboarding_stroke_raw_guide_props,
    onboarding_stroke_sm,
    onboarding_stroke_sm_props,
    onboarding_stroke_xs,
    onboarding_stroke_xs_props,
    onboarding_tick_ruler_medium,
    onboarding_tick_ruler_medium_props,
    onboarding_tick_ruler_wide,
    onboarding_tick_ruler_wide_props,
};
use crate::state::StudioDraft;
use bern::prelude::*;
use misa_rin_protocol::misarin;

/// Medium stroke tier (5.5 - 12 px).
#[component]
pub fn onboarding_stroke_md(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.7, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.1, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 96.5, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 94.9, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 66.4, y: 93.4, width: 3.6, height: 2.9, fill: accent)
                    Shape(kind: ellipse, x: 68.9, y: 91.9, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 73.7, y: 88.9, width: 3.7, height: 3.7, fill: accent)
                    Shape(kind: ellipse, x: 76.1, y: 87.5, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 78.4, y: 86.1, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 80.7, y: 84.8, width: 4.4, height: 4.4, fill: accent)
                    Shape(kind: ellipse, x: 83, y: 83.5, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 85.4, y: 82.2, width: 4.9, height: 4.9, fill: accent)
                    Shape(kind: ellipse, x: 87.7, y: 81, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 90.6, y: 79.6, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 93.6, y: 78.2, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 96.5, y: 77, width: 5.9, height: 5.9, fill: accent)
                    Shape(kind: ellipse, x: 99.4, y: 75.8, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 103, y: 74.5, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 106.5, y: 73.4, width: 6.7, height: 6.7, fill: accent)
                    Shape(kind: ellipse, x: 110, y: 72.4, width: 7, height: 7, fill: accent)
                    Shape(kind: ellipse, x: 114.2, y: 71.4, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 70.7, width: 7.5, height: 7.5, fill: accent)
                    Shape(kind: ellipse, x: 122.5, y: 70.2, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 126.6, y: 69.8, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 131.4, y: 69.8, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 136.1, y: 70, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 140.9, y: 70.5, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 145.7, y: 71.3, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 150.5, y: 72.3, width: 9.3, height: 9.3, fill: accent)
                    Shape(kind: ellipse, x: 155.3, y: 73.6, width: 9.5, height: 9.5, fill: accent)
                    Shape(kind: ellipse, x: 160.1, y: 75.2, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 164.9, y: 77, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 169.8, y: 78.9, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 174.6, y: 81.1, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 179.4, y: 83.5, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 184.3, y: 85.9, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 189.2, y: 88.5, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 194, y: 91.2, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 198.9, y: 94, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 203.8, y: 96.8, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 208.7, y: 99.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 213.6, y: 102.4, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 218.5, y: 105.1, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 223.5, y: 107.8, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 228.4, y: 110.4, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 233.3, y: 112.8, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 115.1, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 243.3, y: 117.2, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 248.2, y: 119.2, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 253.2, y: 120.9, width: 9.5, height: 9.5, fill: accent)
                    Shape(kind: ellipse, x: 258.2, y: 122.4, width: 9.3, height: 9.3, fill: accent)
                    Shape(kind: ellipse, x: 263.2, y: 123.6, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 268.2, y: 124.7, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 273.2, y: 125.4, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 278.3, y: 125.9, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 282.7, y: 126.1, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 287.1, y: 126, width: 7.9, height: 7.9, fill: accent)
                    Shape(kind: ellipse, x: 291.5, y: 125.8, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 295.9, y: 125.4, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 299.7, y: 124.9, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 303.5, y: 124.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 307.3, y: 123.4, width: 6.5, height: 6.5, fill: accent)
                    Shape(kind: ellipse, x: 311.1, y: 122.4, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 314.3, y: 121.5, width: 6, height: 6, fill: accent)
                    Shape(kind: ellipse, x: 317.5, y: 120.5, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 320.7, y: 119.5, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 323.9, y: 118.3, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 326.4, y: 117.4, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 329, y: 116.4, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 331.6, y: 115.3, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 334.1, y: 114.2, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 336.7, y: 113.1, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 339.3, y: 112, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 341.8, y: 110.8, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 344.3, y: 109.6, width: 3.6, height: 3.3, fill: accent)
                    Shape(kind: ellipse, x: 346.7, y: 108.3, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 349.2, y: 107.1, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 351.6, y: 105.8, width: 3.6, height: 2.4, fill: accent)
                    Shape(kind: ellipse, x: 354.1, y: 104.6, width: 3.6, height: 2.1, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 103.3, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 359, y: 101.9, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 51.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 55.9, y: 95.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 60.2, y: 92.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 64.5, y: 90.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 68.7, y: 87.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 73, y: 85.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 77.3, y: 83.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 81.6, y: 81.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 79.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 90.2, y: 77.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 94.4, y: 75.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 99.3, y: 74.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 104.2, y: 72.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 109.1, y: 71.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 114, y: 70.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 118.9, y: 69.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 123.8, y: 69.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 128.7, y: 69.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 133.6, y: 69.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 138.5, y: 70.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 143.4, y: 70.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 148.3, y: 72, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 153.2, y: 73.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 158.1, y: 74.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 163, y: 76.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 78.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 171.6, y: 80.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 175.8, y: 82, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 180.1, y: 84.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 184.4, y: 86.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 188.7, y: 88.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 91, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 197.3, y: 93.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 201.5, y: 95.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 205.8, y: 98.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 210.1, y: 100.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 214.4, y: 103.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 218.7, y: 105.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 223, y: 107.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 227.2, y: 110.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 231.5, y: 112.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 235.8, y: 114.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 240.1, y: 116.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 244.4, y: 118, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 248.7, y: 119.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 253.6, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 258.5, y: 122.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 263.4, y: 123.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 268.2, y: 124.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 273.1, y: 125.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 278, y: 125.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 282.9, y: 125.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 287.8, y: 125.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 292.7, y: 125, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 297.6, y: 124.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 123.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 307.4, y: 121.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 312.3, y: 120.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 317.2, y: 118.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 321.5, y: 116.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 325.8, y: 114.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 330.1, y: 112.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 334.3, y: 110.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 338.6, y: 108.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 342.9, y: 106.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 103.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 351.5, y: 101.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 355.8, y: 98.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 357.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 100.4, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 99.2, width: 3.6, height: 1.9, fill: accent)
                    Shape(kind: ellipse, x: 61.5, y: 97.8, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 64, y: 96.2, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 65.8, y: 94.9, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 67.7, y: 93.4, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 69.5, y: 92, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 71.3, y: 90.5, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 73.2, y: 89, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 74.9, y: 87.7, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 77.2, y: 86, width: 4.1, height: 4.1, fill: accent)
                    Shape(kind: ellipse, x: 79.5, y: 84.5, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 81.9, y: 83.1, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 84.2, y: 81.7, width: 4.8, height: 4.8, fill: accent)
                    Shape(kind: ellipse, x: 86.5, y: 80.3, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 88.9, y: 78.9, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 91.8, y: 77.3, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 94.7, y: 75.9, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 97.7, y: 75.2, width: 6, height: 6, fill: accent)
                    Shape(kind: ellipse, x: 101.2, y: 75.2, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 104.7, y: 75.9, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 108.3, y: 76.6, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 112.4, y: 76.2, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 116, y: 74.4, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 119.5, y: 71.3, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 122.5, y: 68.5, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 126, y: 65.8, width: 8, height: 8, fill: accent)
                    Shape(kind: ellipse, x: 130.2, y: 64.7, width: 8.3, height: 8.3, fill: accent)
                    Shape(kind: ellipse, x: 134.4, y: 66.2, width: 8.5, height: 8.5, fill: accent)
                    Shape(kind: ellipse, x: 138.5, y: 69.2, width: 8.7, height: 8.7, fill: accent)
                    Shape(kind: ellipse, x: 142.7, y: 72.2, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 147.5, y: 74.3, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 152.3, y: 75.2, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 157.1, y: 76.2, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 161.9, y: 77.7, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 79, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 172.8, y: 78.8, width: 10, height: 10, fill: accent)
                    Shape(kind: ellipse, x: 178.2, y: 78.3, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 183.7, y: 80.4, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 187.3, y: 84.4, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 190.4, y: 88.8, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 193.4, y: 93.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 197.1, y: 98.5, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 202, y: 101.9, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 207.5, y: 101.6, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 213, y: 100.2, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 218.5, y: 101.2, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 223.5, y: 104.5, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 227.8, y: 108, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 232.7, y: 111.5, width: 10.1, height: 10.1, fill: accent)
                    Shape(kind: ellipse, x: 237.7, y: 114.4, width: 10, height: 10, fill: accent)
                    Shape(kind: ellipse, x: 242, y: 117.3, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 246.4, y: 120.8, width: 9.7, height: 9.7, fill: accent)
                    Shape(kind: ellipse, x: 250.7, y: 124.1, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 255.7, y: 126, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 260.7, y: 124.8, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 265.1, y: 122.3, width: 9, height: 9, fill: accent)
                    Shape(kind: ellipse, x: 269.5, y: 120.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 274.5, y: 120.1, width: 8.6, height: 8.6, fill: accent)
                    Shape(kind: ellipse, x: 278.9, y: 122.6, width: 8.3, height: 8.3, fill: accent)
                    Shape(kind: ellipse, x: 282.7, y: 125.7, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 286.4, y: 128.2, width: 7.9, height: 7.9, fill: accent)
                    Shape(kind: ellipse, x: 290.9, y: 129.5, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 295.3, y: 128.8, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 299.1, y: 127.1, width: 7.1, height: 7.1, fill: accent)
                    Shape(kind: ellipse, x: 302.9, y: 125.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 306.7, y: 123.5, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 309.9, y: 122.4, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 313.1, y: 121.3, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 316.2, y: 120.1, width: 5.8, height: 5.8, fill: accent)
                    Shape(kind: ellipse, x: 319.4, y: 118.6, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 322, y: 117.4, width: 5.4, height: 5.4, fill: accent)
                    Shape(kind: ellipse, x: 324.5, y: 116.1, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 327.1, y: 115, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 329.6, y: 114.1, width: 4.7, height: 4.7, fill: accent)
                    Shape(kind: ellipse, x: 332.2, y: 113.5, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 334.8, y: 113.2, width: 4.3, height: 4.3, fill: accent)
                    Shape(kind: ellipse, x: 337.3, y: 113, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 339.9, y: 112.7, width: 3.8, height: 3.8, fill: accent)
                    Shape(kind: ellipse, x: 342.5, y: 112.2, width: 3.6, height: 3.5, fill: accent)
                    Shape(kind: ellipse, x: 344.9, y: 111.4, width: 3.6, height: 3.2, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 110.1, width: 3.6, height: 3, fill: accent)
                    Shape(kind: ellipse, x: 349.2, y: 108.9, width: 3.6, height: 2.7, fill: accent)
                    Shape(kind: ellipse, x: 351, y: 107.6, width: 3.6, height: 2.5, fill: accent)
                    Shape(kind: ellipse, x: 352.9, y: 106.2, width: 3.6, height: 2.3, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 104.7, width: 3.6, height: 2, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 103.4, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 102.1, width: 3.6, height: 1.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.2, width: 3.6, height: 1.6, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 51.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 56.5, y: 95.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 60.8, y: 93.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 65.1, y: 90.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 68.7, y: 87.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 73, y: 84.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 77.3, y: 82.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 81.6, y: 80, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 77.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 90.2, y: 75.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 95.1, y: 74, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 99.9, y: 73.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 104.8, y: 75.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 109.7, y: 75.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 114.6, y: 74.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 71.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 122, y: 68, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 126.3, y: 65.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 131.2, y: 64.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 135.4, y: 66.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 139.1, y: 69.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 143.4, y: 72.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 147.7, y: 74.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 152.6, y: 75.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 157.5, y: 76.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 162.4, y: 78.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 79.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 172.2, y: 79.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 177.1, y: 79, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 182, y: 79.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 186.2, y: 82.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 189.3, y: 86.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 192.4, y: 91.5, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 195.4, y: 96.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 198.5, y: 99.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 202.8, y: 102.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 207.7, y: 102.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 212.6, y: 101.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 217.5, y: 101.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 221.7, y: 103.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 225.4, y: 106.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 229.1, y: 109.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 233.4, y: 112.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 237.6, y: 114.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 241.9, y: 117.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 245.6, y: 120.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 249.3, y: 123.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 253.6, y: 125.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 258.5, y: 126, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 262.7, y: 124, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 267, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 271.9, y: 119.6, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 276.8, y: 121.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 281.1, y: 124.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 284.8, y: 127.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 289.1, y: 128.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 294, y: 128.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 298.2, y: 126.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 123.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 306.8, y: 121.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 311.1, y: 120.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 315.4, y: 118.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 319.7, y: 116, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 323.9, y: 113.7, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 328.2, y: 111.9, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 333.1, y: 110.8, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 338, y: 110.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 342.9, y: 108.3, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 105.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 350.9, y: 102.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 99.4, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 357.6, y: 97.6, width: 8.8, height: 8.8, fill: accent)
                }
            }
        }
    }
}

/// Bold stroke tier (12 - 26 px).
#[component]
pub fn onboarding_stroke_lg(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.2, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 97.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 95.6, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 63.5, y: 93.9, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 65.7, y: 92.3, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 68.4, y: 90.3, width: 5.7, height: 5.7, fill: accent)
                    Shape(kind: ellipse, x: 71.2, y: 88.3, width: 6.3, height: 6.3, fill: accent)
                    Shape(kind: ellipse, x: 74.5, y: 86, width: 7, height: 7, fill: accent)
                    Shape(kind: ellipse, x: 77.9, y: 83.8, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 81.8, y: 81.3, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 86.3, y: 78.7, width: 9.2, height: 9.2, fill: accent)
                    Shape(kind: ellipse, x: 90.8, y: 76.3, width: 9.9, height: 9.9, fill: accent)
                    Shape(kind: ellipse, x: 95.9, y: 73.9, width: 10.7, height: 10.7, fill: accent)
                    Shape(kind: ellipse, x: 101.6, y: 71.6, width: 11.5, height: 11.5, fill: accent)
                    Shape(kind: ellipse, x: 107.9, y: 69.5, width: 12.4, height: 12.4, fill: accent)
                    Shape(kind: ellipse, x: 114.8, y: 67.9, width: 13.3, height: 13.3, fill: accent)
                    Shape(kind: ellipse, x: 121.8, y: 66.9, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 129.3, y: 66.6, width: 14.9, height: 14.9, fill: accent)
                    Shape(kind: ellipse, x: 137.5, y: 67.1, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 145.7, y: 68.5, width: 16.4, height: 16.4, fill: accent)
                    Shape(kind: ellipse, x: 154, y: 70.7, width: 16.9, height: 16.9, fill: accent)
                    Shape(kind: ellipse, x: 162.3, y: 73.6, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 170.7, y: 77.2, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 179.1, y: 81.4, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 85.9, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 196.1, y: 90.7, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 204.7, y: 95.6, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 100.5, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 222, y: 105.2, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 230.7, y: 109.5, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 239.5, y: 113.5, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 248.3, y: 116.8, width: 16.9, height: 16.9, fill: accent)
                    Shape(kind: ellipse, x: 257.2, y: 119.5, width: 16.3, height: 16.3, fill: accent)
                    Shape(kind: ellipse, x: 266.1, y: 121.5, width: 15.6, height: 15.6, fill: accent)
                    Shape(kind: ellipse, x: 274.4, y: 122.6, width: 14.8, height: 14.8, fill: accent)
                    Shape(kind: ellipse, x: 282.1, y: 123, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 289.9, y: 122.8, width: 13.3, height: 13.3, fill: accent)
                    Shape(kind: ellipse, x: 297, y: 122.1, width: 12.5, height: 12.5, fill: accent)
                    Shape(kind: ellipse, x: 303.5, y: 121.1, width: 11.7, height: 11.7, fill: accent)
                    Shape(kind: ellipse, x: 309.4, y: 119.9, width: 11, height: 11, fill: accent)
                    Shape(kind: ellipse, x: 315.3, y: 118.3, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 320.6, y: 116.8, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 325.2, y: 115.2, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 329.8, y: 113.6, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 333.8, y: 112.1, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 337.8, y: 110.5, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 341.1, y: 109.1, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 344.5, y: 107.7, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 347.2, y: 106.6, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 349.9, y: 105.5, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 352.6, y: 104.3, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 355.3, y: 103.2, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 357.8, y: 102.1, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 48, y: 94, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 55.3, y: 89.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 62.7, y: 85.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 70, y: 81.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 78, y: 77.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 74, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 93.9, y: 71.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 102.5, y: 68.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 111, y: 66.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 119.6, y: 66, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 128.2, y: 66, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 136.7, y: 66.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 145.3, y: 68.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 153.9, y: 71, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 161.8, y: 73.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 169.8, y: 77.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 177.7, y: 81.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 185.7, y: 85.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 89.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 200.4, y: 93.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 207.7, y: 97.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 215.1, y: 102, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 222.4, y: 105.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 230.4, y: 109.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 113.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 246.3, y: 116.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 254.2, y: 118.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 262.8, y: 120.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 271.4, y: 121.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 279.9, y: 122.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 288.5, y: 121.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 297.1, y: 120, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 305.7, y: 117.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 313.6, y: 115, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 321.6, y: 111.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 329.5, y: 107.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 337.5, y: 103.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 344.8, y: 99.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 352.2, y: 95.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 354, y: 94, width: 16, height: 16, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                    Shape(kind: ellipse, x: 56.6, y: 99.8, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 59.1, y: 98.4, width: 3.6, height: 3.4, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 96.9, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 63.5, y: 95.2, width: 4.6, height: 4.6, fill: accent)
                    Shape(kind: ellipse, x: 65.7, y: 93.3, width: 5.1, height: 5.1, fill: accent)
                    Shape(kind: ellipse, x: 67.9, y: 91.2, width: 5.6, height: 5.6, fill: accent)
                    Shape(kind: ellipse, x: 70.6, y: 88.6, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 73.4, y: 86.2, width: 6.8, height: 6.8, fill: accent)
                    Shape(kind: ellipse, x: 76.8, y: 83.6, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 80.7, y: 81, width: 8.2, height: 8.2, fill: accent)
                    Shape(kind: ellipse, x: 84.6, y: 78.4, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 89.1, y: 75.5, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 94.2, y: 73.1, width: 10.4, height: 10.4, fill: accent)
                    Shape(kind: ellipse, x: 99.9, y: 72.9, width: 11.3, height: 11.3, fill: accent)
                    Shape(kind: ellipse, x: 106.2, y: 74, width: 12.2, height: 12.2, fill: accent)
                    Shape(kind: ellipse, x: 112.5, y: 72, width: 13, height: 13, fill: accent)
                    Shape(kind: ellipse, x: 118.3, y: 66.7, width: 13.7, height: 13.7, fill: accent)
                    Shape(kind: ellipse, x: 124.7, y: 61.9, width: 14.4, height: 14.4, fill: accent)
                    Shape(kind: ellipse, x: 132.3, y: 63.7, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 138.7, y: 68.4, width: 15.8, height: 15.8, fill: accent)
                    Shape(kind: ellipse, x: 146.3, y: 71.3, width: 16.4, height: 16.4, fill: accent)
                    Shape(kind: ellipse, x: 155.2, y: 73, width: 17, height: 17, fill: accent)
                    Shape(kind: ellipse, x: 164.1, y: 75.3, width: 17.5, height: 17.5, fill: accent)
                    Shape(kind: ellipse, x: 173.7, y: 74.3, width: 17.9, height: 17.9, fill: accent)
                    Shape(kind: ellipse, x: 182.2, y: 78.9, width: 18.2, height: 18.2, fill: accent)
                    Shape(kind: ellipse, x: 187.6, y: 86.7, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 193.7, y: 95.1, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 203.5, y: 97.6, width: 18.4, height: 18.4, fill: accent)
                    Shape(kind: ellipse, x: 213.3, y: 96.7, width: 18.3, height: 18.3, fill: accent)
                    Shape(kind: ellipse, x: 221.4, y: 102.1, width: 18.1, height: 18.1, fill: accent)
                    Shape(kind: ellipse, x: 229.5, y: 108, width: 17.8, height: 17.8, fill: accent)
                    Shape(kind: ellipse, x: 237.6, y: 113.1, width: 17.5, height: 17.5, fill: accent)
                    Shape(kind: ellipse, x: 245.2, y: 119.1, width: 17, height: 17, fill: accent)
                    Shape(kind: ellipse, x: 254, y: 122.3, width: 16.5, height: 16.5, fill: accent)
                    Shape(kind: ellipse, x: 262.3, y: 118.4, width: 15.9, height: 15.9, fill: accent)
                    Shape(kind: ellipse, x: 270.6, y: 116.6, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 277.6, y: 121, width: 14.5, height: 14.5, fill: accent)
                    Shape(kind: ellipse, x: 284.1, y: 125.5, width: 13.9, height: 13.9, fill: accent)
                    Shape(kind: ellipse, x: 291.8, y: 126.1, width: 13.1, height: 13.1, fill: accent)
                    Shape(kind: ellipse, x: 298.3, y: 123.4, width: 12.3, height: 12.3, fill: accent)
                    Shape(kind: ellipse, x: 304.2, y: 121, width: 11.6, height: 11.6, fill: accent)
                    Shape(kind: ellipse, x: 310.1, y: 119.1, width: 10.9, height: 10.9, fill: accent)
                    Shape(kind: ellipse, x: 315.3, y: 117.3, width: 10.2, height: 10.2, fill: accent)
                    Shape(kind: ellipse, x: 320.6, y: 115, width: 9.4, height: 9.4, fill: accent)
                    Shape(kind: ellipse, x: 325.2, y: 113.1, width: 8.8, height: 8.8, fill: accent)
                    Shape(kind: ellipse, x: 329.8, y: 111.9, width: 8.1, height: 8.1, fill: accent)
                    Shape(kind: ellipse, x: 334.5, y: 111.5, width: 7.3, height: 7.3, fill: accent)
                    Shape(kind: ellipse, x: 338.5, y: 111.3, width: 6.7, height: 6.7, fill: accent)
                    Shape(kind: ellipse, x: 341.8, y: 110.7, width: 6.1, height: 6.1, fill: accent)
                    Shape(kind: ellipse, x: 345.2, y: 109.6, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 347.9, y: 108.3, width: 5, height: 5, fill: accent)
                    Shape(kind: ellipse, x: 350.6, y: 106.6, width: 4.5, height: 4.5, fill: accent)
                    Shape(kind: ellipse, x: 352.6, y: 105.3, width: 4, height: 4, fill: accent)
                    Shape(kind: ellipse, x: 354.7, y: 103.9, width: 3.6, height: 3.6, fill: accent)
                    Shape(kind: ellipse, x: 356.5, y: 102.7, width: 3.6, height: 3.1, fill: accent)
                    Shape(kind: ellipse, x: 358.4, y: 101.6, width: 3.6, height: 2.6, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 101.1, width: 3.6, height: 1.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 48, y: 94, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 56, y: 90.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 63.3, y: 85.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 70.6, y: 80.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 78, y: 76.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 85.9, y: 72.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 94.5, y: 70.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 103.1, y: 71.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 111.6, y: 70.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 118.4, y: 64.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 126.3, y: 60.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 134.3, y: 65.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 141.6, y: 70, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 150.2, y: 72.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 158.8, y: 74.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 167.3, y: 76.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 175.9, y: 75.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 183.3, y: 80, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 188.1, y: 86.9, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 193, y: 94.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 199.8, y: 99.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 208.3, y: 97.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 216.9, y: 99, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 223.6, y: 104.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 231, y: 109.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 238.3, y: 113.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 245.1, y: 119.1, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 253, y: 122.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 261, y: 119.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 268.9, y: 116, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 276.9, y: 120.2, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 284.2, y: 125, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 292.8, y: 123.6, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 300.1, y: 119.7, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 308.1, y: 116.3, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 316.1, y: 112.4, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 324, y: 108.5, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 106.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 340.5, y: 104, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 98.8, width: 16, height: 16, fill: accent)
                    Shape(kind: ellipse, x: 354, y: 94, width: 16, height: 16, fill: accent)
                }
            }
        }
    }
}

/// Heavy stroke tier (> 26 px).
#[component]
pub fn onboarding_stroke_xl(tapered: bool, smoothed: bool) -> impl View {
    ui! {
        if smoothed {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.3, y: 98.4, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 58.3, y: 96.5, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 60.8, y: 94.1, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 63.8, y: 91.4, width: 7.6, height: 7.6, fill: accent)
                    Shape(kind: ellipse, x: 67.5, y: 88.3, width: 8.9, height: 8.9, fill: accent)
                    Shape(kind: ellipse, x: 71.7, y: 85, width: 10.3, height: 10.3, fill: accent)
                    Shape(kind: ellipse, x: 76.4, y: 81.4, width: 11.8, height: 11.8, fill: accent)
                    Shape(kind: ellipse, x: 82.3, y: 77.4, width: 13.5, height: 13.5, fill: accent)
                    Shape(kind: ellipse, x: 88.8, y: 73.4, width: 15.2, height: 15.2, fill: accent)
                    Shape(kind: ellipse, x: 96.4, y: 69.6, width: 17.1, height: 17.1, fill: accent)
                    Shape(kind: ellipse, x: 105.3, y: 66.1, width: 19, height: 19, fill: accent)
                    Shape(kind: ellipse, x: 115.3, y: 63.6, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 126.6, y: 62.7, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 138.6, y: 63.7, width: 24.5, height: 24.5, fill: accent)
                    Shape(kind: ellipse, x: 151.4, y: 66.8, width: 25.9, height: 25.9, fill: accent)
                    Shape(kind: ellipse, x: 164.3, y: 71.8, width: 27, height: 27, fill: accent)
                    Shape(kind: ellipse, x: 177.4, y: 78.2, width: 27.7, height: 27.7, fill: accent)
                    Shape(kind: ellipse, x: 190.1, y: 85.2, width: 28, height: 28, fill: accent)
                    Shape(kind: ellipse, x: 203, y: 92.6, width: 27.9, height: 27.9, fill: accent)
                    Shape(kind: ellipse, x: 216, y: 99.8, width: 27.6, height: 27.6, fill: accent)
                    Shape(kind: ellipse, x: 229.2, y: 106.4, width: 26.8, height: 26.8, fill: accent)
                    Shape(kind: ellipse, x: 242.6, y: 112, width: 25.8, height: 25.8, fill: accent)
                    Shape(kind: ellipse, x: 256.2, y: 116.1, width: 24.4, height: 24.4, fill: accent)
                    Shape(kind: ellipse, x: 269.2, y: 118.6, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 281.1, y: 119.4, width: 21.1, height: 21.1, fill: accent)
                    Shape(kind: ellipse, x: 292.4, y: 119, width: 19.2, height: 19.2, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 117.7, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 311.3, y: 116, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 319.5, y: 113.9, width: 14.1, height: 14.1, fill: accent)
                    Shape(kind: ellipse, x: 326.3, y: 111.9, width: 12.6, height: 12.6, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 109.9, width: 11.1, height: 11.1, fill: accent)
                    Shape(kind: ellipse, x: 338.1, y: 108, width: 9.8, height: 9.8, fill: accent)
                    Shape(kind: ellipse, x: 343, y: 106.3, width: 8.5, height: 8.5, fill: accent)
                    Shape(kind: ellipse, x: 347.3, y: 104.8, width: 7.4, height: 7.4, fill: accent)
                    Shape(kind: ellipse, x: 350.9, y: 103.5, width: 6.4, height: 6.4, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 102.3, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 357.4, y: 101.3, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 43.5, y: 89.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 55.1, y: 82.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 66.8, y: 76.3, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 79, y: 70.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 91.2, y: 66, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 104.1, y: 62.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 117.6, y: 61.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 131, y: 62.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 143.9, y: 64.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 156.7, y: 69.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 169, y: 74.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 180.6, y: 80.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 192.2, y: 87, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 203.8, y: 93.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 215.5, y: 100.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 227.1, y: 105.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 239.3, y: 111.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 252.2, y: 115, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 265, y: 117.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 278.5, y: 117.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 292, y: 115.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 304.8, y: 112, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 317.1, y: 107.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 329.3, y: 101, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 340.9, y: 94.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 349.5, y: 89.5, width: 25, height: 25, fill: accent)
                }
            }
        } else {
            if tapered {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 54.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                    Shape(kind: ellipse, x: 56.3, y: 99, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 58.8, y: 97.1, width: 5.5, height: 5.5, fill: accent)
                    Shape(kind: ellipse, x: 61.3, y: 95, width: 6.6, height: 6.6, fill: accent)
                    Shape(kind: ellipse, x: 64.3, y: 92, width: 7.8, height: 7.8, fill: accent)
                    Shape(kind: ellipse, x: 68, y: 88.1, width: 9.1, height: 9.1, fill: accent)
                    Shape(kind: ellipse, x: 72.2, y: 83.9, width: 10.5, height: 10.5, fill: accent)
                    Shape(kind: ellipse, x: 77, y: 80, width: 12, height: 12, fill: accent)
                    Shape(kind: ellipse, x: 82.8, y: 75.7, width: 13.6, height: 13.6, fill: accent)
                    Shape(kind: ellipse, x: 89.3, y: 71.3, width: 15.3, height: 15.3, fill: accent)
                    Shape(kind: ellipse, x: 97.5, y: 70, width: 17.3, height: 17.3, fill: accent)
                    Shape(kind: ellipse, x: 106.9, y: 70, width: 19.3, height: 19.3, fill: accent)
                    Shape(kind: ellipse, x: 115.3, y: 62.5, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 126, y: 58.4, width: 22.8, height: 22.8, fill: accent)
                    Shape(kind: ellipse, x: 135.7, y: 65, width: 24.2, height: 24.2, fill: accent)
                    Shape(kind: ellipse, x: 147.9, y: 67.9, width: 25.6, height: 25.6, fill: accent)
                    Shape(kind: ellipse, x: 161.3, y: 70.7, width: 26.8, height: 26.8, fill: accent)
                    Shape(kind: ellipse, x: 175.6, y: 72.3, width: 27.6, height: 27.6, fill: accent)
                    Shape(kind: ellipse, x: 184, y: 83.9, width: 27.9, height: 27.9, fill: accent)
                    Shape(kind: ellipse, x: 195, y: 93.4, width: 28, height: 28, fill: accent)
                    Shape(kind: ellipse, x: 209.8, y: 92.5, width: 27.8, height: 27.8, fill: accent)
                    Shape(kind: ellipse, x: 221.7, y: 101.3, width: 27.3, height: 27.3, fill: accent)
                    Shape(kind: ellipse, x: 234.3, y: 109.5, width: 26.5, height: 26.5, fill: accent)
                    Shape(kind: ellipse, x: 245.8, y: 117.6, width: 25.5, height: 25.5, fill: accent)
                    Shape(kind: ellipse, x: 258.8, y: 113.9, width: 24.1, height: 24.1, fill: accent)
                    Shape(kind: ellipse, x: 271.9, y: 115.6, width: 22.4, height: 22.4, fill: accent)
                    Shape(kind: ellipse, x: 281.8, y: 122.5, width: 21, height: 21, fill: accent)
                    Shape(kind: ellipse, x: 293.1, y: 121.1, width: 19.1, height: 19.1, fill: accent)
                    Shape(kind: ellipse, x: 302.5, y: 117.6, width: 17.4, height: 17.4, fill: accent)
                    Shape(kind: ellipse, x: 311.3, y: 115.1, width: 15.7, height: 15.7, fill: accent)
                    Shape(kind: ellipse, x: 318.8, y: 112.3, width: 14.2, height: 14.2, fill: accent)
                    Shape(kind: ellipse, x: 325.6, y: 110.1, width: 12.7, height: 12.7, fill: accent)
                    Shape(kind: ellipse, x: 332.6, y: 109.6, width: 11.1, height: 11.1, fill: accent)
                    Shape(kind: ellipse, x: 338.8, y: 109.3, width: 9.6, height: 9.6, fill: accent)
                    Shape(kind: ellipse, x: 343.7, y: 108.2, width: 8.4, height: 8.4, fill: accent)
                    Shape(kind: ellipse, x: 348, y: 106.2, width: 7.2, height: 7.2, fill: accent)
                    Shape(kind: ellipse, x: 351.6, y: 104.2, width: 6.2, height: 6.2, fill: accent)
                    Shape(kind: ellipse, x: 354.5, y: 102.6, width: 5.2, height: 5.2, fill: accent)
                    Shape(kind: ellipse, x: 357.4, y: 101.2, width: 4.2, height: 4.2, fill: accent)
                    Shape(kind: ellipse, x: 360.2, y: 100.6, width: 3.6, height: 2.8, fill: accent)
                }
            } else {
                Canvas(width: 418, height: 204) {
                    Shape(kind: ellipse, x: 43.5, y: 89.5, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 55.7, y: 83.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 66.8, y: 75.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 78.4, y: 69.4, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 91.2, y: 65.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 104.7, y: 66.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 115.1, y: 58.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 128.6, y: 59.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 140.2, y: 66.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 153, y: 69.6, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 166.5, y: 71.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 179.4, y: 76.2, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 186.7, y: 87.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 197.7, y: 94.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 211.2, y: 93.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 222.2, y: 102, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 233.2, y: 108.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 243.6, y: 116.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 256.5, y: 114.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 269.9, y: 113.9, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 281.6, y: 120.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 293.8, y: 116.1, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 306, y: 110.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 317.7, y: 104.7, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 330.5, y: 101.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 342.2, y: 94.8, width: 25, height: 25, fill: accent)
                    Shape(kind: ellipse, x: 349.5, y: 89.5, width: 25, height: 25, fill: accent)
                }
            }
        }
    }
}

/// Live stroke curve reacting to Brush Size, Virtual Pressure, Streamline, and Stabilizer.
#[component]
pub fn onboarding_stroke_preview(app: misarin::Client) -> impl View {
    ui! {
        if app.tools.pen_size <= 2.5 {
            onboarding_stroke_xs(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 5.5 {
            onboarding_stroke_sm(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 12.0 {
            onboarding_stroke_md(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else if app.tools.pen_size <= 26.0 {
            onboarding_stroke_lg(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        } else {
            onboarding_stroke_xl(
                tapered: app.features.virtual_pressure && app.brush_options.simulate_pressure,
                smoothed: (app.features.streamline && app.brush_options.streamline_enabled) || app.brush_options.stabilizer_pct > 0,
            )
        }
    }
}

#[component]
pub fn onboarding_step_brush_feel(app: misarin::Client, #[session] draft: StudioDraft) -> impl View {
    ui! {
        Row(gap: 0, width: 960, height: 559, align: top) {
            // Left 495px Default Brush Controls
            Column(gap: 16, padding_x: 28, padding_y: 22, width: 495, height: 559, align: leading) {
                Text(
                    content: tr! {
                        "zh-Hans" => "默认笔触",
                        "zh-Hant" => "預設筆觸",
                        "en" => "Default Brush",
                        "ja" => "既定のブラシ",
                        "ko" => "기본 브러시"
                    },
                    style: title3,
                    bold: true,
                    lines: 1,
                )

                // 1. Streamline Default Toggle (guarded by `app.features.streamline`)
                if app.features.streamline {
                    Stack(variant: hud_panel, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                icon: "assets/icons/tool_curve_pen.svg",
                                font_size: 15,
                                color: text.secondary,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                style: body,
                                lines: 1,
                            )
                            Spacer
                            Switch(
                                id: onb_brush_streamline_default,
                                label: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                label_hidden: true,
                                checked: app.brush_options.streamline_enabled,
                            ) => app.set_streamline_enabled(app.brush_options.streamline_enabled)
                        }
                    }
                } else {
                    Stack(variant: pref_table_frame, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                icon: "assets/icons/tool_curve_pen.svg",
                                font_size: 15,
                                color: disabled.foreground,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "流线默认", "zh-Hant" => "流線預設", "en" => "Streamline by Default", "ja" => "流線補正（既定）", "ko" => "스트림라인 기본" },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 6, padding_y: 0, height: 22, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                            Button(
                                id: onb_quick_enable_streamline,
                                label: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "Enable", "ja" => "有効化", "ko" => "켜기" },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_optional_feature("streamline", true)
                        }
                    }
                }

                // 2. Virtual Pressure Default Toggle (guarded by `app.features.virtual_pressure`)
                if app.features.virtual_pressure {
                    Stack(variant: hud_panel, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                icon: "assets/icons/tool_pen.svg",
                                font_size: 15,
                                color: text.secondary,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                style: body,
                                lines: 1,
                            )
                            Spacer
                            Switch(
                                id: onb_brush_pressure_default,
                                label: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                label_hidden: true,
                                checked: app.brush_options.simulate_pressure,
                            ) => app.set_simulate_pressure(app.brush_options.simulate_pressure)
                        }
                    }
                } else {
                    Stack(variant: pref_table_frame, width: 439, height: 44) {
                        Row(gap: 10, padding_x: 14, padding_y: 0, width: 437, height: 42, align: center) {
                            Label(
                                title: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                icon: "assets/icons/tool_pen.svg",
                                font_size: 15,
                                color: disabled.foreground,
                                display: icon,
                            )
                            Text(
                                content: tr! { "zh-Hans" => "虚拟压感默认", "zh-Hant" => "虛擬筆壓預設", "en" => "Virtual Pressure by Default", "ja" => "仮想筆圧（既定）", "ko" => "가상 필압 기본" },
                                style: body,
                                emphasis: secondary,
                                lines: 1,
                            )
                            Spacer
                            Stack(variant: sharp_tag, height: 22) {
                                Row(padding_x: 6, padding_y: 0, height: 22, align: center) {
                                    Text(
                                        content: tr! { "zh-Hans" => "模块已关闭", "zh-Hant" => "模組已關閉", "en" => "Module Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                        style: caption2,
                                        emphasis: secondary,
                                        lines: 1,
                                    )
                                }
                            }
                            Button(
                                id: onb_quick_enable_pressure,
                                label: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "Enable", "ja" => "有効化", "ko" => "켜기" },
                                height: 24,
                                variant: sharp_micro,
                            ) => app.set_optional_feature("virtual_pressure", true)
                        }
                    }
                }

                // 3. Stabilizer Precision Scrub Track (0% - 100%)
                Column(gap: 8, width: 439) {
                    Row(gap: 8, width: 439, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{v}%",
                                "zh-Hant" => "{v}%",
                                "en" => "{v}%",
                                "ja" => "{v}%",
                                "ko" => "{v}%";
                                v: app.brush_options.stabilizer_pct
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }

                    Stack(width: 439, height: 32) {
                        if draft.onboarding_stab_active {
                            Stack(variant: scrub_box_active, width: 439, height: 32) {}
                        } else {
                            Stack(variant: scrub_box, width: 439, height: 32) {}
                        }
                        Swipe(
                            id: onb_scrub_stabilizer,
                            label: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ補正", "ko" => "손떨림 보정" },
                            value: draft.scrub_stabilizer,
                            min: 0.0,
                            max: 1.0,
                            axis: horizontal,
                            track: true,
                            continuous: true,
                            active: draft.onboarding_stab_active,
                        ) {
                            Stack(width: 439, height: 32) {
                                WheelUp => app.step_stabilizer(4.0)
                                WheelDown => app.step_stabilizer(-4.0)
                                Column(gap: 0, width: 437, height: 30, align: center) {
                                    Row(gap: 8, padding_x: 10, padding_y: 0, width: 437, height: 22, align: center) {
                                        Stack(width: 417, height: 4) {
                                            Progress(
                                                value: app.brush_options.stabilizer_strength,
                                                total: 1.0,
                                                style: bar,
                                            )
                                        }
                                    }
                                    onboarding_tick_ruler_wide()
                                }
                            }
                        } => app.set_stabilizer_strength(draft.scrub_stabilizer)
                    }

                    // Quick Stabilizer Detents: 0% / 15% / 30% / 50%
                    Row(gap: 6, width: 439, align: center) {
                        if app.brush_options.stabilizer_pct == 0 {
                            Button(id: onb_stab_0_on, label: tr! { "zh-Hans" => "0%", "zh-Hant" => "0%", "en" => "0%", "ja" => "0%", "ko" => "0%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(0.0)
                        } else {
                            Button(id: onb_stab_0_off, label: tr! { "zh-Hans" => "0%", "zh-Hant" => "0%", "en" => "0%", "ja" => "0%", "ko" => "0%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(0.0)
                        }
                        if app.brush_options.stabilizer_pct == 15 {
                            Button(id: onb_stab_15_on, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(15.0)
                        } else {
                            Button(id: onb_stab_15_off, label: tr! { "zh-Hans" => "15%", "zh-Hant" => "15%", "en" => "15%", "ja" => "15%", "ko" => "15%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(15.0)
                        }
                        if app.brush_options.stabilizer_pct == 30 {
                            Button(id: onb_stab_30_on, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(30.0)
                        } else {
                            Button(id: onb_stab_30_off, label: tr! { "zh-Hans" => "30%", "zh-Hant" => "30%", "en" => "30%", "ja" => "30%", "ko" => "30%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(30.0)
                        }
                        if app.brush_options.stabilizer_pct == 50 {
                            Button(id: onb_stab_50_on, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, height: 24, variant: sharp_primary) => app.set_stabilizer_pct(50.0)
                        } else {
                            Button(id: onb_stab_50_off, label: tr! { "zh-Hans" => "50%", "zh-Hant" => "50%", "en" => "50%", "ja" => "50%", "ko" => "50%" }, height: 24, variant: sharp_micro) => app.set_stabilizer_pct(50.0)
                        }
                        Spacer
                    }
                }

                // 4. Brush Size Precision Scrub Track (1 - 60 px) + 1:1 Reticle
                Column(gap: 8, width: 439) {
                    Row(gap: 8, width: 439, align: center) {
                        Text(
                            content: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                            style: body,
                            lines: 1,
                        )
                        Spacer
                        Text(
                            content: tr! {
                                "zh-Hans" => "{sz} px",
                                "zh-Hant" => "{sz} px",
                                "en" => "{sz} px",
                                "ja" => "{sz} px",
                                "ko" => "{sz} px";
                                sz: app.tools.pen_size_label
                            },
                            style: code,
                            bold: true,
                            lines: 1,
                        )
                    }

                    Row(gap: 12, width: 439, height: 68, align: center) {
                        Column(gap: 10, width: 359, height: 68, align: leading) {
                            Stack(width: 359, height: 32) {
                                if draft.onboarding_size_active {
                                    Stack(variant: scrub_box_active, width: 359, height: 32) {}
                                } else {
                                    Stack(variant: scrub_box, width: 359, height: 32) {}
                                }
                                Swipe(
                                    id: onb_scrub_size,
                                    label: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Brush Size", "ja" => "ブラシサイズ", "ko" => "브러시 크기" },
                                    value: draft.onboarding_size_draft,
                                    min: 1.0,
                                    max: 60.0,
                                    axis: horizontal,
                                    track: true,
                                    continuous: true,
                                    active: draft.onboarding_size_active,
                                ) {
                                    Stack(width: 359, height: 32) {
                                        WheelUp => app.step_pen_size(1.0)
                                        WheelDown => app.step_pen_size(-1.0)
                                        Column(gap: 0, width: 357, height: 30, align: center) {
                                            Row(gap: 8, padding_x: 10, padding_y: 0, width: 357, height: 22, align: center) {
                                                Stack(width: 337, height: 4) {
                                                    Progress(
                                                        value: if app.tools.pen_size > 60.0 { 60.0 } else { app.tools.pen_size },
                                                        total: 60.0,
                                                        style: bar,
                                                    )
                                                }
                                            }
                                            onboarding_tick_ruler_medium()
                                        }
                                    }
                                } => app.set_pen_size(draft.onboarding_size_draft)
                            }

                            // Quick Brush Size Detents: 2 px / 3 px / 8 px / 18 px / 36 px
                            Row(gap: 6, width: 359, align: center) {
                                if app.tools.pen_size == 2.0 {
                                    Button(id: onb_size_2_on, label: tr! { "zh-Hans" => "2 px", "zh-Hant" => "2 px", "en" => "2 px", "ja" => "2 px", "ko" => "2 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(2.0)
                                } else {
                                    Button(id: onb_size_2_off, label: tr! { "zh-Hans" => "2 px", "zh-Hant" => "2 px", "en" => "2 px", "ja" => "2 px", "ko" => "2 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(2.0)
                                }
                                if app.tools.pen_size == 3.0 {
                                    Button(id: onb_size_3_on, label: tr! { "zh-Hans" => "3 px", "zh-Hant" => "3 px", "en" => "3 px", "ja" => "3 px", "ko" => "3 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(3.0)
                                } else {
                                    Button(id: onb_size_3_off, label: tr! { "zh-Hans" => "3 px", "zh-Hant" => "3 px", "en" => "3 px", "ja" => "3 px", "ko" => "3 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(3.0)
                                }
                                if app.tools.pen_size == 8.0 {
                                    Button(id: onb_size_8_on, label: tr! { "zh-Hans" => "8 px", "zh-Hant" => "8 px", "en" => "8 px", "ja" => "8 px", "ko" => "8 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(8.0)
                                } else {
                                    Button(id: onb_size_8_off, label: tr! { "zh-Hans" => "8 px", "zh-Hant" => "8 px", "en" => "8 px", "ja" => "8 px", "ko" => "8 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(8.0)
                                }
                                if app.tools.pen_size == 18.0 {
                                    Button(id: onb_size_18_on, label: tr! { "zh-Hans" => "18 px", "zh-Hant" => "18 px", "en" => "18 px", "ja" => "18 px", "ko" => "18 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(18.0)
                                } else {
                                    Button(id: onb_size_18_off, label: tr! { "zh-Hans" => "18 px", "zh-Hant" => "18 px", "en" => "18 px", "ja" => "18 px", "ko" => "18 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(18.0)
                                }
                                if app.tools.pen_size == 36.0 {
                                    Button(id: onb_size_36_on, label: tr! { "zh-Hans" => "36 px", "zh-Hant" => "36 px", "en" => "36 px", "ja" => "36 px", "ko" => "36 px" }, height: 24, variant: sharp_primary) => app.set_pen_size(36.0)
                                } else {
                                    Button(id: onb_size_36_off, label: tr! { "zh-Hans" => "36 px", "zh-Hant" => "36 px", "en" => "36 px", "ja" => "36 px", "ko" => "36 px" }, height: 24, variant: sharp_micro) => app.set_pen_size(36.0)
                                }
                                Spacer
                            }
                        }

                        // 1:1 true pixel diameter crosshair reticle
                        onboarding_brush_reticle(app: app)
                    }
                }
            }

            Stack(variant: pref_rule_line, width: 1, height: 559) {}

            // Right 464px Darkroom Dot-Matrix Brush Preview Cabin (420×452, zero truncation)
            Stack(variant: pref_sidebar_bg, width: 464, height: 559) {
                Column(gap: 0, padding_x: 22, padding_y: 22, width: 464, height: 559, align: center) {
                    Spacer

                    Stack(variant: pref_table_frame, width: 420, height: 452) {
                        Column(gap: 0, width: 418, height: 450) {
                            // 1. Top Telemetry Bar (height: 36)
                            Stack(variant: dock_panel, width: 418, height: 36) {
                                Row(gap: 6, padding_x: 12, padding_y: 0, width: 418, height: 36, align: center) {
                                    Text(
                                        content: tr! {
                                            "zh-Hans" => "尺寸 {sz} px · 防抖 {st}%",
                                            "zh-Hant" => "尺寸 {sz} px · 防手震 {st}%",
                                            "en" => "Size {sz} px · Stab {st}%",
                                            "ja" => "サイズ {sz} px · 手ブレ {st}%",
                                            "ko" => "크기 {sz} px · 보정 {st}%";
                                            sz: app.tools.pen_size_label,
                                            st: app.brush_options.stabilizer_pct
                                        },
                                        style: code,
                                        bold: true,
                                        lines: 1,
                                    )
                                    Spacer
                                    Row(gap: 5, align: center) {
                                        if app.features.streamline && app.brush_options.streamline_enabled {
                                            Stack(variant: topbar_ctrl_box_active, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "流线 开", "zh-Hant" => "流線 開", "en" => "Stream On", "ja" => "流線 オン", "ko" => "유선 켬" },
                                                        style: caption2,
                                                        bold: true,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        } else {
                                            Stack(variant: sharp_tag, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "流线 关", "zh-Hant" => "流線 關", "en" => "Stream Off", "ja" => "流線 オフ", "ko" => "유선 끔" },
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }

                                        if app.features.virtual_pressure && app.brush_options.simulate_pressure {
                                            Stack(variant: topbar_ctrl_box_active, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "虚拟压感 开", "zh-Hant" => "虛擬筆壓 開", "en" => "Press On", "ja" => "筆圧 オン", "ko" => "필압 켬" },
                                                        style: caption2,
                                                        bold: true,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        } else {
                                            Stack(variant: sharp_tag, height: 20) {
                                                Row(padding_x: 6, padding_y: 0, height: 20, align: center) {
                                                    Text(
                                                        content: tr! { "zh-Hans" => "虚拟压感 关", "zh-Hant" => "虛擬筆壓 關", "en" => "Press Off", "ja" => "筆圧 オフ", "ko" => "필압 끔" },
                                                        style: caption2,
                                                        emphasis: secondary,
                                                        lines: 1,
                                                    )
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            Divider

                            // 2. Central Darkroom Dot-Matrix Stage (418×356):
                            //    Upper 152px = 1:1 Real-Pixel Diameter Reticle (2..=64 px)
                            //    Lower 204px = Live 4-Param Reactive Calligraphic Stroke Curve
                            Stack(width: 418, height: 356, align: center) {
                                onboarding_darkroom_dot_backdrop()

                                Column(gap: 0, width: 418, height: 356, align: center) {
                                    // Upper zone: 1:1 true-pixel diameter circle centered at (209, 76)
                                    Stack(width: 418, height: 152, align: center) {
                                        Canvas(
                                            width: if app.tools.pen_size > 64.0 {
                                                64.0
                                            } else {
                                                if app.tools.pen_size < 2.0 { 2.0 } else { app.tools.pen_size }
                                            },
                                            height: if app.tools.pen_size > 64.0 {
                                                64.0
                                            } else {
                                                if app.tools.pen_size < 2.0 { 2.0 } else { app.tools.pen_size }
                                            },
                                        ) {
                                            Shape(kind: ellipse, fill: accent)
                                        }
                                    }

                                    // Lower zone: live stroke demonstration curve + raw jitter comparison guide
                                    Stack(width: 418, height: 204, align: center) {
                                        if (app.features.streamline && app.brush_options.streamline_enabled)
                                            || app.brush_options.stabilizer_pct > 0
                                        {
                                            onboarding_stroke_raw_guide()
                                        }
                                        onboarding_stroke_preview(app: app)
                                    }
                                }
                            }

                            Divider

                            // 3. Bottom 4-Cell Precision Parameter Readout Strip (height: 56)
                            Stack(variant: dock_panel, width: 418, height: 56) {
                                Row(gap: 0, width: 418, height: 56, align: center) {
                                    // Cell 1: Brush Size
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "画笔尺寸", "zh-Hant" => "畫筆尺寸", "en" => "Size", "ja" => "サイズ", "ko" => "크기" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{sz} px",
                                                "zh-Hant" => "{sz} px",
                                                "en" => "{sz} px",
                                                "ja" => "{sz} px",
                                                "ko" => "{sz} px";
                                                sz: app.tools.pen_size_label
                                            },
                                            style: code,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 2: Stabilizer
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "防抖", "zh-Hant" => "防手震", "en" => "Stabilizer", "ja" => "手ブレ", "ko" => "보정" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        Text(
                                            content: tr! {
                                                "zh-Hans" => "{st}%",
                                                "zh-Hant" => "{st}%",
                                                "en" => "{st}%",
                                                "ja" => "{st}%",
                                                "ko" => "{st}%";
                                                st: app.brush_options.stabilizer_pct
                                            },
                                            style: code,
                                            bold: true,
                                            lines: 1,
                                        )
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 3: Streamline
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 103, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "流线", "zh-Hant" => "流線", "en" => "Streamline", "ja" => "流線", "ko" => "스트림라인" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        if !app.features.streamline {
                                            Text(
                                                content: tr! { "zh-Hans" => "模块关闭", "zh-Hant" => "模組關閉", "en" => "Mod Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        } else if app.brush_options.streamline_enabled {
                                            Text(
                                                content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" },
                                                style: callout,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } else {
                                            Text(
                                                content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                                style: callout,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                        Spacer
                                    }

                                    Stack(variant: pref_rule_line, width: 1, height: 56) {}

                                    // Cell 4: Virtual Pressure
                                    Column(gap: 3, padding_x: 6, padding_y: 0, width: 104, height: 56, align: center) {
                                        Spacer
                                        Text(
                                            content: tr! { "zh-Hans" => "虚拟压感", "zh-Hant" => "虛擬筆壓", "en" => "Pressure", "ja" => "仮想筆圧", "ko" => "가상 필압" },
                                            style: caption2,
                                            emphasis: secondary,
                                            lines: 1,
                                        )
                                        if !app.features.virtual_pressure {
                                            Text(
                                                content: tr! { "zh-Hans" => "模块关闭", "zh-Hant" => "模組關閉", "en" => "Mod Off", "ja" => "機能オフ", "ko" => "모듈 꺼짐" },
                                                style: caption,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        } else if app.brush_options.simulate_pressure {
                                            Text(
                                                content: tr! { "zh-Hans" => "开启", "zh-Hant" => "開啟", "en" => "On", "ja" => "オン", "ko" => "켬" },
                                                style: callout,
                                                bold: true,
                                                lines: 1,
                                            )
                                        } else {
                                            Text(
                                                content: tr! { "zh-Hans" => "关闭", "zh-Hant" => "關閉", "en" => "Off", "ja" => "オフ", "ko" => "끔" },
                                                style: callout,
                                                emphasis: secondary,
                                                lines: 1,
                                            )
                                        }
                                        Spacer
                                    }
                                }
                            }
                        }
                    }

                    Spacer
                }
            }
        }
    }
}
