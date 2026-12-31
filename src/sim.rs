//! A pretend PengVIn with a pretend game in it, so tests can run the whole mod: natives, memory,
//! settings, keys and controllers go through the same table as in the game. One per thread.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::mem::offset_of;
use std::path::PathBuf;

use pengvin_mod::actions::{ActionDesc, ActionId, ActionsApi};
use pengvin_mod::config::{ConfigApi, ConfigBoolFn, ConfigButtonFn, ConfigChoiceFn, ConfigFloatFn, ConfigId, ConfigIntFn};
use pengvin_mod::input::Pad;
use pengvin_mod::{ABI_VERSION, Host, HostApi, NativeMod, Utf8};

use crate::RealisticDamage;
use crate::body::*;
use crate::crush::V3;
use crate::game::*;
use crate::menu::Menu;
use crate::testing::BONES;

const PED: Handle = [0xED, 1];
/// Where on the map every car stands, and how it is turned. What the tests say is as seen from the car.
const PLACE: V3 = [-765.0, -810.0, 4.6];
const TURN: f32 = 0.9;
const TITLE: usize = 0x1_4000_0000;
/// Memory of car n: `CARS + n * ROOM`, with its damage object, its points and so on inside.
const CARS: usize = 0x2000_0000_0000;
const ROOM: usize = 0x1_0000;
const DAMAGE: usize = 0x100;
const LIVE: usize = 0x2000;
const REST: usize = 0x4000;
const POINTS: usize = 72;
/// The list of nearby vehicles, and what PengVIn's menu shows.
const LIST: usize = 0x3000_0000_0000;
const MENU: usize = 0x4000_0000_0000;

pub struct Auto {
    pub h: Handle,
    pub v: V3,
    pub exists: bool,
    /// A mission's for good. Besides, the game calls the player's vehicle that, and goes on for a
    /// moment after they got out (up to 0.2 s, measured).
    pub mission: bool,
    used_until: i32,
    pub boat: bool,
    pub collided: bool,
    /// The game's class: 8 = motorbikes, 13 = bicycles, 14 = boats.
    pub class: u32,
    /// The game drops its soft body a moment after a hit; here the test says when.
    pub awake: bool,
    pub engine: f32,
    pub hull: f32,
    /// How often its speed was asked for.
    pub watched: u32,
    /// What the mod did: points written, engine killed, engine damage sent, pushed, sunk.
    pub writes: u32,
    pub kills: u32,
    pub sent: u32,
    pub pushes: u32,
    pub sinks: u32,
    /// Parts it was asked to damage, with how much in all, and the doors that were broken off.
    pub parts: BTreeMap<u32, f32>,
    pub doors: Vec<u32>,
    /// How often either was asked for.
    pub broken: u32,
    /// Its wheels can break.
    pub wheels: bool,
    /// The game's list of nearby vehicles has it.
    pub listed: bool,
    /// The game has its data together; for a moment after a car appears it has not.
    pub loaded: bool,
    memory: Vec<u8>,
}

impl Auto {
    /// Its undamaged body, so many times as tall as a car's.
    pub fn shape(&mut self, tall: f32) {
        for (i, p) in crate::testing::shape().iter().enumerate() {
            for (k, v) in [p[0], p[1], p[2] * tall].iter().enumerate() {
                self.put(LIVE + i * 16 + k * 4, &v.to_le_bytes());
                self.put(REST + i * 16 + k * 4, &v.to_le_bytes());
            }
        }
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.memory[at..at + bytes.len()].copy_from_slice(bytes);
    }

    pub fn stiffness(&self) -> f32 {
        f32::from_le_bytes(self.memory[DAMAGE + SCALE..][..4].try_into().unwrap())
    }

    pub fn set_stiffness(&mut self, v: f32) {
        self.put(DAMAGE + SCALE, &v.to_le_bytes());
    }

    /// Everything the mod can do to it at once: any change shows here.
    pub fn done(&self) -> (u32, u32, u32, u32, u32) {
        (self.writes, self.kills, self.sent + self.broken, self.pushes, self.sinks)
    }
}

/// What to call when a setting changed.
#[derive(Clone, Copy)]
enum Call {
    Bool(Option<ConfigBoolFn>),
    Float(Option<ConfigFloatFn>),
    Choice(Option<ConfigChoiceFn>),
    Button(Option<ConfigButtonFn>),
}

struct Entry {
    key: String,
    label: String,
    value: f64,
    default: f64,
    call: Call,
    user: usize,
}

pub struct Sim {
    pub cars: RefCell<Vec<Auto>>,
    /// The vehicle the player is in, or getting into while not `seated`.
    pub using: Cell<Handle>,
    pub seated: Cell<bool>,
    /// 0 = running, 1 = pause menu, 2 = loading.
    pub pause: Cell<u8>,
    pub ready: Cell<bool>,
    pub known_title: Cell<bool>,
    /// The game's code is that of the build the addresses are for.
    pub known_code: Cell<bool>,
    ms: Cell<i32>,
    ray: Cell<Option<V3>>,
    /// The post that cars hit, as seen from them; 0.4 m wide.
    pub post: Cell<[f32; 2]>,
    /// How high it goes, seen from there too.
    pub post_top: Cell<f32>,
    settings: RefCell<Vec<Entry>>,
    /// How often the mod looked for a car's soft body or its stiffness.
    pub looks: Cell<u32>,
    /// Changes asked of cars that are gone.
    pub stray: Cell<u32>,
    /// How often PengVIn wrote its own file of them, which outlives a restart.
    pub saves: Cell<u32>,
    changes: RefCell<Vec<(ConfigId, f64)>>,
    pub pads: RefCell<[Option<Pad>; 8]>,
    pub keys: RefCell<Vec<u8>>,
    /// Whether the mod keeps the keys and pads from the title in this tick.
    pub blocked: Cell<bool>,
    pub log: RefCell<Vec<String>>,
    /// The settings on PengVIn's page while the Mods page is up.
    pub shown: RefCell<Vec<u32>>,
    pub dir: PathBuf,
}

thread_local!(static SIM: Cell<Option<&'static Sim>> = const { Cell::new(None) });

fn sim() -> &'static Sim {
    SIM.get().expect("Sim::new() first")
}

impl Sim {
    pub fn new() -> &'static Self {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let s: &'static Self = Box::leak(Box::new(Self {
            cars: RefCell::default(),
            using: Cell::new(NONE),
            seated: Cell::new(true),
            pause: Cell::new(0),
            ready: Cell::new(true),
            known_title: Cell::new(true),
            known_code: Cell::new(true),
            ms: Cell::new(1_000),
            ray: Cell::new(None),
            post: Cell::new([0.0, 2.45]),
            post_top: Cell::new(9.0),
            settings: RefCell::default(),
            looks: Cell::new(0),
            stray: Cell::new(0),
            saves: Cell::new(0),
            changes: RefCell::default(),
            pads: RefCell::default(),
            keys: RefCell::default(),
            blocked: Cell::new(false),
            log: RefCell::default(),
            shown: RefCell::default(),
            dir: std::env::temp_dir().join(format!("rd-sim-{}-{n}", std::process::id())).join(".pengvin/data/realistic-damage"),
        }));
        SIM.set(Some(s));
        s
    }

    /// Starts PengVIn with the mod, a second time as well: only the two settings files stay.
    pub fn start(&self) -> Box<RealisticDamage> {
        self.settings.borrow_mut().clear();
        self.changes.borrow_mut().clear();
        // SAFETY: the table is leaked, and has everything the mod uses.
        let host = unsafe { Host::from_raw(table(self)) }.expect("a table the mod accepts");
        let m = Box::new(RealisticDamage::init(host).unwrap());
        m.register(host).unwrap();
        m
    }

    /// Another car, standing still, with stiffness 1.
    pub fn car(&self) -> Handle {
        let mut cars = self.cars.borrow_mut();
        let n = cars.len();
        let h = [0x1000 + n as u64, 7];
        let base = CARS + n * ROOM;
        let mut a = Auto {
            h, v: [0.0; 3], exists: true, mission: false, used_until: 0, boat: false, collided: false, class: 4, awake: true, engine: 1.0, hull: 1.0,
            watched: 0, writes: 0, kills: 0, sent: 0, pushes: 0, sinks: 0, parts: BTreeMap::new(), doors: Vec::new(), broken: 0, wheels: true, listed: true, loaded: true, memory: vec![0; ROOM],
        };
        let at = |offset: usize| ((base + offset) as u64).to_le_bytes();
        a.put(ENTITY_ID, &(n as u32).to_le_bytes());
        a.set_stiffness(1.0);
        a.put(DAMAGE + 8, &at(0x500)); // its owner
        a.put(0x600 + 0xE0, &at(0x800)); // frag -> dent
        a.put(0x800 + 0x18, &at(0x900));
        a.put(0x800 + 0x38, &at(0x880));
        a.put(0x800 + 0x48, &at(0x1800));
        a.put(0x880, &0x100_u32.to_le_bytes());
        a.put(0x900 + 0x2F8, &at(0xD00));
        a.put(0xD00 + 8, &at(0xE00));
        a.put(0x900 + 0x108, &at(0xF00));
        a.put(0xF00, &at(0x1000));
        a.put(0x900 + 0x150, &at(LIVE));
        a.put(0x1000 + 0x24, &(POINTS as u32).to_le_bytes());
        a.put(0x1000 + 0x18, &at(0x1100));
        a.put(0x1100, &at(REST));
        a.shape(1.0);
        cars.push(a);
        h
    }

    pub fn boat(&self) -> Handle {
        let h = self.car();
        self.with(h, |a| (a.boat, a.class, a.awake) = (true, 14, false));
        h
    }

    pub fn with<T>(&self, h: Handle, f: impl FnOnce(&mut Auto) -> T) -> T {
        f(self.cars.borrow_mut().iter_mut().find(|a| a.h == h).expect("no such car"))
    }

    pub fn go(&self, h: Handle, mph: f32) {
        self.with(h, |a| a.v = [0.0, mph / crate::fold::MPH, 0.0]);
    }

    pub fn done(&self, h: Handle) -> (u32, u32, u32, u32, u32) {
        self.with(h, |a| a.done())
    }

    /// One tick of 20 ms, as PengVIn does it: what was queued first, then the mod.
    pub fn tick(&self, m: &RealisticDamage) {
        for (id, value) in self.changes.take() {
            let (call, user) = { let s = self.settings.borrow(); let e = &s[id as usize - 1]; (e.call, e.user) };
            // SAFETY: the mod's own functions with the mod's own address.
            unsafe {
                match call {
                    Call::Bool(Some(f)) => f(user, id, value != 0.0),
                    Call::Float(Some(f)) => f(user, id, value),
                    Call::Choice(Some(f)) => f(user, id, value as u32),
                    Call::Button(Some(f)) => f(user, id),
                    _ => {}
                }
            }
        }
        if self.pause.get() == 0 {
            self.ms.set(self.ms.get() + 20);
        }
        self.blocked.set(false);
        if let Some(car) = self.cars.borrow_mut().iter_mut().find(|a| a.h == self.using.get()) {
            car.used_until = self.ms.get() + 200;
        }
        m.tick(0, 0.02, self.ready.get());
    }

    pub fn run(&self, m: &RealisticDamage, ticks: u32) {
        for _ in 0..ticks {
            self.tick(m);
        }
    }

    /// Someone changes a setting on PengVIn's page.
    pub fn set(&self, key: &str, value: f64) {
        change(self.id(key), value);
    }

    pub fn get(&self, key: &str) -> f64 {
        read(self.id(key))
    }

    /// PengVIn's own reset of one setting.
    pub fn reset(&self, key: &str) {
        let id = self.id(key);
        let to = self.settings.borrow()[id as usize - 1].default;
        change(id, to);
    }

    pub fn press(&self, key: &str) {
        self.changes.borrow_mut().push((self.id(key), 0.0));
    }

    /// PengVIn's own file.
    pub fn file(&self) -> PathBuf {
        self.dir.parent().unwrap().parent().unwrap().join("config/realistic-damage.toml")
    }

    pub fn label(&self, key: &str) -> String {
        self.settings.borrow()[self.id(key) as usize - 1].label.clone()
    }

    pub fn has(&self, key: &str) -> bool {
        self.settings.borrow().iter().any(|e| e.key == key)
    }

    fn id(&self, key: &str) -> ConfigId {
        self.settings.borrow().iter().position(|e| e.key == key).unwrap_or_else(|| panic!("no '{key}' on the page")) as ConfigId + 1
    }

    /// Lets the mod recognise PengVIn's page, which it can't in a test program.
    pub fn known_menu(&self, m: &mut RealisticDamage) {
        m.menu = Some(Menu { page: MENU, tab: MENU + 8, items: MENU + 16 });
    }

    pub fn all_ids(&self) -> Vec<u32> {
        (1..=self.settings.borrow().len() as u32).collect()
    }

    fn list(&self) -> Vec<u8> {
        let cars = self.cars.borrow();
        let near: Vec<_> = cars.iter().filter(|a| a.exists && a.listed).collect();
        let mut b = vec![0u8; 0x28];
        b[0x08..0x0C].copy_from_slice(&(near.len() as u32).to_le_bytes());
        b[0x10..0x14].copy_from_slice(&16_u32.to_le_bytes());
        for a in near {
            b.extend(a.h.iter().flat_map(|w| w.to_le_bytes()));
        }
        b
    }

    fn menu(&self) -> Vec<u8> {
        let shown = self.shown.borrow();
        let mut b = vec![0u8; 0x100];
        b[0] = u8::from(!shown.is_empty());
        b[8..12].copy_from_slice(&0x5056_1006_u32.to_le_bytes());
        for (i, v) in [0, shown.len(), MENU + 0x100, shown.len()].into_iter().enumerate() {
            b[16 + i * 8..][..8].copy_from_slice(&(v as u64).to_le_bytes());
        }
        for id in shown.iter() {
            b.extend(0x1000_u64.to_le_bytes());
            b.extend((0x4000_0000 + id).to_le_bytes());
            b.extend(0_u32.to_le_bytes());
        }
        b
    }
}

fn change(id: ConfigId, value: f64) -> bool {
    let s = sim();
    {
        let mut all = s.settings.borrow_mut();
        let Some(e) = all.get_mut((id as usize).wrapping_sub(1)) else { return false };
        if e.value == value {
            return true;
        }
        e.value = value;
        // only what is registered by now gets into the file
        let text: String = all.iter().filter(|e| !matches!(e.call, Call::Button(_))).map(|e| match e.call {
            Call::Bool(_) => format!("{} = {}\n", e.key, e.value != 0.0),
            Call::Float(_) => format!("{} = {:?}\n", e.key, e.value),
            _ => format!("{} = {}\n", e.key, e.value),
        }).collect();
        std::fs::create_dir_all(s.file().parent().unwrap()).unwrap();
        std::fs::write(s.file(), text).unwrap();
    }
    s.saves.set(s.saves.get() + 1);
    s.changes.borrow_mut().push((id, value));
    true
}

fn read(id: ConfigId) -> f64 {
    sim().settings.borrow().get((id as usize).wrapping_sub(1)).map_or(0.0, |e| e.value)
}

fn register(key: Utf8, label: Utf8, default: f64, call: Call, user: usize) -> ConfigId {
    // SAFETY: borrowed for this call.
    let [key, label] = [key, label].map(|t| unsafe { t.text(128) }.unwrap().to_owned());
    let mut all = sim().settings.borrow_mut();
    assert!(all.iter().all(|e| e.key != key), "{key} twice");
    // PengVIn reads its file once, before the first setting is registered
    let value = LOADED.with(|l| {
        if all.is_empty() {
            let text = std::fs::read_to_string(sim().file()).unwrap_or_default();
            *l.borrow_mut() = text.lines().filter_map(|line| line.split_once(" = ")).map(|(k, v)| {
                (k.to_owned(), match v { "true" => 1.0, "false" => 0.0, _ => v.parse().unwrap() })
            }).collect();
        }
        l.borrow().get(&key).copied().unwrap_or(default)
    });
    all.push(Entry { key, label, value, default, call, user });
    all.len() as ConfigId
}
thread_local!(static LOADED: RefCell<HashMap<String, f64>> = RefCell::default());

fn unpack(a: u64, b: u64) -> V3 {
    [f32::from_bits(a as u32), f32::from_bits((a >> 32) as u32), f32::from_bits(b as u32)]
}

/// A direction as seen from the car, in the world, and back.
fn turned(v: V3, by: f32) -> V3 {
    let (s, c) = by.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// The same for a place.
fn on_map(p: V3) -> V3 {
    let p = turned(p, TURN);
    std::array::from_fn(|i| p[i] + PLACE[i])
}

fn from_car(p: V3) -> V3 {
    turned(std::array::from_fn(|i| p[i] - PLACE[i]), -TURN)
}

fn bits(v: V3) -> [u64; 2] {
    [f(v[0]) | f(v[1]) << 32, f(v[2])]
}

unsafe extern "C" fn invoke(hash: u64, args: *const u64, count: usize, results: *mut u64, cap: usize) -> bool {
    let s = sim();
    // SAFETY: the mod's own argument list and result cells.
    let a = unsafe { std::slice::from_raw_parts(args, count) };
    let h = if count >= 2 { [a[0], a[1]] } else { NONE };
    let mut cars = s.cars.borrow_mut();
    let mut out = [0_u64; 2];
    match hash {
        PLAYER_PED_ID => out = PED,
        GET_VEHICLE_PED_IS_USING => out = s.using.get(),
        GET_GAME_TIMER => out[0] = s.ms.get() as u32 as u64,
        // SAFETY: the mod passes the address of a local.
        GET_PED_NEARBY_VEHICLES => unsafe { (a[2] as *mut u64).write_volatile(LIST as u64) },
        DOES_ENTITY_EXIST if h == PED => out[0] = 1,
        IS_PED_IN_ANY_BOAT => out[0] = u64::from(s.seated.get() && cars.iter().any(|c| c.h == s.using.get() && c.boat)),
        RAY => {
            let (from, to, post) = (from_car(unpack(a[0], a[1])), from_car(unpack(a[2], a[3])), s.post.get());
            let (d, p) = ([to[0] - from[0], to[1] - from[1]], [post[0] - from[0], post[1] - from[1]]);
            let long = d[0].hypot(d[1]);
            let (along, beside) = ((p[0] * d[0] + p[1] * d[1]) / long, (p[0] * d[1] - p[1] * d[0]) / long);
            let hit = beside.abs() < 0.2 && (0.0..long).contains(&along) && from[2] <= s.post_top.get();
            s.ray.set(hit.then(|| on_map([from[0] + d[0] * along / long, from[1] + d[1] * along / long, from[2]])));
            out[0] = 1;
        }
        // SAFETY: as above.
        RAY_RESULT => unsafe {
            (a[1] as *mut u64).write_volatile(u64::from(s.ray.get().is_some()));
            (a[2] as *mut [u64; 2]).write_volatile(bits(s.ray.get().unwrap_or_default()));
            out[0] = 2;
        },
        _ => {
            let changes = [SET_VEHICLE_DEFORMATION_SCALE, SET_VEHICLE_PART_GROUP_DAMAGE, SET_VEHICLE_PART_DAMAGE, SET_VEHICLE_DOOR_BROKEN, SET_VEHICLE_WHEELS_CAN_BREAK, SET_ENTITY_VELOCITY];
            if changes.contains(&hash) && !cars.iter().any(|c| c.h == h && c.exists) {
                s.stray.set(s.stray.get() + 1);
            }
            // the game ignores a handle that is gone
            if let Some(c) = cars.iter_mut().find(|c| c.h == h && c.exists) {
                match hash {
                    DOES_ENTITY_EXIST => out[0] = 1,
                    IS_ENTITY_A_MISSION_ENTITY => out[0] = u64::from(c.mission || s.ms.get() < c.used_until),
                    SET_VEHICLE_DEFORMATION_SCALE => c.set_stiffness(f32::from_bits(a[2] as u32)),
                    SET_VEHICLE_PART_DAMAGE => {
                        assert_eq!(a[4..], [1, 1, 0, 0, 0], "relative, added, no culprit");
                        c.broken += 1;
                        *c.parts.entry(a[2] as u32).or_default() += f32::from_bits(a[3] as u32);
                    }
                    SET_VEHICLE_DOOR_BROKEN => {
                        assert_eq!(a[3], 0, "it stays on the road");
                        c.broken += 1;
                        c.doors.push(a[2] as u32);
                    }
                    GET_VEHICLE_CLASS => out[0] = u64::from(c.class),
                    GET_ENTITY_BONE_INDEX_BY_NAME => {
                        out[0] = BONES.iter().position(|(n, _)| u64::from(crate::loose::id(n)) == a[2]).map_or(u64::MAX, |i| i as u64);
                    }
                    GET_WORLD_POSITION_OF_ENTITY_BONE => out = bits(on_map(BONES[a[2] as usize].1)),
                    GET_VEHICLE_WHEELS_CAN_BREAK => out[0] = u64::from(c.wheels),
                    SET_VEHICLE_WHEELS_CAN_BREAK => c.wheels = a[2] != 0,
                    SMASH_VEHICLE_WINDOW => {}
                    GET_VEHICLE_ENGINE_HEALTH => out[0] = f(c.engine),
                    GET_VEHICLE_PART_GROUP_DAMAGE => out[0] = f(1.0 - c.hull),
                    GET_IS_VEHICLE_ENGINE_RUNNING => out[0] = u64::from(c.engine > 0.0),
                    GET_ENTITY_SPEED => out[0] = f(crate::fold::flat(c.v)),
                    GET_ENTITY_VELOCITY => {
                        out = bits(turned(c.v, TURN));
                        c.watched += 1;
                    }
                    SET_ENTITY_VELOCITY => {
                        c.v = turned(unpack(a[2], a[3]), -TURN);
                        c.pushes += 1;
                    }
                    GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS => out = bits(on_map(unpack(a[2], a[3]))),
                    HAS_ENTITY_COLLIDED_WITH_ANYTHING => out[0] = u64::from(c.collided),
                    SET_BOAT_SINKS_WHEN_WRECKED => c.sinks += 1,
                    SET_VEHICLE_PART_GROUP_DAMAGE => {
                        let amount = f32::from_bits(a[3] as u32);
                        match (a[2], a[5] != 0) {
                            (BODY_PART, true) => {
                                c.hull = (c.hull - amount).max(0.0);
                                c.sent += 1;
                            }
                            // the game takes engine damage five times over
                            (ENGINE_PART, true) => {
                                c.engine = (c.engine - amount * 5.0).max(0.0);
                                c.sent += 1;
                            }
                            (ENGINE_PART, false) => {
                                c.engine = 1.0 - amount;
                                c.kills += 1;
                            }
                            other => panic!("part group damage {other:x?}"),
                        }
                    }
                    other => panic!("a native the tests don't know: {other:#x}"),
                }
            }
        }
    }
    for (i, v) in out.iter().enumerate().take(cap) {
        // SAFETY: `cap` cells.
        unsafe { results.add(i).write(*v) };
    }
    true
}

unsafe extern "C" fn read_memory(at: usize, out: *mut u8, len: usize) -> bool {
    let s = sim();
    let copy = |from: &[u8], base: usize| {
        let Some(b) = from.get(at - base..at - base + len) else { return false };
        // SAFETY: `len` bytes of the mod's own buffer.
        unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), out, len) };
        true
    };
    match at {
        MENU.. => copy(&s.menu(), MENU),
        LIST.. => copy(&s.list(), LIST),
        CARS.. => {
            let n = (at - CARS) / ROOM;
            let mut cars = s.cars.borrow_mut();
            let Some(c) = cars.get_mut(n).filter(|c| c.exists) else { return false };
            // asleep: no soft body
            let dent = if c.awake { (CARS + n * ROOM + 0x800) as u64 } else { 0 };
            c.put(0x600 + 0xE0, &dent.to_le_bytes());
            copy(&c.memory, CARS + n * ROOM)
        }
        _ if at == TITLE + 0x0744_6278 => copy(&[s.pause.get()], at),
        _ if !s.known_code.get() => copy(&vec![0xCC; len], at),
        _ => CHECKS.iter().map(|(o, b)| (*o, &b[..])).chain(HEADS.iter().map(|(o, b)| (*o, &b[..]))).any(|(o, b)| at == TITLE + o && len <= b.len() && copy(b, at)),
    }
}

unsafe extern "C" fn write_memory(at: usize, data: *const u8, len: usize) -> bool {
    let (n, offset) = ((at - CARS) / ROOM, (at - CARS) % ROOM);
    assert_eq!((offset, len), (LIVE, POINTS * 16), "only a car's points are ever written");
    let mut cars = sim().cars.borrow_mut();
    let c = &mut cars[n];
    assert!(c.exists && c.awake, "a write to a body that isn't there");
    // SAFETY: `len` bytes of the mod's own buffer.
    c.put(offset, unsafe { std::slice::from_raw_parts(data, len) });
    c.writes += 1;
    true
}

unsafe extern "C" fn call_win64(function: usize, args: *const u64, _: usize, out: *mut u64, _: *mut u32) -> bool {
    // SAFETY: each has one argument.
    let a = unsafe { args.read() };
    sim().looks.set(sim().looks.get() + 1);
    let cars = sim().cars.borrow();
    let base = |n: usize| (CARS + n * ROOM) as u64;
    let r = match function - TITLE {
        // SAFETY: a pointer to a handle.
        ENTITY_FN => cars.iter().position(|c| c.exists && c.loaded && c.h == unsafe { (a as *const Handle).read() }).map_or(0, base),
        DAMAGE_FN => base(a as usize) + DAMAGE as u64,
        FRAG_FN => a - 0x500 + 0x600,
        other => panic!("a call to {other:#x}"),
    };
    // SAFETY: the mod's result cell.
    unsafe { out.write(r) };
    true
}

unsafe extern "C" fn log(_: usize, _: u8, text: Utf8) {
    // SAFETY: borrowed for this call.
    sim().log.borrow_mut().push(unsafe { text.text(4096) }.unwrap().to_owned());
}
unsafe extern "C" fn toast(_: usize, text: Utf8, _: u32) {
    // SAFETY: as above.
    unsafe { log(0, 0, text) };
}
unsafe extern "C" fn action(_: usize, _: *const ActionDesc) -> ActionId {
    1
}
unsafe extern "C" fn unused() {
    panic!("the mod called something this has no answer for");
}

macro_rules! config {
    ($($register:ident, $get:ident, $set:ident, $t:ty, $f:ty, $kind:ident, ($($limit:ident),*), $from:expr, $to:expr;)*) => {$(
        unsafe extern "C" fn $register(_: usize, key: Utf8, label: Utf8, _: Utf8, first: $t, $($limit: $t,)* f: Option<$f>, user: usize) -> ConfigId {
            $(let _ = $limit;)*
            register(key, label, $from(first), Call::$kind(f), user)
        }
        extern "C" fn $get(_: usize, id: ConfigId) -> $t { $to(read(id)) }
        extern "C" fn $set(_: usize, id: ConfigId, value: $t) -> bool { change(id, $from(value)) }
    )*};
}
config! {
    register_bool, get_bool, set_bool, bool, ConfigBoolFn, Bool, (), |v: bool| f64::from(u8::from(v)), |v: f64| v != 0.0;
    register_float, get_float, set_float, f64, ConfigFloatFn, Float, (lo, hi, step), |v: f64| v, |v: f64| v;
}
/// PengVIn shows these as "21 / 31" instead of 30, so the mod has none.
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn whole(_: usize, _: Utf8, _: Utf8, _: Utf8, _: i64, _: i64, _: i64, _: i64, _: Option<ConfigIntFn>, _: usize) -> ConfigId {
    panic!("a whole number on PengVIn's page");
}
extern "C" fn get_int(_: usize, _: ConfigId) -> i64 {
    panic!("no setting is a whole number");
}
extern "C" fn set_int(_: usize, _: ConfigId, _: i64) -> bool {
    panic!("no setting is a whole number");
}
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn register_choice(_: usize, key: Utf8, label: Utf8, _: Utf8, _: *const Utf8, _: usize, first: u32, f: Option<ConfigChoiceFn>, user: usize) -> ConfigId {
    register(key, label, f64::from(first), Call::Choice(f), user)
}
extern "C" fn get_choice(_: usize, id: ConfigId) -> u32 {
    read(id) as u32
}
extern "C" fn set_choice(_: usize, id: ConfigId, index: u32) -> bool {
    change(id, f64::from(index))
}
unsafe extern "C" fn register_button(_: usize, key: Utf8, label: Utf8, _: Utf8, f: Option<ConfigButtonFn>, user: usize) -> ConfigId {
    register(key, label, 0.0, Call::Button(f), user)
}

/// PengVIn's table with what the mod uses. It says it is of ABI 1.2, so newer parts are never asked for.
fn table(s: &Sim) -> *const HostApi {
    let text = |t: String| Utf8::new(Box::leak(t.into_boxed_str()));
    let nothing = unused as unsafe extern "C" fn() as *const c_void as usize;
    let all: &'static mut [usize] = Box::leak(vec![nothing; size_of::<HostApi>().div_ceil(8)].into_boxed_slice());
    let t = all.as_mut_ptr().cast::<HostApi>();
    // SAFETY: room for the whole table, each field written with its own type.
    unsafe {
        (&raw mut (*t).abi_version).write(ABI_VERSION);
        (&raw mut (*t).size).write(offset_of!(HostApi, texture_layers) as u32);
        (&raw mut (*t).title_base).write(TITLE);
        (&raw mut (*t).title_image_size).write(0x0800_0000);
        (&raw mut (*t).title_timestamp).write(if s.known_title.get() { 1_794_606_036 } else { 1 });
        (&raw mut (*t).mod_id).write(text("realistic-damage".to_owned()));
        (&raw mut (*t).data_dir).write(text(s.dir.to_str().unwrap().to_owned()));
        (&raw mut (*t).mod_dir).write(text(String::new()));
        (&raw mut (*t).ctx).write(0);
        (&raw mut (*t).log).write(log);
        (&raw mut (*t).toast).write(toast);
        (&raw mut (*t).actions).write(ActionsApi { ctx: 0, register: action });
        (&raw mut (*t).config).write(ConfigApi {
            ctx: 0, register_bool, register_int: whole, register_float, register_choice, register_button,
            get_bool, set_bool, get_int, set_int, get_float, set_float, get_choice, set_choice,
        });
        (&raw mut (*t).natives.exists).write({
            extern "C" fn exists(_: u64) -> bool { true }
            exists
        });
        (&raw mut (*t).natives.invoke).write(invoke);
        (&raw mut (*t).memory.read).write(read_memory);
        (&raw mut (*t).memory.write).write(write_memory);
        (&raw mut (*t).memory.call_win64).write(call_win64);
        (&raw mut (*t).input.ctx).write(0);
        (&raw mut (*t).input.focus).write({
            extern "C" fn focus(_: usize, _: bool) -> bool { true }
            focus
        });
        (&raw mut (*t).input.block_title).write({
            extern "C" fn block(_: usize, _: u32) { sim().blocked.set(true) }
            block
        });
        (&raw mut (*t).input.is_key_down).write({
            extern "C" fn down(vk: u8) -> bool { sim().keys.borrow().contains(&vk) }
            down
        });
        (&raw mut (*t).input.pad_state).write({
            unsafe extern "C" fn pad(slot: u32, out: *mut Pad) -> bool {
                let pad = sim().pads.borrow().get(slot as usize).copied().flatten();
                // SAFETY: the mod's own cell.
                pad.map(|p| unsafe { out.write(p) }).is_some()
            }
            pad
        });
    }
    t
}
