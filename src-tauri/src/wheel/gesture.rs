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
    pull: f64,
    pub slot: u8,
    digit: bool,
}

impl Aim {
    // Keep the 0.2.18 desktop entry and return thresholds on every path.
    const ENGAGE: f64 = 22.0;
    const NEUTRAL: f64 = 16.0;

    // Apply boundary hysteresis only to selection. Clamping the arrow at a
    // seam would stall rotation briefly and then jump into the next wedge.
    pub fn pointer(&self) -> (u8, f64) {
        if self.slot == 0 {
            return (0, 0.0);
        }
        let degrees = if self.digit {
            45.0 * f64::from(self.slot - 1)
        } else {
            (self.angle() * 10.0).round().rem_euclid(3600.0) / 10.0
        };
        (self.slot, degrees)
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
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        if self.slot == 0 || self.digit {
            self.x += dx;
            self.y += dy;
            let radius = self.x.hypot(self.y);
            if radius < Self::ENGAGE {
                return;
            }
            // The first flick sets direction. Don't carry its overshoot
            // into the next turn or make the user repay it on reversal.
            self.x *= Self::ENGAGE / radius;
            self.y *= Self::ENGAGE / radius;
            self.pull = 0.0;
        } else {
            let reach = self.x.hypot(self.y);
            let (ux, uy) = (self.x / reach, self.y / reach);
            let radial = ux * dx + uy * dy;
            let tangent = ux * dy - uy * dx;
            // Within half a sector of the current ray, treat a stroke as
            // a push/pull. Across the ray, preserve the actual arc instead
            // of repeatedly projecting every step onto a new circle.
            let straight = radial.abs() > (1.0 + std::f64::consts::SQRT_2) * tangent.abs();
            if straight {
                let forward = if radial < 0.0 {
                    reach.min(Self::ENGAGE) + radial
                } else {
                    (reach + radial).min(reach.max(Self::ENGAGE))
                };
                self.x = ux * forward - uy * tangent;
                self.y = uy * forward + ux * tangent;
                if forward < -Self::ENGAGE {
                    let scale = Self::ENGAGE / forward.hypot(tangent);
                    self.x *= scale;
                    self.y *= scale;
                }
            } else {
                self.x += dx;
                self.y += dy;
            }
            // A passing arc can skim the neutral zone. A deliberate pull
            // still cancels at the original threshold.
            self.pull = if straight && radial < 0.0 {
                self.pull - radial
            } else {
                0.0
            };
            let radius = self.x.hypot(self.y);
            if radius < Self::NEUTRAL * 0.5
                || (radius < Self::NEUTRAL && self.pull >= Self::ENGAGE - Self::NEUTRAL)
            {
                self.slot = 0;
                return;
            }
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
            (0, -22),
            (16, -16),
            (22, 0),
            (16, 16),
            (0, 22),
            (-16, 16),
            (-22, 0),
            (-16, -16),
        ]
        .into_iter()
        .enumerate()
        {
            let mut aim = Aim::default();
            aim.motion(x, y);
            assert_eq!(aim.pointer(), (i as u8 + 1, 45.0 * i as f64));
            aim.motion(-x, -y);
            assert_eq!(aim.pointer(), (0, 0.0));
        }
    }

    #[test]
    fn turning_is_independent_of_reach_and_outward_pressure() {
        for (x, y) in [
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
        ] {
            for turn in [-12, -6, -1, 1, 6, 12] {
                let stroke = |reach, push| {
                    let mut aim = Aim::default();
                    aim.motion(x * reach, y * reach);
                    aim.motion(x * push - y * turn, y * push + x * turn);
                    aim.pointer()
                };
                let initial = stroke(22, 0);
                for reach in [22, 35, 60, 80, 100, 5000] {
                    assert_eq!(stroke(reach, 0), initial);
                    assert_eq!(stroke(reach, 100), initial);
                }
            }
        }
    }

    #[test]
    fn pointer_moves_within_the_wedge_and_tracks_digit_selection() {
        let mut aim = Aim::default();
        aim.motion(-10, -60);
        assert_eq!(aim.pointer(), (1, 350.5));
        aim.motion(4, 22);
        assert_eq!(aim.pointer(), (0, 0.0));
        let mut aim = Aim::default();
        aim.motion(0, -60);
        aim.motion(10, 0);
        assert_eq!(aim.pointer(), (1, 24.4));
        aim.motion(1, 0);
        assert_eq!(aim.pointer(), (2, 26.6));
        aim.select(7);
        aim.motion(2, 0);
        assert_eq!(aim.pointer(), (7, 270.0));
    }

    #[test]
    fn half_turns_follow_the_arc_in_both_directions() {
        for steps in [12, 36, 90, 180] {
            for radius in [18.0, 22.0, 32.0, 45.0, 60.0, 80.0] {
                for direction in [-1.0, 1.0] {
                    let mut aim = Aim::default();
                    aim.motion(0, -250);
                    let (mut x, mut y) = (0, -radius as i32);
                    let mut previous = 0.0;
                    for step in 1..=steps {
                        let t = std::f64::consts::PI * f64::from(step) / f64::from(steps);
                        let px = (direction * radius * t.sin()).round() as i32;
                        let py = (-radius * t.cos()).round() as i32;
                        aim.motion(px - x, py - y);
                        (x, y) = (px, py);
                        assert_ne!(aim.slot, 0, "lost arc at r={radius} n={steps} i={step}");
                        let angle = (direction * aim.pointer().1).rem_euclid(360.0);
                        assert!(
                            angle + 1.0 >= previous,
                            "backtracked at r={radius} n={steps} i={step}: {previous} -> {angle}"
                        );
                        previous = angle;
                    }
                    assert_eq!(aim.slot, 5, "r={radius} n={steps} end={previous}");
                }
            }
        }
    }

    #[test]
    fn overshoot_does_not_delay_a_pull_back_or_reversal() {
        for push in [22, 55, 100, 2000] {
            let mut aim = Aim::default();
            aim.motion(0, -push);
            aim.motion(0, -push);
            aim.motion(0, 7);
            assert_eq!(aim.slot, 0);
            aim.motion(0, 37);
            assert_eq!(aim.slot, 5);
            aim.motion(0, -44);
            assert_eq!(aim.slot, 1);
        }
    }

    #[test]
    fn desktop_018_thresholds_select_reverse_and_cancel() {
        let mut aim = Aim::default();
        aim.motion(21, 0);
        assert_eq!(aim.slot, 0);
        aim.motion(1, 0);
        assert_eq!(aim.slot, 3);
        aim.motion(-6, 0);
        assert_eq!(aim.slot, 3);
        aim.motion(-1, 0);
        assert_eq!(aim.slot, 0);
        aim.motion(400, 0);
        aim.motion(-44, 0);
        assert_eq!(aim.slot, 7);
        aim.motion(22, 0);
        assert_eq!(aim.slot, 0);
        aim.select(5);
        aim.motion(1, -1);
        assert_eq!(aim.slot, 5);
    }

    #[test]
    fn jitter_dead_zone_and_flicks() {
        let mut aim = Aim::default();
        aim.motion(2, -2);
        assert_eq!(aim.slot, 0);
        aim.select(5);
        aim.motion(-2, 1);
        assert_eq!(aim.slot, 5);
        aim.motion(2, -80);
        assert_eq!(aim.slot, 1);
        aim.motion(10, 0);
        assert_eq!(aim.slot, 1);
        aim.motion(1, 0);
        assert_eq!(aim.slot, 2);
        aim.motion(-3000, 0);
        assert_eq!(aim.slot, 7);
        aim.motion(22, 0);
        assert_eq!(aim.slot, 0);
    }
}
