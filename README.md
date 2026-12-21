# Realistic Damage for PengVIn

A native [PengVIn](https://app.radicle.xyz/nodes/seed.radicle.garden/rad:z2K8fticzSEZb5PF9YDFk2GHY3V3b) mod for the steely wheely automobiley (the car game): cars crumple and break more like real ones. An unofficial port of LoronsoDev's RealisticDamage.

- **More crumpling**: 2x for your car and 3x for the cars around you by default, each adjustable from 0.5x to 20x
- **Parts break off**: bumpers, doors, bonnets and wheels can come off in hard crashes
- **Damaged engines keep failing**: a badly damaged engine wears down while it runs, until it dies
- Mission cars are left alone unless you turn them on
- **Ctrl + Shift + D** turns it on and off (rebindable)

![A crumpled car after a crash](docs/crash.jpg)

*Screenshot taken with your car's deformation turned up to 20x (the default is 2x).*

What's new: see [CHANGELOG.md](CHANGELOG.md).

## Download

Get `realistic-damage-<version>.zip` from [Releases](../../releases).

## Requirements

- PengVIn from the **unstable** channel (the one with mod support): 00ca019 or newer, mod ABI v1. Tested on v0.3.0 (709744f).
- Game version 1.0.2.1
- Linux x86_64

VISE isn't needed.

## Install

1. Close the game.
2. Extract the zip into `~/.local/share/PengVIn/mods/`. Make the `mods` folder if it's missing.
3. Check that `~/.local/share/PengVIn/mods/realistic-damage/mod.toml` exists.
4. Start the game, get in a car and hit something.

## Settings

Pause → PengVIn → Mods → Realistic Damage:

| | |
|---|---|
| Enabled | on / off |
| Your car deformation (x) | 0.5 to 20, default **2** (1 = base game, below 1 = stiffer) |
| Change other cars too | on / off |
| Other cars deformation (x) | 0.5 to 20, default **3** |
| Parts break off | on / off |
| Wheels can break | on / off |
| Mission cars too | on / off, default **off** |
| Damaged engines keep failing | on / off |
| Starts failing below (%) | default **70** |
| Dies after (minutes) | default **7**, at 1x wear |
| Wear when idling (x) | default **0.2** |
| Extra wear at 100 km/h (x) | default **0.2** |
| Last gasp (seconds) | default **15** |
| Hotkey | **Toggle Realistic Damage**, default **Ctrl + Shift + D** |

## Uninstall

Delete the `realistic-damage` folder.

## Building

```sh
cargo build --release   # target/release/librealistic_damage.so
cargo test --release
```

Put `librealistic_damage.so` next to `mod.toml` in a folder named `realistic-damage`. `vendor/pengvin-mod` is a copy of PengVIn's mod library (ABI v1).

## Credits and license

- Original mod, and the research into the game's functions: [LoronsoDev/gta6-vise-mods](https://github.com/LoronsoDev/gta6-vise-mods) (MIT, see `LICENSE-MIT`).
- The per-frame design and the way nearby cars are read follow the PengVIn port of Mimi's Police Overhaul (GPL-3.0-or-later).
- Code: GPL-3.0-or-later (see `LICENSE`), because it includes PengVIn's mod library. Not affiliated with LoronsoDev, the game's makers or PengVIn.
