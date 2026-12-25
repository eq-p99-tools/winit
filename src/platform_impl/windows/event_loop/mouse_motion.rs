//! Convert absolute raw mouse reports to motion in desktop pixels.

use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Desktop {
    pub(crate) virtual_desktop: bool,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

#[derive(Clone, Copy)]
struct Position {
    desktop: Desktop,
    x: f64,
    y: f64,
}

fn absolute_motion(
    previous: Option<Position>,
    report: (i32, i32),
    desktop: Desktop,
) -> ((f64, f64), Position) {
    // Both positions use the same origin, even for a virtual desktop spanning several monitors.
    let current = Position {
        desktop,
        x: f64::from(report.0) * f64::from(desktop.width) / f64::from(u16::MAX),
        y: f64::from(report.1) * f64::from(desktop.height) / f64::from(u16::MAX),
    };
    let last = previous.filter(|p| p.desktop == desktop).unwrap_or(current);
    ((current.x - last.x, current.y - last.y), current)
}

#[derive(Default)]
pub(crate) struct MotionTracker {
    // Keep the full raw device handle, including zero for injected reports.
    positions: HashMap<isize, Position>,
}

impl MotionTracker {
    pub(crate) fn delta(
        &mut self,
        device: isize,
        report: (i32, i32),
        desktop: Option<Desktop>,
    ) -> (f64, f64) {
        let Some(desktop) = desktop else {
            // A button or wheel alone may arrive as a zero relative report.
            if report != (0, 0) {
                self.remove(device);
            }
            return (f64::from(report.0), f64::from(report.1));
        };
        let (delta, position) =
            absolute_motion(self.positions.get(&device).copied(), report, desktop);
        self.positions.insert(device, position);
        delta
    }

    pub(crate) fn remove(&mut self, device: isize) {
        self.positions.remove(&device);
    }

    pub(crate) fn clear(&mut self) {
        self.positions.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Desktop = Desktop { virtual_desktop: false, width: 1920, height: 1080 };

    #[test]
    fn absolute_positions_give_signed_fractional_pixel_deltas() {
        let (first, position) = absolute_motion(None, (32768, 32768), SCREEN);
        assert_eq!(first, (0.0, 0.0));
        let ((x, y), position) = absolute_motion(Some(position), (32767, 32770), SCREEN);
        assert!((x + 1920.0 / 65535.0).abs() < 1e-10);
        assert!((y - 2160.0 / 65535.0).abs() < 1e-10);
        assert_eq!(absolute_motion(Some(position), (32767, 32770), SCREEN).0, (0.0, 0.0));
    }

    #[test]
    fn devices_and_removal_have_independent_baselines() {
        let mut tracker = MotionTracker::default();
        let screen = Some(SCREEN);
        // On 64-bit systems these handles share the same low 32 bits.
        let other = isize::MIN;
        assert_eq!(tracker.delta(0, (0, 65535), screen), (0.0, 0.0));
        assert_eq!(tracker.delta(other, (65535, 0), screen), (0.0, 0.0));
        assert_eq!(tracker.delta(0, (65535, 0), screen), (1920.0, -1080.0));
        tracker.remove(0);
        assert_eq!(tracker.delta(0, (0, 0), screen), (0.0, 0.0));
        assert_eq!(tracker.delta(other, (0, 65535), screen), (-1920.0, 1080.0));
    }

    #[test]
    fn changes_of_size_or_desktop_start_again() {
        let mut tracker = MotionTracker::default();
        let mut desktop = SCREEN;
        tracker.delta(0, (0, 0), Some(desktop));
        desktop.width = 3840;
        assert_eq!(tracker.delta(0, (65535, 0), Some(desktop)), (0.0, 0.0));
        desktop.height = 2160;
        assert_eq!(tracker.delta(0, (65535, 65535), Some(desktop)), (0.0, 0.0));
        desktop.virtual_desktop = true;
        assert_eq!(tracker.delta(0, (0, 0), Some(desktop)), (0.0, 0.0));
        assert_eq!(tracker.delta(0, (65535, 65535), Some(desktop)), (3840.0, 2160.0));
    }

    #[test]
    fn focus_gain_forgets_all_devices_before_the_next_motion() {
        let mut tracker = MotionTracker::default();
        let screen = Some(SCREEN);
        for id in [0, 1] {
            tracker.delta(id, (65535, 65535), screen);
        }
        tracker.clear();
        for id in [0, 1] {
            assert_eq!(tracker.delta(id, (0, 0), screen), (0.0, 0.0));
            assert_eq!(tracker.delta(id, (65535, 0), screen), (1920.0, 0.0));
        }
    }

    #[test]
    fn relative_motion_passes_through_and_button_only_reports_preserve_position() {
        let mut tracker = MotionTracker::default();
        let screen = Some(SCREEN);
        tracker.delta(0, (0, 0), screen);
        assert_eq!(tracker.delta(0, (0, 0), None), (0.0, 0.0));
        assert_eq!(tracker.delta(0, (65535, 0), screen), (1920.0, 0.0));
        assert_eq!(tracker.delta(0, (70000, -3), None), (70000.0, -3.0));
        assert_eq!(tracker.delta(0, (0, 65535), screen), (0.0, 0.0));
    }
}
