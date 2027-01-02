//! Temporary background mouse input for the sound wheel.
use super::*;
use windows_sys::Win32::{
    Foundation::RECT, Graphics::Gdi::ClientToScreen, System::SystemInformation::GetTickCount,
};

// Keep WM_INPUT off the WebView surface. This message-only window shares the
// wheel's UI thread, so movement, paging and release use the same event order.
pub(super) struct Receiver {
    window: HWND,
    previous: RAWINPUTDEVICE,
}

unsafe extern "system" fn receive(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    target: usize,
) -> LRESULT {
    if msg == WM_INPUT {
        on_input(target as HWND, lp);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

impl Receiver {
    pub(super) unsafe fn start(target: HWND) -> Option<Self> {
        let window = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        if !window.is_null() {
            if SetWindowSubclass(window, Some(receive), ID, target as usize) != 0 {
                if let Some(previous) = temporary_input(window, MOUSE) {
                    return Some(Self { window, previous });
                }
            }
            DestroyWindow(window);
        }
        temporary_input(target, MOUSE).map(|previous| Self {
            window: null_mut(),
            previous,
        })
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        unsafe {
            RegisterRawInputDevices(&self.previous, 1, size_of::<RAWINPUTDEVICE>() as u32);
            if !self.window.is_null() {
                RemoveWindowSubclass(self.window, Some(receive), ID);
                // A right click can finish the hold from inside receive().
                PostMessageW(self.window, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Motion {
    trail: Option<Trail>,
    last_raw: Option<Instant>,
}

impl Motion {
    pub(super) fn start(foreground: HWND, held: bool) -> Self {
        if !held {
            return Self::default();
        }
        let trail =
            cursor().map(|p| Trail::new(p, anchored(foreground, p), unsafe { GetTickCount() }));
        Self {
            trail,
            last_raw: None,
        }
    }

    pub(super) fn raw(&mut self) {
        self.last_raw = Some(Instant::now());
    }

    pub(super) fn rebase(&mut self) {
        if let (Some(trail), Some(p)) = (self.trail.as_mut(), cursor()) {
            trail.last = p;
            trail.since = unsafe { GetTickCount() };
        }
    }

    pub(super) fn sample(&mut self) -> (i32, i32) {
        // A raw packet and its desktop echo must never count twice. Allow
        // fallback again if a device stops reporting relative motion.
        if self
            .last_raw
            .is_some_and(|at| at.elapsed() < Duration::from_millis(35))
        {
            self.rebase();
            return (0, 0);
        }
        let (Some(trail), Some(p)) = (self.trail.as_mut(), cursor()) else {
            return (0, 0);
        };
        if trail.anchored {
            // GetMouseMovePointsEx includes the query point and returns the
            // newest first. Coordinates are signed 16-bit on virtual desktops.
            let query = MOUSEMOVEPOINT {
                x: p.x & 0xffff,
                y: p.y & 0xffff,
                ..Default::default()
            };
            let mut points = [MOUSEMOVEPOINT::default(); 64];
            let count = unsafe {
                GetMouseMovePointsEx(
                    size_of::<MOUSEMOVEPOINT>() as u32,
                    &query,
                    points.as_mut_ptr(),
                    points.len() as i32,
                    GMMP_USE_DISPLAY_POINTS,
                )
            };
            if count > 0 {
                return trail.history(&points[..count as usize]);
            }
            // Don't replay a failed lookup as history on the next frame.
            trail.since = unsafe { GetTickCount() };
        }
        trail.step(p)
    }
}

// Minecraft can report CURSOR_SHOWING even when it warps to the middle of
// the client area every frame. A visible desktop pointer elsewhere stays free.
fn anchored(hwnd: HWND, p: POINT) -> bool {
    unsafe {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if GetCursorInfo(&mut info) != 0 && info.flags & CURSOR_SHOWING == 0 {
            return true;
        }
        let mut rect = RECT::default();
        if hwnd.is_null() || GetClientRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let mut center = POINT {
            x: rect.right / 2,
            y: rect.bottom / 2,
        };
        ClientToScreen(hwnd, &mut center) != 0
            && p.x.abs_diff(center.x) <= 1
            && p.y.abs_diff(center.y) <= 1
    }
}

struct Trail {
    origin: POINT,
    last: POINT,
    anchored: bool,
    since: u32,
}

impl Trail {
    fn new(origin: POINT, anchored: bool, since: u32) -> Self {
        Self {
            origin,
            last: origin,
            anchored,
            since,
        }
    }

    fn step(&mut self, p: POINT) -> (i32, i32) {
        let old = std::mem::replace(&mut self.last, p);
        if self.anchored && p.x == self.origin.x && p.y == self.origin.y {
            return (0, 0);
        }
        (p.x - old.x, p.y - old.y)
    }

    fn history(&mut self, newest_first: &[MOUSEMOVEPOINT]) -> (i32, i32) {
        let n = newest_first
            .iter()
            .take_while(|p| (p.time.wrapping_sub(self.since) as i32) > 0)
            .count();
        if n == 0 {
            return (0, 0);
        }
        self.since = newest_first[0].time;
        let mut delta = (0, 0);
        for point in newest_first[..n].iter().rev() {
            let step = self.step(POINT {
                x: point.x as i16 as i32,
                y: point.y as i16 as i32,
            });
            delta.0 += step.0;
            delta.1 += step.1;
        }
        delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: i32, y: i32, time: u32) -> MOUSEMOVEPOINT {
        MOUSEMOVEPOINT {
            x: x & 0xffff,
            y: y & 0xffff,
            time,
            ..Default::default()
        }
    }

    #[test]
    fn message_window_owns_mouse_only_during_the_hold() {
        unsafe fn registered_mouse() -> Option<(usize, u32)> {
            let mut devices = [RAWINPUTDEVICE::default(); 64];
            let mut count = devices.len() as u32;
            let n = GetRegisteredRawInputDevices(
                devices.as_mut_ptr(),
                &mut count,
                size_of::<RAWINPUTDEVICE>() as u32,
            );
            devices[..n as usize]
                .iter()
                .find(|d| d.usUsagePage == 1 && d.usUsage == MOUSE)
                .map(|d| (d.hwndTarget as usize, d.dwFlags))
        }
        unsafe {
            let before = registered_mouse();
            let receiver = Receiver::start(null_mut()).unwrap();
            let hwnd = receiver.window;
            assert!(!hwnd.is_null());
            assert_eq!(registered_mouse(), Some((hwnd as usize, RIDEV_INPUTSINK)));
            drop(receiver);
            assert_eq!(registered_mouse(), before);
            let mut close = MSG::default();
            assert_ne!(
                PeekMessageW(&mut close, hwnd, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                0
            );
            DispatchMessageW(&close);
            assert_eq!(IsWindow(hwnd), 0);
        }
    }

    #[test]
    fn stationary_game_cursor_can_aim_in_all_eight_directions() {
        for (i, (dx, dy)) in [
            (0, -4),
            (4, -4),
            (4, 0),
            (4, 4),
            (0, 4),
            (-4, 4),
            (-4, 0),
            (-4, -4),
        ]
        .into_iter()
        .enumerate()
        {
            let mut trail = Trail::new(POINT { x: 960, y: 540 }, true, 100);
            let mut aim = Aim::default();
            for frame in 0..8 {
                let t = 101 + frame * 2;
                let (x, y) = trail.history(&[point(960, 540, t + 1), point(960 + dx, 540 + dy, t)]);
                aim.motion(x, y);
            }
            assert_eq!(aim.slot, i as u8 + 1);
        }
    }

    #[test]
    fn several_returns_between_frames_accumulate_once() {
        let mut trail = Trail::new(POINT { x: 960, y: 540 }, true, 10);
        let frames = [
            point(960, 540, 16),
            point(976, 536, 15),
            point(965, 539, 14),
            point(960, 540, 13),
            point(970, 537, 12),
            point(960, 540, 11),
            point(700, 800, 9),
        ];
        assert_eq!(trail.history(&frames), (26, -7));
        assert_eq!(trail.history(&frames), (0, 0));
        assert_eq!(
            trail.history(&[point(960, 540, 19), point(953, 549, 18), frames[0]]),
            (-7, 9)
        );
    }

    #[test]
    fn negative_monitor_and_clock_rollover() {
        let mut trail = Trail::new(POINT { x: -960, y: -540 }, true, u32::MAX - 2);
        let points = [
            point(-960, -540, 1),
            point(-960, -570, u32::MAX),
            point(-700, 0, u32::MAX - 3),
        ];
        assert_eq!(trail.history(&points), (0, -30));
    }

    #[test]
    fn ordinary_pointer_can_cancel_at_origin() {
        let origin = POINT { x: 500, y: 320 };
        let mut trail = Trail::new(origin, false, 0);
        assert_eq!(trail.step(POINT { x: 461, y: 320 }), (-39, 0));
        assert_eq!(trail.step(origin), (39, 0));
    }
}
