//! Guards the launcher's text: a string split over source lines without a
//! `\` at the break keeps the next line's indentation, which players see as
//! a long gap in the middle of a sentence.

use std::path::{Path, PathBuf};

/// A gap this long inside a line is taken for indentation. Text laid out in
/// columns on purpose uses fewer spaces.
const STRAY: usize = 5;

/// The string literals in `source`, each with its line number and its text:
/// `\` line breaks joined, `\n` as a line break, other escapes as `?`. Raw
/// strings are left out: they hold files and templates, spaced as meant.
fn literals(source: &str) -> Vec<(usize, String)> {
    let c: Vec<char> = source.chars().collect();
    let at = |i: usize| c.get(i).copied();
    let mut found = Vec::new();
    let (mut i, mut line) = (0, 1);
    while let Some(ch) = at(i) {
        let start = i;
        match ch {
            '/' if at(i + 1) == Some('/') => {
                while at(i).is_some_and(|c| c != '\n') {
                    i += 1;
                }
            }
            '/' if at(i + 1) == Some('*') => {
                let mut depth = 0;
                while let Some(here) = at(i) {
                    match (here, at(i + 1)) {
                        ('/', Some('*')) => (depth, i) = (depth + 1, i + 2),
                        ('*', Some('/')) => (depth, i) = (depth - 1, i + 2),
                        _ => i += 1,
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            // A raw string: `r`, any `#`s, then a quote.
            'r' if at(i + 1 + hashes(&c, i + 1)) == Some('"') => {
                let n = hashes(&c, i + 1);
                i += n + 2;
                while at(i).is_some() && !(at(i) == Some('"') && hashes(&c, i + 1) >= n) {
                    i += 1;
                }
                i += n + 1;
            }
            '"' => {
                let mut text = String::new();
                i += 1;
                while let Some(here) = at(i).filter(|&c| c != '"') {
                    i += 1;
                    if here != '\\' {
                        text.push(here);
                        continue;
                    }
                    match at(i) {
                        Some('\n' | '\r') => {
                            while at(i).is_some_and(char::is_whitespace) {
                                i += 1;
                            }
                            continue;
                        }
                        Some('n') => text.push('\n'),
                        _ => text.push('?'),
                    }
                    i += 1;
                }
                i += 1;
                found.push((line, text));
            }
            // A character literal (`'"'` too); a lifetime is passed over.
            '\'' if at(i + 1) == Some('\\') => {
                i += 3;
                while at(i).is_some_and(|c| c != '\'') {
                    i += 1;
                }
                i += 1;
            }
            '\'' if at(i + 2) == Some('\'') => i += 3,
            _ => i += 1,
        }
        i = i.max(start + 1).min(c.len());
        line += c[start..i].iter().filter(|&&c| c == '\n').count();
    }
    found
}

/// How many `#` start at `i`.
fn hashes(c: &[char], i: usize) -> usize {
    c.iter().skip(i).take_while(|&&c| c == '#').count()
}

/// The line numbers of the strings in `source` with a stray gap.
fn stray(source: &str) -> Vec<usize> {
    let gap = " ".repeat(STRAY);
    literals(source)
        .into_iter()
        .filter(|(_, text)| text.lines().any(|l| l.trim().contains(&gap)))
        .map(|(line, _)| line)
        .collect()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_string_has_a_stray_run_of_spaces() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files.sort();
    assert!(files.len() > 20, "the sources were not found: {files:?}");
    let found: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).unwrap();
            stray(&text)
                .into_iter()
                .map(move |line| format!("{}:{line}", f.display()))
        })
        .collect();
    assert!(
        found.is_empty(),
        "end the broken line with `\\`:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_scan_finds_only_broken_strings() {
    let fine = r##"
        // A "comment      with" a gap, and /* another "      one */
        /* "a      b" /* nested */ "c      d" */
        let quote = ('"', '\'', "x\"      "); fn f<'a>(s: &'a str) {}
        let joined = "one \
                      two";
        let lines = "one\n      two";
        let columns = "x    -    z";
        let raw = r#"Key            : "02""#;
        let indented = "      led";
    "##;
    assert_eq!(stray(fine), Vec::<usize>::new(), "{:?}", literals(fine));
    let broken = r#"let a = 1;
let b = ("one \
  two",
 "three      four");
"#;
    assert_eq!(stray(broken), [4]);
}
