//! The crush itself, in the car's own space (x right, y front, z up). No game calls in here.

pub type V3 = [f32; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// One ray's answer: how far to the side it ran, and how far from the car's middle it hit.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub side: f32,
    pub far: f32,
    pub high: bool,
}

/// Which way the car was going (flat), and the direction across it.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub d: V3,
    pub across: V3,
}

impl Way {
    pub fn new(x: f32, y: f32) -> Option<Self> {
        let l = x.hypot(y);
        (l > 0.01).then(|| {
            let (x, y) = (x / l, y / l);
            Self { d: [x, y, 0.0], across: [y, -x, 0.0] }
        })
    }

    /// Smallest and largest value along `axis`.
    pub fn span(points: &[V3], axis: V3) -> (f32, f32) {
        points.iter().map(|p| dot(*p, axis)).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)))
    }

    /// Where the car's outside is, `side` metres off its middle.
    fn face(&self, points: &[V3], side: f32) -> f32 {
        let near = |reach: f32| {
            points
                .iter()
                .filter(|p| (dot(**p, self.across) - side).abs() <= reach)
                .map(|p| dot(*p, self.d))
                .fold(f32::MIN, f32::max)
        };
        let v = near(0.4);
        if v > f32::MIN { v } else { near(1.5) }
    }
}

/// How much of the car a fold takes in.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// How far the fold spreads over the body, 1 = as a real car would.
    pub area: f32,
    /// Deepest fold, as a share of the car's length.
    pub most: f32,
}

/// Metres of fold for a hit that took `lost` m/s.
pub fn depth(lost: f32, scale: f32, most: f32) -> f32 {
    ((lost - 2.0).max(0.0) * 0.035 * scale).min(5.0 * most + 0.1)
}

/// How far each point moves for a fold of `depth` metres. `points` = the shape before the hit,
/// `rest` = the undamaged one (repeated hits stop at a limit measured from it).
pub fn plan(points: &[V3], rest: &[V3], way: Way, hits: &[Hit], depth: f32, reach: Reach) -> Vec<V3> {
    let none = vec![[0.0; 3]; points.len()];
    if hits.is_empty() || points.is_empty() {
        return none;
    }
    let (lo, hi) = Way::span(rest, way.d);
    let limit = reach.most * (hi - lo).min(5.0);
    let depth = depth.min(limit);
    let (zlo, zhi) = Way::span(rest, [0.0, 0.0, 1.0]);
    let gaps: Vec<f32> = hits.iter().map(|h| h.far - way.face(points, h.side)).collect();
    let first = gaps.iter().copied().fold(f32::MAX, f32::min);
    let tall = hits.iter().zip(&gaps).any(|(h, g)| h.high && g - first < depth);
    // never shorter than this, or the rows behind the nose would be overrun
    let long = (0.36 * (hi - lo) * reach.area).max(depth * 1.7);
    points
        .iter()
        .zip(rest)
        .map(|(p, r)| {
            let side = dot(*p, way.across);
            let (mut push, mut from) = (0.0_f32, side);
            for (h, gap) in hits.iter().zip(&gaps) {
                let far = (h.side - side).abs();
                let w = (depth - (gap - first)).max(0.0) * (1.0 - smooth((far - 0.4 * reach.area) / (0.65 * reach.area)));
                if w > push || (w == push && far < (from - side).abs()) {
                    (push, from) = (w, h.side);
                }
            }
            let back = (way.face(rest, dot(*r, way.across)) - dot(*r, way.d)).max(0.0);
            let along = (1.0 - back / long).max(0.0);
            let height = (p[2] - zlo) / (zhi - zlo).max(0.1);
            let up = if tall { 1.0 - 0.6 * smooth((height - 0.6) / 0.4) } else { 1.0 - smooth((height - 0.5) / 0.4) };
            // never past the limit, counted from the undamaged shape
            let moved = dot(*r, way.d) - dot(*p, way.d);
            let push = (push * along * up).min((limit - moved).max(0.0));
            // what the pole does not reach is pulled in towards it
            let middle = nearest(hits, &gaps, first, side);
            let off = middle - side;
            let pull = if off.abs() > 0.5 { off.signum() * 0.16 * depth * along * up } else { 0.0 };
            let lift = 0.08 * push;
            [
                -way.d[0] * push + way.across[0] * pull,
                -way.d[1] * push + way.across[1] * pull,
                lift,
            ]
        })
        .collect()
}

/// The touched spot closest to `side`.
fn nearest(hits: &[Hit], gaps: &[f32], first: f32, side: f32) -> f32 {
    hits.iter()
        .zip(gaps)
        .filter(|(_, g)| **g - first < 0.25)
        .map(|(h, _)| h.side)
        .min_by(|a, b| (a - side).abs().total_cmp(&(b - side).abs()))
        .unwrap_or(side)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: Reach = Reach { area: 1.0, most: 0.3 };

    fn cage() -> Vec<V3> {
        let mut v = Vec::new();
        for z in [-0.16, 0.41, 1.0] {
            for y in [-2.6, -1.6, -0.6, 0.4, 1.4, 2.4] {
                for x in [-0.96, -0.37, 0.37, 0.96] {
                    v.push([x, y, z]);
                }
            }
        }
        v
    }

    fn at(c: &[V3], m: &[V3], x: f32, y: f32, z: f32) -> V3 {
        m[c.iter().position(|p| *p == [x, y, z]).unwrap()]
    }

    fn hits(from: f32, to: f32, far: f32) -> Vec<Hit> {
        let mut v = Vec::new();
        let mut s = from;
        while s <= to + 0.001 {
            v.push(Hit { side: s, far, high: true });
            s += 0.12;
        }
        v
    }

    #[test]
    fn a_pole_in_the_middle_notches_the_nose() {
        let c = cage();
        let m = plan(&c, &c, Way::new(0.0, 20.0).unwrap(), &hits(-0.12, 0.12, 2.4), 0.8, USUAL);
        assert!((at(&c, &m, 0.37, 2.4, 0.41)[1] + 0.8).abs() < 0.05);
        assert!(at(&c, &m, 0.96, 2.4, 0.41)[1] > -0.25);
        assert!(at(&c, &m, 0.96, 2.4, 0.41)[0] < -0.05, "corners come in");
        assert!(at(&c, &m, -0.96, 2.4, 0.41)[0] > 0.05);
        assert!(at(&c, &m, 0.37, -2.6, 0.41) == [0.0; 3], "the tail stays");
    }

    #[test]
    fn a_wall_flattens_all_of_it() {
        let c = cage();
        let m = plan(&c, &c, Way::new(0.0, 20.0).unwrap(), &hits(-0.96, 0.96, 2.4), 0.8, USUAL);
        assert!((at(&c, &m, 0.37, 2.4, 0.41)[1] - at(&c, &m, 0.96, 2.4, 0.41)[1]).abs() < 0.05);
    }

    #[test]
    fn sides_and_tail_work_and_rows_keep_their_order() {
        let c = cage();
        for (x, y, far) in [(20.0, 0.0, 0.96), (0.0, -20.0, 2.6), (0.0, 20.0, 2.4), (-14.0, 14.0, 2.4)] {
            let way = Way::new(x, y).unwrap();
            let m = plan(&c, &c, way, &hits(-0.12, 0.12, far), 1.6, USUAL);
            let (lo, hi) = Way::span(&c, way.d);
            for (p, q) in c.iter().zip(&m) {
                assert!(q.iter().all(|v| v.is_finite()));
                assert!(-dot(*q, way.d) <= 0.31 * (hi - lo), "{p:?} {q:?}");
            }
        }
        let m = plan(&c, &c, Way::new(0.0, 20.0).unwrap(), &hits(-0.12, 0.12, 2.4), 1.6, USUAL);
        assert!(2.4 + at(&c, &m, 0.37, 2.4, 0.41)[1] > 1.4 + at(&c, &m, 0.37, 1.4, 0.41)[1]);
    }

    #[test]
    fn a_second_hit_stops_at_the_limit() {
        let c = cage();
        let way = Way::new(0.0, 20.0).unwrap();
        let mut now = c.clone();
        for _ in 0..5 {
            let m = plan(&now, &c, way, &hits(-0.12, 0.12, 2.0), 1.0, USUAL);
            for (p, q) in now.iter_mut().zip(m) {
                for i in 0..3 {
                    p[i] += q[i];
                }
            }
        }
        let k = c.iter().position(|p| *p == [0.37, 2.4, 0.41]).unwrap();
        assert!(c[k][1] - now[k][1] <= 1.51);
    }

    #[test]
    fn a_bigger_area_moves_more_points_and_keeps_the_rows_in_order() {
        let c = cage();
        let way = Way::new(0.0, 20.0).unwrap();
        let moved = |area| {
            let m = plan(&c, &c, way, &hits(-0.12, 0.12, 2.4), 0.8, Reach { area, most: 0.3 });
            m.iter().filter(|v| v[1] < -0.02).count()
        };
        assert!(moved(0.5) < moved(1.0) && moved(1.0) < moved(2.0) && moved(2.0) < moved(3.0));
        for (area, most, deep) in [(0.5, 0.5, 9.0), (1.0, 0.5, 9.0), (3.0, 0.5, 9.0), (3.0, 0.1, 9.0)] {
            let m = plan(&c, &c, way, &hits(-0.96, 0.96, 2.4), deep, Reach { area, most });
            for z in [-0.16, 0.41, 1.0] {
                let rows: Vec<f32> = [-2.6, -1.6, -0.6, 0.4, 1.4, 2.4].iter().map(|y| y + at(&c, &m, 0.37, *y, z)[1]).collect();
                assert!(rows.windows(2).all(|w| w[1] > w[0] + 0.1), "{area} {most}: {rows:?}");
            }
            assert!(m.iter().all(|v| -v[1] <= most * 5.0 + 0.01));
        }
    }
}
