use crate::advisor::commits_the_stack;
use crate::preflop::charts::Seating;
use crate::table::{BigBlinds, Chips, PlayerAction, Position, SeatIndex, Street, TableState};

const OPEN_SIZE: f64 = 2.5;
pub(super) const SIX_MAX_PLAYERS: usize = 6;
const HEADS_UP_PLAYERS: usize = 2;
const MINIMUM_OPEN: BigBlinds = BigBlinds(2.0);
const SIX_MAX_MINIMUM_OPEN_DEPTHS: [std::ops::RangeInclusive<f64>; 2] = [18.0..=20.0, 23.0..=25.0];
const HEADS_UP_MINIMUM_OPEN_DEPTHS: std::ops::RangeInclusive<f64> = 16.0..=34.0;
const SMALL_BLIND_OPEN_SIZE: f64 = 3.0;
const ISOLATION_BASE_SIZE: f64 = 3.0;
const EXTRA_PER_LIMPER: f64 = 1.0;
const EXTRA_OUT_OF_POSITION: f64 = 1.0;
const THREE_BET_IN_POSITION: f64 = 3.0;
const SMALLER_THREE_BET_IN_POSITION: f64 = 2.5;
const THREE_BET_OUT_OF_POSITION: f64 = 3.75;
const SMALLER_THREE_BET_OUT_OF_POSITION: f64 = 3.0;
const FOUR_BET_MULTIPLIER: f64 = 2.3;

/// Default open before stack adjustments. The small blind opens to three
/// big blinds outside heads-up play. Other positions open to 2.5.
pub fn open_size(position: Position, heads_up: bool) -> BigBlinds {
    let base = match (position, heads_up) {
        (Position::SmallBlind, false) => SMALL_BLIND_OPEN_SIZE,
        _ => OPEN_SIZE,
    };
    BigBlinds(base)
}

pub(super) fn opening_size_at_depth(
    position: Position,
    dealt_in: usize,
    effective_stack: BigBlinds,
) -> BigBlinds {
    if dealt_in == HEADS_UP_PLAYERS
        && position == Position::Button
        && HEADS_UP_MINIMUM_OPEN_DEPTHS.contains(&effective_stack.0)
    {
        return MINIMUM_OPEN;
    }
    if dealt_in == SIX_MAX_PLAYERS
        && matches!(
            position,
            Position::UnderTheGun | Position::Hijack | Position::Cutoff | Position::Button
        )
        && SIX_MAX_MINIMUM_OPEN_DEPTHS
            .iter()
            .any(|depths| depths.contains(&effective_stack.0))
    {
        return MINIMUM_OPEN;
    }
    open_size(position, dealt_in == HEADS_UP_PLAYERS)
}

/// Raise size over limpers: 3 big blinds, plus 1 per limper, plus 1 when the
/// raiser will be out of position.
pub fn isolation_size(limpers: usize, seating: Seating) -> BigBlinds {
    let out_of_position_extra = match seating {
        Seating::InPosition => 0.0,
        Seating::OutOfPosition => EXTRA_OUT_OF_POSITION,
    };
    BigBlinds(ISOLATION_BASE_SIZE + EXTRA_PER_LIMPER * limpers as f64 + out_of_position_extra)
}

fn smaller_in_position(open: BigBlinds, effective_stack: BigBlinds) -> bool {
    if open == BigBlinds(2.5) {
        return (25.0..=40.0).contains(&effective_stack.0);
    }
    (2.5..=3.0).contains(&open.0) && (29.0..=40.0).contains(&effective_stack.0)
}

fn smaller_out_of_position(open: BigBlinds, effective_stack: BigBlinds) -> bool {
    match open {
        BigBlinds(2.0) => (25.0..=32.0).contains(&effective_stack.0),
        BigBlinds(2.5) => (29.0..=38.0).contains(&effective_stack.0),
        BigBlinds(3.0) => (34.0..=40.0).contains(&effective_stack.0),
        _ => false,
    }
}

pub(super) fn three_bet_depth(
    table: &TableState,
    effective_stack: BigBlinds,
    seating: Seating,
    opener: Option<SeatIndex>,
) -> BigBlinds {
    if !(41.0..=100.0).contains(&effective_stack.0) {
        return effective_stack;
    }
    let blind = table.big_blind();
    let hero_stack = table
        .hero_seat()
        .stack_at_street_start()
        .in_big_blinds(blind);
    if hero_stack > BigBlinds(100.0) {
        return effective_stack;
    }
    let use_opener = match seating {
        Seating::InPosition => matches!(
            table.current_bet().in_big_blinds(blind),
            BigBlinds(2.5) | BigBlinds(3.0)
        ),
        Seating::OutOfPosition => table.hero_position() == Position::SmallBlind,
    };
    if !use_opener {
        return effective_stack;
    }
    opener
        .and_then(|seat| table.seat(seat))
        .map(|player| player.stack_at_street_start().in_big_blinds(blind))
        .filter(|depth| *depth < effective_stack)
        .unwrap_or(effective_stack)
}

/// Returns the rounded preflop raise target for a specified effective stack.
/// The caller still applies legal raise bounds and the all-in threshold.
pub fn three_bet_at_depth(
    table: &TableState,
    effective_stack: BigBlinds,
    seating: Seating,
    callers: usize,
) -> Chips {
    let open = table.current_bet();
    let default = three_bet_to(open, seating, callers);
    let dealt_in = table.dealt_in_player_count();
    if callers != 0 || (dealt_in != SIX_MAX_PLAYERS && dealt_in != HEADS_UP_PLAYERS) {
        return default;
    }
    let open_blinds = open.in_big_blinds(table.big_blind());
    let multiplier = match seating {
        Seating::InPosition
            if dealt_in == SIX_MAX_PLAYERS && smaller_in_position(open_blinds, effective_stack) =>
        {
            SMALLER_THREE_BET_IN_POSITION
        }
        Seating::OutOfPosition if smaller_out_of_position(open_blinds, effective_stack) => {
            let stack = table.hero_seat().stack_at_street_start();
            if commits_the_stack(Street::Preflop, default, stack) {
                return default;
            }
            SMALLER_THREE_BET_OUT_OF_POSITION
        }
        Seating::InPosition | Seating::OutOfPosition => return default,
    };
    if table
        .actions_on(Street::Preflop)
        .any(|record| matches!(record.action, PlayerAction::Call { .. }))
    {
        return default;
    }
    Chips((open.as_f64() * multiplier).round() as u64)
}

/// Default 3-bet size: 3 times the open in position, 3.75 times out of position, plus
/// one more open for each player who called it.
pub fn three_bet_to(open_to: Chips, seating: Seating, callers: usize) -> Chips {
    let multiplier = match seating {
        Seating::InPosition => THREE_BET_IN_POSITION,
        Seating::OutOfPosition => THREE_BET_OUT_OF_POSITION,
    };
    Chips((open_to.as_f64() * (multiplier + callers as f64)).round() as u64)
}

fn heads_up_after_three_bet(table: &TableState, depths: std::ops::RangeInclusive<f64>) -> bool {
    let blind = table.big_blind();
    let mut remaining = table
        .seats()
        .iter()
        .filter(|player| player.status.is_in_hand());
    remaining.clone().count() == 2
        && remaining
            .all(|player| depths.contains(&player.stack_at_street_start().in_big_blinds(blind).0))
        && !table
            .actions_on(Street::Preflop)
            .any(|record| matches!(record.action, PlayerAction::Call { .. }))
}

pub(super) fn standard_three_bet_at_medium_stacks(table: &TableState) -> bool {
    let blind = table.big_blind();
    let open = table.hero_seat().committed_this_street;
    let multiples: &[f64] = match open.in_big_blinds(blind) {
        BigBlinds(2.0) => &[3.0, 3.75],
        BigBlinds(2.5) => &[2.5, 3.0, 3.75],
        _ => return false,
    };
    multiples
        .iter()
        .any(|factor| Chips((open.as_f64() * factor).round() as u64) == table.current_bet())
        && heads_up_after_three_bet(table, 16.0..=40.0)
}

/// Whether the original opener facing a 3-bet should target the legal minimum
/// before applying the all-in threshold.
pub fn use_minimum_four_bet(table: &TableState) -> bool {
    let blind = table.big_blind();
    let open = table.hero_seat().committed_this_street;
    if table.dealt_in_player_count() != SIX_MAX_PLAYERS
        || open.in_big_blinds(blind) != BigBlinds(2.5)
    {
        return false;
    }
    let depths = if table.current_bet() == Chips::from_big_blinds(BigBlinds(6.25), blind) {
        31.0..=40.0
    } else if table.current_bet().in_big_blinds(blind) == BigBlinds(7.5) {
        38.0..=40.0
    } else {
        return false;
    };
    heads_up_after_three_bet(table, depths)
}

/// Default 4-bet size before legal bounds and the all-in threshold.
pub fn four_bet_to(three_bet_to: Chips) -> Chips {
    Chips((three_bet_to.as_f64() * FOUR_BET_MULTIPLIER).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_open_only_applies_at_the_tested_depths_and_table_size() {
        for depth in [18.0, 18.5, 19.0, 20.0, 23.0, 23.5, 24.0, 25.0] {
            assert_eq!(
                opening_size_at_depth(Position::Button, 6, BigBlinds(depth)),
                BigBlinds(2.0)
            );
            assert_eq!(
                opening_size_at_depth(Position::SmallBlind, 6, BigBlinds(depth)),
                BigBlinds(3.0)
            );
            for players in 3..6 {
                assert_eq!(
                    opening_size_at_depth(Position::Button, players, BigBlinds(depth)),
                    BigBlinds(2.5)
                );
            }
        }
        for depth in [16.0, 17.0, 17.9, 20.1, 21.0, 22.0, 22.9, 25.1, 40.0, 100.0] {
            assert_eq!(
                opening_size_at_depth(Position::Button, 6, BigBlinds(depth)),
                BigBlinds(2.5)
            );
        }
        for depth in [16.0, 20.0, 29.0, 34.0] {
            assert_eq!(
                opening_size_at_depth(Position::Button, 2, BigBlinds(depth)),
                BigBlinds(2.0)
            );
        }
        for depth in [15.9, 34.1, 38.0, 100.0] {
            assert_eq!(
                opening_size_at_depth(Position::Button, 2, BigBlinds(depth)),
                BigBlinds(2.5)
            );
        }
    }

    #[test]
    fn sizes_follow_the_plan() {
        assert_eq!(open_size(Position::Cutoff, false), BigBlinds(2.5));
        assert_eq!(open_size(Position::SmallBlind, false), BigBlinds(3.0));
        assert_eq!(open_size(Position::Button, true), BigBlinds(2.5));
        assert_eq!(isolation_size(2, Seating::InPosition), BigBlinds(5.0));
        assert_eq!(isolation_size(1, Seating::OutOfPosition), BigBlinds(5.0));
        assert_eq!(three_bet_to(Chips(50), Seating::InPosition, 0), Chips(150));
        assert_eq!(
            three_bet_to(Chips(50), Seating::OutOfPosition, 0),
            Chips(188)
        );
        assert_eq!(three_bet_to(Chips(50), Seating::InPosition, 1), Chips(200));
        assert_eq!(four_bet_to(Chips(150)), Chips(345));
    }
}
