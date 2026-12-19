//! Game controllers (Xbox, PlayStation, generic USB/Bluetooth pads) for the game's kiosk.
//! A background thread watches the pads and sends simple button presses; the app turns them
//! into the same keys the keyboard uses. On Linux it reads the input devices directly (no
//! extra system libraries); on Windows and macOS it uses the gilrs library.

use std::sync::mpsc::{channel, Receiver, Sender};

/// The buttons the app cares about (named like an Xbox pad).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Btn {
    Up,
    Down,
    Left,
    Right,
    /// bottom button (A on Xbox, cross on PlayStation)
    A,
    /// right button (B, circle)
    B,
    /// left button (X, square)
    X,
    /// top button (Y, triangle)
    Y,
    /// shoulder buttons
    Lb,
    Rb,
    Start,
    Select,
}

/// (button, pressed) — a release is sent too, so held directions can repeat.
pub type PadMsg = (Btn, bool);

/// Start watching the pads. Every press also asks egui for a new frame.
pub fn start(ctx: egui::Context) -> Receiver<PadMsg> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("pads".into())
        .spawn(move || backend::run(tx, ctx))
        .ok();
    rx
}

/// The four directions from the stick, the cross (hat) and the cross buttons, sent once
/// when they change.
#[derive(Default)]
struct Dirs {
    stick: [bool; 4],
    hat: [bool; 4],
    btn: [bool; 4],
    sent: [bool; 4],
}

const DIRS: [Btn; 4] = [Btn::Up, Btn::Down, Btn::Left, Btn::Right];

impl Dirs {
    /// A stick axis from -1 to 1 (y: -1 is up). Some hysteresis so it doesn't flicker.
    fn stick_axis(&mut self, x_axis: bool, v: f32) {
        let (neg, pos) = if x_axis { (2, 3) } else { (0, 1) };
        for (i, on) in [(neg, v < 0.0), (pos, v > 0.0)] {
            let a = v.abs();
            if on && a > 0.6 {
                self.stick[i] = true;
            } else if !on || a < 0.4 {
                self.stick[i] = false;
            }
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn hat_axis(&mut self, x_axis: bool, v: i32) {
        let (neg, pos) = if x_axis { (2, 3) } else { (0, 1) };
        self.hat[neg] = v < 0;
        self.hat[pos] = v > 0;
    }

    fn flush(&mut self, tx: &Sender<PadMsg>, ctx: &egui::Context) -> bool {
        let mut ok = true;
        for i in 0..4 {
            let now = self.stick[i] || self.hat[i] || self.btn[i];
            if now != self.sent[i] {
                self.sent[i] = now;
                ok &= tx.send((DIRS[i], now)).is_ok();
                ctx.request_repaint();
            }
        }
        ok
    }
}

#[cfg(target_os = "linux")]
mod backend {
    use super::*;
    use std::collections::HashSet;
    use std::io::Read;
    use std::os::unix::io::AsRawFd;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const BTN_JOYSTICK: usize = 0x120;
    const BTN_GAMEPAD: usize = 0x130;

    /// The device has gamepad or joystick buttons (from /sys, no permissions needed).
    fn is_pad(event_dir: &std::path::Path) -> bool {
        std::fs::read_to_string(event_dir.join("device/capabilities/key")).map(|c| has_pad_buttons(&c)).unwrap_or(false)
    }

    /// The «key» capabilities of an input device (hex words, the highest first) include
    /// gamepad or joystick buttons.
    pub(super) fn has_pad_buttons(caps: &str) -> bool {
        let words: Vec<u64> = caps.split_whitespace().rev().filter_map(|w| u64::from_str_radix(w, 16).ok()).collect();
        let bit = |b: usize| words.get(b / 64).map(|w| w >> (b % 64) & 1 == 1).unwrap_or(false);
        bit(BTN_GAMEPAD) || bit(BTN_JOYSTICK)
    }

    pub fn run(tx: Sender<PadMsg>, ctx: egui::Context) {
        let open: Arc<Mutex<HashSet<String>>> = Arc::default();
        loop {
            if let Ok(rd) = std::fs::read_dir("/sys/class/input") {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !name.starts_with("event") || open.lock().map(|o| o.contains(&name)).unwrap_or(true) || !is_pad(&e.path()) {
                        continue;
                    }
                    let Ok(file) = std::fs::File::open(format!("/dev/input/{name}")) else { continue };
                    if let Ok(mut o) = open.lock() {
                        o.insert(name.clone());
                    }
                    let (tx, ctx, open) = (tx.clone(), ctx.clone(), open.clone());
                    std::thread::spawn(move || {
                        read_pad(file, &tx, &ctx);
                        if let Ok(mut o) = open.lock() {
                            o.remove(&name);
                        }
                    });
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }

    /// Range of an absolute axis (EVIOCGABS).
    fn abs_range(fd: i32, axis: u32) -> Option<(i32, i32)> {
        let mut info = [0i32; 6];
        let req = (2u64 << 30) | (24u64 << 16) | (0x45u64 << 8) | (0x40 + axis as u64);
        // SAFETY: EVIOCGABS fills a struct input_absinfo, six i32 values
        let r = unsafe { libc::ioctl(fd, req as _, info.as_mut_ptr()) };
        (r >= 0 && info[2] > info[1]).then_some((info[1], info[2]))
    }

    fn read_pad(mut file: std::fs::File, tx: &Sender<PadMsg>, ctx: &egui::Context) {
        let fd = file.as_raw_fd();
        let x = abs_range(fd, 0);
        let y = abs_range(fd, 1);
        let norm = |v: i32, r: Option<(i32, i32)>| {
            let (lo, hi) = r.unwrap_or((-32768, 32767));
            (v - lo) as f32 / (hi - lo) as f32 * 2.0 - 1.0
        };
        let mut dirs = Dirs::default();
        let size = std::mem::size_of::<libc::input_event>();
        let mut buf = vec![0u8; size * 32];
        loop {
            let Ok(n) = file.read(&mut buf) else { return };
            if n == 0 {
                return;
            }
            for chunk in buf[..n].chunks_exact(size) {
                // SAFETY: the kernel writes whole input_event structs
                let ev: libc::input_event = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const libc::input_event) };
                let (kind, code, value) = (ev.type_, ev.code as usize, ev.value);
                match kind {
                    // keys and buttons
                    0x01 => {
                        let btn = match code {
                            0x130 | 0x120 => Some(Btn::A),
                            0x131 | 0x121 => Some(Btn::B),
                            0x133 | 0x122 => Some(Btn::X),
                            0x134 | 0x123 => Some(Btn::Y),
                            0x136 | 0x124 => Some(Btn::Lb),
                            0x137 | 0x125 => Some(Btn::Rb),
                            0x13b | 0x129 => Some(Btn::Start),
                            0x13a | 0x128 => Some(Btn::Select),
                            0x220..=0x223 => {
                                dirs.btn[code - 0x220] = value != 0;
                                None
                            }
                            _ => None,
                        };
                        if let Some(b) = btn {
                            if value != 2 {
                                if tx.send((b, value == 1)).is_err() {
                                    return;
                                }
                                ctx.request_repaint();
                            }
                        }
                    }
                    // sticks and the cross as a hat
                    0x03 => match code {
                        0 => dirs.stick_axis(true, norm(value, x)),
                        1 => dirs.stick_axis(false, norm(value, y)),
                        0x10 => dirs.hat_axis(true, value),
                        0x11 => dirs.hat_axis(false, value),
                        _ => {}
                    },
                    _ => {}
                }
            }
            if !dirs.flush(tx, ctx) {
                return;
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod backend {
    use super::*;
    use gilrs::{Axis, Button, EventType, Gilrs};
    use std::time::Duration;

    pub fn run(tx: Sender<PadMsg>, ctx: egui::Context) {
        let mut g = match Gilrs::new() {
            Ok(g) => g,
            Err(gilrs::Error::NotImplemented(g)) => g,
            Err(_) => return,
        };
        let mut dirs = Dirs::default();
        loop {
            while let Some(ev) = g.next_event() {
                let (b, down) = match ev.event {
                    EventType::ButtonPressed(b, _) => (b, true),
                    EventType::ButtonReleased(b, _) => (b, false),
                    EventType::AxisChanged(Axis::LeftStickX, v, _) => {
                        dirs.stick_axis(true, v);
                        continue;
                    }
                    EventType::AxisChanged(Axis::LeftStickY, v, _) => {
                        // gilrs: up is positive
                        dirs.stick_axis(false, -v);
                        continue;
                    }
                    _ => continue,
                };
                let btn = match b {
                    Button::South => Btn::A,
                    Button::East => Btn::B,
                    Button::West => Btn::X,
                    Button::North => Btn::Y,
                    Button::LeftTrigger => Btn::Lb,
                    Button::RightTrigger => Btn::Rb,
                    Button::Start => Btn::Start,
                    Button::Select => Btn::Select,
                    Button::DPadUp => {
                        dirs.btn[0] = down;
                        continue;
                    }
                    Button::DPadDown => {
                        dirs.btn[1] = down;
                        continue;
                    }
                    Button::DPadLeft => {
                        dirs.btn[2] = down;
                        continue;
                    }
                    Button::DPadRight => {
                        dirs.btn[3] = down;
                        continue;
                    }
                    _ => continue,
                };
                if tx.send((btn, down)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            if !dirs.flush(&tx, &ctx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn pads_are_told_from_keyboards() {
        // a pad: BTN_SOUTH (0x130) is bit 48 of the fifth word from the end
        assert!(backend::has_pad_buttons("7fdb000000000000 0 0 0 0"));
        // a keyboard: only low key codes
        assert!(!backend::has_pad_buttons("fffffffffffffffe"));
        assert!(!backend::has_pad_buttons(""));
    }

    #[test]
    fn the_stick_needs_a_clear_push() {
        let (tx, rx) = channel();
        let ctx = egui::Context::default();
        let mut d = Dirs::default();
        d.stick_axis(false, -0.5);
        d.flush(&tx, &ctx);
        assert!(rx.try_recv().is_err());
        d.stick_axis(false, -0.9);
        d.flush(&tx, &ctx);
        assert_eq!(rx.try_recv().ok(), Some((Btn::Up, true)));
        // still held while it doesn't come back past the middle
        d.stick_axis(false, -0.5);
        d.flush(&tx, &ctx);
        assert!(rx.try_recv().is_err());
        d.stick_axis(false, 0.0);
        d.flush(&tx, &ctx);
        assert_eq!(rx.try_recv().ok(), Some((Btn::Up, false)));
    }
}
