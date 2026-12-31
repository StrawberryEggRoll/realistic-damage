//! Your car folds around what it hits. The game's cars are soft bodies already (see `body.rs`).
//! While a hit keeps one awake, this looks where the obstacle is and how wide, and pushes the
//! body's points back there. The game keeps and draws the result itself.

use pengvin_mod::{Host, LogLevel};

use crate::body::{Cage, Pose};
use crate::crush::{Hit, Reach, V3, Way, depth, dot, plan};
use crate::game::{Game, Handle, NONE};

const MPH: f32 = 2.236_94;
/// The speed before the hit is the highest of this many ticks.
const PAST: usize = 6;
/// Seconds in which the speed lost still counts as this hit.
const MEASURE: f32 = 0.2;
/// Seconds the fold takes.
const FOLD: f32 = 0.12;
/// Seconds after the hit in which the car is kept from springing back.
const SETTLE: f32 = 0.6;
/// Seconds the car's speed is watched for, at least.
const CALM: f32 = 1.2;
/// Fastest it may roll back off the obstacle, m/s.
const BACK: f32 = 0.5;
/// The engine dies this long after the hit: any damage the game still adds to a dead engine
/// would set it on fire.
const WRECK_AFTER: f32 = 1.0;
/// The same once it has settled, so a driver can still back out.
const BACK_LATER: f32 = 4.0;
/// Fastest a crash may throw the car up, m/s.
const UP: f32 = 1.5;
const RAY_STEP: f32 = 0.12;

#[derive(Clone, Copy)]
pub struct Rules {
    pub depth: f32,
    pub reach: Reach,
    pub from_mph: f32,
    /// Speed lost in one hit that kills the engine.
    pub wreck_mph: Option<f32>,
}

struct Crash {
    way: Way,
    before: V3,
    base: Vec<V3>,
    hits: Vec<Hit>,
    lost: f32,
    age: f32,
    wrecked: bool,
    told: bool,
    drift: f32,
    /// The way it was going, in the world.
    ahead: V3,
    want: Vec<V3>,
}

impl Crash {
    /// Stopped by something solid, not just slowed by something that gave way.
    fn stopped(&self) -> bool {
        self.lost >= 0.6 * flat(self.before)
    }

    /// The speed the hit took. A stopped car lost all of it: part of the way it is only still
    /// moving because it folds.
    fn impact(&self) -> f32 {
        if self.stopped() && self.age > FOLD { flat(self.before) } else { self.lost }
    }
}

#[derive(Default)]
pub struct Fold {
    car: Option<Handle>,
    past: Vec<V3>,
    crash: Option<Crash>,
    known: Option<bool>,
    wreck_in: Option<f32>,
}

fn flat(v: V3) -> f32 {
    v[0].hypot(v[1])
}

/// The speed the car should have now, `age` seconds into the hit.
fn hold(crash: &Crash, now: V3, deep: f32) -> V3 {
    let came = flat(crash.before);
    let up = now[2].min(UP.max(crash.before[2]));
    if crash.hits.is_empty() || !crash.stopped() {
        let k = (came / flat(now).max(0.01)).min(1.0);
        return [now[0] * k, now[1] * k, up];
    }
    let ahead = crash.ahead;
    let side: V3 = [ahead[1], -ahead[0], 0.0];
    let press = if crash.age < FOLD { deep / FOLD * (1.0 - crash.age / FOLD) } else { 0.0 };
    let back = if crash.age < SETTLE { -BACK } else { -BACK_LATER };
    let along = dot(now, ahead).clamp(if crash.age < FOLD { press } else { back }, came);
    let across = dot(now, side).clamp(-0.3 * came, 0.3 * came);
    [ahead[0] * along + side[0] * across, ahead[1] * along + side[1] * across, up]
}

fn log(host: Host, msg: &str) {
    host.log(LogLevel::Info, &format!("[Realistic Damage] {msg}"));
}

fn look(game: &Game, car: Handle, pose: &Pose, way: Way, rest: &[V3]) -> Vec<Hit> {
    let (left, right) = Way::span(rest, way.across);
    let (_, front) = Way::span(rest, way.d);
    let (low, top) = Way::span(rest, [0.0, 0.0, 1.0]);
    let mut hits = Vec::new();
    for (part, high) in [(0.35, false), (0.55, false), (0.85, true)] {
        let z = low + (top - low) * part;
        let mut side = left;
        while side <= right + 0.01 {
            let p = |along: f32| -> V3 {
                let v: V3 = std::array::from_fn(|i| way.across[i] * side + way.d[i] * along);
                pose.world([v[0], v[1], z])
            };
            let from = p(0.0);
            if let Some(end) = game.ray(from, p(front + 1.2), car) {
                let far = (0..3).map(|i| (end[i] - from[i]).powi(2)).sum::<f32>().sqrt();
                if far > 0.2 {
                    hits.push(Hit { side, far, high });
                }
            }
            side += RAY_STEP;
        }
    }
    hits
}

fn start(game: &Game, car: Handle, cage: &Cage, pose: &Pose, before: V3, now: V3, held: Option<Vec<V3>>) -> Option<Crash> {
    let lost: V3 = std::array::from_fn(|i| before[i] - now[i]);
    // where the car was pushed from; early on it has hardly slowed, then its own way counts
    let l = if flat(pose.local(lost)) > 0.35 * flat(pose.local(before)) { lost } else { before };
    let l = pose.local(l);
    let way = Way::new(l[0], l[1])?;
    // the game lets go of a fold that is not held, so go on from the held one
    let base = held.or_else(|| game.points(cage.live, cage.rest.len()))?;
    let hits = look(game, car, pose, way, &cage.rest);
    let (a, b) = hits.iter().fold((9.0_f32, -9.0_f32), |(a, b), h| (a.min(h.side), b.max(h.side)));
    log(game.host,
        &format!(
            "hit: {:.0} mph before, way {:.2} {:.2}, {} of the rays hit, from {a:.2} to {b:.2} m, {} points",
            flat(before) * MPH, way.d[0], way.d[1], hits.len(), base.len()
        ),
    );
    let w: V3 = std::array::from_fn(|k| pose.axes[0][k] * way.d[0] + pose.axes[1][k] * way.d[1]);
    // level, so holding the car never lifts or tips it
    let ahead = Way::new(w[0], w[1])?.d;
    Some(Crash { way, before, base, hits, lost: 0.0, age: 0.0, wrecked: false, told: false, drift: 0.0, ahead, want: Vec::new() })
}

/// A car that was really stopped goes on into the obstacle as far as it folds, and stays
/// there. No car leaves a crash faster than it came: buried in a pole at 100 mph, the game
/// throws it across the block otherwise.
fn settle(game: &Game, car: Handle, crash: &Crash, now: V3, deep: f32) {
    let want = hold(crash, now, deep);
    if (0..3).any(|k| (want[k] - now[k]).abs() > 0.01) {
        game.set_velocity(car, want);
    }
}

impl Fold {
    /// Forget the car and any hit it is in.
    pub fn reset(&mut self) {
        *self = Self { known: self.known, ..Self::default() };
    }

    pub fn frame(&mut self, game: &Game, r: &Rules, dt: f32) {
        let s = self;
        let known = *s.known.get_or_insert_with(|| {
            let k = game.can_fold();
            if !k {
                log(game.host, "this game build is not 1.0.2.1: cars don't fold around what they hit");
            }
            k
        });
        let car = Some(game.vehicle_using(game.player())).filter(|h| known && *h != NONE);
        if car != s.car {
            s.car = car;
            s.past.clear();
            s.crash = None;
            s.wreck_in = None;
        }
        let Some(car) = car else { return };
        if let Some(left) = &mut s.wreck_in {
            *left -= dt;
            if *left <= 0.0 {
                s.wreck_in = None;
                if game.engine_health(car).is_none_or(|h| h > 0.0) {
                    game.kill_engine(car);
                }
            }
        }
        let Some(now) = game.velocity(car) else { return };
        let before = s.past.iter().copied().max_by(|a, b| flat(*a).total_cmp(&flat(*b))).unwrap_or(now);
        let slowed = flat(std::array::from_fn(|k| before[k] - now[k])) > 1.5;
        // the body is only looked up around a hit
        let cage = if slowed || s.crash.is_some() { game.cage(car) } else { None };
        if let Some(cage) = &cage
            && slowed
            // something else right behind the first thing counts as a new hit
            && s.crash.as_ref().is_none_or(|c| c.age > MEASURE && !c.stopped() && s.past.iter().map(|v| dot(*v, c.ahead)).fold(0.0, f32::max) - dot(now, c.ahead).max(0.0) > 3.0)
            && flat(before) * MPH >= r.from_mph
            && let Some(pose) = game.pose(car)
        {
            let held = s.crash.take().filter(|c| c.want.len() == cage.rest.len()).map(|c| {
                log(game.host, &format!("again after {:.2} s: lost {:.0} mph", c.age, c.lost * MPH));
                c.want
            });
            s.crash = start(game, car, cage, &pose, before, now, held);
            s.past.clear();
        }
        if s.past.len() >= PAST {
            s.past.remove(0);
        }
        s.past.push(now);
        let Some(crash) = &mut s.crash else { return };
        crash.age += dt;
        if crash.age <= MEASURE {
            let lost: V3 = std::array::from_fn(|k| crash.before[k] - now[k]);
            crash.lost = crash.lost.max(flat(lost).min(flat(crash.before)));
        }
        if !crash.wrecked && r.wreck_mph.is_some_and(|mph| crash.impact() * MPH >= mph) {
            crash.wrecked = true;
            s.wreck_in = Some(WRECK_AFTER);
            game.smash_window(car, 6);
            log(game.host, &format!("wrecked at {:.0} mph", crash.impact() * MPH));
        }
        let deep = depth(crash.impact(), r.depth, r.reach.most);
        settle(game, car, crash, now, deep);
        let Some(cage) = cage.filter(|g| g.rest.len() == crash.base.len()) else {
            if crash.age < CALM {
                return;
            }
            log(game.host,
                &format!("done after {:.2} s: lost {:.0} mph, game moved my points by up to {:.3} m", crash.age, crash.lost * MPH, crash.drift),
            );
            s.crash = None;
            return;
        };
        if crash.hits.is_empty() || deep <= 0.0 {
            return;
        }
        let part = (crash.age / FOLD).min(1.0);
        let moves = plan(&crash.base, &cage.rest, crash.way, &crash.hits, deep, r.reach);
        let want: Vec<V3> = crash.base.iter().zip(&moves).map(|(p, m)| std::array::from_fn(|k| p[k] + m[k] * part)).collect();
        if part >= 1.0 && !crash.told {
            crash.told = true;
            let n = moves.iter().filter(|m| dot(**m, **m) > 0.02 * 0.02).count();
            let far = moves.iter().map(|m| -dot(*m, crash.way.d)).fold(0.0, f32::max);
            log(game.host, &format!("folded {far:.2} m, {n} of {} points moved", moves.len()));
        }
        if part >= 1.0
            && let Some(live) = game.points(cage.live, want.len())
        {
            for (a, b) in live.iter().zip(&want) {
                let off = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                crash.drift = crash.drift.max(off);
            }
        }
        game.write_points(cage.live, &want);
        crash.want = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crash(before: V3, lost: f32, age: f32) -> Crash {
        Crash {
            way: Way::new(0.0, 1.0).unwrap(),
            before,
            base: Vec::new(),
            hits: vec![Hit { side: 0.0, far: 2.4, high: false }],
            lost,
            age,
            wrecked: false,
            told: false,
            drift: 0.0,
            ahead: [0.0, 1.0, 0.0],
            want: Vec::new(),
        }
    }

    #[test]
    fn a_stopped_car_is_not_thrown_out() {
        let v = hold(&crash([0.0, 49.0, 0.0], 40.0, 0.3), [30.0, -70.0, 20.0], 1.5);
        assert!(v[1] >= -BACK && v[0] <= 0.3 * 49.0 + 0.01 && v[2] <= UP);
    }

    #[test]
    fn a_car_that_only_grazed_something_keeps_its_own_speed() {
        let v = hold(&crash([0.0, 20.0, 0.0], 3.0, 0.3), [2.0, 17.0, 0.1], 0.1);
        assert!((v[0] - 2.0).abs() < 0.01 && (v[1] - 17.0).abs() < 0.01 && (v[2] - 0.1).abs() < 0.01);
    }

    #[test]
    fn it_can_back_out_later() {
        let v = hold(&crash([0.0, 20.0, 0.0], 20.0, 1.0), [0.0, -3.0, 0.0], 0.5);
        assert!((v[1] + 3.0).abs() < 0.01);
    }
}
