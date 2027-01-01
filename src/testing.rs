//! A stand-in for the game: one vehicle that goes as fast as the test says.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use crate::body::{Cage, Pose};
use crate::crush::V3;
use crate::fold::{Others, Rules, Sides, World};
use crate::game::{Handle, NONE};

/// The same rules for every car, and all of them may be changed.
pub fn all(r: Rules) -> Sides {
    Sides { mine: r, others: r, who: Others { nearby: true, mission: true } }
}

pub struct Stand {
    speed: Cell<V3>,
    /// The player is not in it.
    pub on_foot: Cell<bool>,
    pub boat: Cell<bool>,
    pub touching: Cell<bool>,
    /// The body does not wake up, as when a script stops the car.
    pub asleep: Cell<bool>,
    /// The live points read as nonsense.
    pub garbage: Cell<bool>,
    /// Writes fail.
    pub locked: Cell<bool>,
    pub writes: Cell<u32>,
    pub pushed: Cell<u32>,
    pub killed: Cell<u32>,
    pub engine: Cell<f32>,
    pub body: Cell<f32>,
    pub sinks: Cell<bool>,
    /// The damage each part was given.
    pub parts: RefCell<BTreeMap<u32, f32>>,
    /// The doors that were broken off.
    pub doors: RefCell<Vec<u32>>,
}

impl Default for Stand {
    fn default() -> Self {
        Self {
            speed: Cell::default(),
            on_foot: Cell::default(),
            boat: Cell::default(),
            touching: Cell::default(),
            asleep: Cell::default(),
            garbage: Cell::default(),
            locked: Cell::default(),
            writes: Cell::default(),
            pushed: Cell::default(),
            killed: Cell::default(),
            engine: Cell::new(1.0),
            body: Cell::new(1.0),
            sinks: Cell::default(),
            parts: RefCell::default(),
            doors: RefCell::default(),
        }
    }
}

impl Stand {
    pub fn go(&self, v: V3) {
        self.speed.set(v);
    }
}

/// Doors with their handles, bonnet and boot, where a real four-door car has them.
pub const BONES: [(&str, V3); 10] = [
    ("door_dside_f", [-0.82, 0.75, 0.3]),
    ("handle_dside_f", [-0.80, -0.16, 0.4]),
    ("door_dside_r", [-0.79, -0.34, 0.3]),
    ("handle_dside_r", [-0.78, -1.21, 0.4]),
    ("door_pside_f", [0.82, 0.75, 0.3]),
    ("handle_pside_f", [0.80, -0.16, 0.4]),
    ("door_pside_r", [0.79, -0.34, 0.3]),
    ("handle_pside_r", [0.78, -1.21, 0.4]),
    ("bonnet", [0.0, 0.79, 0.6]),
    ("boot", [0.0, -1.89, 0.6]),
];

pub fn bone(name: u32) -> Option<V3> {
    BONES.iter().find(|(n, _)| crate::loose::id(n) == name).map(|(_, at)| *at)
}

pub fn shape() -> Vec<V3> {
    let mut v = Vec::new();
    for z in [-0.16, 0.41, 1.0] {
        for y in [-2.6, -1.6, -0.6, 0.4, 1.4, 2.4] {
            v.extend([-0.96, -0.37, 0.37, 0.96].map(|x| [x, y, z]));
        }
    }
    v
}

impl World for Stand {
    fn log(&self, _: &str) {}
    fn car(&self) -> Handle {
        if self.on_foot.get() { NONE } else { [1, 1] }
    }
    fn exists(&self, _: Handle) -> bool {
        true
    }
    fn mission(&self, _: Handle) -> bool {
        false
    }
    fn can_fold(&self) -> bool {
        true
    }
    fn bends(&self, _: Handle) -> bool {
        true
    }
    fn bone(&self, _: Handle, name: u32) -> Option<V3> {
        bone(name)
    }
    fn velocity(&self, _: Handle) -> Option<V3> {
        Some(self.speed.get())
    }
    fn set_velocity(&self, _: Handle, v: V3) {
        self.pushed.set(self.pushed.get() + 1);
        self.go(v);
    }
    fn pose(&self, _: Handle) -> Option<Pose> {
        Some(Pose { at: [0.0; 3], axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] })
    }
    fn cage(&self, _: Handle) -> Option<Cage> {
        (!self.asleep.get() && !self.boat.get()).then(|| Cage { live: 0x1000, rest: shape(), give: None })
    }
    fn points(&self, at: usize, count: usize) -> Option<Vec<V3>> {
        assert_eq!((at, count), (0x1000, shape().len()));
        (!self.garbage.get()).then(shape)
    }
    fn write_points(&self, at: usize, points: &[V3]) -> bool {
        assert_eq!((at, points.len()), (0x1000, shape().len()));
        assert!(points.iter().flatten().all(|v| v.is_finite()));
        self.writes.set(self.writes.get() + 1);
        !self.locked.get()
    }
    /// A pole right in front of the nose.
    fn ray(&self, from: V3, _: V3, _: Handle) -> Option<V3> {
        (from[0].abs() < 0.2).then_some([from[0], 2.45, from[2]])
    }
    fn smash_window(&self, _: Handle, _: u64) {}
    fn damage_part(&self, _: Handle, part: u32, share: f32) {
        *self.parts.borrow_mut().entry(part).or_default() += share;
    }
    fn break_door(&self, _: Handle, door: u32) {
        self.doors.borrow_mut().push(door);
    }
    fn engine_health(&self, _: Handle) -> Option<f32> {
        Some(self.engine.get())
    }
    /// Taken five times over, as the game does.
    fn add_engine_damage(&self, _: Handle, amount: f32) {
        self.engine.set((self.engine.get() - amount * 5.0).max(0.0));
    }
    fn kill_engine(&self, _: Handle) {
        self.engine.set(0.0);
        self.killed.set(self.killed.get() + 1);
    }
    fn in_boat(&self) -> bool {
        self.boat.get()
    }
    fn collided(&self, _: Handle) -> bool {
        self.touching.get()
    }
    fn body_damage(&self, _: Handle) -> Option<f32> {
        Some(1.0 - self.body.get())
    }
    fn add_body_damage(&self, _: Handle, amount: f32) {
        self.body.set((self.body.get() - amount).max(0.0));
    }
    fn sinks_when_wrecked(&self, _: Handle) {
        self.sinks.set(true);
    }
}
