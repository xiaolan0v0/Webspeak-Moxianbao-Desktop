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

    // Only sample keys in the binding. A partially readable chord can still
    // prove that a particular key transitioned from down to up.
    pub fn pressed(self, down: impl Fn(u16) -> bool) -> u32 {
        let mut bits = if down(self.key) { Self::MAIN } else { 0 };
        for (modifier, generic, left, right) in [
            (MOD_ALT, VK_MENU, VK_LMENU, VK_RMENU),
            (MOD_CONTROL, VK_CONTROL, VK_LCONTROL, VK_RCONTROL),
            (MOD_SHIFT, VK_SHIFT, VK_LSHIFT, VK_RSHIFT),
        ] {
            if self.mods & modifier != 0 && (down(generic) || down(left) || down(right)) {
                bits |= modifier;
            }
        }
        bits
    }
    pub const MAIN: u32 = 1 << 4;
    pub fn released_by(self, vk: u16) -> bool {
        let modifier = match vk {
            VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT,
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CONTROL,
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
            _ => 0,
        };
        self.key == vk || self.mods & modifier != 0
    }
}

// Track async and message-queue observations independently. A source that
// never saw a key down must not turn an unreadable zero into a release.
#[derive(Default)]
pub struct Hold {
    pub released: bool,
    seen: u32,
    missing_since: Option<Duration>,
}

impl Hold {
    pub fn observed(&self) -> u32 {
        self.seen
    }

    pub fn start(seen: u32) -> Self {
        Self {
            seen,
            ..Self::default()
        }
    }

    pub fn sample(&mut self, events: bool, pressed: u32, elapsed: Duration) -> bool {
        if self.released {
            return false;
        }
        self.seen |= pressed;
        if self.seen & !pressed == 0 && (self.seen != 0 || events) {
            self.missing_since = None;
            return true;
        }
        let since = self.missing_since.get_or_insert(elapsed);
        elapsed.saturating_sub(*since) < Duration::from_millis(if events { 55 } else { 24 })
    }
    pub fn waiting_for_up(&self) -> bool {
        self.missing_since.is_some()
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
    // The pointer follows the hand even inside a sector. Keep it just inside
    // the selected wedge while hysteresis is holding a boundary.
    pub fn pointer(&self) -> (u8, u16) {
        if self.slot == 0 {
            return (0, 0);
        }
        let center = 45.0 * f64::from(self.slot - 1);
        let offset = if self.digit {
            0.0
        } else {
            (self.angle() - center + 180.0).rem_euclid(360.0) - 180.0
        };
        let degrees = (center + offset.clamp(-21.0, 21.0))
            .round()
            .rem_euclid(360.0);
        (self.slot, degrees as u16)
    }

    fn angle(&self) -> f64 {
        self.x.atan2(-self.y).to_degrees().rem_euclid(360.0)
    }

    pub fn select(&mut self, slot: u8) {
        *self = Self {
            slot,
            digit: true,
            ..Self::default()
        };
    }

    pub fn motion(&mut self, dx: i32, dy: i32) {
        self.advance(f64::from(dx), f64::from(dy), 100.0);
    }

    // A recentered game's cursor history consists of small screen-space
    // excursions, not hardware counts. Four pixels engage the wheel, twelve
    // saturate it, and reversing from one extreme needs at most sixteen.
    pub fn recentered_motion(&mut self, dx: i32, dy: i32) {
        const GAIN: f64 = 22.0 / 4.0;
        self.advance(f64::from(dx) * GAIN, f64::from(dy) * GAIN, 12.0 * GAIN);
    }

    fn advance(&mut self, dx: f64, dy: f64, limit: f64) {
        self.x += dx;
        self.y += dy;
        let radius = self.x.hypot(self.y);
        // A small amount of hand jitter shouldn't replace a number selection.
        if radius < 22.0 {
            if !self.digit && radius < 16.0 {
                self.slot = 0;
            }
            return;
        }
        if radius > limit {
            self.x *= limit / radius;
            self.y *= limit / radius;
        }
        // Clockwise from twelve o'clock. Keep a 3-degree margin at a seam.
        let angle = self.angle();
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
        assert_eq!(
            key.pressed(|vk| matches!(vk, VK_1 | VK_LMENU)),
            Trigger::MAIN | MOD_ALT
        );
        assert_eq!(key.pressed(|vk| vk == VK_1), Trigger::MAIN);
        assert_eq!(key.pressed(|vk| vk == VK_RMENU), MOD_ALT);
        let num = Trigger::new("Ctrl+Shift+Numpad8".parse().unwrap()).unwrap();
        assert_eq!(num.key, VK_NUMPAD8);
        assert_eq!(num.pressed(|vk| vk == VK_LCONTROL), MOD_CONTROL);
        assert_eq!(
            num.pressed(|_| true),
            Trigger::MAIN | MOD_CONTROL | MOD_SHIFT
        );
        assert_eq!(
            Trigger::new("Ctrl+KeyZ".parse().unwrap()).unwrap().key,
            VK_Z
        );
    }

    #[test]
    fn background_zero_is_not_a_release() {
        let trigger = Trigger::new("Alt+Digit1".parse().unwrap()).unwrap();
        let mut hold = Hold::default();
        for ms in [0, 10, 90, 160, 500, 1400] {
            assert!(hold.sample(true, 0, Duration::from_millis(ms)));
        }
        assert!(!trigger.released_by(VK_2));
        assert!(!trigger.released_by(VK_CONTROL));
        assert!(trigger.released_by(VK_LMENU));
        assert!(trigger.released_by(VK_RMENU));
        hold.released = trigger.released_by(VK_1);
        assert!(!hold.sample(true, Trigger::MAIN, Duration::from_millis(1401)));
    }

    #[test]
    fn release_with_partial_or_queued_state_and_no_key_up_event() {
        for mask in [MOD_ALT, Trigger::MAIN, MOD_ALT << 8, Trigger::MAIN << 8] {
            let mut hold = Hold::start(mask);
            assert!(hold.sample(true, mask, DELAY));
            assert!(hold.sample(true, 0, Duration::from_millis(150)));
            assert!(!hold.sample(true, 0, Duration::from_millis(210)));
        }
        let mut hold = Hold::start(Trigger::MAIN | MOD_ALT);
        assert!(hold.sample(true, MOD_ALT, Duration::ZERO));
        assert!(!hold.sample(true, MOD_ALT, DELAY));
    }

    #[test]
    fn transient_gaps_do_not_commit_a_selection() {
        let mut hold = Hold::default();
        let mut sample =
            |ms, down: bool| hold.sample(true, u32::from(down), Duration::from_millis(ms));
        assert!(sample(20, true));
        assert!(sample(100, false));
        assert!(sample(133, false));
        assert!(sample(145, true));
        assert!(sample(240, false));
        assert!(!sample(300, false));
        let mut fallback = Hold::default();
        assert!(fallback.sample(false, 0, Duration::ZERO));
        assert!(!fallback.sample(false, 0, Duration::from_millis(30)));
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
            assert_eq!(aim.pointer(), (i as u8 + 1, 45 * i as u16));
            aim.motion(-x, -y);
            assert_eq!(aim.pointer(), (0, 0));
        }
    }

    #[test]
    fn pointer_moves_within_the_wedge_and_tracks_digit_selection() {
        let mut aim = Aim::default();
        aim.motion(-10, -60);
        assert_eq!(aim.pointer(), (1, 351));
        aim.motion(20, 0);
        assert_eq!(aim.pointer(), (1, 9));
        aim.motion(17, 0);
        assert_eq!(aim.pointer(), (1, 21));
        aim.select(7);
        aim.motion(2, 0);
        assert_eq!(aim.pointer(), (7, 270));
    }

    #[test]
    fn centered_game_uses_short_strokes_for_selection_reversal_and_cancel() {
        let mut aim = Aim::default();
        aim.recentered_motion(3, 0);
        assert_eq!(aim.slot, 0);
        aim.recentered_motion(1, 0);
        assert_eq!(aim.slot, 3);
        aim.recentered_motion(400, 0);
        aim.recentered_motion(-16, 0);
        assert_eq!(aim.slot, 7);
        aim.recentered_motion(4, 0);
        assert_eq!(aim.slot, 0);
        aim.select(5);
        aim.recentered_motion(1, -1);
        assert_eq!(aim.slot, 5);
        let mut desktop = Aim::default();
        desktop.motion(16, 0);
        assert_eq!(desktop.slot, 0);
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
