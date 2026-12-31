//! Game calls. Signatures were read from the 1.0.2.1 handlers by LoronsoDev; a handle takes two
//! argument slots. Only call these from the mod's tick (PengVIn refuses other threads).

use std::sync::{Mutex, PoisonError};

use crate::body::{HAS_ENTITY_COLLIDED_WITH_ANYTHING, IS_PED_IN_ANY_BOAT, SET_BOAT_SINKS_WHEN_WRECKED};
use crate::wear::{HEAD, array_len, plausible};
use pengvin_mod::{Host, LogLevel};

pub type Handle = [u64; 2];
pub const NONE: Handle = [0, 0];

const PLAYER_PED_ID: u64 = 0x6471F11FF69D8A77;
const GET_VEHICLE_PED_IS_USING: u64 = 0xE5D157829F6B52FE;
const GET_PED_NEARBY_VEHICLES: u64 = 0x05DEF27D30079634;
const DOES_ENTITY_EXIST: u64 = 0xD1F0E9882BD42914;
const IS_ENTITY_A_MISSION_ENTITY: u64 = 0xB24B442EEC7E6F09;
const SET_VEHICLE_DEFORMATION_SCALE: u64 = 0x900563B76B45FEF7;
const ENABLE_VEHICLE_PART_BREAKING: u64 = 0x017A5FD5D6677F0C;
const SET_VEHICLE_WHEELS_CAN_BREAK: u64 = 0xFD8A04887C6EC83B;
const SET_VEHICLE_CAN_DEFORM_WHEELS: u64 = 0x62DC67671EB57C32;
const GET_VEHICLE_ENGINE_HEALTH: u64 = 0xBC4DDF7E6F240053;
const GET_VEHICLE_PART_GROUP_DAMAGE: u64 = 0x93C629215C54A852;
const GET_IS_VEHICLE_ENGINE_RUNNING: u64 = 0xD33613CFE552CF8A;
const GET_ENTITY_SPEED: u64 = 0x5ACC207E04945AEF;
const SET_VEHICLE_PART_GROUP_DAMAGE: u64 = 0xAE3C5DD8D5A27CA5;
const GET_GAME_TIMER: u64 = 0x582C0998B0981713;

const ALL: [(&str, u64); 18] = [
    ("PLAYER_PED_ID", PLAYER_PED_ID),
    ("GET_VEHICLE_PED_IS_USING", GET_VEHICLE_PED_IS_USING),
    ("GET_PED_NEARBY_VEHICLES", GET_PED_NEARBY_VEHICLES),
    ("DOES_ENTITY_EXIST", DOES_ENTITY_EXIST),
    ("IS_ENTITY_A_MISSION_ENTITY", IS_ENTITY_A_MISSION_ENTITY),
    ("SET_VEHICLE_DEFORMATION_SCALE", SET_VEHICLE_DEFORMATION_SCALE),
    ("ENABLE_VEHICLE_PART_BREAKING", ENABLE_VEHICLE_PART_BREAKING),
    ("SET_VEHICLE_WHEELS_CAN_BREAK", SET_VEHICLE_WHEELS_CAN_BREAK),
    ("SET_VEHICLE_CAN_DEFORM_WHEELS", SET_VEHICLE_CAN_DEFORM_WHEELS),
    ("GET_VEHICLE_ENGINE_HEALTH", GET_VEHICLE_ENGINE_HEALTH),
    ("GET_IS_VEHICLE_ENGINE_RUNNING", GET_IS_VEHICLE_ENGINE_RUNNING),
    ("GET_ENTITY_SPEED", GET_ENTITY_SPEED),
    ("SET_VEHICLE_PART_GROUP_DAMAGE", SET_VEHICLE_PART_GROUP_DAMAGE),
    ("GET_GAME_TIMER", GET_GAME_TIMER),
    ("GET_VEHICLE_PART_GROUP_DAMAGE", GET_VEHICLE_PART_GROUP_DAMAGE),
    ("IS_PED_IN_ANY_BOAT", IS_PED_IN_ANY_BOAT),
    ("HAS_ENTITY_COLLIDED_WITH_ANYTHING", HAS_ENTITY_COLLIDED_WITH_ANYTHING),
    ("SET_BOAT_SINKS_WHEN_WRECKED", SET_BOAT_SINKS_WHEN_WRECKED),
];

/// The two lookups the deformation setter itself uses: handle -> entity (takes a pointer to the
/// 16-byte handle), then the id at entity+0x9C -> the car's damage object, whose float at +0x284
/// is the deformation scale. Addresses and code heads are the original's, for 1.0.2.1.
pub const ENTITY_FN: usize = 0xD35050;
pub const DAMAGE_FN: usize = 0x4DB7A10;
const SETTER_FN: usize = 0x5E8B790;
pub const ENTITY_ID: usize = 0x9C;
const SCALE: usize = 0x284;
const CHECKS: [(usize, [u8; 16]); 3] = [
    (ENTITY_FN, [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x76, 0x22, 0x70, 0xFF, 0x48, 0x85, 0xC0, 0x74, 0x1E, 0x48]),
    (DAMAGE_FN, [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D, 0x00, 0x00, 0x04, 0x00, 0x75, 0x33, 0x81, 0xE1]),
    (SETTER_FN, [0x48, 0x83, 0xEC, 0x68, 0xC5, 0xF8, 0x29, 0x74, 0x24, 0x50, 0x48, 0x8B, 0x01, 0x48, 0x8B, 0x49]),
];

#[derive(Clone, Copy, PartialEq)]
enum Reader {
    Untried,
    Ready(usize),
    Off,
}

struct Shared(Mutex<Reader>);

impl Shared {
    fn get(&self) -> Reader {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, to: Reader) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = to;
    }
}

/// The engine part group (the game's own engine-health natives use it).
const ENGINE_PART: u64 = 0xC647B0E0;
/// The body group: a boat's hull.
const BODY_PART: u64 = 0x7570E9F7;

/// Room for a native's out value; aligned and zeroed.
#[repr(C, align(16))]
struct Out([u64; 8]);

pub fn f(v: f32) -> u64 {
    u64::from(v.to_bits())
}

pub struct Game {
    pub host: Host,
    reader: Shared,
}

impl Game {
    pub fn new(host: Host) -> Self {
        Self { host, reader: Shared(Mutex::new(Reader::Untried)) }
    }

    pub fn missing(&self) -> Vec<&'static str> {
        let n = self.host.natives();
        ALL.iter().filter(|(_, h)| !n.exists(*h)).map(|(name, _)| *name).collect()
    }

    pub fn call<const N: usize>(&self, hash: u64, args: &[u64]) -> Option<[u64; N]> {
        // SAFETY: argument lists follow the handlers; the host refuses unknown hashes and other threads.
        unsafe { self.host.natives().call::<N>(hash, args) }
    }

    fn run(&self, hash: u64, args: &[u64]) -> bool {
        // SAFETY: as in `call`.
        unsafe { self.host.natives().call_void(hash, args) }
    }

    fn flag(&self, hash: u64, h: Handle) -> bool {
        self.call::<1>(hash, &h).is_some_and(|r| r[0] & 0xFF != 0)
    }

    fn float(&self, hash: u64, h: Handle) -> Option<f32> {
        self.call::<1>(hash, &h)
            .map(|r| f32::from_bits(r[0] as u32))
            .filter(|v| v.is_finite())
    }

    pub fn timer(&self) -> Option<i32> {
        self.call::<1>(GET_GAME_TIMER, &[]).map(|r| r[0] as u32 as i32)
    }

    pub fn player(&self) -> Handle {
        self.call(PLAYER_PED_ID, &[]).unwrap_or(NONE)
    }

    pub fn vehicle_using(&self, ped: Handle) -> Handle {
        self.call(GET_VEHICLE_PED_IS_USING, &[ped[0], ped[1], 0]).unwrap_or(NONE)
    }

    pub fn exists(&self, h: Handle) -> bool {
        h != NONE && self.flag(DOES_ENTITY_EXIST, h)
    }

    /// A car that can't be asked about counts as a mission's, so it is left alone.
    pub fn mission(&self, h: Handle) -> bool {
        self.call::<1>(IS_ENTITY_A_MISSION_ENTITY, &h).is_none_or(|r| r[0] & 0xFF != 0)
    }

    pub fn speed(&self, h: Handle) -> Option<f32> {
        self.float(GET_ENTITY_SPEED, h)
    }

    pub fn engine_health(&self, h: Handle) -> Option<f32> {
        self.float(GET_VEHICLE_ENGINE_HEALTH, h)
    }

    /// 0 = whole, 1 = gone. (The body's health runs from 1 to 0.2, or higher with armour.)
    pub fn body_damage(&self, h: Handle) -> Option<f32> {
        self.call::<1>(GET_VEHICLE_PART_GROUP_DAMAGE, &[h[0], h[1], BODY_PART])
            .map(|r| f32::from_bits(r[0] as u32))
            .filter(|v| v.is_finite())
    }

    pub fn engine_running(&self, h: Handle) -> bool {
        self.flag(GET_IS_VEHICLE_ENGINE_RUNNING, h)
    }

    fn reader_off(&self, why: &str) {
        self.reader.set(Reader::Off);
        self.host.log(
            LogLevel::Warn,
            &format!("[Realistic Damage] cannot read cars' own stiffness ({why}); taking it as 1.0"),
        );
    }

    /// Whether cars' own stiffness can be read on this build.
    pub fn can_read_stiffness(&self) -> bool {
        if self.reader.get() == Reader::Untried {
            let base = self.host.title_base();
            let memory = self.host.memory();
            let matches = base != 0
                && CHECKS.iter().all(|(at, want)| {
                    let mut got = [0u8; 16];
                    memory.read(base + at, &mut got) && got == *want
                });
            if matches {
                self.reader.set(Reader::Ready(base));
            } else {
                self.reader_off("game code differs from 1.0.2.1");
            }
        }
        matches!(self.reader.get(), Reader::Ready(_))
    }

    pub fn stiffness(&self, h: Handle) -> Option<f32> {
        if !self.can_read_stiffness() {
            return None;
        }
        let Reader::Ready(base) = self.reader.get() else {
            return None;
        };
        #[repr(C, align(16))]
        struct Aligned(Handle);
        let copy = Aligned(h);
        let memory = self.host.memory();
        // SAFETY: the code heads were checked; the setter calls both the same way on this thread.
        let entity = match unsafe { memory.call_win64(base + ENTITY_FN, &[(&raw const copy) as u64]) } {
            Ok(p) => p as usize,
            Err(signal) => {
                self.reader_off(&format!("entity lookup faulted, signal {signal}"));
                return None;
            }
        };
        if entity == 0 {
            return None;
        }
        let mut id = [0u8; 4];
        if !memory.read(entity + ENTITY_ID, &mut id) {
            return None;
        }
        // SAFETY: as above.
        let damage = match unsafe { memory.call_win64(base + DAMAGE_FN, &[u64::from(u32::from_le_bytes(id))]) } {
            Ok(p) => p as usize,
            Err(signal) => {
                self.reader_off(&format!("damage lookup faulted, signal {signal}"));
                return None;
            }
        };
        let mut v = [0u8; 4];
        if damage == 0 || !memory.read(damage + SCALE, &mut v) {
            return None;
        }
        Some(f32::from_le_bytes(v)).filter(|v| plausible(*v))
    }

    pub fn set_stiffness(&self, h: Handle, v: f32) -> bool {
        self.run(SET_VEHICLE_DEFORMATION_SCALE, &[h[0], h[1], f(v)])
    }

    pub fn parts_break(&self, h: Handle) -> bool {
        self.run(ENABLE_VEHICLE_PART_BREAKING, &[h[0], h[1], 1])
    }

    pub fn wheels_break(&self, h: Handle) -> bool {
        self.run(SET_VEHICLE_WHEELS_CAN_BREAK, &[h[0], h[1], 1])
            && self.run(SET_VEHICLE_CAN_DEFORM_WHEELS, &[h[0], h[1], 1])
    }

    /// (vehicle, group, amount, relative to max, add to current, culprit handle, damage type)
    pub fn add_engine_damage(&self, h: Handle, amount: f32) {
        self.run(SET_VEHICLE_PART_GROUP_DAMAGE, &[h[0], h[1], ENGINE_PART, f(amount), 1, 1, 0, 0, 0]);
    }

    pub fn add_body_damage(&self, h: Handle, amount: f32) {
        self.run(SET_VEHICLE_PART_GROUP_DAMAGE, &[h[0], h[1], BODY_PART, f(amount), 1, 1, 0, 0, 0]);
    }

    /// Exactly full damage; going past it is what sets an engine on fire.
    pub fn kill_engine(&self, h: Handle) {
        self.run(SET_VEHICLE_PART_GROUP_DAMAGE, &[h[0], h[1], ENGINE_PART, f(1.0), 1, 0, 0, 0, 0]);
    }

    /// Empty when the game has no list ready, which is normal while it loads.
    pub fn nearby_vehicles(&self, ped: Handle) -> Vec<Handle> {
        let mut out = Out([0; 8]);
        if !self.run(GET_PED_NEARBY_VEHICLES, &[ped[0], ped[1], out.0.as_mut_ptr() as u64]) {
            return Vec::new();
        }
        // SAFETY: `out` is a live local; volatile because the game wrote it through an integer address.
        let at = unsafe { std::ptr::read_volatile(out.0.as_ptr()) };
        if !(0x1_0000..1 << 47).contains(&at) {
            return Vec::new();
        }
        let memory = self.host.memory();
        let mut head = [0u8; HEAD];
        if !memory.read(at as usize, &mut head) {
            return Vec::new();
        }
        let mut data = vec![0u8; array_len(&head) * 16];
        if data.is_empty() || !memory.read(at as usize + HEAD, &mut data) {
            return Vec::new();
        }
        data.as_chunks::<16>()
            .0
            .iter()
            .map(|c| {
                let (mut a, mut b) = ([0; 8], [0; 8]);
                a.copy_from_slice(&c[..8]);
                b.copy_from_slice(&c[8..]);
                [u64::from_le_bytes(a), u64::from_le_bytes(b)]
            })
            .filter(|h| *h != NONE)
            .collect()
    }
}
