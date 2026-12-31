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
mod loose;
mod menu;
mod page;
mod settings;
#[cfg(test)]
mod sim;
#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
mod wear;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use fold::{Fold, Folding, Others, Sides};
use game::{Game, Handle, NONE};
use menu::Menu;
use page::{Nav, Page};
use pengvin_mod::actions::{ActionId, KeyChord};
use pengvin_mod::config::ConfigId;
use pengvin_mod::input::{self as inp, MOD_CTRL, MOD_SHIFT, VK_D};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use settings::*;
use wear::{Clock, Scale, engine_send, engine_step};

/// Seconds between two looks at the cars around the player.
const LOOK: f32 = 0.5;
const MAX_CARS: usize = 512;
/// Cars whose own stiffness is written to the log.
const LOG_CARS: u32 = 12;

/// The title build this address belongs to.
const BUILD: u32 = 1_794_606_036;
/// The title's pause state: 0 = running, 1 = pause menu or phone.
const PAUSED: usize = 0x0744_6278;
/// PengVIn's page counts as left once it was not seen for this many ticks: now and then its list is
/// caught half built.
const LEFT: u32 = 5;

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
    wheels: bool,
    wear: Option<Wear>,
}

#[derive(Clone, Copy)]
struct Rules {
    who: Others,
    mine: Group,
    others: Group,
}

impl Rules {
    fn new(s: &Settings) -> Self {
        let group = |mult, wheels, engine, below, minutes| Group {
            mult: s.get(mult),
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
            who: others(s),
            mine: group(MINE, WHEELS, ENGINE, BELOW, MINUTES),
            others: group(OTHERS, NPC_WHEELS, NPC_ENGINE, NPC_BELOW, NPC_MINUTES),
        }
    }
}

fn others(s: &Settings) -> Others {
    Others { nearby: s.on(NEARBY), mission: s.on(MISSION) }
}

fn fold_rules(s: &Settings, fold: [usize; 5], wreck: [usize; 2], parts: usize) -> fold::Rules {
    let [on, depth, area, most, from] = fold;
    fold::Rules {
        fold: s.on(on).then(|| Folding {
            depth: s.get(depth),
            reach: crush::Reach { area: s.get(area), most: s.get(most) / 100.0 },
            from_mph: s.get(from),
        }),
        wreck_mph: s.on(wreck[0]).then(|| s.get(wreck[1])),
        boat_mph: s.on(BOATS).then(|| s.get(BOAT_MPH)),
        parts: s.on(parts),
    }
}

#[derive(Default)]
struct Car {
    h: Handle,
    scale: Option<Scale>,
    /// Where a failing engine's health should be by now.
    target: Option<f32>,
    gasp: Option<f32>,
    /// Its wheels could break before this mod kept them on.
    wheels_held: bool,
    /// It has no bodywork that bends, so there is no stiffness to change.
    stiff: bool,
}

#[derive(Default)]
struct State {
    /// The cars that were changed, however far they are by now: their own stiffness is known only here.
    cars: Vec<Car>,
    /// The other cars that may be changed, as of the last look around.
    near: Vec<Handle>,
    /// Stiffnesses set so far, each with the car's own.
    ours: Vec<(f32, f32)>,
    since: f32,
    /// As of the last look; anything else means looking again at once.
    seen: Option<(Handle, Others)>,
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
    /// Where PengVIn keeps what its menu shows, if this build is known.
    menu: Option<Menu>,
    /// PengVIn's page has every setting this time, and there is no window.
    compatible: OnceLock<bool>,
    page: Mutex<Page>,
    /// Ticks since PengVIn's page was last seen.
    away: AtomicU32,
    /// The player closed the window while still on the mod's page.
    dismissed: AtomicBool,
    state: Mutex<State>,
    fold: Mutex<Fold>,
    clock: Mutex<Clock>,
    toggle: AtomicBool,
    failed: AtomicBool,
}

/// So 0.1 does not become 0.10000000149.
fn wide(v: f32) -> f64 {
    (f64::from(v) * 1000.0).round() / 1000.0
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

    fn save(&self) {
        let on_page = self.compatible.get() == Some(&true);
        if let Err(why) = self.set().save(Path::new(self.host.data_dir()), on_page) {
            self.log(LogLevel::Warn, &format!("can't save the settings: {why}"));
        }
    }

    fn edit(&self, edit: impl FnOnce(&mut Settings)) {
        let (old, new) = {
            let mut s = lock(&self.settings);
            let old = *s;
            edit(&mut s);
            (old, *s)
        };
        if new == old {
            return;
        }
        if new.on(MENU) != old.on(MENU) {
            self.host.toast("Settings menu changes the next time the game starts.", 6_000);
        }
        for i in (0..FIELDS.len()).filter(|i| new.get(*i) != old.get(*i)) {
            self.show_in_config(i);
        }
        self.save();
    }

    /// Puts a setting on PengVIn's own page and notes its id. PengVIn resets it to what is
    /// registered here, so that is always the default; what was saved follows once all are there.
    fn register_field(&self, i: usize) -> Result<ConfigId, String> {
        let user = std::ptr::from_ref(self) as usize;
        let c = self.host.config();
        let first = Settings::default().get(i);
        let Field { key, label, help, .. } = FIELDS[i];
        let id = match FIELDS[i].kind {
            Kind::Bool => c.register_bool(key, label, help, first != 0.0, Some(on_bool), user),
            Kind::Choice(names) => c.register_choice(key, label, help, names, first as u32, Some(on_choice), user),
            // never as a whole number: PengVIn shows 30 of 10 to 40 as "21 / 31"
            Kind::Num(lo, hi, step, unit) => {
                let mut label = label.to_owned();
                if !label.contains('%') {
                    label += &format!(" ({})", unit.trim());
                }
                c.register_float(key, &label, help, wide(first), wide(lo), wide(hi), wide(step), Some(on_float), user)
            }
        };
        let id = id.ok_or_else(|| format!("failed to register '{key}'"))?;
        lock(&self.shown).push((id, i));
        lock(&self.ids).push(id);
        Ok(id)
    }

    /// What PengVIn's page has for a setting.
    fn in_config(&self, id: ConfigId, i: usize) -> f32 {
        let c = self.host.config();
        match FIELDS[i].kind {
            Kind::Bool => f32::from(u8::from(c.get_bool(id))),
            Kind::Choice(_) => c.get_choice(id) as f32,
            Kind::Num(..) => c.get_float(id) as f32,
        }
    }

    /// Makes PengVIn's page say what the setting is now, if it's on there.
    fn show_in_config(&self, i: usize) {
        let Some(id) = lock(&self.shown).iter().find(|(_, f)| *f == i).map(|(id, _)| *id) else { return };
        let now = self.set().get(i);
        if (self.in_config(id, i) - now).abs() <= 1e-4 {
            return;
        }
        let c = self.host.config();
        _ = match FIELDS[i].kind {
            Kind::Bool => c.set_bool(id, now != 0.0),
            Kind::Choice(_) => c.set_choice(id, now as u32),
            Kind::Num(..) => c.set_float(id, wide(now)),
        };
    }

    /// PengVIn's page changed a setting. What it has now counts, not what it had when it queued this:
    /// two changes in one tick would otherwise undo each other for ever.
    fn config_changed(&self, id: ConfigId) {
        let i = lock(&self.shown).iter().find(|(o, _)| *o == id).map(|(_, i)| *i);
        if let Some(i) = i {
            let now = self.in_config(id, i);
            self.edit(|s| s.put(i, now));
        }
    }

    /// The game's own pause state, where this title build is known.
    fn paused(&self) -> Option<bool> {
        let mut state = [0u8; 1];
        let base = self.host.title_base();
        let known = base != 0 && self.host.title_timestamp() == BUILD;
        (known && self.host.memory().read(base + PAUSED, &mut state)).then_some(state[0] == 1)
    }

    /// Whether PengVIn is showing this mod's settings page. On a build that isn't known the answer is
    /// always no.
    fn on_our_page(&self) -> bool {
        self.paused() != Some(false) && self.menu.as_ref().is_some_and(|m| m.shows(&self.host, &lock(&self.ids)))
    }

    fn open_page(&self, by_hand: bool) {
        self.dismissed.store(false, Ordering::Relaxed);
        self.away.store(0, Ordering::Relaxed);
        lock(&self.page).show(by_hand);
        self.host.input().focus(true);
    }

    /// The button is on PengVIn's page. If that page isn't recognised even now, it never will be, and
    /// the window stays open until the player closes it.
    fn button(&self) {
        self.open_page(!self.on_our_page());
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
        let input = self.host.input();
        let pads: Vec<inp::Pad> = (0..8).filter_map(|slot| input.pad_state(slot)).collect();
        if lock(&self.page).closing {
            if pads.iter().any(|pad| pad.buttons != 0) {
                input.block_title(inp::BLOCK_ALL_PAD);
            } else {
                lock(&self.page).closing = false;
            }
        }
        let here = self.on_our_page();
        let away = if here { 0 } else { self.away.load(Ordering::Relaxed).saturating_add(1) };
        self.away.store(away, Ordering::Relaxed);
        let left = away >= LEFT;
        if left {
            self.dismissed.store(false, Ordering::Relaxed);
        }
        let (open, by_hand) = {
            let page = lock(&self.page);
            (page.open, page.by_hand)
        };
        if open {
            if if by_hand { self.paused() == Some(false) } else { left } {
                self.close_page();
                return;
            }
        } else if here && !self.dismissed.load(Ordering::Relaxed) {
            self.open_page(false);
        } else {
            return;
        }
        input.block_title(inp::BLOCK_KEYBOARD | inp::BLOCK_ALL_PAD | inp::BLOCK_MOUSE);
        let held = input.is_key_down(inp::VK_DELETE)
            || input.is_key_down(inp::VK_Y)
            || pads.iter().any(|pad| pad.buttons & inp::PAD_Y != 0);
        self.with_page(|page, s| match page.pad(&pads, s) {
            Nav::Stay => page.restore_hold(held),
            nav => nav,
        });
    }

    fn with_page(&self, f: impl FnOnce(&mut Page, &mut Settings) -> Nav) {
        let old = self.set();
        let mut s = old;
        let nav = f(&mut lock(&self.page), &mut s);
        match nav {
            Nav::Stay if s == old => {}
            Nav::Stay => self.edit(|now| *now = s),
            Nav::Close => {
                self.dismissed.store(true, Ordering::Relaxed);
                self.close_page();
                lock(&self.page).closing = true;
            }
            Nav::Restore => {
                self.edit(|now| *now = Settings::default());
                self.host.toast("Realistic Damage settings are back to the defaults.", 6_000);
            }
        }
    }

    /// Forgets cars that are gone or no longer to be changed; those get back what was their own.
    fn restore(&self, s: &mut State, which: impl Fn(&Car) -> bool) {
        let g = &self.game;
        for car in s.cars.extract_if(.., |c| which(c)) {
            if !g.exists(car.h) {
                continue;
            }
            if let Some(scale) = car.scale {
                g.set_stiffness(car.h, scale.own);
            }
            if car.wheels_held {
                g.let_wheels_break(car.h, true);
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

    fn visit(&self, s: &mut State, h: Handle, of: Group, mine: bool, dt: f32) {
        let g = &self.game;
        let at = match s.cars.iter().position(|c| c.h == h) {
            Some(at) => at,
            None if s.cars.len() >= MAX_CARS => return,
            None => {
                s.cars.push(Car { h, stiff: !g.bends(h), ..Car::default() });
                s.cars.len() - 1
            }
        };
        let car = &mut s.cars[at];
        let now = if car.stiff { None } else { g.stiffness(h) };
        // a car that cannot be read yet is left for the next look, not guessed at
        if !car.stiff && (now.is_some() || !g.can_read_stiffness()) {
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
        // cars whose wheels the game itself protects stay as they are
        if car.wheels_held == of.wheels && (car.wheels_held || g.wheels_can_break(h)) {
            g.let_wheels_break(h, of.wheels);
            car.wheels_held = !of.wheels;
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
            // the cars may be others by the time it is ready again
            s.near.clear();
            s.seen = None;
            return;
        }
        if dt <= 0.0 {
            return;
        }
        let set = self.set();
        if !set.on(ENABLED) {
            self.restore(s, |_| true);
            s.near.clear();
            s.seen = None;
            return;
        }
        let r = Rules::new(&set);
        let g = &self.game;
        let ped = g.player();
        if !g.exists(ped) {
            return;
        }
        self.once(s, LOG_READY, "running (player found)");
        let mine = Some(g.vehicle_using(ped)).filter(|h| g.exists(*h)).unwrap_or(NONE);
        if let Some(car) = s.cars.iter_mut().find(|c| c.h == mine) {
            self.engine(car, r.mine.wear, 0.0003, dt);
            self.once(s, LOG_ENGINE, "watching your car's engine");
        }
        s.since += dt;
        // at once when the player got in or out, or a setting changed which cars count
        if s.since < LOOK && s.seen == Some((mine, r.who)) {
            return;
        }
        let left = s.seen.replace((mine, r.who)).map_or(NONE, |(h, _)| h);
        let step = std::mem::take(&mut s.since);
        let may = |h| r.who.may_change(g, h, h == left);
        self.restore(s, |c| c.h != mine && !may(c.h));
        if mine != NONE {
            self.once(s, LOG_MINE, "changing your car");
            self.visit(s, mine, r.mine, true, step);
        }
        s.near.clear();
        if r.who.nearby {
            self.once(s, LOG_NEARBY, "looking up nearby cars");
            let mut near = g.nearby_vehicles(ped);
            // the game's own list may take a moment to have the car that was just left
            if left != NONE && !near.contains(&left) {
                near.push(left);
            }
            for h in near {
                if h != mine && may(h) {
                    self.once(s, LOG_OTHER, "changing nearby cars");
                    self.visit(s, h, r.others, false, step);
                    s.near.push(h);
                }
            }
        }
    }

    fn fold_frame(&self, dt: f32, ready: bool) {
        let s = self.set();
        let fold = &mut *lock(&self.fold);
        if !ready || !s.on(ENABLED) {
            fold.reset();
            return;
        }
        let r = Sides {
            mine: fold_rules(&s, [FOLD, DEPTH, AREA, MOST, FROM], [WRECK, WRECK_MPH], PARTS),
            others: fold_rules(&s, [NPC_FOLD, NPC_DEPTH, NPC_AREA, NPC_MOST, NPC_FROM], [NPC_WRECK, NPC_WRECK_MPH], NPC_PARTS),
            who: others(&s),
        };
        fold.frame(&self.game, &r, &lock(&self.state).near, dt);
    }
}

impl NativeMod for RealisticDamage {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let settings = Settings::load(Path::new(host.data_dir()));
        Ok(Self {
            host,
            game: Game::new(host),
            settings: Mutex::new(settings),
            shown: Mutex::default(),
            ids: Mutex::default(),
            menu: Menu::find(),
            compatible: OnceLock::new(),
            page: Mutex::default(),
            away: AtomicU32::new(0),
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
            let id = self.register_field(i)?;
            let now = self.in_config(id, i);
            lock(&self.settings).put(i, now);
        }
        if *self.compatible.get_or_init(|| self.set().on(MENU)) {
            for i in MENU + 1..FIELDS.len() {
                self.register_field(i)?;
            }
            // all of them first: PengVIn saves only what is registered by then
            for i in MENU + 1..FIELDS.len() {
                self.show_in_config(i);
            }
        } else {
            let help = "Opens the settings. Up and down move, left and right change a value, Enter or A turns a switch. Hold Y or Delete for the defaults. Esc or B closes.";
            let user = std::ptr::from_ref(self) as usize;
            let id = host.config().register_button("settings", "Settings", help, on_settings, user);
            lock(&self.ids).push(id.ok_or("failed to register 'settings'")?);
            if self.menu.is_none() {
                self.log(LogLevel::Info, "this PengVIn build's settings page isn't known: the Settings button on it opens the menu");
            }
        }
        self.save();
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

    fn on_key(&self, vk: u8, down: bool, repeats: u16, _modifiers: u8) -> bool {
        let open = lock(&self.page).open;
        if open && down && (repeats == 0 || page::repeats(vk)) {
            self.with_page(|page, s| page.key(vk, s));
        }
        open
    }

    fn on_gamepad(&self, _slot: u32, _connected: bool, pad: &mut inp::Pad) -> u32 {
        let page = lock(&self.page);
        if page.open || page.closing {
            *pad = inp::Pad::default();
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
unsafe extern "C" fn on_bool(user: usize, id: ConfigId, _: bool) {
    with(user, |m| m.config_changed(id));
}
unsafe extern "C" fn on_choice(user: usize, id: ConfigId, _: u32) {
    with(user, |m| m.config_changed(id));
}
unsafe extern "C" fn on_float(user: usize, id: ConfigId, _: f64) {
    with(user, |m| m.config_changed(id));
}
unsafe extern "C" fn on_settings(user: usize, _id: ConfigId) {
    with(user, RealisticDamage::button);
}

unsafe extern "C" fn on_toggle(user: usize, _id: ActionId) {
    if user != 0 {
        // SAFETY: `user` is the mod's stable address, valid until shutdown completes.
        let m = unsafe { &*(user as *const RealisticDamage) };
        m.toggle.store(true, Ordering::Release);
    }
}

declare_mod!(RealisticDamage);
