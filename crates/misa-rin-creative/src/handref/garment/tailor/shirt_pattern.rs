//! 1:1 port of `src/garment/shirtPattern.ts`.
//!
//! Drafts flat 2D dress-shirt pattern pieces (`front-L`, `front-R`, `back`, `placket-L`, `placket-R`,
//! `sleeve-L`, `sleeve-R`) with bust dart rotation & closure, yoke ease ratio (`0.96`),
//! arc-length matched cubic Bézier armholes, and bisected sleeve crown height.

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use super::panel_mesh::{Measure, Paper, PaperLine};
use super::specs::{ShirtBlock, TopSpec, bisect};

type XY = [f64; 2];

fn straight(a: XY, b: XY) -> PaperLine {
    let [x, y] = a;
    let [u, v] = b;
    Arc::new(move |t: f64, _reverse: bool| [x + t * (u - x), y + t * (v - y)])
}

struct TracedCurve {
    length: f64,
    at: Arc<dyn Fn(f64) -> XY + Send + Sync>,
    distances: Arc<[f64]>,
}

impl TracedCurve {
    fn new(at: impl Fn(f64) -> XY + Send + Sync + 'static) -> Self {
        const N: usize = 64;
        let mut distances = Vec::with_capacity(N + 1);
        distances.push(0.0);
        let mut prev = at(0.0);
        for i in 1..=N {
            let p = at(i as f64 / N as f64);
            distances.push(distances[i - 1] + (p[0] - prev[0]).hypot(p[1] - prev[1]));
            prev = p;
        }
        let length = distances[N];
        Self {
            length,
            at: Arc::new(at),
            distances: distances.into(),
        }
    }

    fn point(&self, t: f64) -> XY {
        const N: usize = 64;
        let d = self.length * t;
        let mut i = 1usize;
        while i < N && self.distances[i] < d {
            i += 1;
        }
        let seg = (self.distances[i] - self.distances[i - 1]).max(1e-15);
        let frac = ((d - self.distances[i - 1]) / seg).clamp(0.0, 1.0);
        (self.at)((i as f64 - 1.0 + frac) / N as f64)
    }

    fn into_line(self) -> PaperLine {
        Arc::new(move |t: f64, _reverse: bool| self.point(t))
    }
}

fn bezier(a: XY, b: XY, c: XY, d: XY) -> TracedCurve {
    TracedCurve::new(move |t: f64| {
        let r = 1.0 - t;
        let r2 = r * r;
        let r3 = r2 * r;
        let t2 = t * t;
        let t3 = t2 * t;
        let eval = |k: usize| r3 * a[k] + 3.0 * r2 * t * b[k] + 3.0 * r * t2 * c[k] + t3 * d[k];
        [eval(0), eval(1)]
    })
}

fn mirror_line(line: PaperLine, direction: f64) -> PaperLine {
    Arc::new(move |t: f64, reverse: bool| {
        let [x, y] = line(t, reverse);
        [direction * x, y]
    })
}

/// 1:1 `sleevePaper` (`shirtPattern.ts:54-75`): solves one-piece sleeve crown height by bisection
/// to match `front + back + yoke` armhole arc lengths and adds `cuff_ease` + `slack`.
fn sleeve_paper(
    spec: &TopSpec,
    measure: Measure<'_>,
    front: f64,
    back: f64,
    yoke: f64,
) -> impl Fn(&str, f64) -> Paper {
    let bicep = spec.sleeve.bicep;
    let end = spec.sleeve.end;
    let slack = spec.sleeve.slack;
    let cuff_ease = spec.sleeve.cuff_ease;

    let half = PI * bicep;
    let opening = PI * end + cuff_ease / 2.0;
    let length = measure("underarm-L") + slack;
    let make_cap = move |height: f64| {
        TracedCurve::new(move |t: f64| {
            let s = (PI * t).sin();
            [half * (1.0 - 2.0 * t), -height * s * s]
        })
    };
    let total = front + back + yoke;
    let crown_height = bisect(|h| make_cap(h).length - total, 0.0, total / 2.0);
    let crown = Arc::new(make_cap(crown_height));

    move |s: &str, sign: f64| -> Paper {
        let section = |d: f64, span: f64| -> PaperLine {
            let crown_ref = crown.clone();
            Arc::new(move |t: f64, _reverse: bool| {
                let [x, y] = crown_ref.point((d + span * t) / total);
                [sign * x, y]
            })
        };
        let mut p = Paper::new();
        p.insert(format!("armhole-front-{s}"), section(0.0, front));
        p.insert(format!("armhole-yoke-{s}"), section(front + yoke, -yoke));
        p.insert(format!("armhole-back-{s}"), section(total, -back));
        p.insert(
            format!("underarm-{s}"),
            Arc::new(move |t: f64, reverse: bool| {
                let dir = if reverse { 1.0 } else { -1.0 };
                [sign * dir * (half + (opening - half) * t), length * t]
            }),
        );
        p.insert(
            format!("sleeve-end-{s}"),
            straight([-opening, length], [opening, length]),
        );
        p
    }
}

/// 1:1 `shirtPattern` (`shirtPattern.ts:78-144`).
pub fn shirt_pattern(
    spec: &TopSpec,
    block: &ShirtBlock,
    measure: Measure<'_>,
) -> HashMap<String, Paper> {
    let front = block.front;
    let back = block.back;
    let hem = block.hem;
    let suppression = block.suppression;
    let dart = block.dart;
    let slope = block.slope;
    let scoop = block.scoop;

    let edge = spec.closing.width / 2.0;
    let neck = measure("front-edge-L");
    let rise = spec.hem_rise;
    let pit = spec.armhole.depth - spec.hem;

    let side = move |width: f64, sign: f64| -> PaperLine {
        Arc::new(move |t: f64, _reverse: bool| {
            [
                sign * (hem + (width - hem) * t - 4.0 * suppression * t * (1.0 - t)),
                rise + (pit - rise) * t,
            ]
        })
    };

    let hemline = move |x: f64, width: f64, angle: f64| -> PaperLine {
        TracedCurve::new(move |t: f64| {
            let c = (angle * t).cos();
            [x + width * t, rise * c * c]
        })
        .into_line()
    };

    let n = measure("neck-front-L");
    let neck_point: XY = [edge + 0.82 * n, neck + 0.6 * n];
    let seam = measure("shoulder-L");
    let tip: XY = [
        neck_point[0] + seam * slope.cos(),
        neck_point[1] - seam * slope.sin(),
    ];
    let shoulder = straight(neck_point, tip);

    // Bust dart cut from armhole pit towards bust apex, rotating upper dart leg open.
    let apex: XY = [0.123, pit - 0.03];
    let dx = front - apex[0];
    let dy = pit - apex[1];
    let open: XY = [
        apex[0] + dx * dart.cos() - dy * dart.sin(),
        apex[1] + dx * dart.sin() + dy * dart.cos(),
    ];
    let lower = straight([front, pit], apex);
    let upper = straight(open, apex);
    let scye = Arc::new(bezier(
        open,
        [tip[0] - scoop, open[1]],
        [tip[0] - scoop / 2.0, tip[1] - 0.065],
        tip,
    ));

    let yoke = measure("yoke-seam") * 0.96 / 2.0;
    let yoke_height = spec.yoke.expect("shirt must have yoke") - spec.hem + 0.037;
    let rear = Arc::new(bezier(
        [back, pit],
        [yoke - 0.008, pit],
        [yoke - 0.014, yoke_height - 0.06],
        [yoke, yoke_height],
    ));

    let build_sleeve = sleeve_paper(
        spec,
        measure,
        scye.length,
        rear.length,
        measure("armhole-yoke-L"),
    );

    let mut pieces: HashMap<String, Paper> = HashMap::new();
    let mut rear_panel = Paper::new();
    rear_panel.insert("hem-back".to_string(), hemline(-hem, 2.0 * hem, PI));
    rear_panel.insert(
        "yoke-seam".to_string(),
        straight([-yoke, yoke_height], [yoke, yoke_height]),
    );

    for s in ["L", "R"] {
        let sign = if s == "L" { 1.0 } else { -1.0 };
        let height = measure(&format!("front-edge-{s}"));
        let center = straight([sign * edge, 0.0], [sign * edge, height]);
        let neck_curve = bezier(
            neck_point,
            [neck_point[0] - 0.008, height],
            [edge + 0.025, height],
            [edge, height],
        )
        .into_line();

        let lower_ref = lower.clone();
        let upper_ref = upper.clone();
        let dart_line: PaperLine = Arc::new(move |t: f64, reverse: bool| {
            if reverse {
                upper_ref(t, reverse)
            } else {
                lower_ref(t, reverse)
            }
        });

        let scye_ref = scye.clone();
        let scye_line: PaperLine = Arc::new(move |t: f64, _reverse: bool| scye_ref.point(t));

        let rear_ref = rear.clone();
        let rear_line: PaperLine = Arc::new(move |t: f64, _reverse: bool| rear_ref.point(t));

        let mut front_panel = Paper::new();
        front_panel.insert(format!("side-{s}"), side(front, sign));
        front_panel.insert(format!("dart-{s}"), mirror_line(dart_line, sign));
        front_panel.insert(format!("armhole-front-{s}"), mirror_line(scye_line, sign));
        front_panel.insert(format!("shoulder-{s}"), mirror_line(shoulder.clone(), sign));
        front_panel.insert(format!("neck-front-{s}"), mirror_line(neck_curve, sign));
        front_panel.insert(format!("front-edge-{s}"), center.clone());
        front_panel.insert(
            format!("hem-front-{s}"),
            mirror_line(hemline(hem, edge - hem, FRAC_PI_2), sign),
        );
        pieces.insert(format!("front-{s}"), front_panel);

        let mut placket_panel = Paper::new();
        placket_panel.insert(
            format!("hem-placket-{s}"),
            straight([-sign * edge, 0.0], [sign * edge, 0.0]),
        );
        placket_panel.insert(format!("front-edge-{s}"), center);
        placket_panel.insert(
            format!("neck-center-{s}"),
            straight([sign * edge, height], [0.0, height]),
        );
        placket_panel.insert(
            format!("tab-{s}"),
            straight([0.0, height], [-sign * edge, height]),
        );
        placket_panel.insert(
            format!("free-{s}"),
            straight([-sign * edge, 0.0], [-sign * edge, height]),
        );
        pieces.insert(format!("placket-{s}"), placket_panel);

        rear_panel.insert(format!("side-{s}"), side(back, -sign));
        rear_panel.insert(format!("armhole-back-{s}"), mirror_line(rear_line, -sign));
        pieces.insert(format!("sleeve-{s}"), build_sleeve(s, sign));
    }

    pieces.insert("back".to_string(), rear_panel);
    pieces
}
