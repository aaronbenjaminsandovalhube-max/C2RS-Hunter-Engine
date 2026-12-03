//! Finds `charN` condition words that name no menu slot of their own game.
//!
//! In the original a `charN` past the game's huntable slots never holds, so
//! the condition is dead there. A combine that kept the word as written would
//! make it name another game's slot at that number, so a game carrying one is
//! worth a warning ([`crate::validate`]).

use c2_formats::res_txt::{Block, ResTxt, Sub};

/// Each `charN` word (lowercase, once, sorted) in a condition header of
/// `res` whose `N` is not below `slots`.
pub fn out_of_range(res: &ResTxt, slots: usize) -> Vec<String> {
    let mut out = Vec::new();
    for s in &res.sections {
        subs(&s.subs, slots, &mut out);
        for b in &s.blocks {
            block(b, slots, &mut out);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn block(b: &Block, slots: usize, out: &mut Vec<String>) {
    subs(&b.subs, slots, out);
}

fn subs(list: &[Sub], slots: usize, out: &mut Vec<String>) {
    for s in list {
        for w in s.name.split_whitespace() {
            let l = w.to_ascii_lowercase();
            let past = l
                .strip_prefix("char")
                .and_then(|d| d.parse::<usize>().ok())
                .is_some_and(|n| n >= slots);
            if past {
                out.push(l);
            }
        }
        block(&s.block, slots, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_past_the_slots_are_listed_once() {
        let res = ResTxt::parse(
            "characters {\n{\n name = 'a'\n overwrite char1 area2 {\n ai = 1\n }\n \
             addition CHAR7 {\n ai = 1\n overwrite char7 char3 {\n ai = 2\n }\n }\n}\n}\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(out_of_range(&res, 4), ["char7"]);
        assert!(out_of_range(&res, 8).is_empty());
    }
}
