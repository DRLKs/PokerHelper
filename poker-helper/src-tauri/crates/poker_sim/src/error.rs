use poker_agent::advisor::{AdviceError, Recommendation};
use poker_agent::math::LegalActions;
use poker_agent::table::{SeatIndex, TableError};
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum SimError {
    Table(TableError),
    Engine(AdviceError),
    OldEngine(String),
    /// A bot chose an action the rules do not allow.
    IllegalAction {
        seat: SeatIndex,
        recommendation: Recommendation,
        legal: LegalActions,
    },
    /// The chips paid out differ from the chips put in, which means a bug in
    /// the pot settlement.
    ChipsNotConserved {
        difference: i64,
    },
}

impl fmt::Display for SimError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SimError::Table(error) => write!(formatter, "invalid table: {error}"),
            SimError::Engine(error) => write!(formatter, "the engine failed: {error}"),
            SimError::OldEngine(error) => write!(formatter, "the old engine failed: {error}"),
            SimError::IllegalAction {
                seat,
                recommendation,
                legal,
            } => write!(
                formatter,
                "seat {} chose {recommendation:?}, which is not allowed with {legal:?}",
                seat.0
            ),
            SimError::ChipsNotConserved { difference } => write!(
                formatter,
                "the hand paid out {difference} chips more than were put in"
            ),
        }
    }
}

impl std::error::Error for SimError {}

impl From<TableError> for SimError {
    fn from(error: TableError) -> SimError {
        SimError::Table(error)
    }
}

impl From<AdviceError> for SimError {
    fn from(error: AdviceError) -> SimError {
        SimError::Engine(error)
    }
}
