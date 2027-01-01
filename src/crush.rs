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

/// The heights to look at from a body between `low` and `top`, and whether that is up at the roof.
/// What a truck or a bus hits is often no higher than a car, so two of theirs stay down there.
pub fn rows(low: f32, top: f32) -> Vec<(f32, bool)> {
    let [first, second, roof] = [0.35, 0.55, 0.85].map(|share| (top - low) * share);
    let mut rows = vec![(low + first.min(0.55), false), (low + second.min(0.9), false), (low + roof, true)];
    if second > 1.1 {
        rows.push((low + second, false));
    }
    rows
}

/// Where the car was touched, in its own space: what is in front of the body within reach of the first
/// thing there.
pub fn touched(rest: &[V3], way: Way, hits: &[Hit]) -> Vec<V3> {
    const REACH: f32 = 0.3;
    let gap = |h: &Hit| h.far - way.face(rest, h.side);
    let first = hits.iter().map(gap).fold(f32::MAX, f32::min);
    let near = hits.iter().filter(|h| gap(h) - first <= REACH);
    near.map(|h| std::array::from_fn(|k| way.across[k] * h.side + way.d[k] * h.far)).collect()
}

/// How much of the car a fold takes in.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// How far the fold spreads over the body, 1 = as a real car would.
    pub area: f32,
    /// Deepest fold, as a share of the car's length.
    pub most: f32,
}

impl Reach {
    /// The deepest fold along `way` in metres, counted from the undamaged shape `rest`.
    fn limit(&self, rest: &[V3], way: Way) -> f32 {
        let (lo, hi) = Way::span(rest, way.d);
        self.most * (hi - lo).min(5.0)
    }
}

/// How far a point that started at `r` was already pushed in.
fn moved(p: &V3, r: &V3, way: Way) -> f32 {
    dot(*r, way.d) - dot(*p, way.d)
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
    let limit = reach.limit(rest, way);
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
            let push = (push * along * up).min((limit - moved(p, r, way)).max(0.0));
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

/// Blocks of a body that are softer or stiffer than usual.
#[derive(Clone, Debug, PartialEq)]
pub struct Give {
    /// For each point, how far it goes compared with a usual one.
    share: Vec<f32>,
    blocks: Vec<[u16; 8]>,
}

impl Give {
    /// `blocks`: corners and stiffness. None if all are as usual, or if it makes no sense.
    pub fn new(blocks: &[([u16; 8], f32)], points: usize) -> Option<Self> {
        const USUAL: f32 = 1.514e7;
        const NEVER: f32 = 1e12; // the game's own trucks have 1e20 around the cabin
        if blocks.iter().any(|(c, k)| !(1e5..=1e21).contains(k) || c.iter().any(|&i| i as usize >= points))
            || blocks.iter().all(|(_, k)| (k / USUAL - 1.0).abs() < 0.05)
        {
            return None;
        }
        let mut share = vec![(0.0_f32, 0.0_f32); points];
        let mut still = vec![false; points];
        for (corners, k) in blocks {
            for &i in corners {
                let s = &mut share[i as usize];
                *s = (s.0 + (USUAL / k).powf(0.85).min(1.5), s.1 + 1.0);
                still[i as usize] |= *k > NEVER;
            }
        }
        let share = share.iter().zip(still).map(|(s, still)| if still { 0.0 } else if s.1 > 0.0 { s.0 / s.1 } else { 1.0 }).collect();
        Some(Self { share, blocks: blocks.iter().map(|b| b.0).collect() })
    }

    /// Soft blocks go further and stiff ones less far, but never past the deepest fold, and nothing is
    /// pushed through a block that stays.
    pub fn apply(&self, moves: &mut [V3], points: &[V3], rest: &[V3], way: Way, reach: Reach) {
        if [moves.len(), points.len(), rest.len()] != [self.share.len(); 3] {
            return;
        }
        let limit = reach.limit(rest, way);
        for ((m, s), (p, r)) in moves.iter_mut().zip(&self.share).zip(points.iter().zip(rest)) {
            *m = m.map(|x| x * s);
            let over = -dot(*m, way.d) - (limit - moved(p, r, way)).max(0.0);
            if over > 0.0 {
                (0..3).for_each(|k| m[k] += way.d[k] * over);
            }
        }
        let along = |v: &V3| dot(*v, way.d);
        for _ in 0..6 {
            for c in &self.blocks {
                for (i, j) in (0..8).flat_map(|i| [1, 2, 4].map(|b| (i, i ^ b))) {
                    let (front, back) = (c[i] as usize, c[j] as usize);
                    let gap = along(&rest[front]) - along(&rest[back]);
                    if gap <= 0.05 {
                        continue;
                    }
                    let now = along(&points[front]) + along(&moves[front]) - along(&points[back]) - along(&moves[back]);
                    // it may only take back what this hit would push
                    let short = (0.25 * gap - now).min(-along(&moves[front]));
                    if short > 0.0 {
                        (0..3).for_each(|k| moves[front][k] += way.d[k] * short);
                    }
                }
            }
        }
    }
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

    /// Lower and upper edge of real bodies, and the heights above the lower one.
    #[test]
    fn tall_vehicles_look_low_too() {
        let above = |low: f32, top: f32| rows(low, top).iter().map(|(z, _)| ((z - low) * 10.0).round() / 10.0).collect::<Vec<_>>();
        assert_eq!(above(-0.48, 1.13), [0.6, 0.9, 1.4], "sultan");
        assert_eq!(above(-0.47, 0.60), [0.4, 0.6, 0.9], "infernus2");
        assert_eq!(above(-0.63, 1.52), [0.6, 0.9, 1.8, 1.2], "burrito");
        assert_eq!(above(-0.87, 2.38), [0.6, 0.9, 2.8, 1.8], "bus2");
        assert_eq!(above(-1.14, 2.94), [0.6, 0.9, 3.5, 2.2], "phantom3");
        assert!(rows(-1.14, 2.94).iter().filter(|(_, roof)| *roof).eq(&[(-1.14 + 0.85 * 4.08, true)]));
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
    fn soft_blocks_stop_at_the_deepest_fold_too() {
        let c = cage();
        let way = Way::new(0.0, 20.0).unwrap();
        let all: Vec<([u16; 8], f32)> = (0..2_u16)
            .flat_map(|z| (0..5_u16).flat_map(move |y| (0..3_u16).map(move |x| z * 24 + y * 4 + x)))
            .map(|o| ([o, o + 1, o + 4, o + 5, o + 24, o + 25, o + 28, o + 29], 1e7))
            .collect();
        let give = Give::new(&all, c.len()).unwrap();
        for most in [0.1, 0.3] {
            let reach = Reach { area: 1.0, most };
            let limit = most * 5.0;
            let mut now = c.clone();
            for hit in 0..4 {
                let wall = hits(-0.96, 0.96, way.face(&now, 0.0));
                let mut m = plan(&now, &c, way, &wall, 2.0, reach);
                give.apply(&mut m, &now, &c, way, reach);
                now = now.iter().zip(&m).map(|(p, m)| std::array::from_fn(|k| p[k] + m[k])).collect();
                let far = c.iter().zip(&now).map(|(r, p)| r[1] - p[1]).fold(0.0, f32::max);
                assert!(far <= limit + 0.001, "{far} m after hit {hit}, at most {limit}");
                assert!(far > 0.9 * limit, "{far} m after hit {hit} is too little");
            }
        }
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

    /// Two blocks wide, `n` long, half a metre each; corners as in the game: up, across, along.
    fn blocks(n: usize, k: impl Fn(usize) -> f32) -> (Vec<V3>, Vec<([u16; 8], f32)>) {
        let at = |x: usize, y: usize, z: usize| ((y * 3 + x) * 2 + z) as u16;
        let points = (0..=n).flat_map(|y| (0..3).flat_map(move |x| (0..2).map(move |z| [x as f32 - 1.0, y as f32 * 0.5, z as f32]))).collect();
        let list = (0..n).flat_map(|y| (0..2).map(move |x| (y, x))).map(|(y, x)| (std::array::from_fn(|b| at(x + (b >> 1 & 1), y + (b >> 2 & 1), b & 1)), k(y)));
        (points, list.collect())
    }

    #[test]
    fn usual_blocks_change_nothing_and_nonsense_is_ignored() {
        let (points, list) = blocks(4, |_| 1.514e7);
        assert_eq!(Give::new(&list, points.len()), None);
        assert_eq!(Give::new(&blocks(4, |_| f32::NAN).1, points.len()), None);
        assert_eq!(Give::new(&blocks(4, |_| 1e7).1, 5), None);
    }

    #[test]
    fn a_stiff_cabin_stays_and_the_nose_stops_in_front_of_it() {
        // eight rows to 4 m: the front three soft, the middle unbendable
        let (points, list) = blocks(8, |y| if y > 4 { 1e7 } else if y > 2 { 1e20 } else { 1.514e7 });
        let give = Give::new(&list, points.len()).unwrap();
        let way = Way::new(0.0, 20.0).unwrap();
        let usual = plan(&points, &points, way, &hits(-0.96, 0.96, 4.0), 1.5, USUAL);
        let mut m = usual.clone();
        give.apply(&mut m, &points, &points, way, USUAL);
        let gone = |m: &[V3], y: usize| (0..6).map(|i| -m[y * 6 + i][1]).fold(0.0, f32::max);
        assert!(gone(&usual, 5) > 0.1, "{}", gone(&usual, 5));
        for y in 3..=5 {
            assert_eq!(gone(&m, y), 0.0);
        }
        assert!(gone(&m, 8) > 0.5, "{}", gone(&m, 8));
        for c in &list {
            for b in 0..4 {
                let (back, front) = (c.0[b] as usize, c.0[b + 4] as usize);
                let gap = points[front][1] + m[front][1] - points[back][1] - m[back][1];
                assert!(gap > 0.11, "{gap}");
            }
        }
        // stiffer blocks go less far, softer ones further
        for (k, more) in [(3.162e7, false), (1e7, true)] {
            let (p, l) = blocks(8, |_| k);
            let mut m = plan(&p, &p, way, &hits(-0.96, 0.96, 4.0), 0.4, USUAL);
            let before = gone(&m, 8);
            Give::new(&l, p.len()).unwrap().apply(&mut m, &p, &p, way, USUAL);
            assert!((gone(&m, 8) > before * 1.2) == more && (gone(&m, 8) < before * 0.7) != more, "{k}");
        }
    }
}
