//! Score scaling over registry score facts (docs/SPECIES-VARIANTS.md §3.7,
//! D16). Pure functions; `crate::species::scores` applies them in builds (P6).
//!
//! **Precedence.** A variant's pinned score (the user's manual override)
//! beats the derived score (from the species score `T` and the policy),
//! which beats the source's own score.
//!
//! **Source relationships.** Every value is computed from the source's
//! values, never from an earlier rounded result, and rounded once at the
//! end, so repeated edits do not drift. Stats are never touched here.

use std::collections::BTreeMap;

use super::VariantId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    /// `S'_v = T × (S_v / S_d)`.
    #[default]
    Multiplicative,
    /// `S'_v = T + (S_v − S_d)`.
    FixedDifference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// To 0.5: dialect games read `basescore` as a decimal (as
    /// `balance::scale_scores` rounds).
    Half,
    /// To whole points: original-engine games read it with `atoi`.
    Whole,
}

impl Rounding {
    pub fn for_game(dialect: bool) -> Self {
        if dialect {
            Rounding::Half
        } else {
            Rounding::Whole
        }
    }

    fn apply(self, v: f64) -> f64 {
        let r = match self {
            Rounding::Half => (v * 2.0).round() / 2.0,
            Rounding::Whole => v.round(),
        };
        // No negative zero in written files.
        if r == 0.0 {
            0.0
        } else {
            r
        }
    }
}

/// One variant's source scores.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantScore {
    pub id: VariantId,
    /// Its top-level `basescore` (`S_v`).
    pub source: f64,
    /// Its context scores (`overwrite charN { basescore }` and the like),
    /// as the source has them.
    pub contexts: Vec<f64>,
}

/// The user's choices for one species.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// The species score `T`: the default variant's new score. `None`
    /// keeps the source's scores.
    pub target: Option<f64>,
    pub policy: Policy,
    /// Manual overrides, never rescaled. Removing one returns the variant
    /// to the policy.
    pub pins: BTreeMap<VariantId, f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The user's manual override.
    Pinned,
    /// From `T` and the policy.
    Derived,
    /// The source's own score.
    Original,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scaled {
    pub id: VariantId,
    pub score: f64,
    pub contexts: Vec<f64>,
    pub origin: Origin,
    /// The author's multiplier against the default (`S_v / S_d`), from
    /// source values; `None` when `S_d` is not positive.
    pub author_multiplier: Option<f64>,
}

/// Why the policy asked for is not the one used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// `S_d` is 0: the multiplier is undefined.
    DefaultScoreZero,
    /// A negative `S_d` or `T`: a multiplier would flip signs.
    NegativeScore,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub variants: Vec<Scaled>,
    /// The policy actually used for derived scores.
    pub policy: Policy,
    pub notice: Option<Notice>,
}

/// The species' scores under `settings`. `default_source` is `S_d`.
pub fn scale(
    default_source: f64,
    variants: &[VariantScore],
    settings: &Settings,
    rounding: Rounding,
) -> Outcome {
    let (policy, notice) = match (settings.policy, settings.target) {
        (Policy::Multiplicative, Some(_)) if default_source == 0.0 => {
            (Policy::FixedDifference, Some(Notice::DefaultScoreZero))
        }
        (Policy::Multiplicative, Some(t)) if default_source < 0.0 || t < 0.0 => {
            (Policy::FixedDifference, Some(Notice::NegativeScore))
        }
        (p, _) => (p, None),
    };
    // Clamp at 0 only when the source has no penalties at all.
    let clamp = variants
        .iter()
        .all(|v| v.source >= 0.0 && v.contexts.iter().all(|&c| c >= 0.0));
    let floor = |v: f64| if clamp { v.max(0.0) } else { v };
    let species_k = settings
        .target
        .filter(|_| default_source > 0.0)
        .map(|t| t / default_source);

    let out = variants
        .iter()
        .map(|v| {
            let author_multiplier = (default_source > 0.0).then(|| v.source / default_source);
            let (raw, origin) = if let Some(&pin) = settings.pins.get(&v.id) {
                (pin, Origin::Pinned)
            } else if let Some(t) = settings.target {
                let derived = match policy {
                    Policy::Multiplicative => t * (v.source / default_source),
                    Policy::FixedDifference => t + (v.source - default_source),
                };
                (floor(derived), Origin::Derived)
            } else {
                (v.source, Origin::Original)
            };
            let contexts = v
                .contexts
                .iter()
                .map(|&c| match origin {
                    Origin::Original => c,
                    _ => {
                        let moved = if v.source != 0.0 {
                            // Context scores follow their own variant: k_v.
                            c * (raw / v.source)
                        } else if let (Policy::Multiplicative, Some(k), Origin::Derived) =
                            (policy, species_k, origin)
                        {
                            // `S_v = 0` has no k_v: the species' factor.
                            c * k
                        } else {
                            c + (raw - v.source)
                        };
                        let moved = if origin == Origin::Derived {
                            floor(moved)
                        } else {
                            moved
                        };
                        rounding.apply(moved)
                    }
                })
                .collect();
            let score = match origin {
                Origin::Original => v.source,
                Origin::Pinned => raw,
                Origin::Derived => rounding.apply(raw),
            };
            Scaled {
                id: v.id.clone(),
                score,
                contexts,
                origin,
                author_multiplier,
            }
        })
        .collect();
    Outcome {
        variants: out,
        policy,
        notice,
    }
}

/// The author's multiplier as text ("2.5×"), from source values.
pub fn multiplier_text(m: f64) -> String {
    let r = (m * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}×")
}

#[cfg(test)]
mod tests;
