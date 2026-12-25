use super::{
    policy_payout, replay_three_bet, select_three_bets, support, ActionChange, OpeningSize,
    SizingPolicy, ThreeBet,
};
use poker_agent::advisor::Recommendation;
use poker_agent::preflop::charts::Seating;
use poker_agent::preflop::spot::classify;
use poker_agent::table::{SeatIndex, TableState};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::cmp::Ordering;
use std::error::Error;

pub(super) fn run(config: &MatchConfig, opening: OpeningSize) -> Result<(), Box<dyn Error>> {
    let results = support::run(config, |config, index| {
        compare_opener(config, index, opening)
    })?;
    report_opener(&results);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OpenerChange {
    UseShorterStack,
    RestoreDefaultWhenCovered,
}

#[derive(Default)]
struct PositionChanges {
    in_position: ActionChange,
    out_of_position: ActionChange,
}

impl PositionChanges {
    fn record(&mut self, seating: Seating, difference: i64) {
        match seating {
            Seating::InPosition => self.in_position.record(difference),
            Seating::OutOfPosition => self.out_of_position.record(difference),
        }
    }

    fn payout(&self) -> i64 {
        self.in_position.payout + self.out_of_position.payout
    }
}

#[derive(Default)]
struct OpenerComparison {
    shorter: PositionChanges,
    covering: PositionChanges,
}

fn opener_change(
    view: &TableState,
    spot: ThreeBet,
    _: Recommendation,
) -> Option<(OpenerChange, Seating, Recommendation)> {
    let opener = classify(view).last_raiser?;
    let stack = view.seat(opener.seat)?.stack_at_street_start();
    let (experiment, candidate) = match stack.cmp(&spot.stack) {
        Ordering::Less => {
            if stack == view.effective_stack(view.hero()) {
                return None;
            }
            let depth = stack.in_big_blinds(view.big_blind());

            (OpenerChange::UseShorterStack, spot.at_depth(view, depth))
        }
        Ordering::Greater => (OpenerChange::RestoreDefaultWhenCovered, spot.action),
        Ordering::Equal => return None,
    };
    (candidate != spot.table_action(view)).then_some((experiment, spot.seating, candidate))
}

fn compare_opener(
    config: &MatchConfig,
    index: u32,
    opening: OpeningSize,
) -> Result<OpenerComparison, SimError> {
    let setup = config.hand_setup(index);
    let changes = select_three_bets(&setup, config.opponent, opening, opener_change)?;
    let mut result = OpenerComparison::default();
    for (seat, selected) in changes.into_iter().enumerate() {
        let Some((experiment, seating, candidate)) = selected else {
            continue;
        };
        let hero = SeatIndex(seat as u8);
        let baseline = policy_payout(
            SizingPolicy::TableDepth,
            &setup,
            hero,
            config.opponent,
            opening,
        )?;
        let (payout, _) = replay_three_bet(&setup, hero, config.opponent, opening, |_| candidate)?;
        let group = match experiment {
            OpenerChange::UseShorterStack => &mut result.shorter,
            OpenerChange::RestoreDefaultWhenCovered => &mut result.covering,
        };
        group.record(seating, payout - baseline);
    }
    Ok(result)
}

fn report_opener(results: &[OpenerComparison]) {
    let report_group = |label: &str, group: fn(&OpenerComparison) -> &PositionChanges| {
        let in_position: usize = results
            .iter()
            .map(|deck| group(deck).in_position.changed)
            .sum();
        let out_of_position: usize = results
            .iter()
            .map(|deck| group(deck).out_of_position.changed)
            .sum();
        println!("{label} vs table depth ({in_position} changes in position, {out_of_position} out of position)");
        support::report(
            "In position",
            results.iter().map(|deck| group(deck).in_position.payout),
        );
        support::report(
            "Out of position",
            results
                .iter()
                .map(|deck| group(deck).out_of_position.payout),
        );
        support::report("Combined", results.iter().map(|deck| group(deck).payout()));
    };
    report_group("Use shorter opener stack", |deck| &deck.shorter);
    report_group("Restore default when covered", |deck| &deck.covering);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare_policy;
    use poker_agent::table::{
        BigBlinds, Chips, PlayerAction, RecordedAction, Seat, SeatStatus, Street, TableSetup,
    };
    use poker_sim::bots::{Engine, Player};
    use poker_sim::game::play_hand;
    use poker_sim::matchup::BLINDS;

    fn button_facing_open(hero: u64, opener: u64, blind: u64) -> TableState {
        let seat = |total, committed, status| Seat {
            stack: Chips(total - committed),
            committed_this_street: Chips(committed),
            status,
        };
        TableState::new(TableSetup {
            hero: SeatIndex(0),
            button: SeatIndex(0),
            seats: vec![
                seat(hero, 0, SeatStatus::Active),
                seat(blind, 5, SeatStatus::Active),
                seat(blind, 10, SeatStatus::Active),
                seat(opener, 30, SeatStatus::Active),
                seat(400, 0, SeatStatus::Folded),
                seat(400, 0, SeatStatus::Folded),
            ],
            hero_cards: ["Ah", "Ad"].map(|card| card.parse().unwrap()),
            board: Vec::new(),
            blinds: BLINDS,
            pot_from_previous_streets: Chips::ZERO,
            history: vec![RecordedAction {
                seat: SeatIndex(3),
                street: Street::Preflop,
                action: PlayerAction::Raise { to: Chips(30) },
            }],
        })
        .unwrap()
    }

    #[test]
    fn shorter_opener_only_matters_when_another_live_stack_changes_the_size() {
        for (hero, opener, blind, expected) in [
            (400, 250, 400, Some((OpenerChange::UseShorterStack, 90))),
            (600, 340, 600, Some((OpenerChange::UseShorterStack, 75))),
            (
                340,
                400,
                250,
                Some((OpenerChange::RestoreDefaultWhenCovered, 90)),
            ),
            (400, 250, 200, None),
            (400, 340, 400, None),
            (400, 400, 600, None),
        ] {
            let view = button_facing_open(hero, opener, blind);
            let current = Engine.decide(&view).unwrap();
            let reference = support::reference_raises(&view, current);
            let spot = ThreeBet::from_action(&view, reference).unwrap();
            assert_eq!(
                opener_change(&view, spot, current),
                expected.map(|(experiment, total)| (
                    experiment,
                    Seating::InPosition,
                    Recommendation::RaiseTo {
                        total: Chips(total)
                    }
                ))
            );
        }
    }

    fn full_replay(config: &MatchConfig, index: u32, experiment: OpenerChange) -> i64 {
        let setup = config.hand_setup(index);
        let mut difference = 0;
        for seat in 0..setup.stacks.len() {
            let hero = SeatIndex(seat as u8);
            let outcome = play_hand(&setup, &mut |seat, view| {
                if seat != hero {
                    return support::reference_action(view, hero, config.opponent);
                }
                let current = Engine.decide(view)?;
                let reference = support::reference_raises(view, current);
                let Some(spot) = ThreeBet::from_action(view, reference) else {
                    return Ok(current);
                };
                let baseline = spot.table_action(view);
                match opener_change(view, spot, current) {
                    Some((selected, _, candidate)) if selected == experiment => Ok(candidate),
                    _ => Ok(baseline),
                }
            })
            .unwrap();
            difference += outcome.net[seat]
                - policy_payout(
                    SizingPolicy::TableDepth,
                    &setup,
                    hero,
                    config.opponent,
                    OpeningSize::BotDefault,
                )
                .unwrap();
        }
        difference
    }

    #[test]
    fn restoring_the_default_reverses_the_current_comparison_for_distinct_stacks() {
        let config =
            support::replay_settings(&["20,40,25,38,29,34", "85", "855", "nit"].map(String::from))
                .unwrap();
        for index in [333, 854] {
            let opening = OpeningSize::Fixed(BigBlinds(3.0));
            let original =
                compare_policy(SizingPolicy::TableDepth, &config, index, opening).unwrap();
            let reversed = compare_opener(&config, index, opening).unwrap().covering;
            assert_ne!(original.covering_opener.payout, 0);
            assert_eq!(reversed.payout(), -original.covering_opener.payout);
            assert_eq!(
                reversed.in_position.changed + reversed.out_of_position.changed,
                original.covering_opener.changed
            );
        }
    }

    #[test]
    fn focused_replay_matches_every_seat_in_both_positions() {
        for (bot, index, experiment) in [
            ("regular", 7, OpenerChange::UseShorterStack),
            ("nit", 681, OpenerChange::UseShorterStack),
            ("regular", 333, OpenerChange::RestoreDefaultWhenCovered),
            ("nit", 854, OpenerChange::RestoreDefaultWhenCovered),
        ] {
            let config = support::replay_settings(
                &["20,40,25,38,29,34", "85", "855", bot].map(String::from),
            )
            .unwrap();
            let results = compare_opener(&config, index, OpeningSize::BotDefault).unwrap();
            let expected = full_replay(&config, index, experiment);
            assert_ne!(expected, 0);
            let group = match experiment {
                OpenerChange::UseShorterStack => results.shorter,
                OpenerChange::RestoreDefaultWhenCovered => results.covering,
            };
            assert_eq!(group.payout(), expected);
        }
    }
}
