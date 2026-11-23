//! Notes about answers whose target is not in the game. A recipe that
//! drops a source keeps that source's answers (they are never deleted);
//! each would warn on its own, so they are reported once per source.

use std::collections::BTreeMap;

/// The suffix every "target missing" note ends with.
const MISSING: &str = "not in the game";

/// The source id of a note's first quoted ID (`'src:...'`), for a note
/// that ends in "not in the game".
fn source_of(note: &str) -> Option<&str> {
    if !note.ends_with(MISSING) {
        return None;
    }
    let start = note.find('\'')? + 1;
    let quoted = &note[start..start + note[start..].find('\'')?];
    let (source, _) = quoted.split_once(':')?;
    (!source.is_empty() && !source.contains(' ')).then_some(source)
}

/// `notes` with every "not in the game" note of one source replaced by a
/// single "N answers kept for <source>, not in this recipe". Other notes
/// and their order are kept; a lone note stays as it is.
pub fn collapse(notes: Vec<String>) -> Vec<String> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for n in &notes {
        if let Some(s) = source_of(n) {
            *count.entry(s.to_string()).or_default() += 1;
        }
    }
    let mut said: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for n in notes {
        match source_of(&n).map(str::to_string) {
            Some(s) if count[&s] > 1 => {
                if !said.contains(&s) {
                    out.push(format!(
                        "{} answers kept for {s}, not in this recipe",
                        count[&s]
                    ));
                    said.push(s);
                }
            }
            _ => out.push(n),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::collapse;

    #[test]
    fn one_note_per_source_and_lone_notes_stay() {
        let notes = vec![
            "skin 'fk:a.car': not in the game".to_string(),
            "identity of 'fk:b.car': not in the game".to_string(),
            "skin 'gen:c.car': not in the game".to_string(),
            "link 'x': something else".to_string(),
            "skin 'fk:d.car': 'g:menu:x' is not in the game".to_string(),
        ];
        assert_eq!(
            collapse(notes),
            [
                "3 answers kept for fk, not in this recipe",
                "skin 'gen:c.car': not in the game",
                "link 'x': something else",
            ]
        );
    }
}
