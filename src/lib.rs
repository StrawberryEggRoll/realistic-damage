//! RealisticDamage for GTA VI 1.0.2.1: cars crumple and break like real ones.
//! Original (a VISE plugin) Copyright (c) 2026 LoronsoDev, MIT License (see LICENSE-MIT).
//!
//! This port runs from PengVIn's own script tick and calls natives through PengVIn. The first
//! port ran the original's endless loop as a VISE script (its own switched stack), and the game
//! crashed with it.
//!
//! Folding around obstacles (`fold.rs`, `body.rs`, `crush.rs`) is this port's own addition.
//!
//! The port is GPL-3.0-or-later (see LICENSE).

mod body;
mod crush;
mod fold;
mod game;
mod wear;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use fold::Fold;
use game::{Game, Handle, NONE};
use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input::{MOD_CTRL, MOD_SHIFT, VK_D};
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use wear::{Scale, engine_step};

const POLL: f32 = 0.5;
/// Every ~20 s, drop cars the game has removed. Cars that still exist are kept, however far: their
/// own stiffness is known only here.
const PRUNE_POLLS: u32 = 40;
const MAX_CARS: usize = 512;
/// Cars whose own stiffness is written to the log.
const LOG_CARS: u32 = 12;

#[derive(Clone, Copy, Default)]
struct Ids {
    enabled: ConfigId,
    mine: ConfigId,
    others: ConfigId,
    nearby: ConfigId,
    parts: ConfigId,
    wheels: ConfigId,
    mission: ConfigId,
    engine: ConfigId,
    below: ConfigId,
    minutes: ConfigId,
    idle: ConfigId,
    at100: ConfigId,
    gasp: ConfigId,
    fold: ConfigId,
    fold_depth: ConfigId,
    fold_area: ConfigId,
    fold_most: ConfigId,
    fold_from: ConfigId,
    wreck: ConfigId,
    wreck_mph: ConfigId,
}

#[derive(Clone, Copy)]
struct Rules {
    enabled: bool,
    mine: f32,
    others: f32,
    nearby: bool,
    parts: bool,
    wheels: bool,
    mission: bool,
    engine: bool,
    below: f32,
    minutes: f32,
    idle: f32,
    at100: f32,
    gasp: f32,
}

struct Car {
    h: Handle,
    scale: Option<Scale>,
    skip: bool,
    mine: bool,
    /// Where a failing engine's health should be by now.
    target: Option<f32>,
    /// Damage owed but not yet sent.
    pending: f32,
    gasp: Option<f32>,
    parts: bool,
    wheels: bool,
}

impl Car {
    fn new(h: Handle, skip: bool) -> Self {
        Self {
            h,
            scale: None,
            skip,
            mine: false,
            target: None,
            pending: 0.0,
            gasp: None,
            parts: false,
            wheels: false,
        }
    }
}

#[derive(Default)]
struct State {
    cars: Vec<Car>,
    poll: u32,
    since: f32,
    timer: Option<i32>,
    was_on: bool,
    nearby: bool,
    mission: bool,
    /// Which first-time log lines were written, so a crash shows how far the mod got.
    logged: u32,
    cars_logged: u32,
}

const LOG_READY: u32 = 1;
const LOG_MINE: u32 = 2;
const LOG_NEARBY: u32 = 4;
const LOG_OTHER: u32 = 8;
const LOG_ENGINE: u32 = 16;

struct RealisticDamage {
    host: Host,
    game: Game,
    ids: Mutex<Ids>,
    state: Mutex<State>,
    fold: Mutex<Fold>,
    toggle: AtomicBool,
    failed: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl RealisticDamage {
    fn log(&self, level: LogLevel, msg: &str) {
        self.host.log(level, &format!("[Realistic Damage] {msg}"));
    }

    fn once(&self, s: &mut State, bit: u32, msg: &str) {
        if s.logged & bit == 0 {
            s.logged |= bit;
            self.log(LogLevel::Info, msg);
        }
    }

    fn rules(&self) -> Rules {
        let i = *lock(&self.ids);
        let c = self.host.config();
        let f = |id, lo: f32, hi: f32| {
            let v = c.get_float(id) as f32;
            if v.is_finite() { v.clamp(lo, hi) } else { lo }
        };
        Rules {
            enabled: c.get_bool(i.enabled),
            mine: f(i.mine, 0.5, 20.0),
            others: f(i.others, 0.5, 20.0),
            nearby: c.get_bool(i.nearby),
            parts: c.get_bool(i.parts),
            wheels: c.get_bool(i.wheels),
            mission: c.get_bool(i.mission),
            engine: c.get_bool(i.engine),
            below: c.get_int(i.below).clamp(1, 99) as f32 / 100.0,
            minutes: f(i.minutes, 0.5, 60.0),
            idle: f(i.idle, 0.0, 10.0),
            at100: f(i.at100, 0.0, 10.0),
            gasp: f(i.gasp, 0.0, 120.0),
        }
    }

    /// The cars that are no longer to be changed get their own stiffness back.
    fn restore(&self, s: &mut State, which: impl Fn(&Car) -> bool) {
        for car in s.cars.extract_if(.., |c| which(c)) {
            if let Some(scale) = car.scale
                && self.game.exists(car.h)
            {
                self.game.set_stiffness(car.h, scale.own);
            }
        }
    }

    fn engine(&self, car: &mut Car, r: &Rules, write: f32, dt: f32) {
        let g = &self.game;
        let Some(health) = g.engine_health(car.h) else {
            return;
        };
        if !r.engine || health >= r.below || health <= 0.0 {
            // fine, repaired or dead
            car.target = None;
            car.pending = 0.0;
            car.gasp = None;
            return;
        }
        let mut target = match car.target {
            Some(t) if health >= t - 0.02 => t,
            _ => {
                // starts failing, or was hit again
                car.pending = 0.0;
                health
            }
        };
        let running = g.engine_running(car.h);
        if running {
            let speed = g.speed(car.h).unwrap_or(0.0);
            let next = engine_step(target, r.below, r.minutes, r.idle, r.at100, speed, dt);
            car.pending += target - next;
            target = next;
        }
        car.target = Some(target);
        // the last bit is kill_engine's
        let owed = car.pending.min(health - 0.01);
        if target <= 0.0 {
            if owed > 0.0 {
                g.add_engine_damage(car.h, owed);
            }
            car.pending = 0.0;
            let mut left = car.gasp.unwrap_or(r.gasp);
            if running {
                left -= dt;
            }
            car.gasp = Some(left);
            if left <= 0.0 {
                g.kill_engine(car.h);
            }
        } else if car.pending >= write {
            if owed > 0.0 {
                g.add_engine_damage(car.h, owed);
            }
            car.pending = 0.0;
        }
    }

    fn visit(&self, s: &mut State, h: Handle, mine: bool, r: &Rules, dt: f32) {
        let g = &self.game;
        if !g.exists(h) {
            return;
        }
        let at = match s.cars.iter().position(|c| c.h == h) {
            Some(at) => at,
            None => {
                if s.cars.len() >= MAX_CARS {
                    return;
                }
                let skip = !mine && !r.mission && g.mission(h);
                s.cars.push(Car::new(h, skip));
                s.cars.len() - 1
            }
        };
        let car = &mut s.cars[at];
        car.mine = mine;
        if mine {
            car.skip = false;
        }
        if car.skip {
            return;
        }
        let mult = if mine { r.mine } else { r.others };
        let now = g.stiffness(h);
        // a car that cannot be read yet is left for the next look, not guessed at
        if now.is_some() || !g.can_read_stiffness() {
            let scale = car.scale.get_or_insert_with(|| Scale::new(now.unwrap_or(1.0)));
            let first = scale.asked.is_none();
            if let Some(want) = scale.update(now, mult)
                && g.set_stiffness(h, want)
            {
                scale.set(want, g.stiffness(h));
                if first && s.cars_logged < LOG_CARS {
                    s.cars_logged += 1;
                    let (own, held) = (scale.own, scale.held);
                    let whose = if mine { "your car" } else { "another car" };
                    self.log(LogLevel::Info, &format!("{whose}: own stiffness {own:.3}, set {want:.3}, game holds {held:.3}"));
                }
            }
        }
        if r.parts && !car.parts {
            car.parts = g.parts_break(h);
        }
        if r.wheels && !car.wheels {
            car.wheels = g.wheels_break(h);
        }
        // the player's car is worn every frame so its gauge falls smoothly
        if !mine {
            self.engine(car, r, 0.005, dt);
        }
    }

    fn frame(&self, ready: bool) {
        let s = &mut *lock(&self.state);
        let toggled = self.toggle.swap(false, Ordering::AcqRel);
        if toggled {
            let id = lock(&self.ids).enabled;
            let on = !self.host.config().get_bool(id);
            self.host.config().set_bool(id, on);
            let msg = if on { "Realistic Damage on" } else { "Realistic Damage off" };
            self.host.toast(msg, 1_500);
            self.log(LogLevel::Info, if on { "switched on" } else { "switched off" });
        }
        if !ready {
            // cars gone by the time it is ready again are dropped at the next prune
            s.poll = 0;
            s.timer = None;
            return;
        }
        // game time, so nothing wears down while the game is paused
        let Some(now) = self.game.timer() else { return };
        let Some(before) = s.timer.replace(now) else {
            return;
        };
        let dt = (now.wrapping_sub(before) as f32 / 1000.0).clamp(0.0, 0.5);
        if dt <= 0.0 {
            return;
        }
        let r = self.rules();
        if !r.enabled {
            if s.was_on {
                self.restore(s, |_| true);
                s.was_on = false;
            }
            return;
        }
        s.was_on = true;
        if r.mission != s.mission {
            s.mission = r.mission;
            if r.mission {
                s.cars.retain(|c| !c.skip);
            } else {
                self.restore(s, |c| !c.mine && self.game.mission(c.h));
            }
        }
        if r.nearby != s.nearby {
            s.nearby = r.nearby;
            if !r.nearby {
                self.restore(s, |c| !c.mine);
            }
        }
        let g = &self.game;
        let ped = g.player();
        if !g.exists(ped) {
            return;
        }
        self.once(s, LOG_READY, "running (player found)");
        let mine = g.vehicle_using(ped);
        if mine != NONE
            && r.engine
            && let Some(at) = s.cars.iter().position(|c| c.h == mine && c.mine)
            && g.exists(mine)
        {
            self.once(s, LOG_ENGINE, "watching your car's engine");
            self.engine(&mut s.cars[at], &r, 0.0003, dt);
        }
        s.since += dt;
        if s.since < POLL {
            return;
        }
        let step = std::mem::take(&mut s.since);
        s.poll += 1;
        for car in &mut s.cars {
            car.mine = false;
        }
        if mine != NONE {
            self.once(s, LOG_MINE, "changing your car");
            self.visit(s, mine, true, &r, step);
        }
        if r.nearby {
            self.once(s, LOG_NEARBY, "looking up nearby cars");
            for h in g.nearby_vehicles(ped) {
                if h != mine {
                    self.once(s, LOG_OTHER, "changing nearby cars");
                    self.visit(s, h, false, &r, step);
                }
            }
        }
        if s.poll % PRUNE_POLLS == 1 {
            s.cars.retain(|c| g.exists(c.h));
        }
    }
}

impl RealisticDamage {
    fn fold_frame(&self, dt: f32, ready: bool) {
        let i = *lock(&self.ids);
        let c = self.host.config();
        let fold = &mut *lock(&self.fold);
        if !ready || !c.get_bool(i.enabled) || !c.get_bool(i.fold) {
            fold.reset();
            return;
        }
        let f = |id, lo: f64, hi: f64| c.get_float(id).clamp(lo, hi) as f32;
        let rules = fold::Rules {
            depth: f(i.fold_depth, 0.0, 3.0),
            reach: crush::Reach { area: f(i.fold_area, 0.5, 3.0), most: c.get_int(i.fold_most).clamp(10, 40) as f32 / 100.0 },
            from_mph: f(i.fold_from, 5.0, 60.0),
            wreck_mph: c.get_bool(i.wreck).then(|| f(i.wreck_mph, 10.0, 200.0)),
        };
        fold.frame(&self.game, &rules, dt);
    }
}

impl NativeMod for RealisticDamage {
    fn init(host: Host) -> Result<Self, String> {
        Ok(Self {
            host,
            game: Game::new(host),
            ids: Mutex::default(),
            state: Mutex::default(),
            fold: Mutex::default(),
            toggle: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let c = host.config();
        let need = |id: Option<ConfigId>, key: &str| id.ok_or_else(|| format!("failed to register '{key}'"));
        let flag = |key: &str, label: &str, help: &str, on: bool| {
            need(c.register_bool(key, label, help, on, None, 0), key)
        };
        let num = |key: &str, label: &str, help: &str, v: f64, lo: f64, hi: f64, step: f64| {
            need(c.register_float(key, label, help, v, lo, hi, step, None, 0), key)
        };
        *lock(&self.ids) = Ids {
            enabled: flag("enabled", "Enabled", "Switch the damage changes on or off.", true)?,
            mine: num("your_car", "Your car deformation (x)", "1 = base game, below 1 = stiffer.", 2.0, 0.5, 20.0, 0.25)?,
            fold: flag("fold", "Your car folds around what it hits", "A pole leaves a deep notch, a wall flattens the whole front.", true)?,
            fold_depth: num("fold_depth", "Fold depth (x)", "1 = about 0.9 m at 60 mph.", 1.0, 0.0, 3.0, 0.1)?,
            fold_area: num("fold_area", "Fold area (x)", "How much of the body one hit bends. Higher = more of the car.", 1.0, 0.5, 3.0, 0.25)?,
            fold_most: need(
                c.register_int("fold_most", "Deepest fold (% of the car)", "However hard the hit, it stops here.", 30, 10, 40, 5, None, 0),
                "fold_most",
            )?,
            fold_from: num("fold_from", "Folds from (mph)", "Slower hits stay as the game does them.", 12.0, 5.0, 60.0, 1.0)?,
            wreck: flag("wreck", "Hard hits wreck your car", "The engine dies right away.", true)?,
            wreck_mph: num("wreck_mph", "Wreck speed (mph)", "Speed lost in one hit that kills the engine.", 60.0, 10.0, 200.0, 5.0)?,
            nearby: flag("nearby", "Change other cars too", "Off: only the car you are in is changed.", true)?,
            others: num("other_cars", "Other cars deformation (x)", "1 = base game, below 1 = stiffer.", 3.0, 0.5, 20.0, 0.25)?,
            parts: flag("parts", "Parts break off", "Bumpers, doors and bonnets can come off.", true)?,
            wheels: flag("wheels", "Wheels can break", "Wheels can bend and break off on heavy hits.", true)?,
            mission: flag("mission", "Mission cars too", "Also change cars that belong to a mission. The car you drive is always included.", false)?,
            engine: flag("engine", "Damaged engines keep failing", "A badly damaged engine wears down while it runs until it dies.", true)?,
            below: need(
                c.register_int("engine_below", "Starts failing below (%)", "The game warns at 70%.", 70, 1, 99, 1, None, 0),
                "engine_below",
            )?,
            minutes: num("engine_minutes", "Dies after (minutes)", "Minutes of driving at wear x1 from the threshold until it dies.", 7.0, 0.5, 60.0, 0.5)?,
            idle: num("wear_idle", "Wear when idling (x)", "How fast it wears standing still.", 0.2, 0.0, 10.0, 0.1)?,
            at100: num("wear_100", "Extra wear at 62 mph (x)", "Added at 62 mph, the faster the more.", 0.2, 0.0, 10.0, 0.1)?,
            gasp: num("last_gasp", "Last gasp (seconds)", "How long it hangs on at the bottom before it dies.", 15.0, 0.0, 120.0, 1.0)?,
        };
        host.actions()
            .action("toggle", "Toggle Realistic Damage")
            .description("Switches the damage changes on or off.")
            .default_key(KeyChord::new(VK_D, MOD_CTRL | MOD_SHIFT))
            .consume(false)
            .on_trigger(on_toggle, std::ptr::from_ref(self) as usize)
            .ok_or_else(|| "failed to register 'toggle'".to_owned())?;
        for name in self.game.missing() {
            self.log(LogLevel::Warn, &format!("this game build has no {name}; that part does nothing"));
        }
        Ok(())
    }

    fn tick(&self, _frame: u32, dt: f64, player_ready: bool) {
        if self.failed.load(Ordering::Acquire) {
            return;
        }
        if catch_unwind(AssertUnwindSafe(|| {
            self.frame(player_ready);
            self.fold_frame((dt as f32).clamp(0.0, 0.1), player_ready);
        })).is_err() {
            self.failed.store(true, Ordering::Release);
            self.log(LogLevel::Error, "stopped after an internal error");
        }
    }
}

unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    if user != 0 {
        // SAFETY: `user` is the mod's stable address, valid until shutdown completes.
        let m = unsafe { &*(user as *const RealisticDamage) };
        m.toggle.store(true, Ordering::Release);
    }
}

declare_mod!(RealisticDamage);
