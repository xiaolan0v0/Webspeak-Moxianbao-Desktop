//! Directional input for a single hold. No desktop coordinates or cursor warping.
use std::time::Duration;
use tauri_plugin_global_shortcut::{Modifiers, Shortcut};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const DELAY: Duration = Duration::from_millis(90);

#[derive(Debug, PartialEq)]
pub enum Step {
    Wait,
    Open,
    Cancel,
    Release(u8),
}

#[derive(Clone, Copy)]
pub struct Trigger {
    pub key: u16,
    pub mods: u32,
    pub id: u32,
}

impl Trigger {
    pub fn new(shortcut: Shortcut) -> Option<Self> {
        // The shortcut parser only accepts KeyA..Z, Digit0..9 and Numpad0..9.
        let code = shortcut.key.to_string();
        let key = match code.as_bytes() {
            [b'K', b'e', b'y', ch @ b'A'..=b'Z']
            | [b'D', b'i', b'g', b'i', b't', ch @ b'0'..=b'9'] => u16::from(*ch),
            [b'N', b'u', b'm', b'p', b'a', b'd', n @ b'0'..=b'9'] => {
                VK_NUMPAD0 + u16::from(n - b'0')
            }
            _ => return None,
        };
        let mut mods = 0;
        for (flag, bit) in [
            (Modifiers::ALT, MOD_ALT),
            (Modifiers::CONTROL, MOD_CONTROL),
            (Modifiers::SHIFT, MOD_SHIFT),
        ] {
            if shortcut.mods.contains(flag) {
                mods |= bit;
            }
        }
        Some(Self {
            key,
            mods,
            id: shortcut.id(),
        })
    }

    pub fn held(self, key_down: bool, mods: u32) -> bool {
        key_down && mods & self.mods == self.mods
    }
}

pub fn step(visible: bool, elapsed: Duration, held: bool, cancelled: bool, slot: u8) -> Step {
    if cancelled {
        return Step::Cancel;
    }
    if !held {
        return if visible && slot != 0 {
            Step::Release(slot)
        } else {
            Step::Cancel
        };
    }
    if !visible && elapsed >= DELAY {
        Step::Open
    } else {
        Step::Wait
    }
}

#[derive(Default)]
pub struct Aim {
    x: f64,
    y: f64,
    pub slot: u8,
    digit: bool,
}

impl Aim {
    pub fn select(&mut self, slot: u8) {
        *self = Self {
            slot,
            digit: true,
            ..Self::default()
        };
    }

    pub fn motion(&mut self, dx: i32, dy: i32) {
        self.x += f64::from(dx);
        self.y += f64::from(dy);
        let radius = self.x.hypot(self.y);
        // A small amount of hand jitter shouldn't replace a number selection.
        if radius < 22.0 {
            if !self.digit && radius < 16.0 {
                self.slot = 0;
            }
            return;
        }
        if radius > 100.0 {
            self.x *= 100.0 / radius;
            self.y *= 100.0 / radius;
        }
        // Clockwise from twelve o'clock. Keep a 3-degree margin at a seam.
        let angle = self.x.atan2(-self.y).to_degrees().rem_euclid(360.0);
        if !self.digit && self.slot > 0 {
            let center = 45.0 * f64::from(self.slot - 1);
            let distance = (angle - center).abs();
            if distance.min(360.0 - distance) < 25.5 {
                return;
            }
        }
        self.digit = false;
        self.slot = 1 + (angle / 45.0).round() as u8 % 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_cancel_and_release_are_distinct() {
        assert_eq!(
            step(false, DELAY - Duration::from_millis(1), true, false, 0),
            Step::Wait
        );
        assert_eq!(
            step(false, Duration::from_millis(40), false, false, 3),
            Step::Cancel
        );
        assert_eq!(
            step(false, Duration::from_millis(90), true, false, 0),
            Step::Open
        );
        assert_eq!(step(false, DELAY, false, false, 1), Step::Cancel);
        assert_eq!(step(true, DELAY, false, false, 0), Step::Cancel);
        assert_eq!(step(true, DELAY, false, true, 3), Step::Cancel);
        assert_eq!(step(true, DELAY, false, false, 3), Step::Release(3));
    }

    #[test]
    fn releasing_any_part_of_a_chord_finishes_it() {
        let key = Trigger::new("Alt+Digit1".parse().unwrap()).unwrap();
        assert_eq!(key.key, VK_1);
        assert!(key.held(true, MOD_ALT));
        assert!(!key.held(true, 0));
        assert!(!key.held(false, MOD_ALT));
        let num = Trigger::new("Ctrl+Shift+Numpad8".parse().unwrap()).unwrap();
        assert_eq!(num.key, VK_NUMPAD8);
        assert!(!num.held(true, MOD_CONTROL));
        assert!(num.held(true, MOD_CONTROL | MOD_SHIFT));
        assert_eq!(
            Trigger::new("Ctrl+KeyZ".parse().unwrap()).unwrap().key,
            VK_Z
        );
    }

    #[test]
    fn directions_match_the_rendered_wheel_and_recenter() {
        for (i, (x, y)) in [
            (0, -45),
            (45, -45),
            (45, 0),
            (45, 45),
            (0, 45),
            (-45, 45),
            (-45, 0),
            (-45, -45),
        ]
        .into_iter()
        .enumerate()
        {
            let mut aim = Aim::default();
            aim.motion(x, y);
            assert_eq!(aim.slot, i as u8 + 1);
            aim.motion(-x, -y);
            assert_eq!(aim.slot, 0);
        }
    }

    #[test]
    fn jitter_dead_zone_and_flicks() {
        let mut aim = Aim::default();
        aim.motion(7, -5);
        assert_eq!(aim.slot, 0);
        aim.select(5);
        aim.motion(-2, 1);
        assert_eq!(aim.slot, 5);
        aim.motion(2, -80);
        assert_eq!(aim.slot, 1);
        aim.motion(34, 0);
        assert_eq!(aim.slot, 1);
        aim.motion(6, 0);
        assert_eq!(aim.slot, 2);
        aim.motion(-3000, 0);
        assert_eq!(aim.slot, 7);
        aim.motion(100, 0);
        assert_eq!(aim.slot, 0);
    }
}
