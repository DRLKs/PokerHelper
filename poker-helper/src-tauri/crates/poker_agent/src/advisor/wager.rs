use super::{postflop_street, AdviceError, PlannedResponse, Recommendation};
use crate::math::{legal_actions, RaiseBounds};
use crate::opponent::TableReads;
use crate::postflop::decision;
use crate::preflop::Charts;
use crate::table::{Chips, TableState};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct WagerResponse {
    /// The hero's check, bet or raise assumed before the opponent acts.
    pub after: Recommendation,
    /// The opponent's total commitment on this street.
    pub opponent_total: Chips,
    /// Distinguishes an all-in call from an all-in raise.
    pub response: PlannedResponse,
    /// Calls give the additional chips. Raises and all-ins give the street total.
    pub recommendation: Recommendation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WagerError {
    NoTable,
    Preflop,
    NotHeadsUp,
    NoWager,
    InvalidTotal { total: Chips, bounds: RaiseBounds },
    Advice(AdviceError),
}

impl fmt::Display for WagerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTable => formatter.write_str("observe a table before requesting a response"),
            Self::Preflop => formatter.write_str("wager responses start on the flop"),
            Self::NotHeadsUp => {
                formatter.write_str("wager responses require one opponent left in the hand")
            }
            Self::NoWager => {
                formatter.write_str("the opponent cannot bet or raise after the recommended action")
            }
            Self::InvalidTotal { total, bounds } => write!(
                formatter,
                "the opponent's total of {total} chips is outside the legal range of {} to {}",
                bounds.min_to, bounds.max_to
            ),
            Self::Advice(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for WagerError {}

impl From<AdviceError> for WagerError {
    fn from(error: AdviceError) -> Self {
        Self::Advice(error)
    }
}

/// Evaluates the opponent's exact street total after the recommended action.
///
/// # Errors
///
/// Rejects a hand without a two-player postflop decision, an unavailable or
/// illegal wager, or a failure to load charts or evaluate the hand.
pub fn response_to_wager(
    table: &TableState,
    reads: &TableReads,
    opponent_total: Chips,
) -> Result<WagerResponse, WagerError> {
    let street = postflop_street(table.street()).ok_or(WagerError::Preflop)?;
    let legal = legal_actions(table, table.hero()).ok_or(AdviceError::HeroCannotAct)?;
    let charts = Charts::embedded().map_err(AdviceError::from)?;
    decision::response_to_wager(table, &legal, charts, street, reads, opponent_total)
}
