//! Which size and monitors a session gets.

use engine::{Desktop, DesktopMonitor};
use rdpfile::{DisplaySize, Document, Settings};
use win::monitors::Monitor;

/// The desktop to ask for, and the monitors it fills: none for a window. `monitors`: all of this computer, never
/// empty. `current`: the one the user is looking at.
pub fn choose(
    settings: &Settings,
    document: &Document,
    monitors: &[Monitor],
    current: Monitor,
) -> (Desktop, Vec<Monitor>) {
    if settings.all_monitors {
        let mut chosen = selected(document, monitors);
        if chosen.len() > 1 {
            if !chosen.iter().any(|monitor| monitor.primary) {
                chosen[0].primary = true;
            }
            return (Desktop::Monitors(relative(&chosen)), chosen);
        }
    }
    let single = |width: u32, height: u32| Desktop::Single {
        width: u16::try_from(width).unwrap_or(u16::MAX),
        height: u16::try_from(height).unwrap_or(u16::MAX),
        scale: current.scale,
    };
    match settings.display {
        DisplaySize::Fixed { width, height } if !settings.all_monitors => {
            (single(width.into(), height.into()), Vec::new())
        }
        _ => (single(current.width, current.height), vec![current]),
    }
}

/// `selectedmonitors`, with the numbers `/l` shows. All of them when it is missing or wrong.
fn selected(document: &Document, monitors: &[Monitor]) -> Vec<Monitor> {
    let chosen: Vec<Monitor> = document
        .str("selectedmonitors")
        .unwrap_or_default()
        .split(',')
        .filter_map(|id| monitors.get(id.trim().parse::<usize>().ok()?).copied())
        .collect();
    if chosen.is_empty() { monitors.to_vec() } else { chosen }
}

/// The protocol wants the primary monitor at 0, 0.
fn relative(monitors: &[Monitor]) -> Vec<DesktopMonitor> {
    let origin = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .map_or((0, 0), |primary| (primary.left, primary.top));
    monitors
        .iter()
        .map(|monitor| DesktopMonitor {
            left: monitor.left - origin.0,
            top: monitor.top - origin.1,
            width: monitor.width,
            height: monitor.height,
            primary: monitor.primary,
            scale: monitor.scale,
        })
        .collect()
}

/// The sizes the Display tab offers, smaller than the monitor.
pub fn window_sizes(monitor: Monitor) -> Vec<(u16, u16)> {
    const SIZES: [(u16, u16); 18] = [
        (640, 480),
        (800, 600),
        (1024, 768),
        (1280, 720),
        (1280, 768),
        (1280, 800),
        (1280, 1024),
        (1366, 768),
        (1440, 900),
        (1400, 1050),
        (1600, 900),
        (1600, 1200),
        (1680, 1050),
        (1920, 1080),
        (1920, 1200),
        (2560, 1440),
        (2560, 1600),
        (3840, 2160),
    ];
    SIZES
        .into_iter()
        .filter(|(width, height)| {
            let (width, height) = (u32::from(*width), u32::from(*height));
            width <= monitor.width && height <= monitor.height && (width, height) != (monitor.width, monitor.height)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use rdpfile::Value;

    use super::*;

    fn monitor(left: i32, width: u32, primary: bool) -> Monitor {
        Monitor {
            left,
            top: 0,
            width,
            height: 1080,
            primary,
            scale: 100,
        }
    }

    #[test]
    fn every_choice_of_the_display_tab() {
        let monitors = [
            monitor(0, 1920, true),
            monitor(-1280, 1280, false),
            monitor(1920, 1600, false),
        ];
        let mut settings = Settings::default();
        let mut document = Document::default();
        let single = |width, height| Desktop::Single {
            width,
            height,
            scale: 100,
        };

        let chosen = choose(&settings, &document, &monitors, monitors[2]);
        assert_eq!(chosen, (single(1600, 1080), vec![monitors[2]]));

        settings.display = DisplaySize::Fixed {
            width: 1280,
            height: 720,
        };
        assert_eq!(
            choose(&settings, &document, &monitors, monitors[0]),
            (single(1280, 720), vec![])
        );

        settings.all_monitors = true;
        let (desktop, used) = choose(&settings, &document, &monitors, monitors[0]);
        assert_eq!(used.len(), 3);
        assert!(matches!(desktop, Desktop::Monitors(list) if list[1].left == -1280));

        // Without the primary monitor, another one takes its place at 0, 0.
        document.set("selectedmonitors", Value::Str("2,1,9".into()));
        let (desktop, used) = choose(&settings, &document, &monitors, monitors[0]);
        assert_eq!(used.len(), 2);
        let Desktop::Monitors(list) = desktop else { panic!() };
        assert!(list[0].primary && list[0].left == 0 && list[1].left == -3200);

        // One monitor only: a normal full screen.
        let chosen = choose(&settings, &Document::default(), &monitors[..1], monitors[0]);
        assert_eq!(chosen, (single(1920, 1080), vec![monitors[0]]));
    }

    #[test]
    fn offered_sizes_fit_in_the_monitor() {
        let sizes = window_sizes(monitor(0, 1920, true));
        assert!(sizes.contains(&(1680, 1050)) && !sizes.contains(&(1920, 1080)) && !sizes.contains(&(1600, 1200)));
    }
}
