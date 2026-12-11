use tauri::{Manager, Runtime, WebviewWindowBuilder};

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
