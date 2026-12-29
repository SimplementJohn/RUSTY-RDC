//! The layers of AGENTS.md, and colours that only the theme may name.

use std::{collections::BTreeMap, path::Path, process::Command};

/// What each crate may use of ours.
const BASE: [&str; 6] = ["credentials", "engine", "rdpfile", "ssh", "updater", "win"];

fn allowed(package: &str) -> Vec<&'static str> {
    match package {
        "app" => {
            let mut all = BASE.to_vec();
            all.extend(["dialogs", "dock", "launcher", "session", "split", "terminal", "ui-kit"]);
            all
        }
        "dialogs" | "dock" | "launcher" | "session" | "split" | "terminal" => [&BASE[..], &["ui-kit"]].concat(),
        "ui-kit" => vec!["win"],
        "engine" => vec!["credentials", "rdpfile"],
        "test-server" => vec!["engine"],
        _ => vec![],
    }
}

#[test]
fn crates_only_use_the_layers_below() {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version=1", "--no-deps", "--offline"])
        .output()
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages: BTreeMap<&str, &Vec<serde_json::Value>> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| {
            (
                package["name"].as_str().unwrap(),
                package["dependencies"].as_array().unwrap(),
            )
        })
        .collect();
    assert!(packages.contains_key("app"));
    for (package, dependencies) in &packages {
        for dependency in *dependencies {
            let name = dependency["name"].as_str().unwrap();
            let is_ours = packages.contains_key(name);
            // Tests may use more: the test server, and features for tests.
            if is_ours && dependency["kind"].as_str() != Some("dev") {
                assert!(allowed(package).contains(&name), "{package} must not use {name}");
            }
        }
    }
}

#[test]
fn views_take_their_colours_from_the_theme() {
    fn visit(folder: &Path) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().unwrap() != "examples" {
                    visit(&path);
                }
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && !["theme.rs", "icon.rs"].contains(&path.file_name().unwrap().to_str().unwrap())
            {
                let text = std::fs::read_to_string(&path).unwrap();
                for line in text
                    .lines()
                    .filter(|line| line.contains("rgb(0x") || line.contains("rgba(0x"))
                {
                    // The same veil in both themes.
                    assert!(line.contains("rgba(0x00000099)"), "{}: {line}", path.display());
                }
            }
        }
    }
    visit(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui"));
}
