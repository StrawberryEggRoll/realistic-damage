//! The original's damage arithmetic and its nearby-car array layout.

/// The body stiffness that gives about `mult` times the base game's dents.
pub fn stiffness(own: f32, mult: f32) -> f32 {
    own / mult.powf(1.35)
}

/// One step of a failing engine: below `below` it loses below/minutes per minute times
/// idle + at100 * (speed / 100 km/h). Never raises health, never goes under 0.
pub fn engine_step(health: f32, below: f32, minutes: f32, idle: f32, at100: f32, speed: f32, dt: f32) -> f32 {
    if health <= 0.0 || health >= below || minutes <= 0.0 {
        return health;
    }
    let factor = idle + at100 * speed / 27.8;
    (health - below / (minutes * 60.0) * factor * dt).max(0.0)
}

/// A car's stiffness as the game had it, and what we did to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scale {
    /// The car's own value, before us.
    pub own: f32,
    /// What we asked for, and what the game held right after.
    pub asked: Option<f32>,
    pub held: f32,
}

fn differ(a: f32, b: f32) -> bool {
    (a - b).abs() > 1e-4
}

impl Scale {
    pub fn new(own: f32) -> Self {
        Self { own, asked: None, held: own }
    }

    /// The value to set now, if any. `now` is what the game holds (`None`: cannot be read). When
    /// it is no longer what we left there, the game or another mod set it, so it is the new own.
    pub fn update(&mut self, now: Option<f32>, mult: f32) -> Option<f32> {
        let mut changed = self.asked.is_none();
        if let Some(now) = now
            && differ(now, self.held)
        {
            self.own = now;
            self.held = now;
            changed = true;
        }
        let want = stiffness(self.own, mult);
        (changed || self.asked.is_none_or(|a| differ(a, want))).then_some(want)
    }

    pub fn set(&mut self, asked: f32, now: Option<f32>) {
        self.asked = Some(asked);
        self.held = now.unwrap_or(asked);
    }
}

pub fn plausible(v: f32) -> bool {
    v.is_finite() && v > 0.0 && v <= 100.0
}

pub const HEAD: usize = 0x28;

/// Script array header: u32 count at 0x08, u32 element size at 0x10 (16), data at 0x28.
/// Returns how many handles to read; 0 when it does not look like one.
pub fn array_len(head: &[u8; HEAD]) -> usize {
    let word = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let count = word(0x08) as usize;
    if word(0x10) == 16 && count <= 512 { count.min(64) } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.001, "{a} is not {b}");
    }

    #[test]
    fn stiffness_matches_the_original() {
        near(stiffness(1.0, 1.0), 1.0);
        near(stiffness(1.0, 2.0), 0.392);
        near(stiffness(0.5, 2.0), 0.196);
        near(stiffness(1.0, 0.5), 2.549);
    }

    #[test]
    fn a_cars_own_stiffness_survives() {
        let mut s = Scale::new(0.5);
        let want = s.update(Some(0.5), 2.0).unwrap();
        near(want, 0.196);
        s.set(want, Some(want));
        // seen again, any number of times: not softened twice
        for _ in 0..5 {
            assert_eq!(s.update(Some(want), 2.0), None);
        }
        // a new multiplier starts from the car's own value
        near(s.update(Some(want), 1.0).unwrap(), 0.5);
        near(s.own, 0.5);
        // the game put another value there (a repair, say)
        near(s.update(Some(0.8), 2.0).unwrap(), 0.8 * 0.392);
        near(s.own, 0.8);
    }

    #[test]
    fn a_value_the_game_limits_does_not_spiral() {
        let mut s = Scale::new(1.0);
        let want = s.update(Some(1.0), 20.0).unwrap();
        s.set(want, Some(0.1));
        assert_eq!(s.update(Some(0.1), 20.0), None);
        near(s.own, 1.0);
    }

    #[test]
    fn works_without_reading() {
        let mut s = Scale::new(1.0);
        let want = s.update(None, 2.0).unwrap();
        s.set(want, None);
        assert_eq!(s.update(None, 2.0), None);
    }

    #[test]
    fn engine_matches_the_original() {
        near(engine_step(0.9, 0.7, 5.0, 1.0, 0.5, 20.0, 0.5), 0.9);
        near(engine_step(0.0, 0.7, 5.0, 1.0, 0.5, 20.0, 0.5), 0.0);
        near(engine_step(0.5, 0.7, 5.0, 1.0, 0.5, 27.8, 60.0), 0.29);
        near(engine_step(0.5, 0.7, 5.0, 1.0, 0.5, 0.0, 60.0), 0.36);
        near(engine_step(0.01, 0.7, 5.0, 1.0, 0.5, 27.8, 60.0), 0.0);
    }

    #[test]
    fn array_header_uses_the_originals_layout() {
        let head = |count: u32, size: u32| {
            let mut h = [0u8; HEAD];
            h[8..12].copy_from_slice(&count.to_le_bytes());
            h[12..16].copy_from_slice(&32u32.to_le_bytes());
            h[16..20].copy_from_slice(&size.to_le_bytes());
            h
        };
        assert_eq!(array_len(&head(5, 16)), 5);
        assert_eq!(array_len(&head(0, 16)), 0);
        assert_eq!(array_len(&head(100, 16)), 64);
        assert_eq!(array_len(&head(600, 16)), 0);
        assert_eq!(array_len(&head(5, 8)), 0);
    }
}
