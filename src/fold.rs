//! Cars fold around what they hit. The game's cars are soft bodies already (see `body.rs`).
//! While a hit keeps one awake, this looks where the obstacle is and how wide, and pushes the
//! body's points back there. The game keeps and draws the result itself.

use pengvin_mod::LogLevel;

use crate::boat::Boat;
use crate::body::{Cage, Pose};
use crate::crush::{Hit, Reach, V3, Way, depth, dot, plan, rows, touched};
use crate::game::{Game, Handle, NONE};
use crate::loose::{Loose, Piece, loose};

pub const MPH: f32 = 2.236_94;
/// The speed before the hit is the highest of this many ticks.
const PAST: usize = 6;
/// Two hits that began this close in time and space are one crash between two cars, seconds and metres.
const TOGETHER: f32 = 0.3;
const TOUCHING: f32 = 8.0;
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
/// The game calls the player's own vehicle a mission's, and goes on for up to 0.2 s after they got out.
/// For this long nobody can tell whether it really is one.
const LEAVING: f32 = 0.5;
/// Slower hits take nothing off a car that does not fold, mph.
const SHED_FROM: f32 = 12.0;
/// Fastest a crash may throw the car up, m/s.
const UP: f32 = 1.5;
const RAY_STEP: f32 = 0.12;

/// What this file and `boat.rs` ask of the game, so the tests can stand in for it.
pub trait World {
    fn log(&self, msg: &str);
    /// The vehicle the player is in, or `NONE`.
    fn car(&self) -> Handle;
    fn exists(&self, h: Handle) -> bool;
    /// Whether a mission is using it.
    fn mission(&self, h: Handle) -> bool;
    fn can_fold(&self) -> bool;
    /// Whether it has bodywork that bends.
    fn bends(&self, h: Handle) -> bool;
    /// Where the part with this name is, in the world, if the car has it.
    fn bone(&self, h: Handle, name: u32) -> Option<V3>;
    fn velocity(&self, h: Handle) -> Option<V3>;
    fn set_velocity(&self, h: Handle, v: V3);
    fn pose(&self, h: Handle) -> Option<Pose>;
    fn cage(&self, h: Handle) -> Option<Cage>;
    fn points(&self, at: usize, count: usize) -> Option<Vec<V3>>;
    fn write_points(&self, at: usize, points: &[V3]) -> bool;
    fn ray(&self, from: V3, to: V3, car: Handle) -> Option<V3>;
    fn smash_window(&self, h: Handle, which: u64);
    /// Adds to a part's damage; 1 is all it can take.
    fn damage_part(&self, h: Handle, part: u32, share: f32);
    fn break_door(&self, h: Handle, door: u32);
    fn engine_health(&self, h: Handle) -> Option<f32>;
    fn add_engine_damage(&self, h: Handle, amount: f32);
    fn kill_engine(&self, h: Handle);
    fn in_boat(&self) -> bool;
    fn collided(&self, h: Handle) -> bool;
    fn body_damage(&self, h: Handle) -> Option<f32>;
    fn add_body_damage(&self, h: Handle, amount: f32);
    fn sinks_when_wrecked(&self, h: Handle);
}

impl World for Game {
    fn log(&self, msg: &str) {
        self.host.log(LogLevel::Info, &format!("[Realistic Damage] {msg}"));
    }
    fn car(&self) -> Handle {
        self.vehicle_using(self.player())
    }
    fn exists(&self, h: Handle) -> bool {
        Game::exists(self, h)
    }
    fn mission(&self, h: Handle) -> bool {
        Game::mission(self, h)
    }
    fn can_fold(&self) -> bool {
        Game::can_fold(self)
    }
    fn bends(&self, h: Handle) -> bool {
        Game::bends(self, h)
    }
    fn bone(&self, h: Handle, name: u32) -> Option<V3> {
        Game::bone(self, h, name)
    }
    fn velocity(&self, h: Handle) -> Option<V3> {
        Game::velocity(self, h)
    }
    fn set_velocity(&self, h: Handle, v: V3) {
        Game::set_velocity(self, h, v);
    }
    fn pose(&self, h: Handle) -> Option<Pose> {
        Game::pose(self, h)
    }
    fn cage(&self, h: Handle) -> Option<Cage> {
        Game::cage(self, h)
    }
    fn points(&self, at: usize, count: usize) -> Option<Vec<V3>> {
        Game::points(self, at, count)
    }
    fn write_points(&self, at: usize, points: &[V3]) -> bool {
        Game::write_points(self, at, points)
    }
    fn ray(&self, from: V3, to: V3, car: Handle) -> Option<V3> {
        Game::ray(self, from, to, car)
    }
    fn smash_window(&self, h: Handle, which: u64) {
        Game::smash_window(self, h, which);
    }
    fn damage_part(&self, h: Handle, part: u32, share: f32) {
        Game::damage_part(self, h, part, share);
    }
    fn break_door(&self, h: Handle, door: u32) {
        Game::break_door(self, h, door);
    }
    fn engine_health(&self, h: Handle) -> Option<f32> {
        Game::engine_health(self, h)
    }
    fn add_engine_damage(&self, h: Handle, amount: f32) {
        Game::add_engine_damage(self, h, amount);
    }
    fn kill_engine(&self, h: Handle) {
        Game::kill_engine(self, h);
    }
    fn in_boat(&self) -> bool {
        Game::in_boat(self)
    }
    fn collided(&self, h: Handle) -> bool {
        Game::collided(self, h)
    }
    fn body_damage(&self, h: Handle) -> Option<f32> {
        Game::body_damage(self, h)
    }
    fn add_body_damage(&self, h: Handle, amount: f32) {
        Game::add_body_damage(self, h, amount);
    }
    fn sinks_when_wrecked(&self, h: Handle) {
        Game::sinks_when_wrecked(self, h);
    }
}

#[derive(Clone, Copy)]
pub struct Folding {
    pub depth: f32,
    pub reach: Reach,
    pub from_mph: f32,
}

#[derive(Clone, Copy)]
pub struct Rules {
    pub fold: Option<Folding>,
    /// Speed lost in one hit that kills a car's engine.
    pub wreck_mph: Option<f32>,
    /// Speed lost in one hit that sinks a boat.
    pub boat_mph: Option<f32>,
    /// Bumpers, doors, bonnet and boot come off where the car is hit.
    pub parts: bool,
}

/// Which cars besides the player's may be changed.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Others {
    pub nearby: bool,
    pub mission: bool,
}

impl Others {
    /// Asked right before something is done to a car, not only when it is first seen: it can vanish
    /// or become part of a mission at any moment. `left`: the player got out only now, so what the game
    /// says about missions does not count yet.
    pub fn may_change<W: World>(self, game: &W, h: Handle, left: bool) -> bool {
        self.nearby && game.exists(h) && (self.mission || left || !game.mission(h))
    }
}

pub struct Sides {
    pub mine: Rules,
    pub others: Rules,
    pub who: Others,
}

impl Sides {
    fn of(&self, mine: bool) -> &Rules {
        if mine { &self.mine } else { &self.others }
    }
}

struct Crash {
    way: Way,
    before: V3,
    base: Vec<V3>,
    hits: Vec<Hit>,
    /// What this hit can still take off.
    loose: Vec<Loose>,
    lost: f32,
    /// Speed lost in the hits right before this one: a car that goes through one thing into the next is
    /// in a single crash.
    earlier: f32,
    age: f32,
    wrecked: bool,
    told: bool,
    /// Whether this hit folds the body; off once its data stops making sense.
    folds: bool,
    /// Pushed away by what hit it, instead of stopped.
    struck: bool,
    /// Tells this crash from the others; 0 until `pair` gives it one.
    number: u32,
    /// A car that was pushed away: the crash of the car that hit it, and how hard that one was hit.
    by: Option<u32>,
    shared: f32,
    /// The player was in it when it was hit. Its rules stay the same if they get out, so the dent
    /// does not change on the way.
    mine: bool,
    drift: f32,
    /// The way it was going, in the world.
    ahead: V3,
    want: Vec<V3>,
}

impl Crash {
    /// Stopped by something solid, not just slowed by something that gave way.
    fn stopped(&self) -> bool {
        !self.struck && self.lost >= 0.6 * flat(self.before)
    }

    /// The speed the fold is made for. A stopped car lost all of it: part of the way it is only still
    /// moving because it folds.
    fn impact(&self) -> f32 {
        if self.stopped() && self.age > FOLD { flat(self.before) } else { self.lost }
    }

    fn who(&self) -> &'static str {
        who(self.mine)
    }

    /// Takes off what the hit has become hard enough for. `more`: speed lost since the last time.
    fn shed<W: World>(&mut self, game: &W, car: Handle, more: f32) {
        let (who, lost) = (self.who(), self.lost * MPH);
        self.loose.retain(|l| {
            match l.piece {
                // slower hits add up, so each only counts for what it took
                Piece::Part(id) => {
                    game.damage_part(car, id, more * MPH / l.mph);
                    return true;
                }
                Piece::Door(number) if lost >= l.mph => game.break_door(car, number),
                Piece::Door(_) => return true,
            }
            game.log(&format!("{who}lost its {}", l.name));
            false
        });
    }
}

/// For the log: whose car it is.
fn who(mine: bool) -> &'static str {
    if mine { "" } else { "another car: " }
}

#[derive(Default)]
pub struct Fold {
    /// The player's vehicle and the cars around it. What a hit has begun belongs to its car: getting
    /// in or out neither ends it nor takes it along.
    cars: Vec<(Handle, Body)>,
    known: Option<bool>,
    /// How many crashes there were, which numbers them.
    crashes: u32,
}

/// One car's last speeds and the hit it is in.
#[derive(Default)]
struct Body {
    /// Nothing to watch it for: a motorbike, say, has no bodywork that bends. A boat the player sits in
    /// does not count.
    stiff: bool,
    past: Vec<V3>,
    crash: Option<Crash>,
    /// Seconds until the engine dies.
    wreck_in: Option<f32>,
    /// Seconds since the player got out.
    left: Option<f32>,
    /// Set once the player sat in it and it is a boat.
    boat: Option<Boat>,
}

/// Other cars that fold at the same time; looking for what a car hit takes some 90 rays.
const MOST_OTHERS: usize = 6;

pub fn flat(v: V3) -> f32 {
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

fn look<W: World>(game: &W, car: Handle, pose: &Pose, way: Way, rest: &[V3]) -> Vec<Hit> {
    let (left, right) = Way::span(rest, way.across);
    let (_, front) = Way::span(rest, way.d);
    let (low, top) = Way::span(rest, [0.0, 0.0, 1.0]);
    let mut hits = Vec::new();
    for (z, high) in rows(low, top) {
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

/// `base`: the body's points to fold from; none = this hit does not fold.
#[allow(clippy::too_many_arguments)]
fn start<W: World>(game: &W, car: Handle, cage: &Cage, pose: &Pose, before: V3, now: V3, base: Option<Vec<V3>>, r: &Rules, mine: bool) -> Option<Crash> {
    let lost: V3 = std::array::from_fn(|i| before[i] - now[i]);
    // where the car was pushed from; early on it has hardly slowed, then its own way counts
    let l = if flat(pose.local(lost)) > 0.35 * flat(pose.local(before)) { lost } else { before };
    let l = pose.local(l);
    let way = Way::new(l[0], l[1])?;
    let w: V3 = std::array::from_fn(|k| pose.axes[0][k] * way.d[0] + pose.axes[1][k] * way.d[1]);
    // level, so holding the car never lifts or tips it
    let ahead = Way::new(w[0], w[1])?.d;
    let folds = base.is_some();
    let struck = flat(now) > flat(before);
    let hits = if folds || r.parts { look(game, car, pose, way, &cage.rest) } else { Vec::new() };
    let bone = |name| game.bone(car, name).map(|at| pose.inside(at));
    let loose = if r.parts { loose(way, &touched(&cage.rest, way, &hits), bone) } else { Vec::new() };
    let base = base.unwrap_or_default();
    let (a, b) = hits.iter().fold((9.0_f32, -9.0_f32), |(a, b), h| (a.min(h.side), b.max(h.side)));
    game.log(&format!(
        "{}hit: {:.0} mph before, way {:.2} {:.2}, {} of the rays hit, from {a:.2} to {b:.2} m, {} points",
        who(mine), flat(before) * MPH, way.d[0], way.d[1], hits.len(), base.len()
    ));
    Some(Crash { way, before, base, hits, loose, lost: 0.0, earlier: 0.0, age: 0.0, wrecked: false, told: false, folds, struck, number: 0, by: None, shared: 0.0, mine, drift: 0.0, ahead, want: Vec::new() })
}

/// A car that was really stopped goes on into the obstacle as far as it folds, and stays
/// there. No car leaves a crash faster than it came: buried in a pole at 100 mph, the game
/// throws it across the block otherwise.
fn settle<W: World>(game: &W, car: Handle, crash: &Crash, now: V3, deep: f32) {
    let want = hold(crash, now, deep);
    if (0..3).any(|k| (want[k] - now[k]).abs() > 0.01) {
        game.set_velocity(car, want);
    }
}

impl Fold {
    /// Forget the cars and any hit they are in.
    pub fn reset(&mut self) {
        self.cars.clear();
    }

    /// `near`: the other cars, as of the last look around. `dt` is game time: while it stands still
    /// the hits wait too.
    pub fn frame<W: World>(&mut self, game: &W, r: &Sides, near: &[Handle], dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let known = *self.known.get_or_insert_with(|| {
            let k = game.can_fold();
            if !k {
                game.log("this game build is not 1.0.2.1: cars don't fold around what they hit");
            }
            k
        });
        let mine = game.car();
        self.cars.retain(|(h, b)| *h == mine || b.busy() || near.contains(h));
        for h in std::iter::once(&mine).chain(near) {
            if *h != NONE && !self.cars.iter().any(|(o, _)| o == h) {
                self.cars.push((*h, Body { stiff: !game.bends(*h), ..Body::default() }));
            }
        }
        let mut folding = self.cars.iter().filter(|(h, b)| *h != mine && b.crash.is_some()).count();
        for (h, body) in &mut self.cars {
            let (h, is_mine) = (*h, *h == mine);
            body.left = if is_mine { Some(0.0) } else { body.left.map(|t| t + dt).filter(|t| *t < LEAVING) };
            if !is_mine && body.busy() && !r.who.may_change(game, h, body.left.is_some()) {
                *body = Body::default();
            }
            // asked again and again: while the player is still climbing in, the answer is no
            if is_mine && body.boat.is_none() && game.in_boat() {
                *body = Body { boat: Some(Boat::default()), wreck_in: body.wreck_in, ..Body::default() };
            }
            let may = || is_mine || r.who.may_change(game, h, false);
            body.wreck(game, h, r, may, dt);
            if body.stiff {
                continue;
            }
            let Some(now) = game.velocity(h) else { continue };
            if let Some(boat) = &mut body.boat {
                match r.mine.boat_mph {
                    Some(mph) if is_mine || boat.busy() => {
                        if boat.frame(game, h, now, mph, is_mine, dt) {
                            body.wreck_in = Some(WRECK_AFTER);
                        }
                    }
                    _ => boat.rest(),
                }
                continue;
            }
            if known {
                let was = body.crash.is_some();
                let room = || was || may() && (is_mine || folding < MOST_OTHERS);
                body.step(game, h, now, r, is_mine, room, dt);
                folding += usize::from(!is_mine && !was && body.crash.is_some());
            }
        }
        self.pair(game);
    }

    /// Both cars of a crash are pressed by the same force, but the one that is pushed away changes its
    /// own speed much less: it is folded as hard as the one that hit it.
    fn pair<W: World>(&mut self, game: &W) {
        for crash in self.cars.iter_mut().filter_map(|(_, b)| b.crash.as_mut()).filter(|c| c.number == 0) {
            self.crashes += 1;
            crash.number = self.crashes;
        }
        // by crash and not by car: whatever the other car hits later is not this one's business
        let hitters: Vec<(u32, V3, f32, f32)> = self.cars.iter().filter_map(|(h, b)| {
            let c = b.crash.as_ref().filter(|c| !c.struck)?;
            Some((c.number, game.pose(*h)?.at, c.age, c.impact()))
        }).collect();
        for (h, body) in &mut self.cars {
            let Some(crash) = body.crash.as_mut().filter(|c| c.struck) else { continue };
            if crash.by.is_none() {
                let Some(pose) = game.pose(*h) else { continue };
                let gap = |at: &V3| (0..3).map(|k| (pose.at[k] - at[k]).powi(2)).sum::<f32>().sqrt();
                let near = hitters.iter().filter(|(_, at, age, _)| (crash.age - age).abs() < TOGETHER && gap(at) < TOUCHING);
                if let Some((number, _, _, hard)) = near.min_by(|a, b| gap(&a.1).total_cmp(&gap(&b.1))) {
                    crash.by = Some(*number);
                    game.log(&format!("{}folds as hard as the car that hit it ({:.0} mph so far, its own {:.0})", crash.who(), hard * MPH, crash.lost * MPH));
                }
            }
            if let Some((_, _, _, hard)) = hitters.iter().find(|x| Some(x.0) == crash.by) {
                crash.shared = crash.shared.max(*hard);
            }
        }
    }
}

impl Body {
    fn busy(&self) -> bool {
        self.crash.is_some() || self.wreck_in.is_some() || self.boat.as_ref().is_some_and(Boat::busy)
    }

    /// Kills the engine once its time is up and the car `may` be changed, unless wrecks were switched off
    /// meanwhile.
    fn wreck<W: World>(&mut self, game: &W, car: Handle, sides: &Sides, may: impl Fn() -> bool, dt: f32) {
        let Some(left) = self.wreck_in.map(|left| left - dt) else { return };
        let off = match (&self.boat, &self.crash) {
            (Some(_), _) => sides.mine.boat_mph.is_none(),
            (None, Some(crash)) => sides.of(crash.mine).wreck_mph.is_none(),
            (None, None) => false,
        };
        let due = left <= 0.0 && !off && may();
        self.wreck_in = (!due && !off).then_some(left);
        if due && game.engine_health(car).is_none_or(|h| h > 0.0) {
            game.kill_engine(car);
        }
    }

    /// `mine`: the player's car, which is also held in place. `room`: whether a new hit may start.
    #[allow(clippy::too_many_arguments)]
    fn step<W: World>(&mut self, game: &W, car: Handle, now: V3, sides: &Sides, mine: bool, room: impl Fn() -> bool, dt: f32) {
        let s = self;
        let r = sides.of(mine);
        let off = |v: &V3| flat(std::array::from_fn(|k| v[k] - now[k]));
        // a parked car that is rammed was slowest before the hit, not fastest
        let rank = |v: &V3| if mine { flat(*v) } else { off(v) };
        let before = s.past.iter().copied().max_by(|a, b| rank(a).total_cmp(&rank(b))).unwrap_or(now);
        let slowed = off(&before) > 1.5 && room();
        // two alike cars share a hit, so a rammed one only gets half the speed it was hit with
        let came = if mine { flat(before) } else { flat(before).max(2.0 * off(&before)) } * MPH;
        let folds = r.fold.is_some_and(|f| came >= f.from_mph);
        // what the player's car lost right before counts as the same crash
        let prior = s.crash.as_ref().filter(|c| mine && c.mine && c.age < CALM).map_or(0.0, |c| c.earlier + c.lost);
        // the body is only looked up around a hit; the game wakes it for nothing else
        let cage = if slowed || s.crash.is_some() { game.cage(car) } else { None };
        if let Some(cage) = &cage
            && slowed
            // something else right behind the first thing counts as a new hit
            && s.crash.as_ref().is_none_or(|c| c.age > MEASURE && !c.stopped() && s.past.iter().map(|v| dot(*v, c.ahead)).fold(0.0, f32::max) - dot(now, c.ahead).max(0.0) > 3.0)
            && (folds || r.wreck_mph.is_some_and(|mph| came + prior * MPH >= mph) || (r.parts && came >= SHED_FROM))
            && let Some(pose) = game.pose(car)
        {
            let last = s.crash.take();
            let wrecked = last.as_ref().is_some_and(|c| c.mine == mine && c.age < CALM && c.wrecked);
            let held = last.filter(|c| c.folds && c.want.len() == cage.rest.len()).map(|c| {
                game.log(&format!("again after {:.2} s: lost {:.0} mph", c.age, c.lost * MPH));
                c.want
            });
            // the game lets go of a fold that is not held, so go on from the held one
            let base = if folds { held.or_else(|| game.points(cage.live, cage.rest.len())) } else { None };
            s.crash = start(game, car, cage, &pose, before, now, base, r, mine);
            if let Some(c) = &mut s.crash {
                (c.earlier, c.wrecked) = (prior, wrecked);
            }
            s.past.clear();
        }
        if s.past.len() >= PAST {
            s.past.remove(0);
        }
        s.past.push(now);
        let Some(crash) = &mut s.crash else { return };
        let r = sides.of(crash.mine);
        crash.age += dt;
        if crash.age <= MEASURE {
            let lost: V3 = std::array::from_fn(|k| crash.before[k] - now[k]);
            let most = if crash.struck { f32::MAX } else { flat(crash.before) };
            let was = crash.lost;
            crash.lost = was.max(flat(lost).min(most));
            if crash.lost > was {
                crash.shed(game, car, crash.lost - was);
            }
            // what is measured here must not count again as the next hit
            s.past.clear();
            s.past.push(now);
        }
        // only what the hit really took counts here, not the fold's estimate
        if !crash.wrecked && r.wreck_mph.is_some_and(|mph| (crash.earlier + crash.lost) * MPH >= mph) {
            crash.wrecked = true;
            s.wreck_in = Some(WRECK_AFTER);
            game.smash_window(car, 6);
            game.log(&format!("{}wrecked: lost {:.0} mph", crash.who(), (crash.earlier + crash.lost) * MPH));
        }
        let fold = r.fold.filter(|_| crash.folds);
        let deep = fold.map_or(0.0, |f| depth(crash.impact().max(crash.shared), f.depth, f.reach.most));
        if fold.is_some() && crash.mine {
            settle(game, car, crash, now, deep);
        }
        let Some(cage) = cage.filter(|g| !crash.folds || g.rest.len() == crash.base.len()) else {
            if crash.age < CALM {
                return;
            }
            let engine = game.engine_health(car).unwrap_or(-0.01) * 100.0;
            game.log(&format!(
                "{}done after {:.2} s: lost {:.0} mph, game moved my points by up to {:.3} m, engine {engine:.0}%",
                crash.who(), crash.age, crash.lost * MPH, crash.drift
            ));
            s.crash = None;
            return;
        };
        let Some(fold) = fold else { return };
        if crash.hits.is_empty() || deep <= 0.0 {
            return;
        }
        // nothing is written over data that does not look like this body's points
        let Some(live) = game.points(cage.live, crash.base.len()) else {
            game.log("the body's points stopped making sense: this fold ends here");
            crash.folds = false;
            return;
        };
        let part = (crash.age / FOLD).min(1.0);
        let mut moves = plan(&crash.base, &cage.rest, crash.way, &crash.hits, deep, fold.reach);
        if let Some(give) = &cage.give {
            give.apply(&mut moves, &crash.base, &cage.rest, crash.way, fold.reach);
        }
        let want: Vec<V3> = crash.base.iter().zip(&moves).map(|(p, m)| std::array::from_fn(|k| p[k] + m[k] * part)).collect();
        if part >= 1.0 {
            if !crash.told {
                crash.told = true;
                let n = moves.iter().filter(|m| dot(**m, **m) > 0.02 * 0.02).count();
                let far = moves.iter().map(|m| -dot(*m, crash.way.d)).fold(0.0, f32::max);
                let own = if cage.give.is_some() { ", with its own stiffness" } else { "" };
                game.log(&format!("{}folded {far:.2} m, {n} of {} points moved{own}", crash.who(), moves.len()));
            }
            for (a, b) in live.iter().zip(&want) {
                let off = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt();
                crash.drift = crash.drift.max(off);
            }
        }
        if !game.write_points(cage.live, &want) {
            game.log("the body's points could not be written: this fold ends here");
            crash.folds = false;
            return;
        }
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
            loose: Vec::new(),
            lost,
            earlier: 0.0,
            age,
            wrecked: false,
            told: false,
            folds: true,
            struck: false,
            number: 0,
            by: None,
            shared: 0.0,
            mine: true,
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

    use crate::testing::{Stand, all};

    fn rules() -> Rules {
        Rules {
            fold: Some(Folding { depth: 1.0, reach: Reach { area: 1.0, most: 0.3 }, from_mph: 12.0 }),
            wreck_mph: Some(60.0),
            boat_mph: Some(50.0),
            parts: false,
        }
    }

    /// Drives straight at `from` mph, hits something that leaves `to` mph, and goes on for `ticks`.
    fn hit(fold: &mut Fold, g: &Stand, r: &Rules, from: f32, to: f32, ticks: u32) {
        g.go([0.0, from / MPH, 0.0]);
        for _ in 0..8 {
            fold.frame(g, &all(*r), &[], 1.0 / 60.0);
        }
        g.go([0.0, to / MPH, 0.0]);
        for _ in 0..ticks {
            fold.frame(g, &all(*r), &[], 1.0 / 60.0);
            // the obstacle holds whatever the fold presses in
            g.go([0.0, to / MPH, 0.0]);
        }
    }

    #[test]
    fn only_the_speed_really_lost_wrecks_the_engine() {
        for (from, to, wrecked) in [(65.0, 24.0, false), (65.0, 0.0, true), (59.0, 0.0, false), (100.0, 35.0, true)] {
            let (g, mut f) = (Stand::default(), Fold::default());
            hit(&mut f, &g, &rules(), from, to, 120);
            assert_eq!(g.killed.get() > 0, wrecked, "{from} to {to} mph");
            assert!(g.writes.get() > 0, "{from} to {to} mph folds the nose");
        }
    }

    #[test]
    fn hits_in_a_row_wreck_the_engine_together() {
        // through one thing into the next: 50 mph each time, which alone is too little
        let (g, mut f) = (Stand::default(), Fold::default());
        hit(&mut f, &g, &rules(), 130.0, 80.0, 20);
        assert_eq!(g.killed.get(), 0);
        hit(&mut f, &g, &rules(), 80.0, 30.0, 120);
        assert!(g.killed.get() > 0);
        // two separate crashes are not one
        let (g, mut f) = (Stand::default(), Fold::default());
        hit(&mut f, &g, &rules(), 130.0, 80.0, 200);
        hit(&mut f, &g, &rules(), 80.0, 30.0, 120);
        assert_eq!(g.killed.get(), 0);
    }

    #[test]
    fn a_slowdown_in_two_steps_counts_once() {
        // 45 mph in all, over while the first hit is still measured; at several frame rates
        for dt in [1.0 / 30.0, 0.02, 1.0 / 60.0, 1.0 / 120.0] {
            for hold in 1..30 {
                let (g, mut f) = (Stand::default(), Fold::default());
                for (mph, ticks) in [(100.0, 8), (80.0, hold), (55.0, 200)] {
                    g.go([0.0, mph / MPH, 0.0]);
                    for _ in 0..ticks {
                        f.frame(&g, &all(rules()), &[], dt);
                        g.go([0.0, mph / MPH, 0.0]);
                    }
                }
                assert_eq!(g.killed.get(), 0, "{hold} ticks of {dt} s between the steps");
            }
        }
    }

    #[test]
    fn hits_in_a_row_add_up_whatever_else_is_switched_on() {
        let plain = Rules { fold: None, parts: false, ..rules() };
        let late = Rules { fold: rules().fold.map(|f| Folding { from_mph: 70.0, ..f }), ..rules() };
        for (n, r) in [rules(), plain, late, Rules { parts: true, ..plain }].into_iter().enumerate() {
            let (g, mut f) = (Stand::default(), Fold::default());
            hit(&mut f, &g, &r, 80.0, 50.0, 20);
            assert_eq!(g.killed.get(), 0);
            hit(&mut f, &g, &r, 50.0, 15.0, 120);
            assert_eq!(g.killed.get(), 1, "rules {n}");
        }
    }

    #[test]
    fn only_the_players_hits_add_up() {
        let g = Stand::default();
        g.on_foot.set(true);
        let mut f = Fold::default();
        for (mph, ticks) in [(80.0, 8), (45.0, 20), (10.0, 120)] {
            g.go([0.0, mph / MPH, 0.0]);
            for _ in 0..ticks {
                f.frame(&g, &all(rules()), &[[2, 2]], 1.0 / 60.0);
            }
        }
        assert!(g.writes.get() > 0);
        assert_eq!(g.killed.get(), 0);
    }

    #[test]
    fn the_engine_dies_a_second_after_the_hit() {
        let (g, mut f) = (Stand::default(), Fold::default());
        hit(&mut f, &g, &rules(), 65.0, 0.0, 50);
        assert_eq!(g.killed.get(), 0);
        for _ in 0..20 {
            f.frame(&g, &all(rules()), &[], 1.0 / 60.0);
        }
        assert_eq!(g.killed.get(), 1);
    }

    #[test]
    fn unreadable_points_are_never_written_over() {
        // from the start, during the fold, and once it is finished
        for good in [0, 3, 30] {
            let (g, mut f) = (Stand::default(), Fold::default());
            hit(&mut f, &g, &rules(), 40.0, 0.0, good);
            let before = g.writes.get();
            g.garbage.set(true);
            for _ in 0..40 {
                f.frame(&g, &all(rules()), &[], 1.0 / 60.0);
            }
            assert_eq!(g.writes.get(), before, "after {good} good ticks");
            g.garbage.set(false);
            for _ in 0..20 {
                f.frame(&g, &all(rules()), &[], 1.0 / 60.0);
            }
            assert!(good == 0 || g.writes.get() == before, "an ended fold stays ended");
        }
    }

    #[test]
    fn a_paused_game_holds_the_hit_where_it_was() {
        let (g, mut f, mut clock, mut ms) = (Stand::default(), Fold::default(), crate::wear::Clock::default(), 1_000);
        let mut run = |ticks: u32, moves: bool| {
            for _ in 0..ticks {
                ms += if moves { 16 } else { 0 };
                f.frame(&g, &all(rules()), &[], clock.step(Some(ms)));
            }
            (g.writes.get(), g.pushed.get(), g.killed.get())
        };
        g.go([0.0, 65.0 / MPH, 0.0]);
        run(8, true);
        g.go([0.0; 3]);
        let hit = run(3, true);
        assert!(hit.0 > 0);
        assert_eq!(run(300, false), hit, "five seconds of pause");
        assert_eq!(run(30, true).2, 0, "half a second after the pause");
        assert_eq!(run(40, true).2, 1);
    }

    #[test]
    fn a_failed_write_ends_the_fold() {
        let (g, mut f) = (Stand::default(), Fold::default());
        g.locked.set(true);
        hit(&mut f, &g, &rules(), 40.0, 0.0, 60);
        assert_eq!(g.writes.get(), 1);
    }

    #[test]
    fn wrecking_and_folding_do_not_need_each_other() {
        let (g, mut f) = (Stand::default(), Fold::default());
        hit(&mut f, &g, &Rules { fold: None, ..rules() }, 65.0, 0.0, 120);
        assert_eq!((g.killed.get(), g.writes.get(), g.pushed.get()), (1, 0, 0));
        let (g, mut f) = (Stand::default(), Fold::default());
        hit(&mut f, &g, &Rules { wreck_mph: None, ..rules() }, 65.0, 0.0, 120);
        assert!(g.killed.get() == 0 && g.writes.get() > 0);
        // "Folds from" does not hold back a lower wreck speed
        let (g, mut f) = (Stand::default(), Fold::default());
        let late = Folding { from_mph: 60.0, ..rules().fold.unwrap() };
        hit(&mut f, &g, &Rules { fold: Some(late), wreck_mph: Some(30.0), ..rules() }, 40.0, 0.0, 120);
        assert_eq!((g.killed.get(), g.writes.get()), (1, 0));
    }

    /// Another car at `from` mph that goes on at `to` mph after a hit.
    fn other(g: &Stand, r: &Sides, from: f32, to: f32) {
        let mut f = Fold::default();
        g.on_foot.set(true);
        for (mph, ticks) in [(from, 10), (to, 120)] {
            g.go([0.0, mph / MPH, 0.0]);
            for _ in 0..ticks {
                f.frame(g, r, &[[2, 2]], 1.0 / 60.0);
            }
        }
    }

    #[test]
    fn other_cars_fold_and_keep_their_engine() {
        for (from, to) in [(40.0, 0.0), (0.0, -30.0), (0.0, 7.0)] {
            let g = Stand::default();
            other(&g, &all(rules()), from, to);
            assert!(g.writes.get() > 0, "{from} to {to} mph");
            assert_eq!((g.killed.get(), g.pushed.get()), (0, 0), "{from} to {to} mph");
        }
        let g = Stand::default();
        other(&g, &all(rules()), 70.0, 0.0);
        assert_eq!(g.killed.get(), 1, "a really hard hit still kills it");
        let g = Stand::default();
        other(&g, &Sides { who: Others::default(), ..all(rules()) }, 70.0, 0.0);
        assert_eq!((g.killed.get(), g.writes.get()), (0, 0), "switched off");
    }

    #[test]
    fn only_so_many_other_cars_fold_at_once() {
        let g = Stand::default();
        g.on_foot.set(true);
        let near: Vec<Handle> = (2..30).map(|i| [i, i]).collect();
        let mut f = Fold::default();
        for mph in [40.0, 40.0, 40.0, 0.0, 0.0] {
            g.go([0.0, mph / MPH, 0.0]);
            f.frame(&g, &all(rules()), &near, 1.0 / 60.0);
        }
        assert_eq!(f.cars.iter().filter(|(_, b)| b.crash.is_some()).count(), MOST_OTHERS);
    }

    #[test]
    fn a_car_stopped_by_a_script_is_left_alone() {
        let (g, mut f) = (Stand::default(), Fold::default());
        g.asleep.set(true);
        hit(&mut f, &g, &rules(), 80.0, 0.0, 120);
        assert_eq!((g.killed.get(), g.writes.get()), (0, 0));
    }

    #[test]
    fn the_car_that_is_rammed_folds_as_hard_as_the_one_that_hit_it() {
        let g = Stand::default();
        let body = |c: Crash| Body { crash: Some(c), ..Body::default() };
        let rammer = crash([0.0, 30.0, 0.0], 20.0, 0.1);
        let mut rammed = crash([0.0; 3], 9.0, 0.1);
        rammed.struck = true;
        let mut f = Fold { cars: vec![([1, 1], body(rammer)), ([2, 2], body(rammed))], ..Fold::default() };
        f.pair(&g);
        assert_eq!(f.cars[1].1.crash.as_ref().unwrap().shared, 20.0);
        assert_eq!(f.cars[0].1.crash.as_ref().unwrap().shared, 0.0, "the one that hit is left as it was");
        // what the other car hits next is its own crash, even while this one still folds
        f.cars[0].1 = body(crash([0.0, 30.0, 0.0], 29.0, 0.02));
        for _ in 0..3 {
            f.pair(&g);
        }
        assert_eq!(f.cars[1].1.crash.as_ref().unwrap().shared, 20.0);
        // a hit long after the other one is not the same crash
        let mut late = crash([0.0; 3], 9.0, 1.0);
        late.struck = true;
        f.cars[1].1 = body(late);
        f.pair(&g);
        assert_eq!(f.cars[1].1.crash.as_ref().unwrap().shared, 0.0);
    }
}
