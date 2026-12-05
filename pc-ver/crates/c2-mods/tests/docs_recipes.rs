//! The recipe examples in `docs/RECIPES.md` parse without errors or unknown-key warnings.

use c2_mods::recipe::Recipe;

#[test]
fn recipes_guide_examples_load_cleanly() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/RECIPES.md");
    let text = std::fs::read_to_string(path).expect("docs/RECIPES.md");
    let mut blocks = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        match (&mut cur, line.trim_end()) {
            (None, "```toml") => cur = Some(String::new()),
            (Some(_), "```") => blocks.push(cur.take().unwrap_or_default()),
            (Some(b), l) => {
                b.push_str(l);
                b.push('\n');
            }
            _ => {}
        }
    }
    let recipes: Vec<_> = blocks.iter().filter(|b| b.contains("[recipe]")).collect();
    assert!(
        recipes.len() >= 2,
        "expected the minimal and complete examples"
    );
    for b in recipes {
        let (_, ignored) = Recipe::parse_checked(b).unwrap_or_else(|e| panic!("{e}\n{b}"));
        assert!(ignored.is_empty(), "unknown keys {ignored:?} in:\n{b}");
    }
}
