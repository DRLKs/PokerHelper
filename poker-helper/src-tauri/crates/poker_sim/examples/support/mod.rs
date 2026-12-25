mod replay;
pub use replay::*;

use poker_agent::advisor::Recommendation;
use poker_agent::preflop::charts::Seating;
use poker_agent::preflop::sizing::{four_bet_to, three_bet_to};
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::table::{SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::SimError;

pub fn reference_action(
    view: &TableState,
    hero: SeatIndex,
    opponent: BotKind,
) -> Result<Recommendation, SimError> {
    let action = if view.hero() == hero {
        Engine.decide(view)?
    } else if opponent == BotKind::Nit {
        return Nit.decide(view);
    } else {
        Regular.decide(view)?
    };
    Ok(reference_raises(view, chart_four_bet(view, action)?))
}

pub fn reference_raises(view: &TableState, action: Recommendation) -> Recommendation {
    if view.street() != Street::Preflop || !matches!(action, Recommendation::RaiseTo { .. }) {
        return action;
    }
    let total = match classify(view).spot {
        PreflopSpot::FacingOpen {
            opener,
            callers: 0,
            hero_limped: false,
        } => {
            let seating = Seating::of(view.hero_position(), opener);
            three_bet_to(view.current_bet(), seating, 0)
        }
        PreflopSpot::FacingThreeBet { .. } => four_bet_to(view.current_bet()),
        _ => return action,
    };
    capped_raise(total, view.hero_seat().stack_at_street_start())
}
