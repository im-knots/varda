//! `--list-monitors`: print the connected monitors and exit, before any
//! window, GPU context or engine exists.

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

/// Print every connected monitor to stdout.
///
/// # Errors
///
/// Fails when the event loop cannot start.
pub fn list_monitors() -> anyhow::Result<()> {
    let event_loop = EventLoop::new()?;
    let mut lister = Lister::default();
    event_loop
        .run_app(&mut lister)
        .map_err(|e| anyhow::anyhow!("Event loop error: {e:?}"))?;
    print!("{}", format_monitors(&lister.monitors));
    Ok(())
}

/// One monitor, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MonitorLine {
    name: String,
    size: (u32, u32),
    position: (i32, i32),
    primary: bool,
}

#[derive(Default)]
struct Lister {
    monitors: Vec<MonitorLine>,
}

impl ApplicationHandler for Lister {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let primary = event_loop.primary_monitor();
        self.monitors = event_loop
            .available_monitors()
            .map(|m| {
                let size = m.size();
                let position = m.position();
                MonitorLine {
                    name: crate::output::window::monitor_name(&m),
                    size: (size.width, size.height),
                    position: (position.x, position.y),
                    primary: primary.as_ref() == Some(&m),
                }
            })
            .collect();
        event_loop.exit();
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

/// The names line up so `--display` values can be read off the first column.
fn format_monitors(monitors: &[MonitorLine]) -> String {
    use std::fmt::Write;
    if monitors.is_empty() {
        return "No monitors found\n".into();
    }
    let name_width = monitors.iter().map(|m| m.name.len()).max().unwrap_or(0);
    let sizes: Vec<String> = monitors
        .iter()
        .map(|m| format!("{}x{}", m.size.0, m.size.1))
        .collect();
    let size_width = sizes.iter().map(String::len).max().unwrap_or(0);
    let mut out = String::new();
    for (monitor, size) in monitors.iter().zip(&sizes) {
        let (x, y) = monitor.position;
        let primary = if monitor.primary { "  (primary)" } else { "" };
        let _ = writeln!(
            out,
            "{:<name_width$}  {size:<size_width$}  at {x},{y}{primary}",
            monitor.name
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str, size: (u32, u32), position: (i32, i32), primary: bool) -> MonitorLine {
        MonitorLine {
            name: name.into(),
            size,
            position,
            primary,
        }
    }

    #[test]
    fn monitors_list_in_aligned_columns() {
        let text = format_monitors(&[
            line("DP-1", (720, 480), (1920, 0), false),
            line("HDMI-A-1", (1920, 1080), (0, 0), true),
        ]);
        assert_eq!(
            text,
            "DP-1      720x480    at 1920,0\n\
             HDMI-A-1  1920x1080  at 0,0  (primary)\n"
        );
    }

    #[test]
    fn no_monitors_says_so() {
        assert_eq!(format_monitors(&[]), "No monitors found\n");
    }
}
