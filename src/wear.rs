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

/// The part of what is still missing that is sent at a time. The game takes engine damage about
/// five times over (measured on cars and boats alike) and may show it a few ticks late, so sending
/// all of it wore engines down in a fifth of the time that was set.
const SEND: f32 = 0.04;

/// Engine damage to send now, so the health the game reports comes down to `target`. The last bit
/// is left: only `kill_engine` takes that, exactly.
pub fn engine_send(health: f32, target: f32) -> f32 {
    (health - target.max(0.01)).max(0.0) * SEND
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
    /// For a car seen for the first time, holding `now`. The game swaps a parked car for a fresh
    /// one that keeps its stiffness, so a value that was set here before (`ours`) isn't its own.
    pub fn first(now: f32, ours: &[(f32, f32)]) -> Self {
        let own = ours.iter().rev().find(|(held, _)| !differ(*held, now)).map_or(now, |(_, own)| *own);
        Self { own, asked: None, held: now }
    }

    /// Remembers what this car was given, for `first`.
    pub fn remember(&self, ours: &mut Vec<(f32, f32)>) {
        ours.retain(|(held, _)| differ(*held, self.held));
        if ours.len() >= 64 {
            ours.remove(0);
        }
        ours.push((self.held, self.own));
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

/// Seconds of game time since the last look; 0 while the game's own timer stands still.
#[derive(Default)]
pub struct Clock(Option<i32>);

impl Clock {
    /// `None`: not in the game right now, so the next look starts afresh.
    pub fn step(&mut self, now: Option<i32>) -> f32 {
        let before = std::mem::replace(&mut self.0, now);
        match (before, now) {
            (Some(before), Some(now)) => (now.wrapping_sub(before) as f32 / 1000.0).clamp(0.0, 0.5),
            _ => 0.0,
        }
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

    /// Runs a failing engine in a game that takes `gain` times what it is sent and shows it `late`
    /// ticks later; the seconds until it is down to the last bit.
    fn seconds_to_die(gain: f32, late: usize) -> f32 {
        let (mut real, mut target, mut t) = (0.69_f32, 0.69_f32, 0.0);
        let mut shown = std::collections::VecDeque::from(vec![real; late + 1]);
        while real > 0.012 {
            t += 1.0 / 60.0;
            target = engine_step(target, 0.7, 7.0, 0.2, 0.2, 27.8, 1.0 / 60.0);
            let health = shown.pop_front().unwrap();
            if health - target > 0.0003 {
                real -= engine_send(health, target) * gain;
            }
            assert!(real > target - 0.02, "never faster than planned: {real} {target}");
            shown.push_back(real);
            assert!(t < 3_000.0);
        }
        t
    }

    #[test]
    fn an_engine_lasts_as_long_as_set_however_hard_the_game_takes_it() {
        // 7 minutes at wear x1; here x0.4
        for (gain, late) in [(1.0, 0), (1.0, 3), (5.0, 0), (5.0, 3), (7.0, 3)] {
            let t = seconds_to_die(gain, late);
            let set = 420.0 / 0.4 * (0.69 - 0.012) / 0.7;
            assert!((t / set - 1.0).abs() < 0.01, "gain {gain}, {late} late: {t} s, not {set}");
        }
    }

    #[test]
    fn a_swapped_car_is_not_softened_twice() {
        let mut ours = Vec::new();
        let mut give = |now: f32, mult: f32| {
            let mut s = Scale::first(now, &ours);
            let want = s.update(Some(now), mult).unwrap();
            s.set(want, Some(want));
            s.remember(&mut ours);
            (s.own, want)
        };
        let (_, soft) = give(1.0, 3.0);
        assert_eq!(give(soft, 3.0), (1.0, soft), "the same car under a new handle");
        let (own, yours) = give(soft, 2.0);
        assert!(own == 1.0 && yours > soft, "and when it becomes the player's");
        assert_eq!(give(0.6, 3.0).0, 0.6, "a car the game made softer keeps that");
    }

    #[test]
    fn a_frozen_timer_gives_no_time() {
        let mut c = Clock::default();
        assert_eq!(c.step(Some(1_000)), 0.0);
        near(c.step(Some(1_016)), 0.016);
        assert_eq!(c.step(Some(1_016)), 0.0);
        assert_eq!(c.step(Some(1_016)), 0.0);
        near(c.step(Some(1_032)), 0.016);
        assert_eq!(c.step(None), 0.0);
        assert_eq!(c.step(Some(90_000)), 0.0, "the time spent loading does not count");
        assert_eq!(c.step(Some(10)), 0.0, "an older save's timer may be lower");
    }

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
        let mut s = Scale::first(0.5, &[]);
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
        let mut s = Scale::first(1.0, &[]);
        let want = s.update(Some(1.0), 20.0).unwrap();
        s.set(want, Some(0.1));
        assert_eq!(s.update(Some(0.1), 20.0), None);
        near(s.own, 1.0);
    }

    #[test]
    fn works_without_reading() {
        let mut s = Scale::first(1.0, &[]);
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
