//! The settings window (from SE Speedometer). PengVIn draws every registered setting on one page and
//! cannot hide a row; this window lists only what applies, and other cars have a page of their own.

use std::time::{Duration, Instant};

use pengvin_mod::input::{self as inp, Pad};
use pengvin_mod::overlay::Overlay;

use crate::settings::*;

/// The settings page's Restore All prompt is a hold, not a tap.
const RESTORE_HOLD: Duration = Duration::from_millis(750);
const SHOWN: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    Set(usize),
    /// Opens the page for other cars.
    Others,
    Back,
}

fn rows(s: &Settings, others: bool) -> Vec<Row> {
    let mut out = Vec::new();
    // a switch, and what belongs to it while it is on
    let mut group = |of: usize, more: &[usize]| {
        out.push(of);
        if s.on(of) {
            out.extend(more);
        }
    };
    if others {
        group(NEARBY, &[OTHERS]);
        if s.on(NEARBY) {
            group(NPC_FOLD, &[NPC_DEPTH, NPC_AREA, NPC_MOST, NPC_FROM]);
            group(NPC_PARTS, &[]);
            group(NPC_WHEELS, &[]);
            group(NPC_WRECK, &[NPC_WRECK_MPH]);
            group(NPC_ENGINE, &[NPC_BELOW, NPC_MINUTES]);
            group(MISSION, &[]);
        }
        return std::iter::once(Row::Back).chain(out.into_iter().map(Row::Set)).collect();
    }
    group(ENABLED, &[]);
    out.push(MENU);
    if !s.on(ENABLED) {
        return out.into_iter().map(Row::Set).collect();
    }
    out.push(MINE);
    let mut group = |of: usize, more: &[usize]| {
        out.push(of);
        if s.on(of) {
            out.extend(more);
        }
    };
    group(FOLD, &[DEPTH, AREA, MOST, FROM]);
    group(WRECK, &[WRECK_MPH]);
    group(PARTS, &[]);
    group(WHEELS, &[]);
    group(ENGINE, &[BELOW, MINUTES, IDLE, AT100, GASP]);
    group(BOATS, &[BOAT_MPH]);
    let mut rows: Vec<Row> = out.into_iter().map(Row::Set).collect();
    // near the top: it is the way to half of the settings
    rows.insert(2, Row::Others);
    rows
}

fn label(row: Row) -> &'static str {
    match row {
        Row::Set(i) => FIELDS[i].label,
        Row::Others => "Other cars",
        Row::Back => "Back",
    }
}

fn help(row: Row) -> &'static str {
    match row {
        Row::Set(i) => FIELDS[i].help,
        Row::Others => "What happens to the cars around you: which parts of the mod they get, and how strong. Enter or A opens it.",
        Row::Back => "Return to the settings for your car.",
    }
}

#[derive(Default)]
pub struct Page {
    pub open: bool,
    /// Opened with the button on a PengVIn build whose page can't be recognised, so nothing but the
    /// player closes it.
    pub by_hand: bool,
    others: bool,
    row: usize,
    /// Closed by the player: a button that is still down is not also one for PengVIn's page behind it.
    pub closing: bool,
    /// Just opened: what the controller holds now was meant for PengVIn's page.
    fresh: bool,
    pad_prev: u32,
    hold: (i32, Option<Instant>),
    restore_since: Option<Instant>,
    /// Y or Delete has to be let go before it counts.
    restore_wait: bool,
}

#[derive(Debug, PartialEq)]
pub enum Nav {
    Stay,
    Close,
    Restore,
}

/// Keys that go on while they are held. The others count once per press, and a press from before the
/// window opened, like the one that opened it, not at all.
pub fn repeats(vk: u8) -> bool {
    matches!(vk, inp::VK_UP | inp::VK_DOWN | inp::VK_LEFT | inp::VK_RIGHT)
}

impl Page {
    pub fn show(&mut self, by_hand: bool) {
        *self = Self { open: true, by_hand, fresh: true, restore_wait: true, ..Self::default() };
    }

    pub fn hide(&mut self) {
        *self = Self::default();
    }

    /// Goes to or from the page for other cars; back lands on the row that opened it.
    fn turn(&mut self, others: bool, s: &Settings) {
        self.others = others;
        self.row = if others { 1 } else { rows(s, false).iter().position(|r| *r == Row::Others).unwrap_or(0) };
    }

    fn activate(&mut self, s: &mut Settings) {
        match rows(s, self.others).get(self.row) {
            Some(Row::Others) => self.turn(true, s),
            Some(Row::Back) => self.turn(false, s),
            Some(Row::Set(i)) if matches!(FIELDS[*i].kind, Kind::Bool) => s.nudge(*i, 1.0),
            _ => {}
        }
    }

    /// Hold Y or Delete, the same prompt the settings page already shows.
    pub fn restore_hold(&mut self, held: bool) -> Nav {
        if !held {
            self.restore_since = None;
            self.restore_wait = false;
            return Nav::Stay;
        }
        let start = *self.restore_since.get_or_insert_with(Instant::now);
        if !self.restore_wait && start.elapsed() >= RESTORE_HOLD {
            self.restore_wait = true;
            self.others = false;
            self.row = 0;
            return Nav::Restore;
        }
        Nav::Stay
    }

    pub fn key(&mut self, vk: u8, s: &mut Settings) -> Nav {
        let last = rows(s, self.others).len() - 1;
        self.row = self.row.min(last);
        match vk {
            inp::VK_ESCAPE | inp::VK_BACK if self.others => self.turn(false, s),
            inp::VK_ESCAPE | inp::VK_BACK => return Nav::Close,
            inp::VK_UP => self.row = self.row.saturating_sub(1),
            inp::VK_DOWN => self.row = (self.row + 1).min(last),
            inp::VK_LEFT | inp::VK_RIGHT => {
                if let Row::Set(i) = rows(s, self.others)[self.row] {
                    s.nudge(i, if vk == inp::VK_LEFT { -1.0 } else { 1.0 });
                }
            }
            inp::VK_RETURN | inp::VK_SPACE => self.activate(s),
            _ => {}
        }
        Nav::Stay
    }

    pub fn pad(&mut self, pads: &[Pad], s: &mut Settings) -> Nav {
        let buttons = pads.iter().fold(0, |all, p| all | p.buttons);
        let stick = pads.iter().map(|p| p.left_x).fold(0.0_f32, |a, x| if x.abs() > a.abs() { x } else { a });
        let fresh = std::mem::take(&mut self.fresh);
        let pressed = if fresh { 0 } else { buttons & !self.pad_prev };
        self.pad_prev = buttons;
        for (button, vk) in [
            (inp::PAD_B, inp::VK_ESCAPE),
            (inp::PAD_A, inp::VK_RETURN),
            (inp::PAD_DPAD_UP, inp::VK_UP),
            (inp::PAD_DPAD_DOWN, inp::VK_DOWN),
        ] {
            if pressed & button != 0 && self.key(vk, s) == Nav::Close {
                return Nav::Close;
            }
        }
        let dir = if buttons & inp::PAD_DPAD_LEFT != 0 || stick < -0.5 {
            -1
        } else {
            i32::from(buttons & inp::PAD_DPAD_RIGHT != 0 || stick > 0.5)
        };
        let now = Instant::now();
        let first = dir != self.hold.0;
        if dir == 0 || fresh {
            self.hold = (dir, None);
        } else if first || self.hold.1.is_some_and(|at| now >= at) {
            self.key(if dir < 0 { inp::VK_LEFT } else { inp::VK_RIGHT }, s);
            self.hold = (dir, Some(now + Duration::from_millis(if first { 350 } else { 70 })));
        }
        Nav::Stay
    }

    pub fn draw(&self, o: &Overlay, settings: &Settings) {
        if !self.open {
            return;
        }
        let s = o.height / 1080.0;
        let px = |h: f32| {
            let (_, mh) = o.measure("Ag", 1.0);
            if mh > 0.0 { h * s / mh } else { h * s }
        };
        let (row_sz, title_sz, body_sz) = (px(22.0), px(26.0), px(18.0));
        let white = [0.90, 0.90, 0.90, 1.0];
        let dark = [0.10, 0.10, 0.10, 1.0];
        let list = rows(settings, self.others);
        let at = self.row.min(list.len() - 1);
        // Hide the PengVIn mod page under the tabs, and leave the header and the bottom buttons.
        o.rect_gradient(
            8.0 * s,
            168.0 * s,
            1004.0 * s,
            752.0 * s,
            #[allow(clippy::approx_constant)]
            &[[0.192, 0.012, 0.008, 1.0], [0.318, 0.071, 0.090, 1.0], [0.169, 0.000, 0.000, 1.0], [0.102, 0.000, 0.000, 1.0]],
        );
        o.rect_gradient(
            1140.0 * s,
            176.0 * s,
            740.0 * s,
            264.0 * s,
            &[[0.345, 0.078, 0.110, 1.0], [0.408, 0.106, 0.149, 1.0], [0.384, 0.094, 0.133, 1.0], [0.275, 0.051, 0.063, 1.0]],
        );
        let title = if self.others { "OTHER CARS" } else { "REALISTIC DAMAGE" };
        o.text(37.0 * s, 194.0 * s, title, title_sz, white, 0);
        let row_h = 68.0 * s;
        let top = (at + 1).saturating_sub(SHOWN);
        let x = 32.0 * s;
        let w = 936.0 * s;
        for (i, row) in list.iter().enumerate().skip(top).take(SHOWN) {
            let ry = 239.0 * s + (i - top) as f32 * row_h;
            let selected = i == at;
            if selected {
                let (edge, mid) = ([0.976, 0.976, 0.976, 1.0], [0.502, 0.337, 0.349, 1.0]);
                o.rect_gradient(x, ry, w, row_h - 1.0 * s, &[edge, mid, mid, edge]);
            } else {
                o.rect(x, ry + row_h - 2.0 * s, w, 1.0 * s, [0.34, 0.16, 0.16, 0.85], 0.0);
            }
            let ink = if selected { dark } else { white };
            let (_, th) = o.measure(label(*row), row_sz);
            let ty = ry + (row_h - th) * 0.5 - 1.0 * s;
            o.text(51.0 * s, ty, label(*row), row_sz, ink, 0);
            match *row {
                Row::Back => {}
                Row::Others => o.text(934.0 * s, ty, "Open", row_sz, ink, 2),
                Row::Set(i) => {
                    let text = settings.show(i);
                    match FIELDS[i].kind {
                        Kind::Bool => {
                            o.text(868.0 * s, ty, &text, row_sz, ink, 2);
                            switch(o, 888.0 * s, ry + 21.0 * s, settings.on(i), s, selected);
                        }
                        Kind::Choice(_) => o.text(934.0 * s, ty, &format!("<   {text}   >"), row_sz, ink, 2),
                        Kind::Num(lo, hi, ..) => {
                            o.text(934.0 * s, ty, &text, row_sz, ink, 2);
                            slider(o, 590.0 * s, ry + row_h * 0.5, (settings.get(i) - lo) / (hi - lo), s, selected);
                        }
                    }
                }
            }
        }
        if list.len() > SHOWN {
            let track_y = 239.0 * s;
            let track_h = SHOWN as f32 * row_h;
            o.rect(978.0 * s, track_y, 6.0 * s, track_h, [0.28, 0.10, 0.11, 0.9], 3.0 * s);
            let thumb_h = (track_h * SHOWN as f32 / list.len() as f32).max(28.0 * s);
            let thumb_y = track_y + (track_h - thumb_h) * top as f32 / (list.len() - SHOWN) as f32;
            o.rect(978.0 * s, thumb_y, 6.0 * s, thumb_h, [0.72, 0.55, 0.55, 1.0], 3.0 * s);
        }
        o.text(37.0 * s, 868.0 * s, &format!("{} / {}", at + 1, list.len()), px(20.0), white, 0);
        o.text(1182.0 * s, 194.0 * s, &label(list[at]).to_uppercase(), title_sz, white, 0);
        o.rect(1180.0 * s, 236.0 * s, 534.0 * s, 2.0 * s, [0.78, 0.22, 0.24, 0.95], 0.0);
        for (i, line) in wrap_help(o, help(list[at]), body_sz, 560.0 * s).into_iter().enumerate() {
            o.text(1182.0 * s, 258.0 * s + i as f32 * 28.0 * s, &line, body_sz, white, 0);
        }
    }
}

/// A flat bar, like PengVIn's own.
fn slider(o: &Overlay, x: f32, mid: f32, part: f32, s: f32, selected: bool) {
    let (w, h) = (180.0 * s, 10.0 * s);
    let track = if selected { [0.45, 0.32, 0.32, 1.0] } else { [0.36, 0.24, 0.24, 1.0] };
    let at = w * part.clamp(0.0, 1.0);
    o.rect(x, mid - h * 0.5, w, h, track, 0.0);
    o.rect(x, mid - h * 0.5, at, h, [0.90, 0.17, 0.17, 1.0], 0.0);
}

fn switch(o: &Overlay, x: f32, y: f32, on: bool, s: f32, selected: bool) {
    let w = 52.0 * s;
    let h = 26.0 * s;
    let track = if on {
        [0.86, 0.18, 0.16, 1.0]
    } else if selected {
        [0.45, 0.32, 0.32, 1.0]
    } else {
        [0.32, 0.18, 0.18, 1.0]
    };
    o.rect(x, y, w, h, track, h * 0.5);
    let knob = 9.0 * s;
    let cx = if on { x + w - 13.0 * s } else { x + 13.0 * s };
    o.circle(cx, y + h * 0.5, knob, [0.96, 0.96, 0.96, 1.0], 0.0);
}

fn wrap_help(o: &Overlay, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if o.measure(&next, size).0 <= width || line.is_empty() {
            line = next;
        } else {
            lines.push(line);
            line = word.to_owned();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(p: &mut Page, s: &Settings, row: Row) {
        p.row = rows(s, p.others).iter().position(|r| *r == row).unwrap();
    }

    #[test]
    fn only_what_applies_is_listed() {
        let mut s = Settings::default();
        assert!(rows(&s, false).contains(&Row::Set(DEPTH)));
        s.put(FOLD, 0.0);
        assert!(!rows(&s, false).contains(&Row::Set(DEPTH)));
        assert!(rows(&s, true).contains(&Row::Set(NPC_DEPTH)), "other cars have their own");
        assert!(!rows(&s, true).contains(&Row::Set(NPC_MINUTES)), "off by default");
        s.put(NEARBY, 0.0);
        assert_eq!(rows(&s, true), [Row::Back, Row::Set(NEARBY)]);
        s.put(ENABLED, 0.0);
        assert_eq!(rows(&s, false), [Row::Set(ENABLED), Row::Set(MENU)]);
    }

    #[test]
    fn every_setting_is_somewhere() {
        let mut s = Settings::default();
        s.put(NPC_ENGINE, 1.0);
        let all: Vec<Row> = rows(&s, false).into_iter().chain(rows(&s, true)).collect();
        for (i, f) in FIELDS.iter().enumerate() {
            assert_eq!(all.iter().filter(|r| **r == Row::Set(i)).count(), 1, "{}", f.key);
        }
    }

    #[test]
    fn the_page_for_other_cars_opens_and_closes() {
        let (mut p, mut s) = (Page::default(), Settings::default());
        p.show(false);
        go(&mut p, &s, Row::Others);
        assert_eq!(p.key(inp::VK_RETURN, &mut s), Nav::Stay);
        assert!(p.others);
        go(&mut p, &s, Row::Set(NPC_FOLD));
        p.key(inp::VK_SPACE, &mut s);
        assert!(!s.on(NPC_FOLD) && s.on(FOLD));
        go(&mut p, &s, Row::Set(NPC_WRECK_MPH));
        p.key(inp::VK_LEFT, &mut s);
        assert_eq!((s.get(NPC_WRECK_MPH), s.get(WRECK_MPH)), (55.0, 60.0));
        assert_eq!(p.key(inp::VK_ESCAPE, &mut s), Nav::Stay);
        assert_eq!(rows(&s, p.others)[p.row], Row::Others);
        assert_eq!(p.key(inp::VK_ESCAPE, &mut s), Nav::Close);
    }

    #[test]
    fn restore_waits_for_the_hold() {
        let mut p = Page { others: true, row: 2, ..Page::default() };
        assert_eq!(p.restore_hold(true), Nav::Stay);
        assert_eq!(p.restore_hold(false), Nav::Stay);
        p.restore_since = Some(Instant::now() - RESTORE_HOLD);
        assert_eq!(p.restore_hold(true), Nav::Restore);
        assert!(!p.others && p.restore_hold(true) == Nav::Stay);
        // held since before the window opened
        p.show(false);
        p.restore_since = Some(Instant::now() - RESTORE_HOLD);
        assert_eq!(p.restore_hold(true), Nav::Stay);
        p.restore_hold(false);
        p.restore_since = Some(Instant::now() - RESTORE_HOLD);
        assert_eq!(p.restore_hold(true), Nav::Restore);
    }

    #[test]
    fn what_the_controller_holds_when_it_opens_does_nothing() {
        let (mut p, mut s) = (Page::default(), Settings::default());
        let pad = |buttons, left_x| [Pad { buttons, left_x, ..Pad::default() }];
        p.show(false);
        for _ in 0..3 {
            assert_eq!(p.pad(&pad(inp::PAD_A | inp::PAD_B, 0.0), &mut s), Nav::Stay);
        }
        assert_eq!((s, p.row), (Settings::default(), 0));
        p.pad(&pad(0, 0.0), &mut s);
        p.pad(&pad(inp::PAD_A, 0.0), &mut s);
        p.pad(&pad(inp::PAD_A, 0.0), &mut s);
        assert!(!s.on(ENABLED), "once, with the next press");
        // the same for a direction
        let mut s = Settings::default();
        p.show(false);
        p.row = 1;
        for _ in 0..3 {
            p.pad(&pad(0, 1.0), &mut s);
        }
        assert_eq!(s, Settings::default());
        p.pad(&pad(0, 0.0), &mut s);
        p.pad(&pad(0, 1.0), &mut s);
        assert!(s.on(MENU));
    }
}
