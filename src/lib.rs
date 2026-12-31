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

mod boat;
mod body;
mod crush;
mod fold;
mod game;
mod menu;
mod page;
mod settings;
#[cfg(test)]
mod testing;
mod wear;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use fold::{Fold, Folding};
use game::{Game, Handle, NONE};
use page::{Nav, Page};
use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input::{self as inp, MOD_CTRL, MOD_SHIFT, VK_D};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use settings::*;
use wear::{Clock, Scale, engine_send, engine_step};

const POLL: f32 = 0.5;
/// Every ~20 s, drop cars the game has removed. Cars that still exist are kept, however far: their
/// own stiffness is known only here.
const PRUNE_POLLS: u32 = 40;
const MAX_CARS: usize = 512;
/// Cars whose own stiffness is written to the log.
const LOG_CARS: u32 = 12;

/// The title build this address belongs to.
const BUILD: u32 = 1_794_606_036;
/// The title's pause state: 0 = running, 1 = pause menu or phone.
const PAUSED: usize = 0x0744_6278;

/// How a failing engine wears down.
#[derive(Clone, Copy)]
struct Wear {
    below: f32,
    minutes: f32,
    idle: f32,
    at100: f32,
    gasp: f32,
}

/// What one group of cars gets.
#[derive(Clone, Copy)]
struct Group {
    mult: f32,
    parts: bool,
    wheels: bool,
    wear: Option<Wear>,
}

#[derive(Clone, Copy)]
struct Rules {
    enabled: bool,
    nearby: bool,
    mission: bool,
    mine: Group,
    others: Group,
}

impl Rules {
    fn new(s: &Settings) -> Self {
        let group = |mult, parts, wheels, engine, below, minutes| Group {
            mult: s.get(mult),
            parts: s.on(parts),
            wheels: s.on(wheels),
            wear: s.on(engine).then(|| Wear {
                below: s.get(below) / 100.0,
                minutes: s.get(minutes),
                idle: s.get(IDLE),
                at100: s.get(AT100),
                gasp: s.get(GASP),
            }),
        };
        Self {
            enabled: s.on(ENABLED),
            nearby: s.on(NEARBY),
            mission: s.on(MISSION),
            mine: group(MINE, PARTS, WHEELS, ENGINE, BELOW, MINUTES),
            others: group(OTHERS, NPC_PARTS, NPC_WHEELS, NPC_ENGINE, NPC_BELOW, NPC_MINUTES),
        }
    }
}

fn fold_rules(s: &Settings, fold: [usize; 5], wreck: [usize; 2]) -> fold::Rules {
    let [on, depth, area, most, from] = fold;
    fold::Rules {
        fold: s.on(on).then(|| Folding {
            depth: s.get(depth),
            reach: crush::Reach { area: s.get(area), most: s.get(most) / 100.0 },
            from_mph: s.get(from),
        }),
        wreck_mph: s.on(wreck[0]).then(|| s.get(wreck[1])),
        boat_mph: s.on(BOATS).then(|| s.get(BOAT_MPH)),
    }
}

struct Car {
    h: Handle,
    scale: Option<Scale>,
    skip: bool,
    mine: bool,
    /// Where a failing engine's health should be by now.
    target: Option<f32>,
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
            gasp: None,
            parts: false,
            wheels: false,
        }
    }
}

#[derive(Default)]
struct State {
    cars: Vec<Car>,
    /// The other cars that may be changed, as of the last look around.
    near: Vec<Handle>,
    /// Stiffnesses set so far, each with the car's own.
    ours: Vec<(f32, f32)>,
    poll: u32,
    since: f32,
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
    settings: Mutex<Settings>,
    /// The settings that are on PengVIn's page, by the id it gave them.
    shown: Mutex<Vec<(ConfigId, usize)>>,
    /// All ids on that page, buttons included, so it can be recognised.
    ids: Mutex<Vec<ConfigId>>,
    /// PengVIn's page has all settings this time: chosen, or this build has no window for them.
    compatible: OnceLock<bool>,
    page: Mutex<Page>,
    /// The player closed the window while still on the mod's page.
    dismissed: AtomicBool,
    state: Mutex<State>,
    fold: Mutex<Fold>,
    clock: Mutex<Clock>,
    toggle: AtomicBool,
    failed: AtomicBool,
}

/// The cars that may no longer be changed, now that the player is in `mine`. Looks at every car when
/// a setting changed, otherwise only at one the player has just left.
fn excluded(cars: &mut [Car], mine: Handle, changed: bool, nearby: bool, mission: bool, is_mission: impl Fn(Handle) -> bool) -> Vec<Handle> {
    let mut out = Vec::new();
    for car in cars {
        let left = car.mine && car.h != mine;
        car.mine = car.h == mine;
        if car.mine {
            car.skip = false;
        } else if (left || changed) && (!nearby || (!mission && is_mission(car.h))) {
            out.push(car.h);
        }
    }
    out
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

    fn set(&self) -> Settings {
        *lock(&self.settings)
    }

    fn edit(&self, edit: impl FnOnce(&mut Settings)) {
        let old = self.set();
        let mut new = old;
        edit(&mut new);
        if new == old {
            return;
        }
        *lock(&self.settings) = new;
        if new.on(MENU) != old.on(MENU) {
            self.host.toast("Settings menu changes the next time the game starts.", 6_000);
        }
        for i in (0..FIELDS.len()).filter(|i| new.get(*i) != old.get(*i)) {
            self.show_in_config(i);
        }
        if let Err(why) = new.save(Path::new(self.host.data_dir())) {
            self.log(LogLevel::Warn, &format!("can't save the settings: {why}"));
        }
    }

    /// Puts a setting on PengVIn's own page and notes its id.
    fn register_field(&self, i: usize) -> Result<(), String> {
        let user = std::ptr::from_ref(self) as usize;
        let c = self.host.config();
        let now = self.set().get(i);
        let Field { key, label, help, .. } = FIELDS[i];
        let wide = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
        let id = match FIELDS[i].kind {
            Kind::Bool => c.register_bool(key, label, help, now != 0.0, Some(on_bool), user),
            Kind::Choice(names) => c.register_choice(key, label, help, names, now as u32, Some(on_choice), user),
            Kind::Num(lo, hi, step, "%") => {
                c.register_int(key, label, help, now as i64, lo as i64, hi as i64, step as i64, Some(on_int), user)
            }
            Kind::Num(lo, hi, step, unit) => {
                let label = format!("{label} ({})", unit.trim());
                c.register_float(key, &label, help, wide(now), wide(lo), wide(hi), wide(step), Some(on_float), user)
            }
        };
        let id = id.ok_or_else(|| format!("failed to register '{key}'"))?;
        lock(&self.shown).push((id, i));
        lock(&self.ids).push(id);
        Ok(())
    }

    /// Makes PengVIn's page say what the setting is now, if it's on there.
    fn show_in_config(&self, i: usize) {
        let Some(id) = lock(&self.shown).iter().find(|(_, f)| *f == i).map(|(id, _)| *id) else { return };
        let now = self.set().get(i);
        let c = self.host.config();
        match FIELDS[i].kind {
            Kind::Bool if c.get_bool(id) != (now != 0.0) => _ = c.set_bool(id, now != 0.0),
            Kind::Choice(_) if c.get_choice(id) != now as u32 => _ = c.set_choice(id, now as u32),
            Kind::Num(.., "%") if c.get_int(id) != now as i64 => _ = c.set_int(id, now as i64),
            Kind::Num(.., unit) if unit != "%" && (c.get_float(id) as f32 - now).abs() > 1e-4 => {
                _ = c.set_float(id, f64::from(now));
            }
            _ => {}
        }
    }

    /// PengVIn's page changed a setting.
    fn config_changed(&self, id: ConfigId, value: f32) {
        let i = lock(&self.shown).iter().find(|(o, _)| *o == id).map(|(_, i)| *i);
        if let Some(i) = i {
            self.edit(|s| s.put(i, value));
        }
    }

    /// Whether PengVIn is showing this mod's settings page.
    fn on_our_page(&self) -> bool {
        let mut state = [0u8; 1];
        let base = self.host.title_base();
        base != 0
            && self.host.title_timestamp() == BUILD
            && self.host.memory().read(base + PAUSED, &mut state)
            && state[0] == 1
            && menu::settings_page_open(&self.host, &lock(&self.ids))
    }

    fn open_page(&self) {
        self.dismissed.store(false, Ordering::Relaxed);
        lock(&self.page).show();
        self.host.input().focus(true);
    }

    fn close_page(&self) {
        let mut page = lock(&self.page);
        if page.open {
            page.hide();
            self.host.input().focus(false);
        }
    }

    fn page_input(&self) {
        if self.compatible.get() != Some(&false) {
            return;
        }
        if !self.on_our_page() {
            self.dismissed.store(false, Ordering::Relaxed);
            self.close_page();
            return;
        }
        if !lock(&self.page).open {
            if self.dismissed.load(Ordering::Relaxed) {
                return;
            }
            self.open_page();
        }
        let input = self.host.input();
        input.block_title(inp::BLOCK_KEYBOARD | inp::BLOCK_ALL_PAD | inp::BLOCK_MOUSE);
        let pads: Vec<inp::Pad> = (0..4).filter_map(|slot| input.pad_state(slot)).collect();
        let held = input.is_key_down(inp::VK_DELETE)
            || input.is_key_down(inp::VK_Y)
            || pads.iter().any(|pad| pad.buttons & inp::PAD_Y != 0);
        self.with_page(|page, s| match page.pad(&pads, s) {
            Nav::Stay => page.restore_hold(held),
            nav => nav,
        });
    }

    fn with_page(&self, f: impl FnOnce(&mut Page, &mut Settings) -> Nav) {
        let mut s = self.set();
        let nav = f(&mut lock(&self.page), &mut s);
        match nav {
            Nav::Stay => self.edit(|now| *now = s),
            Nav::Close => {
                self.dismissed.store(true, Ordering::Relaxed);
                self.close_page();
            }
            Nav::Restore => {
                self.edit(|now| *now = Settings::default());
                self.host.toast("Realistic Damage settings are back to the defaults.", 6_000);
            }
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

    fn engine(&self, car: &mut Car, wear: Option<Wear>, write: f32, dt: f32) {
        let g = &self.game;
        let Some(health) = g.engine_health(car.h) else {
            return;
        };
        let Some(r) = wear.filter(|r| health < r.below && health > 0.0) else {
            // fine, repaired or dead
            car.target = None;
            car.gasp = None;
            return;
        };
        let mut target = match car.target {
            Some(t) if health >= t - 0.02 => t,
            // starts failing, or was hit again
            _ => health,
        };
        let running = g.engine_running(car.h);
        if running {
            let speed = g.speed(car.h).unwrap_or(0.0);
            target = engine_step(target, r.below, r.minutes, r.idle, r.at100, speed, dt);
        }
        car.target = Some(target);
        if health - target > write {
            let send = engine_send(health, target);
            if send > 0.0 {
                g.add_engine_damage(car.h, send);
            }
        }
        if target <= 0.0 {
            let mut left = car.gasp.unwrap_or(r.gasp);
            if running {
                left -= dt;
            }
            car.gasp = Some(left);
            if left <= 0.0 {
                g.kill_engine(car.h);
            }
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
        let of = if mine { r.mine } else { r.others };
        let now = g.stiffness(h);
        // a car that cannot be read yet is left for the next look, not guessed at
        if now.is_some() || !g.can_read_stiffness() {
            let scale = car.scale.get_or_insert_with(|| Scale::first(now.unwrap_or(1.0), &s.ours));
            let first = scale.asked.is_none();
            if let Some(want) = scale.update(now, of.mult)
                && g.set_stiffness(h, want)
            {
                scale.set(want, g.stiffness(h));
                scale.remember(&mut s.ours);
                if first && s.cars_logged < LOG_CARS {
                    s.cars_logged += 1;
                    let (own, held) = (scale.own, scale.held);
                    let whose = if mine { "your car" } else { "another car" };
                    self.log(LogLevel::Info, &format!("{whose}: own stiffness {own:.3}, set {want:.3}, game holds {held:.3}"));
                }
            }
        }
        if of.parts && !car.parts {
            car.parts = g.parts_break(h);
        }
        if of.wheels && !car.wheels {
            car.wheels = g.wheels_break(h);
        }
        // the player's car is worn every frame so its gauge falls smoothly
        if !mine {
            self.engine(car, of.wear, 0.005, dt);
        }
    }

    /// `dt`: seconds of game time, 0 while the game is paused.
    fn frame(&self, dt: f32, ready: bool) {
        let s = &mut *lock(&self.state);
        let toggled = self.toggle.swap(false, Ordering::AcqRel);
        if toggled {
            self.edit(|s| s.nudge(ENABLED, 1.0));
            let on = self.set().on(ENABLED);
            let msg = if on { "Realistic Damage on" } else { "Realistic Damage off" };
            self.host.toast(msg, 1_500);
            self.log(LogLevel::Info, if on { "switched on" } else { "switched off" });
        }
        if !ready {
            // cars gone by the time it is ready again are dropped at the next prune
            s.poll = 0;
            return;
        }
        if dt <= 0.0 {
            return;
        }
        let r = Rules::new(&self.set());
        if !r.enabled {
            if s.was_on {
                self.restore(s, |_| true);
                s.was_on = false;
            }
            return;
        }
        s.was_on = true;
        let g = &self.game;
        let ped = g.player();
        if !g.exists(ped) {
            return;
        }
        self.once(s, LOG_READY, "running (player found)");
        let mine = g.vehicle_using(ped);
        let changed = (r.nearby, r.mission) != (s.nearby, s.mission);
        if r.mission && !s.mission {
            s.cars.retain(|c| !c.skip);
        }
        (s.nearby, s.mission) = (r.nearby, r.mission);
        let out = excluded(&mut s.cars, mine, changed, r.nearby, r.mission, |h| g.mission(h));
        if !out.is_empty() {
            self.restore(s, |c| out.contains(&c.h));
            s.near.retain(|h| !out.contains(h));
        }
        if mine != NONE
            && let Some(at) = s.cars.iter().position(|c| c.h == mine && c.mine)
            && g.exists(mine)
        {
            self.once(s, LOG_ENGINE, "watching your car's engine");
            self.engine(&mut s.cars[at], r.mine.wear, 0.0003, dt);
        }
        s.since += dt;
        if s.since < POLL {
            return;
        }
        let step = std::mem::take(&mut s.since);
        s.poll += 1;
        if mine != NONE {
            self.once(s, LOG_MINE, "changing your car");
            self.visit(s, mine, true, &r, step);
        }
        s.near.clear();
        if r.nearby {
            self.once(s, LOG_NEARBY, "looking up nearby cars");
            for h in g.nearby_vehicles(ped) {
                if h != mine {
                    self.once(s, LOG_OTHER, "changing nearby cars");
                    self.visit(s, h, false, &r, step);
                    if s.cars.iter().any(|c| c.h == h && !c.skip) {
                        s.near.push(h);
                    }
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
        let s = self.set();
        let fold = &mut *lock(&self.fold);
        if !ready || !s.on(ENABLED) {
            fold.reset();
            return;
        }
        let rules = fold_rules(&s, [FOLD, DEPTH, AREA, MOST, FROM], [WRECK, WRECK_MPH]);
        fold.frame(&self.game, &rules, dt);
        let near = lock(&self.state).near.clone();
        let rules = fold_rules(&s, [NPC_FOLD, NPC_DEPTH, NPC_AREA, NPC_MOST, NPC_FROM], [NPC_WRECK, NPC_WRECK_MPH]);
        fold.others(&self.game, &near, s.on(NEARBY).then_some(&rules), dt);
    }
}

impl NativeMod for RealisticDamage {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        Ok(Self {
            host,
            game: Game::new(host),
            settings: Mutex::new(Settings::load(Path::new(host.data_dir()))),
            shown: Mutex::default(),
            ids: Mutex::default(),
            compatible: OnceLock::new(),
            page: Mutex::default(),
            dismissed: AtomicBool::new(false),
            state: Mutex::default(),
            fold: Mutex::default(),
            clock: Mutex::default(),
            toggle: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        // these two are PengVIn's to remember; the rest is in our own file
        for i in [ENABLED, MENU] {
            self.register_field(i)?;
            let id = lock(&self.ids)[i];
            let c = host.config();
            let kept = if i == ENABLED { f32::from(u8::from(c.get_bool(id))) } else { c.get_choice(id) as f32 };
            lock(&self.settings).put(i, kept);
        }
        let window = menu::available();
        if !window {
            self.log(LogLevel::Warn, "this PengVIn build's settings page isn't known: all settings are on that page itself");
        }
        if *self.compatible.get_or_init(|| self.set().on(MENU) || !window) {
            for i in MENU + 1..FIELDS.len() {
                self.register_field(i)?;
                self.show_in_config(i);
            }
        } else {
            let help = "Opens the settings. Up and down move, left and right change a value, Enter or A turns a switch. Hold Y or Delete for the defaults. Esc or B closes.";
            let user = std::ptr::from_ref(self) as usize;
            let id = host.config().register_button("settings", "Settings", help, on_settings, user);
            lock(&self.ids).push(id.ok_or("failed to register 'settings'")?);
        }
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

    fn tick(&self, _frame: u32, _dt: f64, player_ready: bool) {
        if self.failed.load(Ordering::Acquire) {
            return;
        }
        if catch_unwind(AssertUnwindSafe(|| {
            self.page_input();
            // game time for everything, so nothing goes on while the game is paused
            let now = if player_ready { self.game.timer() } else { None };
            let dt = lock(&self.clock).step(now);
            self.frame(dt, player_ready);
            self.fold_frame(dt.min(0.1), player_ready);
        })).is_err() {
            self.failed.store(true, Ordering::Release);
            self.close_page();
            self.log(LogLevel::Error, "stopped after an internal error");
        }
    }

    fn overlay(&self, surface: &Overlay) {
        lock(&self.page).draw(surface, &self.set());
    }

    fn on_key(&self, vk: u8, down: bool, _repeats: u16, _modifiers: u8) -> bool {
        let open = lock(&self.page).open;
        if open && down {
            self.with_page(|page, s| page.key(vk, s));
        }
        open
    }

    fn on_gamepad(&self, _slot: u32, _connected: bool, pad: &mut inp::Pad) -> u32 {
        if lock(&self.page).open {
            pad.buttons = 0;
            (pad.left_x, pad.left_y, pad.right_x, pad.right_y) = (0.0, 0.0, 0.0, 0.0);
        }
        0
    }

    fn on_mouse(&self, _buttons: u8, _dx: i32, _dy: i32, _wheel: i32) -> bool {
        lock(&self.page).open
    }
}

fn with(user: usize, f: impl FnOnce(&RealisticDamage)) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if user != 0 {
            // SAFETY: `user` is the mod's stable address, valid until shutdown completes.
            f(unsafe { &*(user as *const RealisticDamage) });
        }
    }));
}
unsafe extern "C" fn on_bool(user: usize, id: ConfigId, value: bool) {
    with(user, |m| m.config_changed(id, f32::from(u8::from(value))));
}
unsafe extern "C" fn on_choice(user: usize, id: ConfigId, index: u32) {
    with(user, |m| m.config_changed(id, index as f32));
}
unsafe extern "C" fn on_int(user: usize, id: ConfigId, value: i64) {
    with(user, |m| m.config_changed(id, value as f32));
}
unsafe extern "C" fn on_float(user: usize, id: ConfigId, value: f64) {
    with(user, |m| m.config_changed(id, value as f32));
}
unsafe extern "C" fn on_settings(user: usize, _id: ConfigId) {
    with(user, RealisticDamage::open_page);
}

unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    if user != 0 {
        // SAFETY: `user` is the mod's stable address, valid until shutdown completes.
        let m = unsafe { &*(user as *const RealisticDamage) };
        m.toggle.store(true, Ordering::Release);
    }
}

declare_mod!(RealisticDamage);

#[cfg(test)]
mod tests {
    use super::*;

    const MINE: Handle = [1, 1];
    const OTHER: Handle = [2, 2];

    fn cars() -> Vec<Car> {
        let mut v = vec![Car::new(MINE, false), Car::new(OTHER, false)];
        v[0].mine = true;
        v
    }

    #[test]
    fn a_car_just_left_is_given_back_when_only_the_players_car_counts() {
        // out of the car and the setting off before the next look around, in either order
        let mut c = cars();
        assert!(excluded(&mut c, NONE, false, true, false, |_| false).is_empty());
        assert_eq!(excluded(&mut c, NONE, true, false, false, |_| false), [MINE, OTHER]);
        let mut c = cars();
        assert_eq!(excluded(&mut c, MINE, true, false, false, |_| false), [OTHER]);
        assert_eq!(excluded(&mut c, NONE, false, false, false, |_| false), [MINE]);
        let mut c = cars();
        assert_eq!(excluded(&mut c, NONE, true, false, false, |_| false), [MINE, OTHER]);
    }

    #[test]
    fn a_mission_car_just_left_is_checked_again() {
        let mission = |h| h == MINE;
        let mut c = cars();
        assert!(excluded(&mut c, MINE, false, true, false, mission).is_empty(), "the one being driven always counts");
        assert_eq!(excluded(&mut c, NONE, false, true, false, mission), [MINE]);
        let mut c = cars();
        assert_eq!(excluded(&mut c, NONE, true, true, false, mission), [MINE]);
        let mut c = cars();
        assert!(excluded(&mut c, NONE, false, true, true, mission).is_empty());
        assert!(!c[0].mine);
    }
}
