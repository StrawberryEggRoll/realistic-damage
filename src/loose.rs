//! What comes off a car where it is hit: bumpers, doors, the bonnet, the boot. The game can do all of it,
//! but its own crashes hardly ever get that far. (Wheels do come off by themselves once a car folds.)

use crate::crush::{V3, Way, dot};

/// Speed lost in one hit, mph, that takes the bumper off. Slower hits add up.
const BUMPER: f32 = 30.0;
/// The same for a door, and for the bonnet or the boot. These need one hit this hard.
const DOOR: f32 = 30.0;
const LID: f32 = 70.0;

/// The number the game knows a name by.
pub const fn id(name: &str) -> u32 {
    let (name, mut h, mut i) = (name.as_bytes(), 0_u32, 0);
    while i < name.len() {
        h = h.wrapping_add(name[i] as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// Falls off once its damage is full.
    Part(u32),
    /// The game's number for a door; 4 is the bonnet, 5 the boot.
    Door(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    pub name: &'static str,
    pub piece: Piece,
    pub mph: f32,
}

const fn part(name: &'static str) -> Loose {
    Loose { name, piece: Piece::Part(id(name)), mph: BUMPER }
}

const FRONT: [Loose; 3] = [part("bumperf"), part("grill"), part("platef")];
const REAR: [Loose; 2] = [part("bumperr"), part("plater")];
/// With the engine in the back, the bonnet is there and the boot in front.
const LIDS: [(&str, u32); 2] = [("bonnet", 4), ("boot", 5)];
/// Where each door hangs, and its handle.
const DOORS: [(&str, u32, u32, u32); 4] = [
    ("front door", 0, id("door_dside_f"), id("handle_dside_f")),
    ("rear door", 1, id("door_dside_r"), id("handle_dside_r")),
    ("front door", 2, id("door_pside_f"), id("handle_pside_f")),
    ("rear door", 3, id("door_pside_r"), id("handle_pside_r")),
];

/// What a hit can take off a car. `way`: where it was going, `touched`: where it was hit, `bone`: where
/// something on it is, if it has that; all in its own space.
pub fn loose(way: Way, touched: &[V3], bone: impl Fn(u32) -> Option<V3>) -> Vec<Loose> {
    let mut all = Vec::new();
    if way.d[1].abs() >= 0.5 {
        let front = way.d[1] > 0.0;
        all.extend(if front { &FRONT[..] } else { &REAR[..] });
        for (name, number) in LIDS {
            if bone(id(name)).is_some_and(|at| (at[1] > 0.0) == front) {
                all.push(Loose { name, piece: Piece::Door(number), mph: LID });
            }
        }
    }
    for (name, number, hinge, handle) in DOORS {
        let (Some(a), Some(b)) = (bone(hinge), bone(handle)) else { continue };
        // it faces what was hit (a van's rear doors are at its back), and was hit between hinge and handle
        let Some(out) = Way::new(b[1] - a[1], a[0] - b[0]).map(|n| n.d) else { continue };
        let faces = dot(out, way.d) * dot(out, a).signum() >= 0.5;
        let (a, b) = (dot(a, way.across), dot(b, way.across));
        if faces && touched.iter().any(|t| (a.min(b) - 0.1..=a.max(b) + 0.1).contains(&dot(*t, way.across))) {
            all.push(Loose { name, piece: Piece::Door(number), mph: DOOR });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::bone;

    /// A hit on the way `d` at these places of the body.
    fn names(d: [f32; 2], touched: &[[f32; 2]], bone: impl Fn(u32) -> Option<V3>) -> Vec<&'static str> {
        let touched: Vec<V3> = touched.iter().map(|t| [t[0], t[1], 0.0]).collect();
        loose(Way::new(d[0], d[1]).unwrap(), &touched, bone).iter().map(|l| l.name).collect()
    }

    /// A car with only these.
    fn only(all: &[(&str, [f32; 2])]) -> impl Fn(u32) -> Option<V3> {
        move |name| all.iter().find(|(n, _)| id(n) == name).map(|(_, p)| [p[0], p[1], 0.0])
    }

    #[test]
    fn parts_have_the_games_numbers() {
        // read from the game's own list of a car's parts
        assert_eq!([id("bumperf"), id("bumperr"), id("grill"), id("platef"), id("plater")], [0xFA22_2A71, 0xB378_9D13, 0xF7DF_3BD4, 0xF2BF_2AF4, 0xF840_B5C3]);
    }

    #[test]
    fn only_what_was_hit_comes_off() {
        let front = ["bumperf", "grill", "platef", "bonnet"];
        assert_eq!(names([0.0, 1.0], &[[0.0, 2.4]], bone), front);
        assert_eq!(names([0.5, 0.85], &[[0.9, 2.4]], bone), front);
        assert_eq!(names([0.0, -1.0], &[[0.8, -2.6]], bone), ["bumperr", "plater", "boot"]);
        // in the side: by a door, by a wheel, by a whole nose, by something already deep in the car
        assert_eq!(names([1.0, 0.0], &[[0.96, 0.5]], bone), ["front door"]);
        assert_eq!(names([-1.0, 0.0], &[[-0.96, -0.9]], bone), ["rear door"]);
        assert_eq!(names([-1.0, 0.1], &[[-0.96, 1.3]], bone), [""; 0]);
        assert_eq!(names([1.0, 0.0], &[[0.96, 0.4], [0.96, -0.4], [0.96, -1.3]], bone), ["front door", "rear door"]);
        assert_eq!(names([1.0, 0.0], &[[0.3, 0.5]], bone), ["front door"]);
        // sliding: at the front door, and with the nose
        assert_eq!(names([0.9, 0.44], &[[0.96, 0.3]], bone), ["front door"]);
        assert_eq!(names([0.9, 0.44], &[[0.96, 2.3]], bone), [""; 0]);
        // where it was hit is not known
        assert_eq!(names([0.0, 1.0], &[], bone), front);
        assert_eq!(names([1.0, 0.0], &[], bone), [""; 0]);
    }

    #[test]
    fn each_side_has_its_own_doors() {
        let number = |x: f32| loose(Way::new(x, 0.0).unwrap(), &[[x, 0.0, 0.0]], bone)[0].piece;
        assert_eq!((number(-1.0), number(1.0)), (Piece::Door(0), Piece::Door(2)));
    }

    #[test]
    fn every_kind_of_car_loses_its_own_doors() {
        // engine in the back: the lid in front is the boot
        let sporty = only(&[("bonnet", [0.0, -0.7]), ("boot", [0.0, 1.38])]);
        assert_eq!(names([0.0, 1.0], &[[0.0, 2.3]], &sporty), ["bumperf", "grill", "platef", "boot"]);
        assert_eq!(names([0.0, -1.0], &[[0.0, -2.3]], &sporty), ["bumperr", "plater", "bonnet"]);
        // a van's rear doors open to the back
        let van = only(&[("door_dside_f", [-1.1, 1.48]), ("handle_dside_f", [-1.12, 0.4]), ("door_dside_r", [-1.03, -2.6]), ("handle_dside_r", [-0.1, -2.67])]);
        assert_eq!(names([0.0, -1.0], &[[-0.6, -2.7]], &van), ["bumperr", "plater", "rear door"]);
        assert_eq!(names([0.0, -1.0], &[[0.6, -2.7]], &van), ["bumperr", "plater"]);
        assert_eq!(names([-1.0, 0.0], &[[-1.1, -2.6]], &van), [""; 0]);
        assert_eq!(names([-1.0, 0.0], &[[-1.1, 0.9], [-1.1, -2.6]], &van), ["front door"]);
        // a truck's doors sit far in front, a bus has none with a handle
        let truck = only(&[("door_pside_f", [0.98, 3.12]), ("handle_pside_f", [1.03, 2.1])]);
        assert_eq!(names([1.0, 0.0], &[[1.0, 0.2]], &truck), [""; 0]);
        assert_eq!(names([1.0, 0.0], &[[1.0, 2.5]], &truck), ["front door"]);
        assert_eq!(names([1.0, 0.0], &[[1.0, 5.0]], only(&[("door_dside_f", [1.07, 5.6])])), [""; 0]);
    }
}
