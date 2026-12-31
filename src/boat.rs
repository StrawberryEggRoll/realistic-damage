//! Boats have no soft body, so they can't fold. Hard hits cost them hull and engine instead, and
//! once the hull is gone the game's own sinking takes over.

use crate::crush::V3;
use crate::fold::{MPH, World, flat};
use crate::game::Handle;
use crate::wear::engine_send;

/// The speed before the hit is the highest of this many ticks.
const PAST: usize = 6;
/// Seconds in which the speed lost still counts as this hit.
const MEASURE: f32 = 0.35;
/// Seconds a touch counts for; the speed is often lost a tick or two later.
const TOUCH: f32 = 0.15;
/// Slower hits do nothing, so mooring and beaching are free.
const FROM_MPH: f32 = 10.0;
/// What the engine takes of the hull's damage.
const ENGINE: f32 = 0.6;
/// Seconds that damage may take to arrive; an engine that can't be hurt is left alone after that.
const SENDING: f32 = 5.0;

#[derive(Default)]
pub struct Boat {
    past: Vec<V3>,
    touched: f32,
    hit: Option<Hit>,
    /// Where the last hit is taking the engine's health, and how long that may still take.
    engine: Option<(f32, f32)>,
    sunk: bool,
}

struct Hit {
    before: V3,
    lost: f32,
    age: f32,
}

impl Boat {
    /// Whether a hit is still being worked out.
    pub fn busy(&self) -> bool {
        self.hit.is_some() || self.engine.is_some()
    }

    /// Nobody is at the wheel, or boats are to be left alone: only whether it sank is kept.
    pub fn rest(&mut self) {
        *self = Self { sunk: self.sunk, ..Self::default() };
    }

    /// True when this hit wrecked the boat: its engine is to be killed a little later. Without the
    /// player (`mine`) only what has begun goes on: a hard hit throws them off a jet ski.
    pub fn frame<W: World>(&mut self, game: &W, boat: Handle, now: V3, wreck_mph: f32, mine: bool, dt: f32) -> bool {
        if let Some((to, left)) = self.engine {
            let health = game.engine_health(boat).filter(|h| h - to > 0.01 && left > 0.0);
            if let Some(health) = health {
                game.add_engine_damage(boat, engine_send(health, to));
            }
            self.engine = health.map(|_| (to, left - dt));
        }
        // waves and scripts slow a boat too, but they don't touch it
        self.touched = if game.collided(boat) { TOUCH } else { self.touched - dt };
        let before = self.past.iter().copied().max_by(|a, b| flat(*a).total_cmp(&flat(*b))).unwrap_or(now);
        let off = |from: V3| flat(std::array::from_fn(|k| from[k] - now[k])).min(flat(from));
        if mine && self.hit.is_none() && self.touched > 0.0 && off(before) > 1.5 {
            self.hit = Some(Hit { before, lost: 0.0, age: 0.0 });
        }
        if self.past.len() >= PAST {
            self.past.remove(0);
        }
        self.past.push(now);
        let Some(hit) = &mut self.hit else { return false };
        hit.lost = hit.lost.max(off(hit.before));
        hit.age += dt;
        if hit.age < MEASURE {
            return false;
        }
        let mph = hit.lost * MPH;
        self.hit = None;
        self.past.clear();
        if mph < FROM_MPH || self.sunk {
            return false;
        }
        let share = mph / wreck_mph;
        let left = 1.0 - game.body_damage(boat).unwrap_or(0.0) - share;
        game.add_body_damage(boat, share);
        if left <= 0.0 {
            self.sunk = true;
            self.engine = None;
            game.log(&format!("boat hit: lost {mph:.0} mph, it sinks"));
            game.sinks_when_wrecked(boat);
            return true;
        }
        // never all of it: a boat with a dead engine and a sound hull just drifts
        self.engine = game.engine_health(boat).map(|h| ((h - share * ENGINE).max(0.1), SENDING));
        game.log(&format!("boat hit: lost {mph:.0} mph, {:.0}% of the hull left", left * 100.0));
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crush::Reach;
    use crate::fold::{Fold, Folding, Rules};
    use crate::testing::{Stand, all};

    const RULES: Rules = Rules {
        fold: Some(Folding { depth: 1.0, reach: Reach { area: 1.0, most: 0.3 }, from_mph: 12.0 }),
        wreck_mph: Some(60.0),
        boat_mph: Some(50.0),
        parts: true,
    };

    fn at_sea() -> Stand {
        let g = Stand::default();
        g.boat.set(true);
        g
    }

    fn hit(f: &mut Fold, g: &Stand, r: &Rules, from: f32, to: f32, touch: bool) {
        for (mph, touch, ticks) in [(from, false, 10), (to, touch, 2), (to, false, 100)] {
            g.go([mph / MPH, 0.0, 0.0]);
            g.touching.set(touch);
            for _ in 0..ticks {
                f.frame(g, &all(*r), &[], 1.0 / 60.0);
            }
        }
    }

    #[test]
    fn a_hard_hit_sinks_it_and_smaller_ones_add_up() {
        let (g, mut f) = (at_sea(), Fold::default());
        hit(&mut f, &g, &RULES, 55.0, 0.0, true);
        assert!(g.sinks.get() && g.killed.get() == 1 && g.writes.get() == 0);

        let (g, mut f) = (at_sea(), Fold::default());
        hit(&mut f, &g, &RULES, 30.0, 0.0, true);
        assert!(!g.sinks.get() && g.killed.get() == 0);
        assert!((g.body.get() - 0.4).abs() < 0.01 && (g.engine.get() - 0.64).abs() < 0.02);
        hit(&mut f, &g, &RULES, 30.0, 0.0, true);
        assert!(g.sinks.get() && g.killed.get() == 1);
    }

    #[test]
    fn slow_bumps_waves_and_the_switch_leave_it_whole() {
        for (from, touch, r) in [(9.0, true, RULES), (60.0, false, RULES), (60.0, true, Rules { boat_mph: None, ..RULES })] {
            let (g, mut f) = (at_sea(), Fold::default());
            hit(&mut f, &g, &r, from, 0.0, touch);
            assert!(!g.sinks.get() && g.killed.get() == 0 && g.body.get() == 1.0, "{from} mph");
        }
    }

    #[test]
    fn one_hit_counts_once() {
        let (g, mut f) = (at_sea(), Fold::default());
        g.go([20.0 / MPH, 0.0, 0.0]);
        for _ in 0..10 {
            f.frame(&g, &all(RULES), &[], 1.0 / 60.0);
        }
        g.go([0.0; 3]);
        g.touching.set(true);
        for _ in 0..200 {
            f.frame(&g, &all(RULES), &[], 1.0 / 60.0);
        }
        assert!((g.body.get() - 0.6).abs() < 0.01);
    }
}
