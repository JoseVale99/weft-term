use serde::{Deserialize, Serialize};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use tauri::{Manager, Runtime, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// The window geometry the user last left, restored on the next launch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) maximized: bool,
}

/// A saved geometry is only usable when it fits a real window.
fn usable(geometry: Geometry) -> bool {
    geometry.width.is_finite()
        && geometry.height.is_finite()
        && geometry.width >= 400.0
        && geometry.height >= 300.0
        && geometry.x.is_finite()
        && geometry.y.is_finite()
        && geometry.x.abs() < 100_000.0
        && geometry.y.abs() < 100_000.0
}

fn parse_geometry(text: &str) -> Option<Geometry> {
    let geometry = serde_json::from_str::<Geometry>(text).ok()?;
    usable(geometry).then_some(geometry)
}

fn geometry_path<R: Runtime, M: Manager<R>>(manager: &M) -> Option<std::path::PathBuf> {
    manager
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("window.json"))
}

fn write_geometry(path: &std::path::Path, geometry: &Geometry) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = match serde_json::to_string(geometry) {
        Ok(text) => text,
        Err(_) => return,
    };
    let temp = path.with_extension("json.tmp");
    // Atomic swap: a crash mid-write never corrupts the last good geometry.
    if std::fs::write(&temp, text).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

/// Builds the window where the user last left it; the config default applies
/// only to the first launch.
pub fn restore<'a, R: Runtime, M: Manager<R>>(
    manager: &M,
    builder: WebviewWindowBuilder<'a, R, M>,
) -> (WebviewWindowBuilder<'a, R, M>, Option<Geometry>) {
    let Some(path) = geometry_path(manager) else {
        return (builder, None);
    };
    let saved = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_geometry(&text));
    let Some(geometry) = saved else {
        return (builder, None);
    };
    let builder = builder
        .position(geometry.x, geometry.y)
        .inner_size(geometry.width, geometry.height);
    (builder, Some(geometry))
}

/// Saves the geometry while the window moves or resizes, debounced, plus once
/// more when it closes. `saved` seeds the last known normal state.
pub fn track(window: &WebviewWindow, saved: Option<Geometry>) {
    let Some(path) = geometry_path(window) else {
        return;
    };
    // While maximized the size and position describe the monitor, so the last
    // normal geometry is kept for the next unmaximized launch.
    let last = Arc::new(Mutex::new(saved));
    let (send, recv) = mpsc::channel::<Geometry>();
    let writer_path = path.clone();
    let writer = std::thread::Builder::new()
        .name("weft-window-geometry".into())
        .spawn(move || {
            let mut pending: Option<Geometry>;
            loop {
                pending = match recv.recv() {
                    Ok(geometry) => Some(geometry),
                    Err(_) => return,
                };
                // Debounce: a resize storm ends as one write of the last value.
                loop {
                    match recv.recv_timeout(std::time::Duration::from_millis(300)) {
                        Ok(latest) => pending = Some(latest),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Some(geometry) = pending.take() {
                                write_geometry(&writer_path, &geometry);
                            }
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            if let Some(geometry) = pending.take() {
                                write_geometry(&writer_path, &geometry);
                            }
                            return;
                        }
                    }
                }
            }
        });
    // The writer lives for the whole process; the handle is not needed again.
    std::mem::forget(writer);
    let sender = Arc::new(Mutex::new(send));
    // The handler must outlive this call, so it holds a window handle clone.
    let handle = window.clone();
    let on_event = {
        let last = Arc::clone(&last);
        let sender = Arc::clone(&sender);
        move |event: &WindowEvent| {
            if !matches!(
                event,
                WindowEvent::Resized(_)
                    | WindowEvent::Moved(_)
                    | WindowEvent::CloseRequested { .. }
                    | WindowEvent::Destroyed
            ) {
                return;
            }
            let geometry = capture(&handle, &last);
            let Some(geometry) = geometry else { return };
            if let Ok(sender) = sender.lock() {
                let _ = sender.send(geometry);
            }
        }
    };
    window.on_window_event(on_event);
}

/// Reads the current window state as a geometry, keeping the last normal
/// geometry while maximized so only the flag changes.
fn capture(window: &WebviewWindow, last: &Mutex<Option<Geometry>>) -> Option<Geometry> {
    let scale = window.scale_factor().ok()?;
    let maximized = window.is_maximized().ok()?;
    let mut guard = last.lock().ok()?;
    if maximized {
        // Keep the previous normal geometry; only the flag changes.
        let normal = (*guard)?;
        return Some(Geometry {
            maximized,
            ..normal
        });
    }
    let size = window.inner_size().ok()?;
    let position = window.outer_position().ok()?;
    let geometry = Geometry {
        x: position.x as f64 / scale,
        y: position.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
        maximized: false,
    };
    if !usable(geometry) {
        return None;
    }
    *guard = Some(geometry);
    Some(geometry)
}

#[cfg(target_os = "macos")]
pub fn decorate<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    // The webview paints its own translucency from the terminal opacity
    // setting; the window itself just allows it.
    builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(14.0, 15.0))
        .transparent(true)
}

#[cfg(not(target_os = "macos"))]
pub fn decorate<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder.decorations(false).transparent(true)
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum Control {
    Minimize,
    Maximize,
    Close,
}

#[derive(serde::Serialize)]
pub struct Controls {
    left: Vec<Control>,
    right: Vec<Control>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            left: Vec::new(),
            right: vec![Control::Minimize, Control::Maximize, Control::Close],
        }
    }
}

#[tauri::command]
pub async fn window_controls() -> Result<ControlPreference, String> {
    crate::background(|| {
        Ok(ControlPreference {
            layout: platform::controls(),
            watch: platform::WATCH_LAYOUT,
        })
    })
    .await
}

#[derive(serde::Serialize)]
pub struct ControlPreference {
    layout: Controls,
    watch: bool,
}

mod platform {
    pub(super) const WATCH_LAYOUT: bool = cfg!(target_os = "linux");

    #[cfg(not(target_os = "linux"))]
    pub(super) fn controls() -> super::Controls {
        super::Controls::default()
    }

    #[cfg(target_os = "linux")]
    pub(super) use linux::controls;

    #[cfg(target_os = "linux")]
    mod linux {
        use super::super::{Control, Controls};
        use std::{env, fs, path::PathBuf, process::Command};

        pub(in super::super) fn controls() -> Controls {
            let desktop = env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let root = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
            if desktop
                .split(':')
                .any(|name| matches!(name, "kde" | "plasma"))
                || env::var_os("KDE_FULL_SESSION").is_some()
            {
                return root
                    .as_ref()
                    .and_then(|root| {
                        fs::read_to_string(root.join("kwinrc"))
                            .ok()
                            .and_then(|config| kde_layout(&config))
                            .or_else(|| {
                                fs::read_to_string(root.join("kdedefaults/kwinrc"))
                                    .ok()
                                    .and_then(|config| kde_layout(&config))
                            })
                    })
                    .unwrap_or_default();
            }
            if desktop.contains("xfce") {
                return setting(
                    "xfconf-query",
                    &["-c", "xfwm4", "-p", "/general/button_layout"],
                )
                .and_then(|value| {
                    value.split_once('|').map(|(left, right)| {
                        layout(button_codes(left, "HMC"), button_codes(right, "HMC"))
                    })
                })
                .unwrap_or_default();
            }
            let schema = if desktop.contains("cinnamon") {
                "org.cinnamon.desktop.wm.preferences"
            } else if desktop.contains("mate") {
                "org.mate.Marco.general"
            } else {
                "org.gnome.desktop.wm.preferences"
            };
            let preference = setting("gsettings", &["get", schema, "button-layout"]);
            preference
                .as_deref()
                .and_then(named_layout)
                .unwrap_or_default()
        }

        fn setting(program: &str, args: &[&str]) -> Option<String> {
            let output = Command::new(program).args(args).output().ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        }

        fn kde_layout(config: &str) -> Option<Controls> {
            let (mut left, mut right) = (None, None);
            let mut in_group = false;
            for line in config.lines().map(str::trim) {
                if line.starts_with('[') {
                    in_group = line == "[org.kde.kdecoration2]";
                } else if in_group && let Some((key, value)) = line.split_once('=') {
                    match key.trim() {
                        "ButtonsOnLeft" => left = Some(value.trim()),
                        "ButtonsOnRight" => right = Some(value.trim()),
                        _ => {}
                    }
                }
            }
            if left.is_none() && right.is_none() {
                return None;
            }
            let left = left.unwrap_or_default();
            let right = right.unwrap_or(if left.contains('X') { "" } else { "IAX" });
            Some(layout(
                button_codes(left, "IAX"),
                button_codes(right, "IAX"),
            ))
        }

        fn button_codes(value: &str, codes: &str) -> Vec<Control> {
            value
                .chars()
                .filter_map(|code| match codes.find(code) {
                    Some(0) => Some(Control::Minimize),
                    Some(1) => Some(Control::Maximize),
                    Some(2) => Some(Control::Close),
                    _ => None,
                })
                .collect()
        }

        fn named_layout(value: &str) -> Option<Controls> {
            let (left, right) = value.trim_matches(['\'', '"']).split_once(':')?;
            let buttons = |side: &str| {
                side.split(',')
                    .filter_map(|item| match item.trim() {
                        "minimize" => Some(Control::Minimize),
                        "maximize" => Some(Control::Maximize),
                        "close" => Some(Control::Close),
                        _ => None,
                    })
                    .collect()
            };
            Some(layout(buttons(left), buttons(right)))
        }

        fn layout(left: Vec<Control>, right: Vec<Control>) -> Controls {
            let mut seen = Vec::new();
            let mut unique = |mut buttons: Vec<Control>| {
                buttons.retain(|button| {
                    if seen.contains(button) {
                        return false;
                    }
                    seen.push(*button);
                    true
                });
                buttons
            };
            let mut result = Controls {
                left: unique(left),
                right: unique(right),
            };
            for button in [Control::Minimize, Control::Maximize, Control::Close] {
                if result.left.contains(&button) || result.right.contains(&button) {
                    continue;
                }
                if result.left.contains(&Control::Close)
                    || (result.right.is_empty() && !result.left.is_empty())
                {
                    result.left.push(button);
                } else {
                    let index = result
                        .right
                        .iter()
                        .position(|item| *item == Control::Close)
                        .unwrap_or(result.right.len());
                    result.right.insert(index, button);
                }
            }
            result
        }

        #[cfg(test)]
        mod tests {
            use super::*;

            #[test]
            fn desktop_preferences_preserve_side_and_order() {
                let kde = kde_layout("[other]\nButtonsOnLeft=IAX\n[org.kde.kdecoration2]\nButtonsOnLeft=XAI\nButtonsOnRight=").expect("KWin layout");
                assert!(kde.left == [Control::Close, Control::Maximize, Control::Minimize]);
                assert!(kde.right.is_empty());
                let split = named_layout("'close:minimize,maximize'").expect("GNOME layout");
                assert!(split.left == [Control::Close]);
                assert!(split.right == [Control::Minimize, Control::Maximize]);
                let gnome = named_layout("'appmenu:close'").expect("GNOME defaults");
                assert!(gnome.left.is_empty());
                assert!(gnome.right == [Control::Minimize, Control::Maximize, Control::Close]);
                assert!(
                    button_codes("SHMC", "HMC")
                        == [Control::Minimize, Control::Maximize, Control::Close]
                );
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn software_rendering(renderer: Option<&str>) -> bool {
    renderer == Some("software")
}

#[cfg(target_os = "linux")]
pub fn configure_rendering(window: &WebviewWindow) -> tauri::Result<()> {
    use webkit2gtk::{
        CacheModel, HardwareAccelerationPolicy, SettingsExt, WebContextExt, WebViewExt,
    };
    let software = software_rendering(std::env::var("WEFT_RENDERER").ok().as_deref());
    window.with_webview(move |view| {
        let webview = view.inner();
        // The desktop contains a single local document, with no back/forward cache.
        if let Some(context) = webview.context() {
            context.set_cache_model(CacheModel::DocumentViewer);
        }
        if software && let Some(settings) = webview.settings() {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    })
}

#[cfg(not(target_os = "linux"))]
pub fn configure_rendering(_: &WebviewWindow) -> tauri::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_round_trips_through_the_saved_file_format() {
        let geometry = Geometry {
            x: -8.0,
            y: 24.0,
            width: 1440.0,
            height: 900.0,
            maximized: false,
        };
        let text = serde_json::to_string(&geometry).expect("serialize");
        assert_eq!(parse_geometry(&text), Some(geometry));
    }

    #[test]
    fn unusable_geometries_are_rejected() {
        let valid = Geometry {
            x: 0.0,
            y: 0.0,
            width: 1440.0,
            height: 900.0,
            maximized: false,
        };
        let too_small = Geometry {
            width: 10.0,
            ..valid
        };
        let text = serde_json::to_string(&too_small).expect("serialize");
        assert_eq!(parse_geometry(&text), None);
        let nan = Geometry {
            x: f64::NAN,
            ..valid
        };
        let text = serde_json::to_string(&nan).expect("serialize");
        assert_eq!(parse_geometry(&text), None);
        assert_eq!(parse_geometry("no es json"), None);
    }

    #[test]
    fn a_maximized_launch_keeps_the_last_normal_geometry() {
        let normal = Geometry {
            x: 10.0,
            y: 20.0,
            width: 1440.0,
            height: 900.0,
            maximized: false,
        };
        let maximized = Geometry {
            maximized: true,
            ..normal
        };
        let text = serde_json::to_string(&maximized).expect("serialize");
        let parsed = parse_geometry(&text).expect("usable");
        assert!(parsed.maximized);
        assert_eq!(
            (parsed.x, parsed.y, parsed.width, parsed.height),
            (10.0, 20.0, 1440.0, 900.0)
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn software_rendering_is_opt_in() {
    assert!(!software_rendering(None));
    assert!(software_rendering(Some("software")));
    assert!(!software_rendering(Some("auto")));
}
