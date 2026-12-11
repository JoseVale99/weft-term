use std::path::PathBuf;

use serde as _;
use thiserror as _;
use toml as _;
use weft_config::{Config, Error};

fn temporary(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weft-config-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("config.toml")
}

#[test]
fn a_missing_file_yields_the_defaults() {
    let path = temporary("missing");
    let config = Config::load(&path).expect("missing file is not an error");
    assert_eq!(config, Config::default());
    assert_eq!(config.terminal.scrollback, 10_000);
    assert_eq!(config.terminal.font_size, 15);
    assert_eq!(config.terminal.opacity, 100);
    assert!(!config.agent.auto_approve);
}

#[test]
fn partial_sections_fall_back_to_defaults() {
    let path = temporary("partial");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[terminal]\nscrollback = 500\n").unwrap();

    let config = Config::load(&path).expect("partial file must load");
    assert_eq!(config.terminal.scrollback, 500);
    assert_eq!(config.terminal.theme, "weft-dark");
    assert_eq!(config.terminal.opacity, 100);
    assert_eq!(config.terminal.font_size, 15);
    assert_eq!(config.editor.history_limit, 5_000);
}

#[test]
fn unknown_keys_are_rejected_instead_of_ignored() {
    let path = temporary("unknown");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[terminal]\nscrollbak = 500\n").unwrap();

    match Config::load(&path) {
        Err(Error::Parse { .. }) => {}
        other => panic!("expected a parse error, got {other:?}"),
    }
}

#[test]
fn values_out_of_range_are_rejected() {
    let path = temporary("range");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[terminal]\nscrollback = 3\n").unwrap();

    match Config::load(&path) {
        Err(Error::Invalid { field, .. }) => assert_eq!(field, "terminal.scrollback"),
        other => panic!("expected an invalid value error, got {other:?}"),
    }
}

#[test]
fn font_sizes_outside_the_supported_range_are_rejected() {
    let path = temporary("font-range");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for font_size in [0, 7, 49, u16::MAX] {
        std::fs::write(&path, format!("[terminal]\nfont_size = {font_size}\n")).unwrap();
        assert!(matches!(
            Config::load(&path),
            Err(Error::Invalid {
                field: "terminal.font_size",
                ..
            })
        ));
    }
}

#[test]
fn supported_font_sizes_survive_saving_and_loading() {
    let path = temporary("font-roundtrip");
    for font_size in [8, 22, 48] {
        let mut config = Config::default();
        config.terminal.font_size = font_size;
        config.save(&path).expect("save font size");
        assert_eq!(
            Config::load(&path)
                .expect("load font size")
                .terminal
                .font_size,
            font_size
        );
    }
}

#[test]
fn retention_limits_are_validated() {
    let path = temporary("retention");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[store]
session_limit = 0
",
    )
    .unwrap();

    match Config::load(&path) {
        Err(Error::Invalid { field, .. }) => assert_eq!(field, "store.session_limit"),
        other => panic!("expected an invalid value error, got {other:?}"),
    }
}

#[test]
fn configured_storage_is_applied_to_the_clickable_sidebar() {
    let path = temporary("storage");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[store]
history_limit = 40
session_limit = 7
",
    )
    .unwrap();
    let config = Config::load(&path).expect("valid file");
    assert_eq!(config.store.history_limit, 40);
    assert_eq!(config.store.session_limit, 7);
}

#[test]
fn an_empty_theme_is_rejected() {
    let path = temporary("theme");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[terminal]\ntheme = \"\"\n").unwrap();

    assert!(matches!(
        Config::load(&path),
        Err(Error::Invalid {
            field: "terminal.theme",
            ..
        })
    ));
}

#[test]
fn saving_and_loading_round_trips_every_field() {
    let path = temporary("roundtrip");
    let config = Config {
        terminal: weft_config::Terminal {
            shell: Some("/bin/zsh".to_owned()),
            scrollback: 42_000,
            theme: "weft-light".to_owned(),
            font_size: 18,
            opacity: 80,
        },
        desktop: weft_config::Desktop {
            follow_system_theme: true,
            window_palette: weft_config::WindowPalette::Light,
            theme_scope: weft_config::ThemeScope::Application,
            use_terminal_accent: true,
            show_explorer: true,
            font_family: "DejaVu Sans Mono".into(),
            cursor: weft_config::Cursor::Bar,
            density: weft_config::Density::Compact,
            ..Default::default()
        },
        themes: Vec::new(),
        store: weft_config::Store {
            history_limit: 1_500,
            session_limit: 120,
        },
        editor: weft_config::Editor {
            multiline: false,
            history_limit: 900,
        },
        agent: weft_config::Agent {
            provider: Some("openai".to_owned()),
            model: Some("gpt-4.1".to_owned()),
            base_url: Some("https://example.test/v1".to_owned()),
            ca_file: None,
            auto_approve: true,
            monthly_budget: Some(250_000),
            retention_days: Some(30),
            rates: vec![weft_config::AgentRate {
                model: "gpt-4.1".to_owned(),
                input_per_1k: 1_500,
                output_per_1k: 6_000,
                since: "2026-01-01".to_owned(),
            }],
        },
        workflows: vec![weft_config::Workflow {
            name: "build".to_owned(),
            description: "compile everything".to_owned(),
            command: "cargo build {{profile}}".to_owned(),
        }],
    };

    config.save(&path).expect("save must succeed");
    let loaded = Config::load(&path).expect("load must succeed");
    assert_eq!(loaded, config);
}

#[test]
fn saving_creates_missing_directories() {
    let path = temporary("nested");
    let nested = path.parent().unwrap().join("a/b/c/config.toml");
    Config::default().save(&nested).expect("save must succeed");
    assert!(nested.exists());
}

#[test]
fn saving_replaces_the_previous_file_atomically() {
    let path = temporary("replace");
    let mut config = Config::default();
    config.terminal.scrollback = 1_000;
    config.save(&path).unwrap();
    config.terminal.scrollback = 2_000;
    config.save(&path).unwrap();

    assert_eq!(Config::load(&path).unwrap().terminal.scrollback, 2_000);
    assert!(!path.with_extension("toml.tmp").exists());
}

#[test]
fn workflows_load_with_parameters() {
    let path = temporary("workflows");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[[workflows]]\nname = \"greet\"\ndescription = \"say hi\"\ncommand = \"echo {{who}} {{who}}\"\n",
    )
    .unwrap();

    let config = Config::load(&path).expect("workflow must load");
    let workflow = &config.workflows[0];
    assert_eq!(workflow.name, "greet");
    assert_eq!(workflow.placeholders(), ["who"]);
    assert_eq!(
        workflow.expand(&[("who", "world")]).unwrap(),
        "echo world world"
    );
}

#[test]
fn a_missing_parameter_is_an_error() {
    let mut config = Config::default();
    config.workflows.push(weft_config::Workflow {
        name: "deploy".to_owned(),
        description: String::new(),
        command: "deploy {{target}}".to_owned(),
    });
    config.validate().unwrap();

    match config.workflows[0].expand(&[]) {
        Err(Error::MissingParameter {
            workflow,
            parameter,
        }) => {
            assert_eq!(workflow, "deploy");
            assert_eq!(parameter, "target");
        }
        other => panic!("expected a missing parameter error, got {other:?}"),
    }
}

#[test]
fn duplicate_workflow_names_are_rejected() {
    let mut config = Config::default();
    for _ in 0..2 {
        config.workflows.push(weft_config::Workflow {
            name: "build".to_owned(),
            description: String::new(),
            command: "cargo build".to_owned(),
        });
    }

    match config.validate() {
        Err(Error::Invalid { field, .. }) => assert_eq!(field, "workflows"),
        other => panic!("expected an invalid workflow error, got {other:?}"),
    }
}

#[test]
fn a_workflow_without_a_command_is_rejected() {
    let mut config = Config::default();
    config.workflows.push(weft_config::Workflow {
        name: "empty".to_owned(),
        description: String::new(),
        command: "   ".to_owned(),
    });

    match config.validate() {
        Err(Error::Invalid { field, .. }) => assert_eq!(field, "workflows"),
        other => panic!("expected an invalid workflow error, got {other:?}"),
    }
}

#[test]
fn a_custom_theme_accepts_partial_colors() {
    let path = temporary("custom-theme");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r##"[terminal]
theme = "solar"

[[themes]]
name = "solar"

[themes.terminal]
background = "#101010"

[themes.normal]
red = "#ff0000"
"##,
    )
    .unwrap();

    let config = Config::load(&path).expect("partial themes must load");
    assert_eq!(config.themes.len(), 1);
    assert_eq!(config.themes[0].name, "solar");
    assert_eq!(config.themes[0].terminal.background, "#101010");
    assert_eq!(config.themes[0].normal.red, "#ff0000");
    assert_eq!(config.themes[0].normal.green, "");
}

#[test]
fn a_malformed_theme_color_is_rejected() {
    let path = temporary("bad-theme");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        r#"[[themes]]
name = "solar"

[themes.normal]
red = "not-a-color"
"#,
    )
    .unwrap();

    match Config::load(&path) {
        Err(Error::Invalid { field, reason }) => {
            assert_eq!(field, "themes");
            assert!(reason.contains("normal.red"), "{reason}");
        }
        other => panic!("expected an invalid color error, got {other:?}"),
    }
}
