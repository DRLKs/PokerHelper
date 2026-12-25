use crate::evaluator::fast_eval::{evaluate, CardMask};
use crate::math::Probability;
use crate::postflop::reading::outs;
use crate::range::{Combo, Range};

/// Outs from which a draw is strong enough to keep betting or calling.
pub const STRONG_DRAW_OUTS: u8 = 8;

/// How much of a range is left after an action on a board: the strongest
/// `keep_share` of the combos by made hand, plus every combo below that cut
/// with a strong draw at `draw_weight` of its weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Narrowing {
    pub keep_share: f64,
    pub draw_weight: f32,
}

impl Narrowing {
    /// Default share of made hands kept after a call. See the second sweep in `docs/STRATEGY_PLAN.md`.
    pub const CALL: Narrowing = Narrowing {
        keep_share: 0.75,
        draw_weight: 1.0,
    };
    pub const BET: Narrowing = Narrowing {
        keep_share: 0.45,
        draw_weight: 1.0,
    };
    pub const RAISE: Narrowing = Narrowing {
        keep_share: 0.25,
        draw_weight: 0.5,
    };

    /// The same narrowing keeping `factor` times as much of the range, at
    /// most all of it.
    pub fn scaled(self, factor: f64) -> Narrowing {
        Narrowing {
            keep_share: (self.keep_share * factor).clamp(0.0, 1.0),
            draw_weight: self.draw_weight,
        }
    }

    /// The hands that keep playing against a bet: `share` of the range by
    /// made hand, plus strong draws.
    pub fn continuing(share: Probability) -> Narrowing {
        Narrowing {
            keep_share: share.fraction(),
            draw_weight: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Narrowed {
    pub range: Range,
    /// Weight of the narrowed range over the weight of the live input range.
    pub kept_share: Probability,
}

struct RankedCombo {
    combo: Combo,
    weight: f32,
    strength: u32,
}

impl RankedCombo {
    fn retained_weight(&self, made_share: f32, board: CardMask, draw_weight: f32) -> f32 {
        if made_share == 1.0 {
            return self.weight;
        }
        let share = if draw_weight > 0.0 && outs(self.combo.mask(), board) >= STRONG_DRAW_OUTS {
            made_share + (1.0 - made_share) * draw_weight
        } else {
            made_share
        };
        self.weight * share
    }
}

fn total_weight(hands: &[RankedCombo]) -> f64 {
    hands.iter().map(|hand| f64::from(hand.weight)).sum()
}

fn made_hand_share(remaining: f64, group_weight: f64, group_size: usize) -> f32 {
    if remaining <= 0.0 {
        return 0.0;
    }
    if remaining >= group_weight {
        return 1.0;
    }
    let combinations = group_size as f64;
    let kept_combinations = (remaining * combinations / group_weight).ceil();
    (kept_combinations / combinations) as f32
}

/// Cuts `range` down to the hands that take an action on `board`. Combos
/// that use a card in `dead_cards` or on the board are dropped first.
///
/// At the cutoff, round the number of combos up using the group's mean
/// weight. Every tied combo keeps the same fraction of its input weight.
/// Strong draws retain their draw share of the weight left out by the cut.
pub fn narrow(
    range: &Range,
    board: CardMask,
    dead_cards: CardMask,
    narrowing: Narrowing,
) -> Narrowed {
    let dead_cards = dead_cards | board;
    let mut by_strength: Vec<RankedCombo> = range
        .weighted_combos()
        .filter(|(combo, _)| combo.mask() & dead_cards == 0)
        .map(|(combo, weight)| RankedCombo {
            combo,
            weight,
            strength: evaluate(board | combo.mask()),
        })
        .collect();
    by_strength.sort_unstable_by(|left, right| right.strength.cmp(&left.strength));

    let live_weight = total_weight(&by_strength);
    let mut remaining = live_weight * narrowing.keep_share.clamp(0.0, 1.0);
    let mut narrowed = Range::empty();
    let mut kept_weight = 0.0;
    for group in by_strength.chunk_by(|left, right| left.strength == right.strength) {
        let group_weight = total_weight(group);
        let made_share = made_hand_share(remaining, group_weight, group.len());
        remaining -= group_weight;
        for hand in group {
            let kept = hand.retained_weight(made_share, board, narrowing.draw_weight);
            narrowed.set_weight(hand.combo, kept);
            kept_weight += f64::from(kept);
        }
    }

    let kept_share = if live_weight > 0.0 {
        Probability::saturating(kept_weight / live_weight)
    } else {
        Probability::ZERO
    };
    Narrowed {
        range: narrowed,
        kept_share,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::postflop::validated_cards_mask;
    use crate::table::state::tests::cards;

    fn mask(text: &str) -> CardMask {
        validated_cards_mask(&cards(text))
    }

    fn combo(text: &str) -> Combo {
        let parsed = cards(text);
        Combo::of([parsed[0], parsed[1]]).unwrap()
    }

    #[test]
    fn keeps_the_strongest_hands_and_the_strong_draws() {
        let board = mask("Kh 7h 2c");
        let range: Range = "AA, KK, 77, AKo, 98o, 65o, A5s".parse().unwrap();
        let narrowed = narrow(
            &range,
            board,
            0,
            Narrowing {
                keep_share: 0.2,
                draw_weight: 1.0,
            },
        );
        assert!(narrowed.range.weight(combo("Kd Ks")) > 0.0);
        assert!(narrowed.range.weight(combo("7d 7s")) > 0.0);
        assert_eq!(narrowed.range.weight(combo("9c 8d")), 0.0);
        assert_eq!(narrowed.range.weight(combo("6c 5d")), 0.0);
        assert_eq!(narrowed.range.weight(combo("Ah 5h")), 1.0);
        assert_eq!(narrowed.range.weight(combo("Ac 5c")), 0.0);
        assert!(narrowed.kept_share.fraction() < 0.4);
    }

    #[test]
    fn removes_dead_cards_and_measures_the_share_of_live_combos() {
        let board = mask("Kh 7h 2c");
        let range: Range = "AA, QQ".parse().unwrap();
        let narrowed = narrow(
            &range,
            board,
            mask("Ad Ac"),
            Narrowing::continuing(Probability::ONE),
        );
        assert_eq!(narrowed.range.combo_count(), 7.0);
        assert_eq!(narrowed.kept_share, Probability::ONE);

        let tenth = narrow(
            &range,
            board,
            mask("Ad Ac"),
            Narrowing::continuing(Probability::new(0.1).unwrap()),
        );
        assert_eq!(tenth.range.combo_count(), 1.0);
        assert_eq!(tenth.range.weight(combo("Ah As")), 1.0);
    }

    #[test]
    fn a_call_keeps_more_medium_pairs_than_a_bet() {
        let board = mask("8s 4h 2c");
        let range: Range = "99+, 77, 66".parse().unwrap();
        let caller = narrow(&range, board, 0, Narrowing::CALL);
        let bettor = narrow(&range, board, 0, Narrowing::BET);

        assert_eq!(caller.range.weight(combo("9h 9c")), 1.0);
        assert_eq!(caller.range.weight(combo("7h 7c")), 0.0);
        assert_eq!(bettor.range.weight(combo("9h 9c")), 0.0);
    }

    #[test]
    fn splits_only_the_tied_hands_at_the_cutoff() {
        let board = mask("Kc 8d 2s");
        let range: Range = "AA, QQ, JJ".parse().unwrap();
        let half = Narrowing::continuing(Probability::new(0.5).unwrap());
        let narrowed = narrow(&range, board, 0, half);

        let expected: Range = "AA, QQ:0.5".parse().unwrap();
        assert_eq!(narrowed.range, expected);
        assert_eq!(narrowed.kept_share.fraction(), 0.5);
    }

    #[test]
    fn a_fractional_cut_keeps_one_combo_worth_across_all_six_pairs() {
        let board = mask("Kc 8d 2s");
        let range: Range = "QQ".parse().unwrap();
        let tenth = Narrowing::continuing(Probability::new(0.1).unwrap());
        let narrowed = narrow(&range, board, 0, tenth);

        for (hand, _) in range.weighted_combos() {
            assert_eq!(narrowed.range.weight(hand), 1.0 / 6.0);
        }
        assert!((narrowed.range.combo_count() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_royal_flush_on_the_board_preserves_the_whole_live_distribution() {
        let board = mask("Th Jh Qh Kh Ah");
        let range: Range = "AA, QQ:0.5, 65s".parse().unwrap();
        let narrowed = narrow(&range, board, 0, Narrowing::RAISE);
        let expected: Range = "AA:0.3, QQ:0.15, 65s:0.3".parse().unwrap();

        assert_eq!(narrowed.range, expected.without_cards(board));
        assert!((narrowed.kept_share.fraction() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn repeated_cuts_preserve_prior_weights_among_live_ties() {
        let board = mask("Kc 8d 2s");
        let dead = mask("Qh");
        let mut range = Range::empty();
        range.set_weight(combo("Qc Qs"), 1.0);
        range.set_weight(combo("Qc Qd"), 0.5);
        range.set_weight(combo("Qd Qh"), 1.0);
        let half = Narrowing::continuing(Probability::new(0.5).unwrap());

        let first = narrow(&range, board, dead, half);
        let second = narrow(&first.range, board, dead, half);
        assert_eq!(second.range.weight(combo("Qc Qs")), 0.25);
        assert_eq!(second.range.weight(combo("Qc Qd")), 0.125);
        assert_eq!(second.range.weight(combo("Qd Qh")), 0.0);
        assert_eq!(first.kept_share.fraction(), 0.5);
        assert_eq!(second.kept_share.fraction(), 0.5);
    }

    #[test]
    fn strong_draws_keep_their_share_of_the_unselected_weight() {
        let board = mask("Kh 7h 2c");
        let range: Range = "A5s".parse().unwrap();
        let narrowed = narrow(&range, board, 0, Narrowing::RAISE);
        assert_eq!(narrowed.range.weight(combo("Ah 5h")), 0.625);
        assert_eq!(narrowed.range.weight(combo("Ac 5c")), 0.25);
        assert_eq!(narrowed.kept_share.fraction(), 1.375 / 4.0);

        let caller = narrow(&range, board, 0, Narrowing::CALL);
        assert_eq!(caller.range.weight(combo("Ah 5h")), 1.0);
        assert_eq!(caller.range.weight(combo("Ac 5c")), 0.75);
    }

    #[test]
    fn an_empty_range_stays_empty() {
        let narrowed = narrow(&Range::empty(), mask("Kh 7h 2c"), 0, Narrowing::CALL);
        assert_eq!(narrowed.range.combo_count(), 0.0);
        assert_eq!(narrowed.kept_share, Probability::ZERO);
    }
}
