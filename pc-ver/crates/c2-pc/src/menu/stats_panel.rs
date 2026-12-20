//! The statistics panel's wording: the hunter's last-hunt and overall
//! figures from the save (`TStats`), worked out apart from drawing so the
//! units and the empty default (a new hunter) are tested.

use c2_formats::sav::Stats;

/// Rank names as the original shows them (`Save::rank` 0 to 2).
fn rank_name(rank: i32) -> &'static str {
    ["Beginner", "Advanced", "Expert"][rank.clamp(0, 2) as usize]
}

/// The lines of one block: path, time, shots, success. `path` is stored in
/// half metres (distance / 128 units); `us` picks miles over kilometres.
pub(super) fn stat_lines(st: &Stats, us: bool) -> [String; 4] {
    let metres = st.path * 2.0;
    let path = if us {
        format!("{:.2} mi", metres / 1609.3)
    } else {
        format!("{:.2} km", metres / 1000.0)
    };
    let t = st.time.max(0.0) as i32;
    [
        format!("Path: {path}"),
        format!("Time: {}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
        format!("Shots: {}", st.shots_made),
        format!("Success: {}", st.success),
    ]
}

/// The two blocks as drawn: (top of the block, its lines). The overall
/// block ends with the hunter's rank.
pub(super) fn panel_blocks(
    last: &Stats,
    total: &Stats,
    rank: i32,
    us: bool,
) -> [(f32, Vec<String>); 2] {
    let mut overall = stat_lines(total, us).to_vec();
    overall.push(format!("Rank: {}", rank_name(rank)));
    [(74.0, stat_lines(last, us).to_vec()), (204.0, overall)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new hunter's empty save shows zeros, not blanks or a panic.
    #[test]
    fn a_new_hunter_shows_zeros() {
        let l = stat_lines(&Stats::default(), false);
        assert_eq!(l[0], "Path: 0.00 km");
        assert_eq!(l[1], "Time: 0:00:00");
        assert_eq!(l[2], "Shots: 0");
        assert_eq!(l[3], "Success: 0");
    }

    #[test]
    fn units_and_clock_follow_the_save() {
        let st = Stats {
            shots_made: 7,
            success: 3,
            path: 1500.0, // 3000 m
            time: 3725.0, // 1:02:05
        };
        let l = stat_lines(&st, false);
        assert_eq!(
            (l[0].as_str(), l[1].as_str()),
            ("Path: 3.00 km", "Time: 1:02:05")
        );
        assert_eq!(stat_lines(&st, true)[0], "Path: 1.86 mi");
        // A negative time (a damaged save) reads as zero.
        let bad = Stats { time: -5.0, ..st };
        assert_eq!(stat_lines(&bad, false)[1], "Time: 0:00:00");
    }

    #[test]
    fn rank_closes_the_overall_block_and_is_clamped() {
        let s = Stats::default();
        let b = panel_blocks(&s, &s, 9, false);
        assert_eq!(b[0].1.len(), 4);
        assert_eq!(b[1].1.last().map(String::as_str), Some("Rank: Expert"));
        let b = panel_blocks(&s, &s, -3, false);
        assert_eq!(b[1].1.last().map(String::as_str), Some("Rank: Beginner"));
        // The blocks sit under the art's LAST HUNT and OVERALL headers.
        assert!(b[0].0 < b[1].0);
    }
}
