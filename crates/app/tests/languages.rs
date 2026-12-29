//! Every text of the program has a translation, which keeps what the program and Windows read in it.

use std::{collections::BTreeSet, path::Path};

use win::i18n::Language;

/// A string literal at the start of `code`, and what follows it.
fn literal(code: &str) -> Option<(String, &str)> {
    let mut rest = code.trim_start().strip_prefix('"')?.chars();
    let mut text = String::new();
    loop {
        match rest.next()? {
            '"' => return Some((text, rest.as_str())),
            '\\' => match rest.next()? {
                'n' => text.push('\n'),
                'u' => {
                    let (code, after) = rest.as_str().strip_prefix('{')?.split_once('}')?;
                    text.push(char::from_u32(u32::from_str_radix(code, 16).ok()?)?);
                    rest = after.chars();
                }
                '\r' | '\n' => rest = rest.as_str().trim_start().chars(),
                other => text.push(other),
            },
            other => text.push(other),
        }
    }
}

/// The English of every `tr("...", "...")`, and of the helpers that pass both on to it.
fn collect(folder: &Path, texts: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            if !["examples", "tests", "test-server"].contains(&name) {
                collect(&path, texts);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" {
            let code = std::fs::read_to_string(&path).unwrap();
            let code = code.split("#[cfg(test)]\nmod tests {").next().unwrap();
            for call in ["tr(", "error(", "with("] {
                for (place, _) in code.match_indices(call) {
                    let Some((_, rest)) = literal(&code[place + call.len()..]) else {
                        continue;
                    };
                    if let Some((english, _)) = rest.trim_start().strip_prefix(',').and_then(literal) {
                        texts.insert(english);
                    }
                }
            }
        }
    }
}

#[test]
fn every_text_is_translated() {
    let mut texts = BTreeSet::new();
    collect(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."), &mut texts);
    assert!(texts.len() > 350, "{} texts found", texts.len());
    let mut wrong = Vec::new();
    for language in Language::all().filter(|language| !["en", "fr"].contains(&language.code())) {
        let translations = language.texts();
        let code = language.code();
        for english in &texts {
            let Some(translation) = translations.get(english) else {
                wrong.push(format!("{code} misses {english:?}"));
                continue;
            };
            // Values, links, access keys and lines.
            for mark in ["{}", "{host}", "[", "]", "&", "\n"] {
                if english.matches(mark).count() != translation.matches(mark).count() {
                    wrong.push(format!("{code}, {mark:?}: {english:?} is {translation:?}"));
                }
            }
        }
        let unused = translations.keys().filter(|english| !texts.contains(*english));
        wrong.extend(unused.map(|english| format!("{code} no longer needs {english:?}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
