//! The whole mod in the pretend game of `sim.rs`.

use pengvin_mod::NativeMod;
use pengvin_mod::input::{self as inp, Pad};

use crate::RealisticDamage;
use crate::game::{Handle, NONE};
use crate::settings::*;
use crate::sim::Sim;

const TICKS_PER_SECOND: u32 = 50;

/// `h` drives for a while. Its body sleeps, as it does in the game when nothing touches it.
fn drive(g: &Sim, m: &RealisticDamage, h: Handle, mph: f32, ticks: u32) {
    g.with(h, |a| a.awake = false);
    g.go(h, mph);
    g.run(m, ticks);
}

/// It stops dead, and one tick goes by.
fn stop(g: &Sim, m: &RealisticDamage, h: Handle) {
    g.with(h, |a| a.awake = true);
    g.go(h, 0.0);
    g.tick(m);
}

fn crash(g: &Sim, m: &RealisticDamage, h: Handle) {
    drive(g, m, h, 65.0, 10);
    stop(g, m, h);
}

/// The obstacle holds, whatever the fold presses in.
fn hold(g: &Sim, m: &RealisticDamage, h: Handle, ticks: u32) {
    for _ in 0..ticks {
        g.tick(m);
        g.go(h, 0.0);
    }
}

fn with(settings: &[(usize, f32)]) -> (&'static Sim, Box<RealisticDamage>) {
    let g = Sim::new();
    let m = g.start();
    m.edit(|s| settings.iter().for_each(|(i, v)| s.put(*i, *v)));
    (g, m)
}

fn put(m: &RealisticDamage, i: usize, v: f32) {
    m.edit(|s| s.put(i, v));
}

#[test]
fn the_pretend_game_crashes_cars_like_the_real_one() {
    let (g, m) = with(&[]);
    let (mine, other) = (g.car(), g.car());
    g.using.set(mine);
    for h in [mine, other] {
        crash(g, &m, h);
        hold(g, &m, h, 2 * TICKS_PER_SECOND);
        let (writes, kills, _, pushes, _) = g.done(h);
        assert!(writes > 20 && kills == 1 && (pushes > 0) == (h == mine), "{:?}", g.done(h));
    }
    assert!(g.with(mine, |a| a.stiffness()) < 0.5 && g.with(other, |a| a.stiffness()) < 0.3);
    put(&m, ENABLED, 0.0);
    g.tick(&m);
    assert_eq!((g.with(mine, |a| a.stiffness()), g.with(other, |a| a.stiffness())), (1.0, 1.0));
}

#[test]
fn a_mission_car_is_let_go_in_the_middle_of_its_hit() {
    // switched off one tick after the hit, a while into it, and while the engine is about to die
    for ticks in [1, 10, 40] {
        for switch in [MISSION, NEARBY, ENABLED] {
            let (g, m) = with(&[(MISSION, 1.0)]);
            let car = g.car();
            g.with(car, |a| a.mission = true);
            crash(g, &m, car);
            hold(g, &m, car, ticks);
            let before = g.done(car);
            assert!(before.0 > 0 && before.1 == 0, "{before:?}");
            put(&m, switch, 0.0);
            hold(g, &m, car, 3 * TICKS_PER_SECOND);
            assert_eq!(g.done(car), before, "after {ticks} ticks, setting {switch}");
            assert_eq!(g.with(car, |a| a.stiffness()), 1.0);
        }
    }
}

#[test]
fn the_list_of_cars_does_not_outlive_a_break() {
    for loading in [false, true] {
        let (g, m) = with(&[(MISSION, 1.0)]);
        let car = g.car();
        g.with(car, |a| a.mission = true);
        drive(g, &m, car, 65.0, 40);
        if loading {
            g.ready.set(false);
        } else {
            put(&m, ENABLED, 0.0);
        }
        g.tick(&m);
        put(&m, MISSION, 0.0);
        g.tick(&m);
        put(&m, ENABLED, 1.0);
        g.ready.set(true);
        g.run(&m, 8);
        stop(g, &m, car);
        hold(g, &m, car, 2 * TICKS_PER_SECOND);
        assert_eq!(g.done(car), (0, 0, 0, 0, 0), "loading: {loading}");
    }
}

#[test]
fn a_car_can_join_and_leave_a_mission() {
    let (g, m) = with(&[]);
    let car = g.car();
    g.run(&m, 5);
    assert!(g.with(car, |a| a.stiffness()) < 1.0);
    g.with(car, |a| a.mission = true);
    g.run(&m, TICKS_PER_SECOND / 2 + 1);
    assert_eq!(g.with(car, |a| a.stiffness()), 1.0, "its own again by the next look");
    crash(g, &m, car);
    hold(g, &m, car, 2 * TICKS_PER_SECOND);
    assert_eq!(g.done(car), (0, 0, 0, 0, 0));
    // flagged between two looks: already the next hit does nothing
    g.with(car, |a| a.mission = false);
    drive(g, &m, car, 65.0, TICKS_PER_SECOND / 2 + 1);
    g.with(car, |a| a.mission = true);
    stop(g, &m, car);
    hold(g, &m, car, 5);
    assert_eq!(g.done(car), (0, 0, 0, 0, 0));
    // and in the middle of a hit
    g.with(car, |a| a.mission = false);
    g.run(&m, TICKS_PER_SECOND);
    crash(g, &m, car);
    let before = g.done(car);
    assert!(before.0 > 0, "an ordinary car again");
    g.with(car, |a| a.mission = true);
    hold(g, &m, car, 2 * TICKS_PER_SECOND);
    assert_eq!(g.done(car), before);
}

/// The kills of two cars and a boat.
fn kills(g: &Sim) -> Vec<u32> {
    g.cars.borrow().iter().map(|a| a.kills).collect()
}

#[test]
fn a_wrecked_car_dies_after_the_driver_got_out() {
    for (settings, dies) in [
        (&[][..], 1),
        // the car you are in is always changed, any other one only if that is wanted
        (&[(NEARBY, 0.0)], 0),
        (&[(WRECK, 0.0)], 0),
        // its driver's rules, not those for other cars
        (&[(NPC_WRECK, 0.0), (NPC_FOLD, 0.0)], 1),
    ] {
        // thrown out at once, got out a bit later, or right before the engine dies
        for (ticks, next) in [(0, false), (0, true), (20, false), (20, true), (45, false), (45, true)] {
            let (g, m) = with(settings);
            let (car, other) = (g.car(), g.car());
            g.using.set(car);
            crash(g, &m, car);
            hold(g, &m, car, ticks);
            g.using.set(if next { other } else { NONE });
            hold(g, &m, car, 5);
            // nothing goes on while the game is paused
            g.pause.set(1);
            g.run(&m, 5 * TICKS_PER_SECOND);
            assert_eq!(kills(g), [0, 0]);
            g.pause.set(0);
            hold(g, &m, car, 5 * TICKS_PER_SECOND);
            assert_eq!(kills(g), [dies, 0], "{settings:?}, after {ticks} ticks, into the next car: {next}");
        }
    }
}

#[test]
fn a_mission_car_left_after_a_wreck_is_left_alone() {
    for (mission, dies) in [(0.0, 0), (1.0, 1)] {
        // the engine would die 50 ticks after the hit
        for ticks in [0, 20, 40, 48] {
            let (g, m) = with(&[(MISSION, mission)]);
            let car = g.car();
            g.with(car, |a| a.mission = true);
            g.using.set(car);
            crash(g, &m, car);
            hold(g, &m, car, ticks);
            assert!(g.done(car).0 > 0, "it is the player's");
            g.using.set(NONE);
            // for a moment nobody can tell it from an ordinary car that was just left: the dent goes on
            hold(g, &m, car, TICKS_PER_SECOND / 2 + 1);
            let after = g.done(car);
            hold(g, &m, car, 5 * TICKS_PER_SECOND);
            assert_eq!(kills(g), [dies], "after {ticks} ticks");
            if dies == 0 {
                assert_eq!((g.done(car), g.with(car, |a| a.stiffness())), (after, 1.0));
            }
        }
    }
    // and it is not hit anew in that moment
    let (g, m) = with(&[]);
    let car = g.car();
    g.with(car, |a| a.mission = true);
    g.using.set(car);
    drive(g, &m, car, 65.0, TICKS_PER_SECOND);
    g.using.set(NONE);
    g.run(&m, 2);
    stop(g, &m, car);
    hold(g, &m, car, 2 * TICKS_PER_SECOND);
    assert_eq!(g.done(car), (0, 0, 0, 0, 0));
}

#[test]
fn a_wrecked_car_dies_although_someone_gets_in() {
    let (g, m) = with(&[]);
    let (car, other) = (g.car(), g.car());
    crash(g, &m, car);
    hold(g, &m, car, 20);
    g.using.set(car);
    g.pause.set(1);
    g.run(&m, 5 * TICKS_PER_SECOND);
    g.pause.set(0);
    assert_eq!(kills(g), [0, 0]);
    hold(g, &m, car, 5 * TICKS_PER_SECOND);
    assert_eq!(kills(g), [1, 0]);
    // out again and on in the other one: nothing is left over
    g.using.set(other);
    g.run(&m, 5 * TICKS_PER_SECOND);
    assert_eq!(kills(g), [1, 0]);
}

#[test]
fn getting_out_does_not_end_the_fold() {
    // nor does it take the rules for other cars
    let (g, m) = with(&[(NPC_FOLD, 0.0)]);
    let car = g.car();
    g.using.set(car);
    crash(g, &m, car);
    let hits = |g: &Sim| g.log.borrow().iter().filter(|l| l.contains("hit:")).count();
    assert_eq!(hits(g), 1);
    g.using.set(NONE);
    let writes = g.done(car).0;
    hold(g, &m, car, 20);
    assert_eq!((g.done(car).0, hits(g)), (writes + 20, 1), "the same hit goes on, every tick");
}

#[test]
fn a_car_that_is_gone_is_not_touched() {
    let (g, m) = with(&[]);
    let car = g.car();
    crash(g, &m, car);
    hold(g, &m, car, 20);
    g.with(car, |a| a.exists = false);
    g.run(&m, 5 * TICKS_PER_SECOND);
    assert_eq!((kills(g), g.stray.get()), (vec![0], 0));
}

#[test]
fn wrecks_switched_off_in_the_pause_menu_do_not_come() {
    let (g, m) = with(&[]);
    let car = g.car();
    g.using.set(car);
    crash(g, &m, car);
    hold(g, &m, car, 20);
    g.pause.set(1);
    put(&m, WRECK, 0.0);
    g.run(&m, 10);
    g.pause.set(0);
    hold(g, &m, car, 5 * TICKS_PER_SECOND);
    assert_eq!(kills(g), [0]);
}

/// Drives `boat` against something at `mph`.
fn ram(g: &Sim, m: &RealisticDamage, boat: Handle, mph: f32) {
    g.go(boat, mph);
    g.run(m, 10);
    g.with(boat, |a| a.collided = true);
    g.go(boat, 0.0);
    g.tick(m);
}

#[test]
fn a_boat_sinks_although_the_driver_is_thrown_off() {
    // at once, before the hit is measured, and while the engine is about to die
    for ticks in [0, 5, 40] {
        let (g, m) = with(&[]);
        let (boat, other) = (g.boat(), g.boat());
        g.using.set(boat);
        ram(g, &m, boat, 50.0);
        g.run(&m, ticks);
        g.using.set(NONE);
        g.pause.set(1);
        g.run(&m, TICKS_PER_SECOND);
        g.pause.set(0);
        g.run(&m, 5 * TICKS_PER_SECOND);
        assert_eq!((g.done(boat).4, kills(g)), (1, vec![1, 0]), "{ticks} ticks");
        assert_eq!(g.done(other), (0, 0, 0, 0, 0));
    }
    // half a wreck: the engine's share still arrives
    let (g, m) = with(&[]);
    let boat = g.boat();
    g.using.set(boat);
    ram(g, &m, boat, 20.0);
    g.using.set(NONE);
    g.run(&m, 5 * TICKS_PER_SECOND);
    let (hull, engine) = g.with(boat, |a| (a.hull, a.engine));
    assert!((hull - 0.5).abs() < 0.02 && (engine - 0.7).abs() < 0.02, "{hull} {engine}");
    // nobody at the wheel: whatever it bumps into from now on does nothing
    let before = g.done(boat);
    ram(g, &m, boat, 50.0);
    g.run(&m, 5 * TICKS_PER_SECOND);
    assert_eq!(g.done(boat), before);
    // not even while that share is still on its way
    let boat = g.boat();
    g.using.set(boat);
    ram(g, &m, boat, 20.0);
    g.run(&m, 18);
    g.using.set(NONE);
    ram(g, &m, boat, 50.0);
    g.run(&m, 5 * TICKS_PER_SECOND);
    assert!(g.done(boat).4 == 0 && (g.with(boat, |a| a.hull) - 0.5).abs() < 0.02);
}

#[test]
fn a_boat_is_known_even_if_boarding_takes_a_while() {
    let (g, m) = with(&[]);
    let boat = g.boat();
    // the game already names it while the player climbs in
    g.using.set(boat);
    g.seated.set(false);
    g.run(&m, 2 * TICKS_PER_SECOND);
    g.seated.set(true);
    ram(g, &m, boat, 20.0);
    g.run(&m, TICKS_PER_SECOND);
    assert!(g.with(boat, |a| a.hull) < 0.6);
}

#[test]
fn boats_switched_off_are_left_alone() {
    let (g, m) = with(&[]);
    let boat = g.boat();
    g.using.set(boat);
    ram(g, &m, boat, 50.0);
    g.run(&m, 30);
    assert_eq!(g.done(boat).4, 1);
    let before = g.done(boat);
    put(&m, BOATS, 0.0);
    g.run(&m, 5 * TICKS_PER_SECOND);
    assert_eq!(g.done(boat), before);
}

/// What the hits took off: how much damage the front bumper got, and the doors.
fn off(g: &Sim, h: Handle) -> (f32, Vec<u32>) {
    g.with(h, |a| (*a.parts.get(&0xFA22_2A71).unwrap_or(&0.0), a.doors.clone()))
}

#[test]
fn parts_come_off_where_a_car_is_hit() {
    let (g, m) = with(&[]);
    let (mine, other) = (g.car(), g.car());
    g.using.set(mine);
    for h in [mine, other] {
        // 65 mph into a post in front of the nose
        crash(g, &m, h);
        hold(g, &m, h, TICKS_PER_SECOND);
        let (bumper, doors) = off(g, h);
        assert!((bumper - 65.0 / 30.0).abs() < 0.05 && doors.is_empty(), "{bumper} {doors:?}");
        // harder: the bonnet as well
        drive(g, &m, h, 0.0, TICKS_PER_SECOND);
        drive(g, &m, h, 90.0, 10);
        stop(g, &m, h);
        hold(g, &m, h, TICKS_PER_SECOND);
        assert_eq!(off(g, h).1, [4]);
    }
}

/// What a truck or a bus hits is often no higher than a car's bonnet.
#[test]
fn a_truck_bends_around_a_low_post() {
    for tall in [1.0, 2.0, 3.5] {
        let (g, m) = with(&[]);
        let (mine, other) = (g.car(), g.car());
        g.using.set(mine);
        g.post_top.set(0.5);
        for h in [mine, other] {
            g.with(h, |a| a.shape(tall));
            crash(g, &m, h);
            hold(g, &m, h, TICKS_PER_SECOND);
            assert!(g.done(h).0 > 0 && off(g, h).0 > 1.0, "{tall} times as tall");
        }
    }
}

/// Comes to a stop over some ticks, like a real one.
fn brake(g: &Sim, m: &RealisticDamage, h: Handle, mph: f32, ticks: u32) {
    g.with(h, |a| a.awake = true);
    for n in (0..ticks).rev() {
        g.go(h, mph * n as f32 / ticks as f32);
        g.tick(m);
    }
}

#[test]
fn a_hit_counts_once_however_long_it_takes() {
    for ticks in [1, 3, 6] {
        let (g, m) = with(&[(FOLD, 0.0), (WRECK, 0.0)]);
        let car = g.car();
        g.using.set(car);
        drive(g, &m, car, 90.0, 10);
        brake(g, &m, car, 90.0, ticks);
        hold(g, &m, car, TICKS_PER_SECOND);
        let (bumper, doors) = off(g, car);
        assert!((bumper - 3.0).abs() < 0.05 && doors == [4], "{ticks}: {bumper} {doors:?}");
    }
}

#[test]
fn a_door_comes_off_where_the_side_is_hit() {
    for (fold, side, post, door) in [(0.0, 1.0, 0.5, 2), (1.0, 1.0, 0.5, 2), (0.0, -1.0, 0.5, 0), (0.0, -1.0, -0.9, 1)] {
        let (g, m) = with(&[(FOLD, fold)]);
        let car = g.car();
        g.using.set(car);
        g.post.set([side * 1.2, post]);
        // slides sideways into the post, first too slowly
        for (mph, doors) in [(25.0, vec![]), (45.0, vec![door])] {
            drive(g, &m, car, 0.0, TICKS_PER_SECOND);
            g.with(car, |a| (a.v, a.awake) = ([side * mph / crate::fold::MPH, 0.0, 0.0], false));
            g.run(&m, 10);
            stop(g, &m, car);
            hold(g, &m, car, TICKS_PER_SECOND);
            assert_eq!(off(g, car), (0.0, doors), "{fold} {side} {post} {mph}");
        }
    }
}

#[test]
fn a_car_is_watched_from_the_moment_it_is_left() {
    // jumped out of, right before it hits something; the game's list of cars around does not have it yet
    let (g, m) = with(&[]);
    let car = g.car();
    g.using.set(car);
    drive(g, &m, car, 65.0, TICKS_PER_SECOND);
    g.with(car, |a| a.listed = false);
    g.using.set(NONE);
    g.run(&m, 10);
    stop(g, &m, car);
    hold(g, &m, car, 2 * TICKS_PER_SECOND);
    assert!(g.done(car).0 > 0 && g.done(car).1 == 1, "{:?}", g.done(car));
}

#[test]
fn a_car_that_cannot_be_read_yet_has_to_wait() {
    let (g, m) = with(&[]);
    let car = g.car();
    g.with(car, |a| {
        a.loaded = false;
        a.set_stiffness(0.8);
    });
    g.run(&m, TICKS_PER_SECOND);
    assert_eq!(g.with(car, |a| a.stiffness()), 0.8);
    g.with(car, |a| a.loaded = true);
    g.run(&m, TICKS_PER_SECOND);
    assert!(g.with(car, |a| a.stiffness()) < 0.4);
    put(&m, ENABLED, 0.0);
    g.run(&m, 1);
    assert_eq!(g.with(car, |a| a.stiffness()), 0.8, "its own again");
}

#[test]
fn another_game_build_gets_only_the_multiplier() {
    let (g, m) = with(&[]);
    g.known_code.set(false);
    let (car, bike) = (g.car(), g.car());
    g.with(bike, |a| a.class = 8);
    for h in [car, bike] {
        crash(g, &m, h);
        hold(g, &m, h, 2 * TICKS_PER_SECOND);
        assert_eq!(g.done(h), (0, 0, 0, 0, 0));
    }
    assert!(g.with(car, |a| a.stiffness()) < 0.5 && g.with(bike, |a| a.stiffness()) == 1.0);
}

#[test]
fn what_has_no_bodywork_is_left_alone() {
    // motorbikes, bicycles, boats someone else sits in; one that is ridden, one that is met
    for class in [8, 13, 14] {
        for ridden in [true, false] {
            let (g, m) = with(&[(NPC_ENGINE, 1.0)]);
            let bike = g.car();
            g.with(bike, |a| a.class = class);
            g.using.set(if ridden { bike } else { NONE });
            for mph in [30.0, 65.0, 90.0] {
                drive(g, &m, bike, mph, 10);
                stop(g, &m, bike);
                hold(g, &m, bike, 2 * TICKS_PER_SECOND);
            }
            assert_eq!((g.done(bike), g.with(bike, |a| a.stiffness())), ((0, 0, 0, 0, 0), 1.0), "{class} {ridden}");
            assert_eq!((g.with(bike, |a| a.watched), g.looks.get()), (0, 0), "not even watched");
            // its engine can still fail like any other
            g.with(bike, |a| a.engine = 0.2);
            g.run(&m, 20 * TICKS_PER_SECOND);
            assert!(g.with(bike, |a| a.engine) < 0.2);
        }
    }
}

#[test]
fn slow_hits_add_up() {
    let (g, m) = with(&[]);
    let car = g.car();
    g.using.set(car);
    for n in 1..=3 {
        drive(g, &m, car, 15.0, 2 * TICKS_PER_SECOND);
        stop(g, &m, car);
        hold(g, &m, car, TICKS_PER_SECOND);
        assert!((off(g, car).0 - 0.5 * n as f32).abs() < 0.03, "{n}: {}", off(g, car).0);
    }
}

#[test]
fn parts_stay_on_where_they_are_switched_off() {
    // without folding too
    for fold in [0.0, 1.0] {
        let (g, m) = with(&[(PARTS, 0.0), (NPC_PARTS, 1.0), (FOLD, fold), (NPC_FOLD, fold), (WRECK, 0.0), (NPC_WRECK, 0.0)]);
        let (mine, other) = (g.car(), g.car());
        g.using.set(mine);
        for h in [mine, other] {
            crash(g, &m, h);
            hold(g, &m, h, TICKS_PER_SECOND);
        }
        assert_eq!(off(g, mine), (0.0, vec![]));
        assert!(off(g, other).0 > 1.0, "{:?}", off(g, other));
        // and other cars only as far as they may be changed at all
        put(&m, NPC_PARTS, 0.0);
        let before = off(g, other);
        drive(g, &m, other, 65.0, 2 * TICKS_PER_SECOND);
        stop(g, &m, other);
        hold(g, &m, other, TICKS_PER_SECOND);
        assert_eq!(off(g, other), before);
    }
}

#[test]
fn wheels_stay_on_where_they_may_not_break() {
    let can = |g: &Sim, h: Handle| g.with(h, |a| a.wheels);
    let (g, m) = with(&[(MISSION, 1.0)]);
    let (mine, other, protected) = (g.car(), g.car(), g.car());
    g.with(protected, |a| (a.mission, a.wheels) = (true, false));
    g.using.set(mine);
    let look = TICKS_PER_SECOND / 2 + 1;
    g.run(&m, look);
    assert!(can(g, mine) && can(g, other) && !can(g, protected), "as the game has them");
    put(&m, WHEELS, 0.0);
    g.run(&m, look);
    assert!(!can(g, mine) && can(g, other));
    put(&m, NPC_WHEELS, 0.0);
    g.run(&m, look);
    assert!(!can(g, mine) && !can(g, other));
    // every way out gives them back, except to the car the game protects itself
    put(&m, WHEELS, 1.0);
    g.run(&m, look);
    assert!(can(g, mine) && !can(g, other));
    put(&m, NEARBY, 0.0);
    g.run(&m, look);
    assert!(can(g, other) && !can(g, protected));
    put(&m, NEARBY, 1.0);
    put(&m, WHEELS, 0.0);
    g.run(&m, look);
    assert!(!can(g, mine) && !can(g, other));
    put(&m, ENABLED, 0.0);
    g.tick(&m);
    assert!(can(g, mine) && can(g, other) && !can(g, protected));
}

#[test]
fn cars_that_are_gone_are_forgotten() {
    let (g, m) = with(&[]);
    for _ in 0..300 {
        let car = g.car();
        g.run(&m, 1);
        g.run(&m, TICKS_PER_SECOND / 2);
        assert!(g.with(car, |a| a.stiffness()) < 1.0, "every new car is changed");
        g.with(car, |a| a.exists = false);
    }
    g.run(&m, TICKS_PER_SECOND);
    assert_eq!((crate::lock(&m.state).cars.len(), g.stray.get()), (0, 0));
}

// ---- the settings window

fn open(m: &RealisticDamage) -> bool {
    crate::lock(&m.page).open
}

fn enabled(m: &RealisticDamage) -> bool {
    m.set().on(ENABLED)
}

fn pad(g: &Sim, buttons: u32) {
    g.pads.borrow_mut()[5] = Some(Pad { buttons, ..Pad::default() });
}

#[test]
fn the_button_opens_the_window_where_pengvins_page_is_unknown() {
    for known_title in [true, false] {
        let g = Sim::new();
        g.known_title.set(known_title);
        let m = g.start();
        g.pause.set(1);
        g.run(&m, 10);
        assert!(!open(&m));
        g.press("settings");
        g.run(&m, 100);
        assert!(open(&m) && g.blocked.get());
        assert!(m.on_key(inp::VK_RETURN, true, 0, 0) && !enabled(&m));
        assert!(m.on_key(inp::VK_ESCAPE, true, 0, 0) && !open(&m));
        g.run(&m, 100);
        assert!(!open(&m) && !g.blocked.get() && !m.on_key(inp::VK_ESCAPE, true, 0, 0));
        // a second time, closed with the controller
        g.press("settings");
        g.run(&m, 3);
        pad(g, inp::PAD_B);
        g.tick(&m);
        assert!(!open(&m));
        // and with the game running again
        pad(g, 0);
        g.press("settings");
        g.run(&m, 3);
        assert!(open(&m));
        g.pause.set(0);
        g.run(&m, 3);
        assert_eq!(open(&m), !known_title, "only a known title says that it goes on");
    }
}

#[test]
fn the_window_follows_pengvins_page() {
    let g = Sim::new();
    let mut m = g.start();
    g.known_menu(&mut m);
    g.pause.set(1);
    g.run(&m, 3);
    assert!(!open(&m));
    *g.shown.borrow_mut() = vec![900, 901];
    g.run(&m, 3);
    assert!(!open(&m), "another mod's page");
    *g.shown.borrow_mut() = g.all_ids();
    g.tick(&m);
    assert!(open(&m));
    // the list is caught half built for a moment
    m.on_key(inp::VK_DOWN, true, 0, 0);
    g.shown.borrow_mut().clear();
    g.run(&m, 2);
    *g.shown.borrow_mut() = g.all_ids();
    g.run(&m, 2);
    m.on_key(inp::VK_RETURN, true, 0, 0);
    assert!(open(&m) && enabled(&m), "still on the second row");
    // closed by hand, it stays closed until the page is left
    m.on_key(inp::VK_ESCAPE, true, 0, 0);
    g.run(&m, 20);
    g.shown.borrow_mut().clear();
    g.tick(&m);
    *g.shown.borrow_mut() = g.all_ids();
    g.run(&m, 20);
    assert!(!open(&m));
    g.press("settings");
    g.run(&m, 20);
    assert!(open(&m), "or the button on it is pressed");
    m.on_key(inp::VK_ESCAPE, true, 0, 0);
    g.shown.borrow_mut().clear();
    g.run(&m, 20);
    *g.shown.borrow_mut() = g.all_ids();
    g.run(&m, 2);
    assert!(open(&m));
    // left by going on with the game
    g.pause.set(0);
    g.run(&m, 20);
    assert!(!open(&m));
}

#[test]
fn the_press_that_closes_the_window_does_nothing_behind_it() {
    let g = Sim::new();
    let mut m = g.start();
    g.known_menu(&mut m);
    g.pause.set(1);
    *g.shown.borrow_mut() = g.all_ids();
    g.run(&m, 3);
    assert!(open(&m));
    let reaches = |g: &Sim| {
        let mut p = Pad { buttons: inp::PAD_B, ..Pad::default() };
        m.on_gamepad(5, true, &mut p);
        p.buttons != 0 && !g.blocked.get()
    };
    pad(g, inp::PAD_B);
    for _ in 0..20 {
        g.tick(&m);
        assert!(!open(&m) && !reaches(g), "still the same press");
    }
    pad(g, 0);
    g.tick(&m);
    pad(g, inp::PAD_B);
    g.tick(&m);
    assert!(!open(&m) && reaches(g), "the next one is for PengVIn's page");
}

#[test]
fn the_press_that_opened_the_window_does_nothing_in_it() {
    let g = Sim::new();
    let m = g.start();
    g.pause.set(1);
    pad(g, inp::PAD_A);
    g.press("settings");
    g.run(&m, 30);
    assert!(open(&m) && enabled(&m));
    pad(g, 0);
    g.tick(&m);
    pad(g, inp::PAD_A);
    g.run(&m, 30);
    assert!(!enabled(&m), "the next one does, once");
    pad(g, 0);
    g.tick(&m);
    // Enter is still down, so the keyboard repeats it
    for repeats in 1..10 {
        assert!(m.on_key(inp::VK_RETURN, true, repeats, 0));
    }
    assert!(!enabled(&m));
    m.on_key(inp::VK_RETURN, true, 0, 0);
    assert!(enabled(&m));
    // the title gets nothing of all that
    let mut p = Pad { buttons: inp::PAD_A, left_trigger: 1.0, right_trigger: 1.0, ..Pad::default() };
    m.on_gamepad(5, true, &mut p);
    assert!(p.buttons == 0 && p.left_trigger == 0.0 && p.right_trigger == 0.0);
}

// ---- the settings on PengVIn's page

fn all_on_page(g: &Sim) -> Box<RealisticDamage> {
    let m = g.start();
    assert!(!g.has("your_car"));
    g.set("settings_menu", 1.0);
    g.tick(&m);
    let m = g.start();
    assert!(g.has("your_car") && !g.has("settings"));
    m
}

#[test]
fn pengvins_reset_goes_to_the_defaults_not_to_what_was_saved() {
    let g = Sim::new();
    let m = all_on_page(g);
    g.set("your_car", 5.5);
    g.set("fold_most", 25.0);
    g.set("parts", 0.0);
    g.tick(&m);
    assert_eq!((m.set().get(MINE), m.set().get(MOST), m.set().on(PARTS)), (5.5, 25.0, false));
    let m = g.start();
    g.tick(&m);
    assert_eq!((g.get("your_car"), g.get("fold_most"), g.get("parts")), (5.5, 25.0, 0.0), "kept");
    assert_eq!((m.set().get(MINE), m.set().get(MOST), m.set().on(PARTS)), (5.5, 25.0, false));
    for f in &FIELDS[MINE..] {
        g.reset(f.key);
    }
    g.tick(&m);
    assert_eq!((g.get("your_car"), g.get("fold_most"), g.get("parts")), (2.0, 30.0, 1.0));
    let mut want = Settings::default();
    want.put(MENU, 1.0);
    assert_eq!(m.set(), want);
    let m = g.start();
    g.tick(&m);
    assert_eq!((m.set(), g.get("your_car")), (want, 2.0));
}

#[test]
fn every_number_on_pengvins_page_says_its_unit_once() {
    let g = Sim::new();
    let _m = all_on_page(g);
    for f in &FIELDS {
        let label = g.label(f.key);
        let unit = match f.kind {
            Kind::Num(.., unit) => unit.trim(),
            _ => "",
        };
        assert_eq!(label.matches('(').count(), usize::from(!unit.is_empty()), "{label}");
        assert!(label.starts_with(f.label) && label[f.label.find('(').unwrap_or(f.label.len())..].contains(unit), "{label}");
    }
    assert_eq!((g.label("engine_below"), g.label("wear_100")), ("Starts failing below (%)".into(), "Extra wear at 62 mph (x)".into()));
}

#[test]
fn what_was_set_in_the_window_shows_on_pengvins_page_later() {
    let g = Sim::new();
    // values from a time when everything was on that page are old by now
    let m = all_on_page(g);
    g.set("fold_depth", 3.0);
    g.set("settings_menu", 0.0);
    g.tick(&m);
    let m = g.start();
    assert_eq!(m.set().get(DEPTH), 3.0);
    put(&m, DEPTH, 0.1);
    put(&m, MENU, 1.0);
    g.tick(&m);
    let m = g.start();
    g.tick(&m);
    assert_eq!((m.set().get(DEPTH), g.get("fold_depth")), (0.1, 0.1));
    let text = std::fs::read_to_string(g.file()).unwrap();
    assert!(text.contains("fold_depth = 0.1\n") && text.lines().count() == FIELDS.len(), "{text}");
}

#[test]
fn changes_from_pengvins_launcher_count() {
    for dynamic in [false, true] {
        let g = Sim::new();
        let m = all_on_page(g);
        g.set("wreck_mph", 80.0);
        g.tick(&m);
        drop(m);
        let mut text = std::fs::read_to_string(g.file()).unwrap().replace("wreck_mph = 80.0", "wreck_mph = 100.0");
        if dynamic {
            text = text.replace("settings_menu = 1", "settings_menu = 0");
        }
        std::fs::write(g.file(), text).unwrap();
        let m = g.start();
        g.tick(&m);
        assert_eq!((m.set().get(WRECK_MPH), g.has("wreck_mph")), (100.0, !dynamic));
        let m = g.start();
        assert_eq!(m.set().get(WRECK_MPH), 100.0);
    }
}

#[test]
fn quick_changes_settle() {
    let g = Sim::new();
    let m = all_on_page(g);
    g.set("fold_depth", 1.1);
    g.set("fold_depth", 1.2);
    g.set("enabled", 0.0);
    g.set("enabled", 1.0);
    g.run(&m, 3);
    let saves = g.saves.get();
    g.run(&m, 50);
    assert_eq!((g.saves.get(), g.get("fold_depth"), m.set().get(DEPTH), enabled(&m)), (saves, 1.2, 1.2, true));
}
