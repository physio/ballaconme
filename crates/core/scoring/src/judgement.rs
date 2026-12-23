//! Judgements and the thresholds that map a move similarity to one.

use core::fmt;

use crate::PoseSimilarity;

/// The verdict on one move for one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Judgement {
    /// The move was matched almost exactly.
    Perfect,
    /// The move was matched well.
    Good,
    /// The move was roughly matched.
    Ok,
    /// The move was not matched.
    Miss,
}

impl Judgement {
    /// What the judgement adds to the score: 100 for PERFECT, 70 for GOOD, 40 for OK and 0
    /// for MISS.
    #[must_use]
    pub const fn points(self) -> u32 {
        match self {
            Self::Perfect => 100,
            Self::Good => 70,
            Self::Ok => 40,
            Self::Miss => 0,
        }
    }

    /// Whether the judgement is GOOD or better, and so extends a streak.
    #[must_use]
    pub const fn extends_streak(self) -> bool {
        matches!(self, Self::Perfect | Self::Good)
    }
}

impl fmt::Display for Judgement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Perfect => "PERFECT",
            Self::Good => "GOOD",
            Self::Ok => "OK",
            Self::Miss => "MISS",
        })
    }
}

/// The minimum move similarity for PERFECT, GOOD and OK. Below the OK threshold a move is a
/// MISS.
///
/// The thresholds strictly decrease from PERFECT to OK, and the OK one is above 0, so that a
/// move without any match is always a MISS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JudgementThresholds {
    perfect: PoseSimilarity,
    good: PoseSimilarity,
    ok: PoseSimilarity,
}

impl JudgementThresholds {
    /// The default PERFECT threshold, a first estimate to be tuned with real players.
    pub const DEFAULT_PERFECT: f32 = 0.9;
    /// The default GOOD threshold, a first estimate to be tuned with real players.
    pub const DEFAULT_GOOD: f32 = 0.75;
    /// The default OK threshold, a first estimate to be tuned with real players.
    pub const DEFAULT_OK: f32 = 0.5;

    /// The thresholds `perfect`, `good` and `ok`.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidJudgementThresholds`] unless `perfect` > `good` > `ok` > 0.
    pub fn new(
        perfect: PoseSimilarity,
        good: PoseSimilarity,
        ok: PoseSimilarity,
    ) -> Result<Self, InvalidJudgementThresholds> {
        if perfect > good && good > ok && ok > PoseSimilarity::NONE {
            Ok(Self { perfect, good, ok })
        } else {
            Err(InvalidJudgementThresholds { perfect, good, ok })
        }
    }

    /// The minimum move similarity for PERFECT.
    #[must_use]
    pub const fn perfect(self) -> PoseSimilarity {
        self.perfect
    }

    /// The minimum move similarity for GOOD.
    #[must_use]
    pub const fn good(self) -> PoseSimilarity {
        self.good
    }

    /// The minimum move similarity for OK.
    #[must_use]
    pub const fn ok(self) -> PoseSimilarity {
        self.ok
    }

    /// The judgement of a move whose move similarity is `similarity`. A similarity equal to a
    /// threshold reaches it.
    #[must_use]
    pub fn judge(self, similarity: PoseSimilarity) -> Judgement {
        if similarity >= self.perfect {
            Judgement::Perfect
        } else if similarity >= self.good {
            Judgement::Good
        } else if similarity >= self.ok {
            Judgement::Ok
        } else {
            Judgement::Miss
        }
    }
}

impl Default for JudgementThresholds {
    /// PERFECT from 0.9, GOOD from 0.75 and OK from 0.5.
    fn default() -> Self {
        // The default values are valid similarities; the fallbacks are never used.
        Self {
            perfect: PoseSimilarity::new(Self::DEFAULT_PERFECT).unwrap_or(PoseSimilarity::PERFECT),
            good: PoseSimilarity::new(Self::DEFAULT_GOOD).unwrap_or(PoseSimilarity::PERFECT),
            ok: PoseSimilarity::new(Self::DEFAULT_OK).unwrap_or(PoseSimilarity::PERFECT),
        }
    }
}

/// Judgement thresholds were not in strictly decreasing order above 0. Holds the rejected
/// thresholds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidJudgementThresholds {
    /// The rejected PERFECT threshold.
    pub perfect: PoseSimilarity,
    /// The rejected GOOD threshold.
    pub good: PoseSimilarity,
    /// The rejected OK threshold.
    pub ok: PoseSimilarity,
}

impl fmt::Display for InvalidJudgementThresholds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "judgement thresholds must satisfy perfect > good > ok > 0, got perfect {}, \
             good {} and ok {}",
            self.perfect.value(),
            self.good.value(),
            self.ok.value()
        )
    }
}

impl std::error::Error for InvalidJudgementThresholds {}

#[cfg(test)]
mod tests {
    use super::*;

    fn similarity(value: f32) -> PoseSimilarity {
        PoseSimilarity::new(value).unwrap()
    }

    fn thresholds(perfect: f32, good: f32, ok: f32) -> JudgementThresholds {
        JudgementThresholds::new(similarity(perfect), similarity(good), similarity(ok)).unwrap()
    }

    #[test]
    fn gives_points_by_judgement() {
        assert_eq!(Judgement::Perfect.points(), 100);
        assert_eq!(Judgement::Good.points(), 70);
        assert_eq!(Judgement::Ok.points(), 40);
        assert_eq!(Judgement::Miss.points(), 0);
    }

    #[test]
    fn extends_a_streak_only_when_good_or_better() {
        assert!(Judgement::Perfect.extends_streak());
        assert!(Judgement::Good.extends_streak());
        assert!(!Judgement::Ok.extends_streak());
        assert!(!Judgement::Miss.extends_streak());
    }

    #[test]
    fn shows_judgements_in_capitals() {
        let shown: Vec<String> = [
            Judgement::Perfect,
            Judgement::Good,
            Judgement::Ok,
            Judgement::Miss,
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert_eq!(shown, ["PERFECT", "GOOD", "OK", "MISS"]);
    }

    #[test]
    fn accepts_strictly_decreasing_thresholds() {
        let accepted = thresholds(0.8, 0.6, 0.3);
        assert_eq!(accepted.perfect(), similarity(0.8));
        assert_eq!(accepted.good(), similarity(0.6));
        assert_eq!(accepted.ok(), similarity(0.3));
    }

    #[test]
    fn accepts_a_perfect_threshold_of_one() {
        assert_eq!(thresholds(1.0, 0.5, 0.1).perfect(), PoseSimilarity::PERFECT);
    }

    #[test]
    fn rejects_thresholds_out_of_order_equal_or_at_zero() {
        for (perfect, good, ok) in [
            (0.5, 0.75, 0.9),
            (0.9, 0.9, 0.5),
            (0.9, 0.5, 0.5),
            (0.9, 0.75, 0.0),
            (0.0, 0.0, 0.0),
        ] {
            let rejected =
                JudgementThresholds::new(similarity(perfect), similarity(good), similarity(ok));
            assert_eq!(
                rejected,
                Err(InvalidJudgementThresholds {
                    perfect: similarity(perfect),
                    good: similarity(good),
                    ok: similarity(ok),
                }),
                "{perfect}, {good}, {ok} should be rejected"
            );
        }
    }

    #[test]
    fn defaults_to_valid_first_estimates() {
        let defaults = JudgementThresholds::default();
        assert_eq!(defaults, thresholds(0.9, 0.75, 0.5));
    }

    #[test]
    fn judges_each_band_of_similarity() {
        let defaults = JudgementThresholds::default();
        assert_eq!(defaults.judge(similarity(0.95)), Judgement::Perfect);
        assert_eq!(defaults.judge(similarity(0.8)), Judgement::Good);
        assert_eq!(defaults.judge(similarity(0.6)), Judgement::Ok);
        assert_eq!(defaults.judge(similarity(0.2)), Judgement::Miss);
    }

    #[test]
    fn a_similarity_equal_to_a_threshold_reaches_it() {
        let defaults = JudgementThresholds::default();
        assert_eq!(defaults.judge(defaults.perfect()), Judgement::Perfect);
        assert_eq!(defaults.judge(defaults.good()), Judgement::Good);
        assert_eq!(defaults.judge(defaults.ok()), Judgement::Ok);
    }

    #[test]
    fn judges_the_extremes_perfect_and_miss() {
        let defaults = JudgementThresholds::default();
        assert_eq!(defaults.judge(PoseSimilarity::PERFECT), Judgement::Perfect);
        assert_eq!(defaults.judge(PoseSimilarity::NONE), Judgement::Miss);
    }

    #[test]
    fn reports_the_rejected_thresholds() {
        let error = InvalidJudgementThresholds {
            perfect: similarity(0.5),
            good: similarity(0.75),
            ok: similarity(0.25),
        };
        assert_eq!(
            error.to_string(),
            "judgement thresholds must satisfy perfect > good > ok > 0, got perfect 0.5, \
             good 0.75 and ok 0.25"
        );
    }
}
