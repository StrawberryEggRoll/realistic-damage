//! A stand-in for the game: one vehicle that goes as fast as the test says.

use std::cell::Cell;

use crate::body::{Cage, Pose};
use crate::crush::V3;
use crate::fold::World;
use crate::game::Handle;

pub struct Stand {
    speed: Cell<V3>,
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
}

impl Default for Stand {
    fn default() -> Self {
        Self {
            speed: Cell::default(),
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
        }
    }
}

impl Stand {
    pub fn go(&self, v: V3) {
        self.speed.set(v);
    }
}

fn shape() -> Vec<V3> {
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
        [1, 1]
    }
    fn can_fold(&self) -> bool {
        true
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
        (!self.asleep.get() && !self.boat.get()).then(|| Cage { live: 0x1000, rest: shape() })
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
