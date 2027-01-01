# Changelog

## 1.3.1 (2027-01-01)

- Fixed: slowing down in two quick steps could count some of the speed twice and kill your engine.
- Fixed: hits right after each other now add up towards "Hard hits wreck your car" with folding and breaking parts switched off too.
- Fixed: hits in a row no longer add up for other cars. Their engine only dies when one hit takes 60 mph off them, as described.
- Fixed: soft cars could fold further than "Deepest fold" allows.
- Fixed: a car you rammed could fold again when your own car hit something else right after.

## 1.3.0 (2027-01-01)

- **Cars you ram fold as hard as yours.** A car that is pushed away loses little speed itself, so it used to show hardly a dent.
- **Hits right after each other count as one crash.** Going through one thing into the next now adds up towards "Hard hits wreck your car".
- **Each car bends in its own way.** A car can be stiffer or softer in some places, such as the cabin of the game's trucks. Stiff parts now stay straighter and soft parts fold further. Cars without such places fold as before.
- The credits now say that the mod is based on LoronsoDev's RealisticDamage, because most of it is its own by now.

## 1.2.1 (2026-12-31)

- **Parts come off where a car is hit.** Bumpers, doors and bonnets of your car and of other cars break off in hard hits. The switches for parts and wheels did nothing until now: you only saw what the game itself takes off. With the wheel switches off, the wheels now stay on.
- Fixed: a car that a mission starts to use while it is crashing is now left alone right away.
- Fixed: changing cars right after a wreck could kill the engine of the wrong car.
- Fixed: getting out during a crash stopped the fold halfway.
- Fixed: trucks and buses often didn't bend at low things such as bollards and barriers.
- Fixed: the **Settings** button does its job even when the mod can't recognise PengVIn's page.
- Fixed: the controller button that opened the settings also switched the mod off, and B went back two steps at once.
- Fixed: with the Compatible menu, PengVIn's defaults were the values you had when the game started. Percentages showed as steps, such as 21 / 31.
- Fixed: settings changed in the PengVIn Launcher could be overwritten.
- Motorbikes, bicycles and boats have no bodywork that can bend, so the mod no longer tries.

## 1.2.0 (2026-12-31)

- **Boats take damage too.** Ramming something hurts the hull and the engine of the boat you're in, and hits add up. Losing 40 mph in one hit sinks it. The speed is adjustable, and boats have their own switch.
- **Other cars fold too**, where they are hit and around what they hit. Their engine keeps running unless one hit takes 60 mph off them.
- Changed: other cars' damaged engines no longer wear down slowly, so traffic doesn't die off after a crash. A switch brings it back.
- **New settings menu.** It shows only what applies, and other cars have a page of their own with a switch for each part and their own sliders. Prefer every setting on PengVIn's page? Set **Settings menu** to Compatible. Your settings carry over.
- Fixed: damaged engines died about five times faster than the settings say.
- Fixed: "Hard hits wreck your car" goes by the speed you really lose. A hit that only slowed you down could kill the engine.
- Fixed: "Hard hits wreck your car" works with folding switched off too, and "Folds from" no longer holds it back.
- Fixed: a car you just got out of could keep its softer bodywork after you switched off "Change other cars too", or when it belongs to a mission.
- Fixed: some parked cars were softened twice, so they crumpled far more than set.
- Fixed: a crash waits while the game is paused.
- Safer: the car's body data is checked before every change, and folding stops if it doesn't look right.

## 1.1.0 (2026-12-30)

- **Your car folds around what it hits.** A pole leaves a deep notch in the nose, a wall flattens the whole front, and the shape stays. **Fold depth**, **Fold area** (how much of the body one hit bends), **Deepest fold** and the speed it starts at are adjustable, and it can be switched off.
- **Hard hits wreck your car:** losing 60 mph in one hit kills the engine. The speed is adjustable, and it can be switched off.
- Fixed: cars kept their softer bodywork after you switched off "Change other cars too" or "Mission cars too".
- After you put it in by hand, switch it on in the PengVIn Launcher, under Mods.
- Fixed: if the game can't say whether a car belongs to a mission, it's now left alone.

## 1.0.4 (2026-12-20)

First public release: LoronsoDev's RealisticDamage, ported to PengVIn's native mod system (ABI v1).

- **Cars crumple more:** 2x for your car and 3x for the cars around you by default, each adjustable from 0.5x to 20x.
- **Parts break off:** bumpers, doors, bonnets and wheels can come off in hard crashes.
- **Damaged engines keep failing:** under 70% health an engine wears down while it runs, until it dies.
- **Each car keeps its own stiffness:** it's read before it's changed, and put back when the mod is switched off.
- **Mission cars are left alone** unless you turn them on. The car you drive is always included.
- **Toggle hotkey** Ctrl + Shift + D, rebindable in Pause → PengVIn → Mods.
- **Settings** in Pause → PengVIn → Mods → Realistic Damage. VISE isn't needed.
