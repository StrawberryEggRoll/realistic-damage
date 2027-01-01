//! A car's soft body: a coarse cage of points that is awake during a hit and frozen afterwards
//! (addresses for 1.0.2.1), and the calls the fold needs. Only from the mod's tick.

use crate::crush::{Give, V3};
use crate::game::{DAMAGE_FN, ENTITY_FN, ENTITY_ID, Game, Handle, f};

pub const GET_ENTITY_VELOCITY: u64 = 0x27306B56B7FA2D4E;
pub const GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS: u64 = 0x4F1ED7B7E7660CD7;
pub const SET_ENTITY_VELOCITY: u64 = 0x91692E90E3664484;
pub const GET_ENTITY_BONE_INDEX_BY_NAME: u64 = 0x3893EDB145357016;
pub const GET_WORLD_POSITION_OF_ENTITY_BONE: u64 = 0xCB97E35A7D305AF1;
pub const GET_VEHICLE_CLASS: u64 = 0xB9A1D69F41F0839E;
pub const RAY: u64 = 0x5CE1AA79C886F927;
pub const RAY_RESULT: u64 = 0xAEF704E212175383;
pub const SMASH_VEHICLE_WINDOW: u64 = 0x6E20D1C36CF323AE;
pub const IS_PED_IN_ANY_BOAT: u64 = 0xF73BB8B4588F1292;
pub const HAS_ENTITY_COLLIDED_WITH_ANYTHING: u64 = 0x38B06F0020E78AE1;
pub const SET_BOAT_SINKS_WHEN_WRECKED: u64 = 0x5FEE15E29D592CE8;
pub const FRAG_FN: usize = 0x4E98AB0;
pub const HEADS: [(usize, [u8; 8]); 3] = [
    (ENTITY_FN, [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x76, 0x22]),
    (DAMAGE_FN, [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D]),
    (FRAG_FN, [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x37, 0x00, 0x00]),
];
const MAX_POINTS: usize = 1024;

#[repr(C, align(16))]
struct A16([u64; 2]);

/// `base + offset`, unless the base is null or the sum runs over.
fn within(base: usize, offset: usize) -> Option<usize> {
    if base == 0 { None } else { base.checked_add(offset) }
}

/// The same for entry `index` of a table with `size` bytes each.
fn entry(offset: usize, index: usize, size: usize) -> Option<usize> {
    index.checked_mul(size)?.checked_add(offset)
}

fn pack(v: V3) -> [u64; 2] {
    [f(v[0]) | f(v[1]) << 32, f(v[2])]
}

fn unpack(r: [u64; 2]) -> Option<V3> {
    let v = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
    v.iter().all(|c| c.is_finite()).then_some(v)
}

pub struct Pose {
    pub at: V3,
    pub axes: [V3; 3],
}

impl Pose {
    pub fn local(&self, v: V3) -> V3 {
        self.axes.map(|a| crate::crush::dot(a, v))
    }

    /// A place in the world, as seen from the car.
    pub fn inside(&self, p: V3) -> V3 {
        self.local(std::array::from_fn(|i| p[i] - self.at[i]))
    }

    pub fn world(&self, p: V3) -> V3 {
        std::array::from_fn(|i| self.at[i] + (0..3).map(|a| self.axes[a][i] * p[a]).sum::<f32>())
    }
}

/// The awake soft body of a car.
#[derive(Clone)]
pub struct Cage {
    pub live: usize,
    pub rest: Vec<V3>,
    /// How stiff its blocks are, if they are not all alike.
    pub give: Option<Give>,
}

impl Game {
    /// Whether this is the game build the addresses are for.
    pub fn can_fold(&self) -> bool {
        let base = self.host.title_base();
        base != 0
            && HEADS.iter().all(|(at, want)| {
                let mut got = [0u8; 8];
                self.host.memory().read(base + at, &mut got) && got == *want
            })
    }

    fn read<const N: usize>(&self, at: Option<usize>) -> Option<[u8; N]> {
        let mut b = [0u8; N];
        self.host.memory().read(at?, &mut b).then_some(b)
    }

    /// The pointer kept at `base + offset`; a null one is none.
    fn ptr(&self, base: usize, offset: usize) -> Option<usize> {
        let p = u64::from_le_bytes(self.read(within(base, offset))?) as usize;
        (p != 0).then_some(p)
    }

    fn u32(&self, base: usize, offset: usize) -> Option<u32> {
        self.read(within(base, offset)).map(u32::from_le_bytes)
    }

    pub fn velocity(&self, h: Handle) -> Option<V3> {
        unpack(self.call(GET_ENTITY_VELOCITY, &[h[0], h[1], u64::from(u32::MAX)])?)
    }

    pub fn set_velocity(&self, h: Handle, v: V3) {
        let v = pack(v);
        self.call::<1>(SET_ENTITY_VELOCITY, &[h[0], h[1], v[0], v[1]]);
    }

    fn offset(&self, h: Handle, v: V3) -> Option<V3> {
        let v = pack(v);
        unpack(self.call(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, &[h[0], h[1], v[0], v[1]])?)
    }

    pub fn pose(&self, h: Handle) -> Option<Pose> {
        let at = self.offset(h, [0.0; 3])?;
        let mut axes = [[0.0; 3]; 3];
        for (i, a) in axes.iter_mut().enumerate() {
            let mut unit = [0.0; 3];
            unit[i] = 1.0;
            let p = self.offset(h, unit)?;
            *a = std::array::from_fn(|k| p[k] - at[k]);
        }
        Some(Pose { at, axes })
    }

    /// Where the part of a car with this name is, in the world; none if it has no such part.
    pub fn bone(&self, h: Handle, name: u32) -> Option<V3> {
        let index = self.call::<1>(GET_ENTITY_BONE_INDEX_BY_NAME, &[h[0], h[1], u64::from(name)])?[0] as u32 as i32;
        (index >= 0).then(|| self.call(GET_WORLD_POSITION_OF_ENTITY_BONE, &[h[0], h[1], index as u64]))?.and_then(unpack)
    }

    /// Whether it has bodywork that bends. Motorbikes, bicycles and boats have none.
    pub fn bends(&self, h: Handle) -> bool {
        const NONE_OF: [u32; 3] = [8, 13, 14];
        self.call::<1>(GET_VEHICLE_CLASS, &h).is_none_or(|r| !NONE_OF.contains(&(r[0] as u32)))
    }

    fn dent(&self, h: Handle) -> Option<usize> {
        let base = self.host.title_base();
        let m = self.host.memory();
        let copy = A16(h);
        // SAFETY: code heads were checked; the game's own natives call these the same way here.
        let entity = unsafe { m.call_win64(base + ENTITY_FN, &[(&raw const copy) as u64]) }.ok()? as usize;
        if entity == 0 {
            return None;
        }
        let id = self.u32(entity, ENTITY_ID)?;
        // SAFETY: as above.
        let c01 = unsafe { m.call_win64(base + DAMAGE_FN, &[u64::from(id)]) }.ok()? as usize;
        if c01 == 0 {
            return None;
        }
        let owner = self.ptr(c01, 8)?;
        // SAFETY: as above.
        let frag = unsafe { m.call_win64(base + FRAG_FN, &[owner as u64]) }.ok()? as usize;
        if frag == 0 {
            return None;
        }
        self.ptr(frag, 0xE0)
    }

    /// The car's cage while a hit keeps it awake.
    pub fn cage(&self, h: Handle) -> Option<Cage> {
        let dent = self.dent(h)?;
        let w = self.ptr(dent, 0x18)?;
        let item = self.u32(self.ptr(dent, 0x38)?, 0)?;
        if item & 0x100 == 0 {
            return None; // not a part that bends
        }
        let id = self.u32(self.ptr(dent, 0x48)?, entry(0xC, (item & 0xFF) as usize, 0x260)?)?;
        let ids = self.ptr(self.ptr(w, 0x2F8)?, 8)?;
        let slot = self.u32(ids, entry(0, (id >> 16) as usize, 8)?)? >> 16;
        let body = self.ptr(self.ptr(w, 0x108)?, entry(0, slot as usize, 8)?)?;
        let count = self.u32(body, 0x24)? as usize;
        if !(8..=MAX_POINTS).contains(&count) {
            return None;
        }
        let first = self.u32(body, 0x38)? as usize;
        let shape = self.ptr(body, 0x18)?;
        let rest = self.points(self.ptr(shape, 0)?, count)?;
        let live = within(self.ptr(w, 0x150)?, entry(0, first, 16)?)?;
        Some(Cage { live, rest, give: self.give(shape, count) })
    }

    /// The blocks of a cage: eight corners each, then their size and how stiff they are.
    fn give(&self, shape: usize, points: usize) -> Option<Give> {
        const SIZE: usize = 44;
        let count = u16::from_le_bytes(self.read(within(shape, 0x58))?) as usize;
        if !(1..=MAX_POINTS).contains(&count) {
            return None;
        }
        let mut b = vec![0u8; count * SIZE];
        if !self.host.memory().read(self.ptr(shape, 0x50)?, &mut b) {
            return None;
        }
        let blocks = b.as_chunks::<SIZE>().0.iter().map(|c| {
            let corners = std::array::from_fn(|i| u16::from_le_bytes([c[2 * i], c[2 * i + 1]]));
            (corners, f32::from_le_bytes([c[20], c[21], c[22], c[23]]))
        });
        Give::new(&blocks.collect::<Vec<_>>(), points)
    }

    /// `count` points from `at`, if all of them can be read and make sense.
    pub fn points(&self, at: usize, count: usize) -> Option<Vec<V3>> {
        let mut b = vec![0u8; count * 16];
        if !self.host.memory().read(at, &mut b) {
            return None;
        }
        let v: Vec<V3> = b
            .as_chunks::<16>()
            .0
            .iter()
            .map(|c| std::array::from_fn(|i| f32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]])))
            .collect();
        v.iter().flatten().all(|x| x.is_finite() && x.abs() < 50.0).then_some(v)
    }

    pub fn write_points(&self, at: usize, points: &[V3]) -> bool {
        let mut b = Vec::with_capacity(points.len() * 16);
        for p in points {
            for v in [p[0], p[1], p[2], p[1]] {
                b.extend(v.to_le_bytes());
            }
        }
        // SAFETY: `at` is the live point array of a cage looked up in this same tick, and as many
        // points were just read from it.
        unsafe { self.host.memory().write(at, &b) }
    }

    /// Straight line through the world, ignoring the car: where it hits first.
    pub fn ray(&self, from: V3, to: V3, car: Handle) -> Option<V3> {
        const MAP_CARS_OBJECTS: u64 = 1 | 2 | 16;
        let (a, b) = (pack(from), pack(to));
        let id = self.call::<1>(RAY, &[a[0], a[1], b[0], b[1], MAP_CARS_OBJECTS, car[0], car[1], 7])?[0] as u32;
        if id == 0 {
            return None;
        }
        let (mut hit, mut end, mut normal, mut entity) = (A16([0; 2]), A16([0; 2]), A16([0; 2]), A16([0; 2]));
        let state = self.call::<1>(
            RAY_RESULT,
            &[
                u64::from(id),
                (&raw mut hit) as u64,
                (&raw mut end) as u64,
                (&raw mut normal) as u64,
                (&raw mut entity) as u64,
                0,
            ],
        )?[0] as u32;
        // SAFETY: live locals the game wrote through integer addresses.
        let (hit, end) = unsafe { (std::ptr::read_volatile(&raw const hit.0), std::ptr::read_volatile(&raw const end.0)) };
        (state == 2 && hit[0] & 0xFF != 0).then(|| unpack(end)).flatten()
    }

    /// Whether the player sits in a boat (jet skis count).
    pub fn in_boat(&self) -> bool {
        let ped = self.player();
        self.call::<1>(IS_PED_IN_ANY_BOAT, &ped).is_some_and(|r| r[0] & 0xFF != 0)
    }

    pub fn collided(&self, h: Handle) -> bool {
        self.call::<1>(HAS_ENTITY_COLLIDED_WITH_ANYTHING, &h).is_some_and(|r| r[0] & 0xFF != 0)
    }

    /// The game floods and sinks a boat with this set once its engine is dead.
    pub fn sinks_when_wrecked(&self, h: Handle) {
        self.call::<1>(SET_BOAT_SINKS_WHEN_WRECKED, &[h[0], h[1], 1]);
    }

    pub fn smash_window(&self, h: Handle, which: u64) {
        self.call::<1>(SMASH_VEHICLE_WINDOW, &[h[0], h[1], which]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_and_overflowing_addresses_are_refused() {
        assert_eq!(within(0, 0x18), None);
        assert_eq!(within(usize::MAX - 4, 8), None);
        assert_eq!(within(0x1000, 0x18), Some(0x1018));
        assert_eq!(entry(0xC, 3, 0x260), Some(0x72C));
        assert_eq!(entry(1, usize::MAX, 1), None);
        assert_eq!(entry(0, usize::MAX, 16), None);
    }
}
