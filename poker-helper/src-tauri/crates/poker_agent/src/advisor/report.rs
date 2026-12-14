use crate::advisor::{PlannedResponse, Recommendation};
use crate::math::{CallLimit, RaiseBounds};
use crate::table::{Chips, SeatIndex, Street, TableState};
use serde::{Deserialize, Serialize};

/// What to do once an opponent acts after the recommended check, bet or
/// raise, prepared before they act.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResponsePlan {
    /// The summary's call limit in chips committed by the opponent this street.
    /// A specific response can still recommend a raise or an all-in call above it.
    pub fold_above: CallLimit,
    /// Inclusive opponent street totals for an exact query with one opponent left.
    pub wager_bounds: Option<RaiseBounds>,
    /// The response to each typical size, smallest first.
    pub responses: Vec<PlannedBet>,
    /// With one opponent, this guidance applies only to unlisted sizes
    /// when a specific response would contradict it.
    pub summary: String,
}

/// The response to an opponent betting or raising to `total` on the street.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedBet {
    pub total: Chips,
    pub response: PlannedResponse,
}

/// The expected value of one candidate action, in chips won from now on
/// compared with folding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionValue {
    pub recommendation: Recommendation,
    pub instruction: String,
    pub ev: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

/// A reason to trust the advice less.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConfidenceIssue {
    /// An opponent reached the flop with no recorded preflop action, so its
    /// range is a wide guess.
    MissingHistory { seat: SeatIndex },
    /// Three or more players are in the pot, where ranges and equities are
    /// rougher estimates.
    ManyOpponents,
    /// The chips on the table changed between two frames of the same hand
    /// without adding up, so the table reading may be wrong.
    ChipsDoNotAddUp,
}

impl ConfidenceIssue {
    fn level(self) -> ConfidenceLevel {
        match self {
            ConfidenceIssue::MissingHistory { .. } | ConfidenceIssue::ChipsDoNotAddUp => {
                ConfidenceLevel::Low
            }
            ConfidenceIssue::ManyOpponents => ConfidenceLevel::Medium,
        }
    }
}

/// How far the advice can be trusted: the lowest level of its issues, or
/// high when there are none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confidence {
    pub level: ConfidenceLevel,
    pub issues: Vec<ConfidenceIssue>,
}

impl Default for Confidence {
    fn default() -> Confidence {
        Confidence {
            level: ConfidenceLevel::High,
            issues: Vec::new(),
        }
    }
}

impl Confidence {
    /// The issues that the table alone shows.
    pub fn of(table: &TableState) -> Confidence {
        let opponents = table.opponents_in_hand(table.hero());
        let mut confidence = Confidence::default();
        if opponents.len() >= 2 {
            confidence.add(ConfidenceIssue::ManyOpponents);
        }
        if table.street() == Street::Preflop {
            return confidence;
        }
        for seat in opponents {
            let acted_preflop = table
                .actions_on(Street::Preflop)
                .any(|recorded| recorded.seat == seat);
            if !acted_preflop {
                confidence.add(ConfidenceIssue::MissingHistory { seat });
            }
        }
        confidence
    }

    pub fn add(&mut self, issue: ConfidenceIssue) {
        if self.issues.contains(&issue) {
            return;
        }
        self.issues.push(issue);
        self.level = self.level.min(issue.level());
    }
}

pub(crate) fn fold_above_summary(
    fold_above: CallLimit,
    after: Recommendation,
    big_blind: Chips,
    heads_up_responses: Option<&[PlannedBet]>,
) -> String {
    let (noun, verb) = match after {
        Recommendation::Check => ("bet", "bet"),
        Recommendation::Fold
        | Recommendation::Call { .. }
        | Recommendation::BetTo { .. }
        | Recommendation::RaiseTo { .. }
        | Recommendation::AllIn { .. } => ("raise", "raise to"),
    };
    let responses = heads_up_responses.unwrap_or_default();
    match fold_above {
        CallLimit::AnyBet
            if responses
                .iter()
                .any(|bet| bet.response != PlannedResponse::Call) =>
        {
            format!("Follow the listed responses. Call any other {noun}.")
        }
        CallLimit::AnyBet => format!("Call any {noun}."),
        CallLimit::UpTo(limit) => {
            let instruction = if responses
                .iter()
                .any(|bet| bet.total > limit && bet.response != PlannedResponse::Fold)
            {
                "For unlisted sizes, fold"
            } else {
                "Fold"
            };
            format!(
                "{instruction} if they {verb} more than {limit} ({}).",
                limit.in_big_blinds(big_blind)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::state::tests::{cards, six_max_preflop};
    use crate::table::{PlayerAction, RecordedAction, SeatStatus};

    #[test]
    fn the_lowest_issue_sets_the_level() {
        let mut confidence = Confidence::default();
        assert_eq!(confidence.level, ConfidenceLevel::High);
        confidence.add(ConfidenceIssue::ManyOpponents);
        assert_eq!(confidence.level, ConfidenceLevel::Medium);
        confidence.add(ConfidenceIssue::ChipsDoNotAddUp);
        confidence.add(ConfidenceIssue::ManyOpponents);
        assert_eq!(confidence.level, ConfidenceLevel::Low);
        assert_eq!(confidence.issues.len(), 2);
    }

    #[test]
    fn flags_an_opponent_on_the_flop_without_preflop_history() {
        let mut setup = six_max_preflop(0, "Ah Kd");
        for index in [1, 3, 4, 5] {
            setup.seats[index].status = SeatStatus::Folded;
        }
        setup.board = cards("2c 7d Ts");
        setup.seats[2].committed_this_street = Chips::ZERO;
        setup.seats[0].committed_this_street = Chips::ZERO;
        let without_history = TableState::new(setup.clone()).unwrap();
        assert_eq!(
            Confidence::of(&without_history).issues,
            [ConfidenceIssue::MissingHistory { seat: SeatIndex(2) }]
        );

        setup.history = vec![RecordedAction {
            seat: SeatIndex(2),
            street: Street::Preflop,
            action: PlayerAction::Call { to: Chips(5) },
        }];
        let with_history = TableState::new(setup).unwrap();
        assert_eq!(Confidence::of(&with_history), Confidence::default());
    }

    #[test]
    fn summarises_the_fold_limit() {
        let big_blind = Chips(2);
        assert_eq!(
            fold_above_summary(
                CallLimit::UpTo(Chips(40)),
                Recommendation::Check,
                big_blind,
                None,
            ),
            "Fold if they bet more than 40 (20.0 BB)."
        );
        assert_eq!(
            fold_above_summary(
                CallLimit::AnyBet,
                Recommendation::BetTo { total: Chips(6) },
                big_blind,
                None,
            ),
            "Call any raise."
        );
    }

    #[test]
    fn a_call_above_the_limit_takes_priority_over_the_fold_summary() {
        let responses = [
            PlannedBet {
                total: Chips(40),
                response: PlannedResponse::Call,
            },
            PlannedBet {
                total: Chips(50),
                response: PlannedResponse::Fold,
            },
            PlannedBet {
                total: Chips(80),
                response: PlannedResponse::Call,
            },
        ];
        let summary = |bets: &[PlannedBet]| {
            fold_above_summary(
                CallLimit::UpTo(Chips(40)),
                Recommendation::Check,
                Chips(2),
                Some(bets),
            )
        };
        assert_eq!(
            summary(&responses[..2]),
            "Fold if they bet more than 40 (20.0 BB)."
        );
        assert_eq!(
            summary(&responses),
            "For unlisted sizes, fold if they bet more than 40 (20.0 BB)."
        );
    }

    #[test]
    fn call_any_bet_applies_only_to_unlisted_sizes_when_the_plan_raises() {
        let responses = [
            PlannedBet {
                total: Chips(20),
                response: PlannedResponse::ReRaise,
            },
            PlannedBet {
                total: Chips(80),
                response: PlannedResponse::Call,
            },
        ];
        let summary = |bets: &[PlannedBet]| {
            fold_above_summary(
                CallLimit::AnyBet,
                Recommendation::Check,
                Chips(2),
                Some(bets),
            )
        };
        assert_eq!(summary(&responses[1..]), "Call any bet.");
        assert_eq!(
            summary(&responses),
            "Follow the listed responses. Call any other bet."
        );
    }
}
