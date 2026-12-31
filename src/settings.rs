//! Every setting: its name, its range and its default. They are kept in `<data dir>/settings.toml`;
//! only the first two are also PengVIn's to remember.

use std::path::Path;

#[derive(Clone, Copy)]
pub enum Kind {
    Bool,
    Choice(&'static [&'static str]),
    /// Lowest, highest, step, unit.
    Num(f32, f32, f32, &'static str),
}

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    default: f32,
}

pub const ENABLED: usize = 0;
pub const MENU: usize = 1;
pub const MINE: usize = 2;
pub const FOLD: usize = 3;
pub const DEPTH: usize = 4;
pub const AREA: usize = 5;
pub const MOST: usize = 6;
pub const FROM: usize = 7;
pub const WRECK: usize = 8;
pub const WRECK_MPH: usize = 9;
pub const PARTS: usize = 10;
pub const WHEELS: usize = 11;
pub const ENGINE: usize = 12;
pub const BELOW: usize = 13;
pub const MINUTES: usize = 14;
pub const IDLE: usize = 15;
pub const AT100: usize = 16;
pub const GASP: usize = 17;
pub const BOATS: usize = 18;
pub const BOAT_MPH: usize = 19;
pub const NEARBY: usize = 20;
pub const OTHERS: usize = 21;
pub const NPC_FOLD: usize = 22;
pub const NPC_DEPTH: usize = 23;
pub const NPC_AREA: usize = 24;
pub const NPC_MOST: usize = 25;
pub const NPC_FROM: usize = 26;
pub const NPC_PARTS: usize = 27;
pub const NPC_WHEELS: usize = 28;
pub const NPC_WRECK: usize = 29;
pub const NPC_WRECK_MPH: usize = 30;
pub const NPC_ENGINE: usize = 31;
pub const NPC_BELOW: usize = 32;
pub const NPC_MINUTES: usize = 33;
pub const MISSION: usize = 34;

/// In the order of the Compatible page.
#[rustfmt::skip]
pub static FIELDS: [Field; 35] = [
    Field { key: "enabled", label: "Enabled", help: "Switches the whole mod on or off.", kind: Kind::Bool, default: 1.0 },
    Field { key: "settings_menu", label: "Settings menu", help: "Dynamic shows only the settings that apply, in this window. Compatible puts every setting on the PengVIn page. A change applies the next time the game starts.", kind: Kind::Choice(&["Dynamic", "Compatible"]), default: 0.0 },
    Field { key: "your_car", label: "Your car deformation", help: "1x is the base game. Below that it is stiffer.", kind: Kind::Num(0.5, 20.0, 0.25, "x"), default: 2.0 },
    Field { key: "fold", label: "Your car folds around what it hits", help: "A pole leaves a deep notch, a wall flattens the whole front.", kind: Kind::Bool, default: 1.0 },
    Field { key: "fold_depth", label: "Fold depth", help: "1x is about 0.9 m at 60 mph.", kind: Kind::Num(0.0, 3.0, 0.1, "x"), default: 1.0 },
    Field { key: "fold_area", label: "Fold area", help: "How much of the body one hit bends. Higher is more of the car.", kind: Kind::Num(0.5, 3.0, 0.25, "x"), default: 1.0 },
    Field { key: "fold_most", label: "Deepest fold (% of the car)", help: "However hard the hit, it stops here.", kind: Kind::Num(10.0, 40.0, 5.0, "%"), default: 30.0 },
    Field { key: "fold_from", label: "Folds from", help: "Slower hits stay as the game does them.", kind: Kind::Num(5.0, 60.0, 1.0, " mph"), default: 12.0 },
    Field { key: "wreck", label: "Hard hits wreck your car", help: "The engine dies right away. Works without folding too.", kind: Kind::Bool, default: 1.0 },
    Field { key: "wreck_mph", label: "Wreck speed", help: "Speed lost in one hit that kills the engine.", kind: Kind::Num(10.0, 200.0, 5.0, " mph"), default: 60.0 },
    Field { key: "parts", label: "Parts break off", help: "Bumpers, doors and bonnets can come off your car.", kind: Kind::Bool, default: 1.0 },
    Field { key: "wheels", label: "Wheels can break", help: "Wheels can bend and break off on heavy hits.", kind: Kind::Bool, default: 1.0 },
    Field { key: "engine", label: "Damaged engine keeps failing", help: "A badly damaged engine wears down while it runs, until it dies.", kind: Kind::Bool, default: 1.0 },
    Field { key: "engine_below", label: "Starts failing below", help: "The game warns at 70%.", kind: Kind::Num(1.0, 99.0, 1.0, "%"), default: 70.0 },
    Field { key: "engine_minutes", label: "Dies after", help: "Minutes of driving at wear 1x, from the moment it starts failing until it dies.", kind: Kind::Num(0.5, 60.0, 0.5, " min"), default: 7.0 },
    Field { key: "wear_idle", label: "Wear when idling", help: "How fast it wears standing still. Other cars use this too if their engines keep failing.", kind: Kind::Num(0.0, 10.0, 0.1, "x"), default: 0.2 },
    Field { key: "wear_100", label: "Extra wear at 62 mph", help: "Added at 62 mph, the faster the more. Other cars use this too if their engines keep failing.", kind: Kind::Num(0.0, 10.0, 0.1, "x"), default: 0.2 },
    Field { key: "last_gasp", label: "Last gasp", help: "How long it hangs on at the bottom before it dies. Other cars use this too if their engines keep failing.", kind: Kind::Num(0.0, 120.0, 1.0, " s"), default: 15.0 },
    Field { key: "boats", label: "Boats take damage too", help: "Hard hits hurt your boat's hull and engine until it sinks. Hulls can't bend.", kind: Kind::Bool, default: 1.0 },
    Field { key: "boat_mph", label: "Boat wreck speed", help: "Speed lost in one hit that sinks it. Slower hits add up.", kind: Kind::Num(10.0, 200.0, 5.0, " mph"), default: 40.0 },
    Field { key: "nearby", label: "Change other cars too", help: "Off: only the car you are in is changed.", kind: Kind::Bool, default: 1.0 },
    Field { key: "other_cars", label: "Other cars deformation", help: "1x is the base game. Below that they are stiffer.", kind: Kind::Num(0.5, 20.0, 0.25, "x"), default: 3.0 },
    Field { key: "npc_fold", label: "Other cars fold", help: "They bend around what they hit, and where they are hit.", kind: Kind::Bool, default: 1.0 },
    Field { key: "npc_fold_depth", label: "Other cars fold depth", help: "1x is about 0.9 m at 60 mph.", kind: Kind::Num(0.0, 3.0, 0.1, "x"), default: 1.0 },
    Field { key: "npc_fold_area", label: "Other cars fold area", help: "How much of the body one hit bends. Higher is more of the car.", kind: Kind::Num(0.5, 3.0, 0.25, "x"), default: 1.0 },
    Field { key: "npc_fold_most", label: "Other cars deepest fold (% of the car)", help: "However hard the hit, it stops here.", kind: Kind::Num(10.0, 40.0, 5.0, "%"), default: 30.0 },
    Field { key: "npc_fold_from", label: "Other cars fold from", help: "Slower hits stay as the game does them.", kind: Kind::Num(5.0, 60.0, 1.0, " mph"), default: 12.0 },
    Field { key: "npc_parts", label: "Other cars lose parts", help: "Bumpers, doors and bonnets can come off.", kind: Kind::Bool, default: 1.0 },
    Field { key: "npc_wheels", label: "Other cars lose wheels", help: "Wheels can bend and break off on heavy hits.", kind: Kind::Bool, default: 1.0 },
    Field { key: "npc_wreck", label: "Hard hits wreck other cars", help: "Their engine dies right away in a really hard hit. Otherwise it keeps running.", kind: Kind::Bool, default: 1.0 },
    Field { key: "npc_wreck_mph", label: "Other cars wreck speed", help: "Speed lost in one hit that kills their engine.", kind: Kind::Num(10.0, 200.0, 5.0, " mph"), default: 60.0 },
    Field { key: "npc_engine", label: "Their damaged engines keep failing", help: "Off, so traffic does not slowly die after a crash. On, it wears down like yours.", kind: Kind::Bool, default: 0.0 },
    Field { key: "npc_engine_below", label: "Theirs start failing below", help: "The game warns at 70%.", kind: Kind::Num(1.0, 99.0, 1.0, "%"), default: 70.0 },
    Field { key: "npc_engine_minutes", label: "Theirs die after", help: "Minutes of driving at wear 1x until they die.", kind: Kind::Num(0.5, 60.0, 0.5, " min"), default: 7.0 },
    Field { key: "mission", label: "Mission cars too", help: "Also change cars that belong to a mission. The car you drive is always included.", kind: Kind::Bool, default: 0.0 },
];

/// The values, in the order of [`FIELDS`]; a switch is 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings([f32; FIELDS.len()]);

impl Default for Settings {
    fn default() -> Self {
        Self(std::array::from_fn(|i| FIELDS[i].default))
    }
}

impl Settings {
    pub fn get(&self, i: usize) -> f32 {
        self.0[i]
    }

    pub fn on(&self, i: usize) -> bool {
        self.0[i] != 0.0
    }

    /// Stores a value, held to the range the setting has.
    pub fn put(&mut self, i: usize, v: f32) {
        let (lo, hi) = match FIELDS[i].kind {
            Kind::Bool => (0.0, 1.0),
            Kind::Choice(names) => (0.0, (names.len() - 1) as f32),
            Kind::Num(lo, hi, ..) => (lo, hi),
        };
        if v.is_finite() {
            self.0[i] = v.clamp(lo, hi);
        }
    }

    /// One step down or up; switches and choices go round.
    pub fn nudge(&mut self, i: usize, dir: f32) {
        let v = match FIELDS[i].kind {
            Kind::Bool => 1.0 - self.0[i],
            Kind::Choice(names) => (self.0[i] + dir).rem_euclid(names.len() as f32),
            // whole steps, so 0.1 stays 0.1
            Kind::Num(_, _, step, _) => ((self.0[i] / step).round() + dir) * step,
        };
        self.put(i, v);
    }

    pub fn show(&self, i: usize) -> String {
        match FIELDS[i].kind {
            Kind::Bool => if self.on(i) { "On" } else { "Off" }.to_owned(),
            Kind::Choice(names) => names[(self.0[i] as usize).min(names.len() - 1)].to_owned(),
            Kind::Num(_, _, _, unit) => format!("{}{unit}", (self.0[i] * 100.0).round() / 100.0),
        }
    }

    /// Our own file, or the first time what PengVIn's page had (up to 1.1.0).
    pub fn load(data: &Path) -> Self {
        if let Ok(text) = std::fs::read_to_string(data.join("settings.toml")) {
            return Self::parse(&text);
        }
        let old = data.parent().and_then(Path::parent).map(|p| p.join("config").join("realistic-damage.toml"));
        let s = old.and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(Self::default, |text| {
            let mut s = Self::parse(&text);
            // one switch was for all cars
            s.0[NPC_PARTS] = s.0[PARTS];
            s.0[NPC_WHEELS] = s.0[WHEELS];
            s
        });
        let _ = s.save(data);
        s
    }

    /// Written beside it first, so a crash never leaves half a file.
    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(data)?;
        let new = data.join("settings.toml.new");
        std::fs::write(&new, self.text())?;
        std::fs::rename(new, data.join("settings.toml"))
    }

    fn text(&self) -> String {
        FIELDS.iter().zip(self.0).map(|(f, v)| format!("{} = {v}\n", f.key)).collect()
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim().trim_matches('"'));
            let v = match value {
                "true" | "Compatible" => 1.0,
                "false" | "Dynamic" => 0.0,
                _ => value.parse().unwrap_or(f32::NAN),
            };
            if let Some(i) = FIELDS.iter().position(|f| f.key == key) {
                s.put(i, v);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_file_reads_back_the_same() {
        let mut s = Settings::default();
        for (i, f) in FIELDS.iter().enumerate() {
            s.nudge(i, 1.0);
            assert_eq!(FIELDS.iter().filter(|g| g.key == f.key).count(), 1, "{}", f.key);
        }
        assert_ne!(s, Settings::default());
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("fold_depth = nonsense\nwreck_mph = 9999\nother = 3\n").get(WRECK_MPH), 200.0);
    }

    #[test]
    fn steps_stay_round_and_in_range() {
        let mut s = Settings::default();
        for _ in 0..7 {
            s.nudge(DEPTH, 1.0);
        }
        assert_eq!(s.show(DEPTH), "1.7x");
        for _ in 0..99 {
            s.nudge(DEPTH, -1.0);
        }
        assert_eq!(s.show(DEPTH), "0x");
        assert_eq!(s.show(WRECK_MPH), "60 mph");
    }

    #[test]
    fn the_old_settings_come_along() {
        let dir = std::env::temp_dir().join(format!("rd-settings-{}", std::process::id()));
        let data = dir.join("data").join("realistic-damage");
        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::write(dir.join("config/realistic-damage.toml"), "your_car = 5.5\nparts = false\nfold_most = 25\n").unwrap();
        let s = Settings::load(&data);
        assert!(s.get(MINE) == 5.5 && s.get(MOST) == 25.0 && !s.on(PARTS) && !s.on(NPC_PARTS) && s.on(NPC_WHEELS));
        std::fs::write(dir.join("config/realistic-damage.toml"), "your_car = 1.0\n").unwrap();
        assert_eq!(Settings::load(&data), s, "from then on our own file counts");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
