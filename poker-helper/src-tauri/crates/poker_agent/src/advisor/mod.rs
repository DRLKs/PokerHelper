use crate::math::{legal_actions, LegalActions};
use crate::opponent::TableReads;
use crate::postflop::{self, PostflopStreet};
use crate::preflop::{self, ChartError, Charts};
use crate::range::{EquityError, MonteCarloSeed};
use crate::table::{Chips, Seat, Street, TableState};
use serde::{Deserialize, Serialize};
use std::fmt;

pub mod report;
mod wager;

pub use wager::{response_to_wager, WagerError, WagerResponse};

pub use report::{
    ActionValue, Confidence, ConfidenceIssue, ConfidenceLevel, PlannedBet, ResponsePlan,
};

/// The exact action to take now. Amounts are chips; `total` is the hero's
/// whole commitment on the street after acting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Recommendation {
    Fold,
    Check,
    Call {
        amount: Chips,
    },
    /// The first bet on a street after the flop.
    BetTo {
        total: Chips,
    },
    RaiseTo {
        total: Chips,
    },
    AllIn {
        total: Chips,
    },
}

impl Recommendation {
    /// One line the user can follow, such as `Raise to 6 (3.0 BB)`.
    pub fn instruction(self, big_blind: Chips) -> String {
        match self {
            Recommendation::Fold => "Fold".to_string(),
            Recommendation::Check => "Check".to_string(),
            Recommendation::Call { amount } => {
                format!("Call {amount} ({})", amount.in_big_blinds(big_blind))
            }
            Recommendation::BetTo { total } => {
                format!("Bet {total} ({})", total.in_big_blinds(big_blind))
            }
            Recommendation::RaiseTo { total } => {
                format!("Raise to {total} ({})", total.in_big_blinds(big_blind))
            }
            Recommendation::AllIn { total } => {
                format!("All-in: {total} ({})", total.in_big_blinds(big_blind))
            }
        }
    }
}

/// What to do if an opponent raises after the recommended bet or raise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlannedResponse {
    Fold,
    Call,
    ReRaise,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Advice {
    pub recommendation: Recommendation,
    pub instruction: String,
    pub reason: String,
    /// Set only when the recommendation is a bet or raise that leaves chips
    /// behind.
    pub if_reraised: Option<PlannedResponse>,
    /// Set after the flop when the hero checks with an opponent still to
    /// act, or bets or raises and keeps chips behind.
    pub response_plan: Option<ResponsePlan>,
    /// Every action the engine compared, best first. Empty before the flop,
    /// where the charts decide.
    pub ev_by_action: Vec<ActionValue>,
    pub confidence: Confidence,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdviceError {
    /// The hero has folded, is all-in, or is not dealt in.
    HeroCannotAct,
    Charts(ChartError),
    Equity(EquityError),
}

impl fmt::Display for AdviceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AdviceError::HeroCannotAct => write!(formatter, "the hero has no decision to make"),
            AdviceError::Charts(error) => write!(formatter, "{error}"),
            AdviceError::Equity(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for AdviceError {}

impl From<ChartError> for AdviceError {
    fn from(error: ChartError) -> AdviceError {
        AdviceError::Charts(error)
    }
}

impl From<EquityError> for AdviceError {
    fn from(error: EquityError) -> AdviceError {
        AdviceError::Equity(error)
    }
}

/// Advice for the hero, assuming it is the hero's turn to act, with no
/// reads on the opponents.
///
/// Preflop advice follows the charts; later streets pick the action with the
/// highest expected value against the opponents' likely hands.
pub fn advise(table: &TableState) -> Result<Advice, AdviceError> {
    advise_with_reads(table, &TableReads::none())
}

/// Like [`advise`], with the opponents' likely hands and fold rates adjusted
/// to the habits in `reads`. Preflop, the reads change only the decision to
/// call an all-in; the charts stay as they are.
pub fn advise_with_reads(table: &TableState, reads: &TableReads) -> Result<Advice, AdviceError> {
    advise_with_seed(table, reads, MonteCarloSeed::FromSystem)
}

/// Like [`advise_with_reads`], with every equity estimate drawn from `seed`.
/// With a fixed seed the same table and reads always get the same advice,
/// which the simulator needs to compare two versions of the engine.
pub fn advise_with_seed(
    table: &TableState,
    reads: &TableReads,
    seed: MonteCarloSeed,
) -> Result<Advice, AdviceError> {
    let legal = legal_actions(table, table.hero()).ok_or(AdviceError::HeroCannotAct)?;
    let charts = Charts::embedded()?;
    let mut advice = match postflop_street(table.street()) {
        None => preflop::advise(table, &legal, charts, reads, seed)?,
        Some(street) => postflop::advise(table, &legal, charts, street, reads, seed)?,
    };
    advice.confidence = Confidence::of(table);
    Ok(advice)
}

/// Returns the same action as [`advise_with_seed`] without evaluating
/// hypothetical responses to later bets or raises after the flop.
///
/// # Errors
///
/// Returns an error if the hero cannot act, the charts cannot be loaded,
/// or equity for the current decision cannot be calculated.
pub fn recommend_with_seed(
    table: &TableState,
    reads: &TableReads,
    seed: MonteCarloSeed,
) -> Result<Recommendation, AdviceError> {
    let legal = legal_actions(table, table.hero()).ok_or(AdviceError::HeroCannotAct)?;
    let charts = Charts::embedded()?;
    match postflop_street(table.street()) {
        None => Ok(preflop::advise(table, &legal, charts, reads, seed)?.recommendation),
        Some(street) => postflop::decision::recommend(table, &legal, charts, street, reads, seed),
    }
}

fn postflop_street(street: Street) -> Option<PostflopStreet> {
    match street {
        Street::Preflop => None,
        Street::Flop => Some(PostflopStreet::Flop),
        Street::Turn => Some(PostflopStreet::Turn),
        Street::River => Some(PostflopStreet::River),
    }
}

/// What a strategy wants to do, before the table's rules turn it into an
/// exact [`Recommendation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    Fold,
    Call,
    RaiseTo(Chips),
    AllIn,
}

/// Resolves an intent to a legal action using the current street's stack threshold.
pub(crate) fn recommendation_for(
    intent: Intent,
    legal: &LegalActions,
    table: &TableState,
) -> Recommendation {
    resolve_intent(intent, legal, table.hero_seat(), table.street())
}

fn resolve_intent(
    intent: Intent,
    legal: &LegalActions,
    hero: &Seat,
    street: Street,
) -> Recommendation {
    let all_in_total = hero.stack_at_street_start();
    let call_or_check = || {
        if legal.can_check() {
            Recommendation::Check
        } else if legal.to_call == hero.stack {
            Recommendation::AllIn {
                total: all_in_total,
            }
        } else {
            Recommendation::Call {
                amount: legal.to_call,
            }
        }
    };
    match (intent, legal.raise) {
        (Intent::Fold, _) if legal.can_check() => Recommendation::Check,
        (Intent::Fold, _) => Recommendation::Fold,
        (Intent::Call, _) | (Intent::RaiseTo(_) | Intent::AllIn, None) => call_or_check(),
        (Intent::AllIn, Some(bounds)) => Recommendation::AllIn {
            total: bounds.max_to,
        },
        (Intent::RaiseTo(target), Some(bounds)) => {
            let total = target.clamp(bounds.min_to, bounds.max_to);
            if total == bounds.max_to || commits_the_stack(street, total, all_in_total) {
                Recommendation::AllIn {
                    total: bounds.max_to,
                }
            } else {
                Recommendation::RaiseTo { total }
            }
        }
    }
}

pub(crate) fn commits_the_stack(street: Street, raise_to: Chips, starting_stack: Chips) -> bool {
    let total = u128::from(raise_to.0);
    let stack = u128::from(starting_stack.0);
    match street {
        Street::Preflop => total * 3 > stack,
        Street::Flop | Street::Turn | Street::River => total * 4 > stack * 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::RaiseBounds;
    use crate::table::SeatStatus;

    fn hero(stack: u64, committed: u64) -> Seat {
        Seat {
            stack: Chips(stack),
            committed_this_street: Chips(committed),
            status: SeatStatus::Active,
        }
    }

    fn legal(to_call: u64, raise: Option<(u64, u64)>) -> LegalActions {
        LegalActions {
            to_call: Chips(to_call),
            raise: raise.map(|(min_to, max_to)| RaiseBounds {
                min_to: Chips(min_to),
                max_to: Chips(max_to),
            }),
        }
    }

    #[test]
    fn folding_is_a_check_when_it_is_free() {
        let player = hero(198, 2);
        assert_eq!(
            resolve_intent(
                Intent::Fold,
                &legal(0, Some((4, 200))),
                &player,
                Street::Preflop
            ),
            Recommendation::Check
        );
        assert_eq!(
            resolve_intent(
                Intent::Fold,
                &legal(4, Some((10, 200))),
                &player,
                Street::Preflop
            ),
            Recommendation::Fold
        );
    }

    #[test]
    fn raises_are_clamped_and_turn_all_in_when_they_commit_the_stack() {
        let deep = hero(200, 0);
        let bounds = legal(2, Some((4, 200)));
        assert_eq!(
            resolve_intent(Intent::RaiseTo(Chips(5)), &bounds, &deep, Street::Preflop),
            Recommendation::RaiseTo { total: Chips(5) }
        );
        assert_eq!(
            resolve_intent(Intent::RaiseTo(Chips(3)), &bounds, &deep, Street::Preflop),
            Recommendation::RaiseTo { total: Chips(4) }
        );
        assert_eq!(
            resolve_intent(Intent::RaiseTo(Chips(70)), &bounds, &deep, Street::Preflop),
            Recommendation::AllIn { total: Chips(200) }
        );
    }

    #[test]
    fn raises_only_go_all_in_above_the_street_threshold() {
        let player = hero(280, 20);
        let bounds = legal(20, Some((60, 300)));
        for (street, threshold) in [
            (Street::Preflop, 100),
            (Street::Flop, 225),
            (Street::Turn, 225),
            (Street::River, 225),
        ] {
            let raise =
                |total| resolve_intent(Intent::RaiseTo(Chips(total)), &bounds, &player, street);
            assert_eq!(
                raise(threshold),
                Recommendation::RaiseTo {
                    total: Chips(threshold)
                }
            );
            assert_eq!(
                raise(threshold + 1),
                Recommendation::AllIn { total: Chips(300) }
            );
        }
    }

    #[test]
    fn postflop_commitment_uses_the_minimum_legal_raise() {
        let player = hero(300, 0);
        let bounds = legal(115, Some((230, 300)));
        assert_eq!(
            resolve_intent(Intent::RaiseTo(Chips(225)), &bounds, &player, Street::Turn),
            Recommendation::AllIn { total: Chips(300) }
        );
    }

    #[test]
    fn a_raise_that_is_not_allowed_becomes_a_call() {
        let player = hero(100, 0);
        assert_eq!(
            resolve_intent(
                Intent::RaiseTo(Chips(30)),
                &legal(10, None),
                &player,
                Street::Preflop
            ),
            Recommendation::Call { amount: Chips(10) }
        );
        assert_eq!(
            resolve_intent(Intent::AllIn, &legal(100, None), &player, Street::Preflop),
            Recommendation::AllIn { total: Chips(100) }
        );
    }

    #[test]
    fn instructions_show_chips_and_big_blinds() {
        let big_blind = Chips(2);
        assert_eq!(
            Recommendation::RaiseTo { total: Chips(5) }.instruction(big_blind),
            "Raise to 5 (2.5 BB)"
        );
        assert_eq!(
            Recommendation::Call { amount: Chips(4) }.instruction(big_blind),
            "Call 4 (2.0 BB)"
        );
        assert_eq!(
            Recommendation::AllIn { total: Chips(20) }.instruction(big_blind),
            "All-in: 20 (10.0 BB)"
        );
        assert_eq!(
            Recommendation::BetTo { total: Chips(7) }.instruction(big_blind),
            "Bet 7 (3.5 BB)"
        );
        assert_eq!(Recommendation::Fold.instruction(big_blind), "Fold");
    }
}
