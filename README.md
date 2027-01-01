# Realistic Damage for PengVIn

A native [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b) mod for the steely wheely automobiley (the car game): cars crumple, fold and break more like real ones. Based on LoronsoDev's RealisticDamage.

- **More crumpling**: 2x for your car and 3x for the cars around you by default, each adjustable from 0.5x to 20x
- **Your car folds around what it hits**: a pole leaves a deep notch in the nose, a wall flattens the whole front. The faster, the deeper: about 0.9 m at 60 mph. How deep and how much of the car bends is up to you
- **Hard hits wreck your car**: losing 60 mph in one crash kills the engine. Hits right after each other count as one crash
- **Other cars fold too**, where they are hit and around what they hit. A car you ram folds as hard as yours does. Their engine keeps running unless one hit takes 60 mph off them. You choose which parts of the mod other cars get, and how strong
- **Each car bends in its own way**: a car that is stiffer in some places, such as around the cabin, stays straighter there, and its soft parts fold further
- **Boats take damage too**: ramming something hurts the hull and engine, and hard or repeated hits sink the boat. It has its own switch
- **Parts break off**: bumpers, doors and bonnets come off where a car is hit hard, and wheels can break off
- **Damaged engines keep failing**: a badly damaged engine wears down while it runs, until it dies
- Mission cars are left alone unless you turn them on
- **Ctrl + Shift + D** turns it on and off (rebindable)

![A car folded around a concrete post](docs/fold.jpg)

*A post at 65 mph.*

![A crumpled car after a crash](docs/crash.jpg)

*Your car's deformation turned up to 20x (the default is 2x).*

## Requirements

- PengVIn stable 0.3.1 (2aba0df) or newer, or nightly 00ca019 or newer. Tested on nightly 1188c08f.
- Game version 1.0.2.1
- Linux x86_64

VISE isn't needed.

## Install

**In the PengVIn Launcher:** Mods → Browse, search for Realistic Damage and press Install. If it isn't in the list, add the link of this page under Sources there.

**By hand:**

1. Close the game.
2. Extract the zip from **Releases** on this page into `~/.local/share/PengVIn/mods/`. Make the `mods` folder if it's missing.
3. Switch Realistic Damage on in the PengVIn Launcher, under Mods.
4. Start the game, get in a car and hit something.

## Settings

Pause → PengVIn → Mods → Realistic Damage. The menu shows only what applies:

- Up and down move, left and right change a value. Enter or A turns a switch or opens a page
- Hold Y or Delete for the defaults. Esc or B goes back

| | |
|---|---|
| Enabled | on / off |
| Settings menu | **Dynamic**: this menu. **Compatible**: every setting on PengVIn's own page. Applies the next time the game starts |
| Your car deformation (x) | 0.5 to 20, default **2** (1 = base game, below 1 = stiffer) |
| Your car folds around what it hits | on / off. Motorbikes and bicycles have no bodywork that can bend, so they keep their shape |
| Fold depth (x) | 0 to 3, default **1** |
| Fold area (x) | 0.5 to 3, default **1**: how much of the body one hit bends. On a Dominator 1x moves 24 of its 72 body points, 2x moves 48, 3x moves all of them |
| Deepest fold (% of the car) | 10 to 40, default **30**: however hard the hit, it stops here |
| Folds from (mph) | 5 to 60, default **12**. Slower hits stay as the game does them |
| Hard hits wreck your car | on / off. Works with folding switched off too, and "Folds from" doesn't hold it back |
| Wreck speed (mph) | 10 to 200, default **60**: the speed really lost in one crash |
| Boats take damage too | on / off. Only the boat you're in. Boats have no body that can bend, so the hull doesn't change shape |
| Boat wreck speed (mph) | 10 to 200, default **40**: the speed lost in one hit that sinks it. Slower hits add up, and hits under 10 mph do nothing |
| Parts break off | on / off. On, bumpers, doors and bonnets come off where your car is hit. Off, only what the game itself takes off |
| Wheels can break | on / off. Off, they stay on |
| Damaged engines keep failing | on / off |
| Starts failing below (%) | default **70** |
| Dies after (minutes) | default **7**, at 1x wear |
| Wear when idling (x) | default **0.2** |
| Extra wear at 62 mph (x) | default **0.2** |
| Last gasp (seconds) | default **15** |
| Hotkey | **Toggle Realistic Damage**, default **Ctrl + Shift + D** |

**Other cars** has its own page:

| | |
|---|---|
| Change other cars too | on / off |
| Other cars deformation (x) | 0.5 to 20, default **3** |
| Other cars fold | on / off, with their own depth, area, deepest fold and starting speed (same ranges and defaults as yours) |
| Other cars lose parts | on / off, as for your car |
| Other cars lose wheels | on / off. Off, they stay on |
| Hard hits wreck other cars | on / off |
| Other cars wreck speed (mph) | 10 to 200, default **60**: the speed really lost in one crash |
| Their damaged engines keep failing | on / off, default **off**, so traffic doesn't slowly die after a crash |
| Mission cars too | on / off, default **off** |

Up to six other cars fold at the same time.

## Uninstall

Remove it in the PengVIn Launcher, or delete the `realistic-damage` folder.

## Building

```sh
cargo build --release --locked   # target/release/librealistic_damage.so
cargo test --release --locked
```

The release's library comes out byte for byte the same with:

```sh
docker run --rm -v "$PWD":/src -w /src rust:1-bookworm cargo build --release --locked
```

`vendor/pengvin-mod` is a copy of PengVIn's mod library (ABI v1).

## Credits and license

- Based on RealisticDamage by LoronsoDev, who also did the research into the game's functions: [LoronsoDev/gta6-vise-mods](https://github.com/LoronsoDev/gta6-vise-mods) (MIT, see `LICENSE-MIT`).
- The per-frame design and the way nearby cars are read follow the PengVIn port of Mimi's Police Overhaul (GPL-3.0-or-later).
- Code: GPL-3.0-or-later (see `LICENSE`), because it includes PengVIn's mod library. Not affiliated with LoronsoDev, the game's makers or PengVIn.
