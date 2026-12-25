use super::{replay_three_bet, select_three_bets, support, ActionChange, OpeningSize, ThreeBet};
use poker_agent::advisor::Recommendation;
use poker_agent::preflop::charts::Seating;
use poker_agent::preflop::spot::classify;
use poker_agent::table::{BigBlinds, Chips, Position, SeatIndex, TableState};
use poker_sim::game::HandSetup;
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use std::error::Error;
use std::ops::RangeInclusive;

struct StackRanges {
    deep: RangeInclusive<u64>,
    short: RangeInclusive<u64>,
}

fn parse_range(
    text: &str,
    allowed: RangeInclusive<u64>,
) -> Result<RangeInclusive<u64>, Box<dyn Error>> {
    let (first, last) = text
        .split_once('-')
        .ok_or("Give each range as two whole depths, such as 41-60.")?;
    let range = first.parse()?..=last.parse()?;
    if range.is_empty() || !allowed.contains(range.start()) || !allowed.contains(range.end()) {
        return Err(format!(
            "Use an increasing range within {} to {} BB.",
            allowed.start(),
            allowed.end()
        )
        .into());
    }
    Ok(range)
}

impl StackRanges {
    fn parse(text: &str) -> Result<Self, Box<dyn Error>> {
        let (deep, short) = text
            .split_once(',')
            .ok_or("Supply the deep and short ranges together, such as 41-60,29-40.")?;
        Ok(Self {
            deep: parse_range(deep, 41..=100)?,
            short: parse_range(short, 25..=40)?,
        })
    }

    fn deal(&self, config: &MatchConfig, index: u32) -> HandSetup {
        let mut setup = config.hand_setup(index);
        let mut rng = StdRng::seed_from_u64(config.seed.rotate_left(32) ^ u64::from(index));
        let (deep, short) = setup.stacks.split_at_mut(3);
        for (seats, range) in [(deep, &self.deep), (short, &self.short)] {
            for stack in seats {
                *stack = Chips(rng.gen_range(range.clone()) * setup.blinds.big.0);
            }
        }
        setup.stacks.shuffle(&mut rng);
        setup
    }
}

struct Targets {
    position: Position,
    baseline: Recommendation,
    candidate: Recommendation,
}

fn targets(view: &TableState, spot: ThreeBet, seating: Seating) -> Option<Targets> {
    if spot.seating != seating {
        return None;
    }
    let blind = view.big_blind();
    if spot.stack.in_big_blinds(blind) < BigBlinds(41.0) {
        return None;
    }
    let opener = classify(view).last_raiser?;
    let depth = view
        .seat(opener.seat)?
        .stack_at_street_start()
        .in_big_blinds(blind);
    if depth > BigBlinds(40.0) {
        return None;
    }
    let effective = view.effective_stack(view.hero()).in_big_blinds(blind);
    let baseline = spot.at_depth(view, effective);
    let candidate = if effective >= BigBlinds(41.0) {
        spot.at_depth(view, depth)
    } else {
        baseline
    };
    Some(Targets {
        position: view.hero_position(),
        baseline,
        candidate,
    })
}

#[derive(Default)]
struct Sample {
    opportunities: usize,
    changes: ActionChange,
}

#[derive(Default)]
struct Comparison {
    in_position: Sample,
    small_blind: Sample,
    big_blind: Sample,
}

fn compare(
    config: &MatchConfig,
    setup: &HandSetup,
    opening: OpeningSize,
    seating: Seating,
) -> Result<Comparison, SimError> {
    let selections = select_three_bets(setup, config.opponent, opening, |view, spot, _| {
        targets(view, spot, seating)
    })?;
    let mut result = Comparison::default();
    for (seat, selected) in selections.into_iter().enumerate() {
        let Some(target) = selected else {
            continue;
        };
        let sample = match seating {
            Seating::InPosition => &mut result.in_position,
            Seating::OutOfPosition if target.position == Position::BigBlind => {
                &mut result.big_blind
            }
            Seating::OutOfPosition => &mut result.small_blind,
        };
        sample.opportunities += 1;
        if target.candidate == target.baseline {
            continue;
        }
        let hero = SeatIndex(seat as u8);
        let payout = |action| {
            replay_three_bet(setup, hero, config.opponent, opening, |_| action).map(|(net, _)| net)
        };
        sample
            .changes
            .record(payout(target.candidate)? - payout(target.baseline)?);
    }
    Ok(result)
}

fn report_blind(label: &str, results: &[Comparison], sample: fn(&Comparison) -> &Sample) {
    let opportunities: usize = results.iter().map(|deck| sample(deck).opportunities).sum();
    let changes: usize = results
        .iter()
        .map(|deck| sample(deck).changes.changed)
        .sum();
    println!("{label}: {changes} changed out of {opportunities} three-bets");
    if changes > 0 {
        support::report(
            "Opener vs table",
            results.iter().map(|deck| sample(deck).changes.payout),
        );
    }
}

pub(super) fn run(
    arguments: &[String],
    opening: OpeningSize,
    seating: Seating,
) -> Result<(), Box<dyn Error>> {
    let [depths, seed, deals, opponent] = arguments else {
        return Err("Supply two stack ranges, seed, decks and opponent.".into());
    };
    let stacks = StackRanges::parse(depths)?;
    let config = support::replay_config(seed, deals, opponent)?;
    let results =
        support::run_with_stacks(&config, format!("Shuffled {depths} BB"), |config, index| {
            compare(config, &stacks.deal(config, index), opening, seating)
        })?;
    match seating {
        Seating::InPosition => {
            let changes: usize = results
                .iter()
                .map(|deck| deck.in_position.changes.changed)
                .sum();
            println!("{changes} changed in-position three-bets");
            support::report(
                "Opener vs table",
                results.iter().map(|deck| deck.in_position.changes.payout),
            );
        }
        Seating::OutOfPosition => {
            report_blind("Small blind", &results, |deck| &deck.small_blind);
            report_blind("Big blind", &results, |deck| &deck.big_blind);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{policy_payout, SizingPolicy};

    #[test]
    fn rejects_invalid_or_overlapping_ranges() {
        for text in [
            "41-100",
            "40-60,25-28",
            "80-70,25-40",
            "41-101,29-40",
            "41-80,24-29",
            "41-80,29-41",
            "41-80,29-28",
        ] {
            assert!(StackRanges::parse(text).is_err());
        }
    }

    #[test]
    fn shuffling_stacks_preserves_the_deal_and_uses_both_ranges() {
        let config = support::replay_config("94", "1000", "regular").unwrap();
        let ranges = StackRanges::parse("41-100,25-40").unwrap();
        let mut deep_seats = [0; 6];
        let mut seen = [false; 101];
        for index in 0..config.deals {
            let setup = ranges.deal(&config, index);
            let original = config.hand_setup(index);
            assert_eq!(setup.button, original.button);
            assert_eq!(setup.deal, original.deal);
            assert_eq!(setup.stacks, ranges.deal(&config, index).stacks);
            assert_eq!(setup.stacks.iter().filter(|stack| stack.0 > 400).count(), 3);
            for (seat, stack) in setup.stacks.iter().enumerate() {
                let depth = stack.0 / setup.blinds.big.0;
                assert!((25..=100).contains(&depth));
                seen[depth as usize] = true;
                deep_seats[seat] += u32::from(depth > 40);
            }
        }
        assert!(seen[25..].iter().all(|&dealt| dealt));
        assert!(deep_seats
            .iter()
            .all(|count| (1..config.deals).contains(count)));
    }

    #[test]
    fn minimum_opens_and_three_blind_opens_below_twenty_nine_keep_the_same_size() {
        let config = support::replay_config("94", "32", "regular").unwrap();
        let ranges = StackRanges::parse("41-100,25-28").unwrap();
        for index in 0..config.deals {
            let setup = ranges.deal(&config, index);
            for amount in [2.0, 3.0] {
                let result = compare(
                    &config,
                    &setup,
                    OpeningSize::Fixed(BigBlinds(amount)),
                    Seating::InPosition,
                )
                .unwrap()
                .in_position
                .changes;
                assert_eq!(result.changed, 0);
            }
        }
    }

    fn full_replay(config: &MatchConfig, setup: &HandSetup, opening: OpeningSize) -> i64 {
        let mut difference = 0;
        for seat in 0..setup.stacks.len() {
            let hero = SeatIndex(seat as u8);
            let baseline = policy_payout(
                SizingPolicy::TableDepth,
                setup,
                hero,
                config.opponent,
                opening,
            )
            .unwrap();
            let current =
                policy_payout(SizingPolicy::Current, setup, hero, config.opponent, opening)
                    .unwrap();
            difference += current - baseline;
        }
        difference
    }

    #[test]
    fn focused_deep_comparison_matches_all_six_rotations() {
        for (depths, bot, amount, index) in [
            ("41-60,29-40", "regular", 2.5, 936),
            ("81-100,29-40", "nit", 3.0, 936),
            ("41-100,25-28", "regular", 2.5, 403),
        ] {
            let config = support::replay_config("94", "1000", bot).unwrap();
            let setup = StackRanges::parse(depths).unwrap().deal(&config, index);
            let opening = OpeningSize::Fixed(BigBlinds(amount));
            let result = compare(&config, &setup, opening, Seating::InPosition)
                .unwrap()
                .in_position
                .changes;
            assert_eq!(result.changed, 1);
            assert_ne!(result.payout, 0);
            assert_eq!(result.payout, full_replay(&config, &setup, opening));
        }
    }

    #[test]
    fn small_blind_changes_match_full_replays_for_each_open() {
        for (depths, bot, amount, index) in [
            ("41-60,25-32", "regular", 2.0, 808),
            ("61-80,29-38", "regular", 2.5, 872),
            ("81-100,34-40", "nit", 3.0, 1779),
        ] {
            let config = support::replay_config("98", "2000", bot).unwrap();
            let setup = StackRanges::parse(depths).unwrap().deal(&config, index);
            let opening = OpeningSize::Fixed(BigBlinds(amount));
            let result = compare(&config, &setup, opening, Seating::OutOfPosition).unwrap();
            assert_eq!(result.small_blind.opportunities, 1);
            assert_eq!(result.small_blind.changes.changed, 1);
            assert_ne!(result.small_blind.changes.payout, 0);
            assert_eq!(
                result.small_blind.changes.payout,
                full_replay(&config, &setup, opening)
            );
            assert_eq!(result.big_blind.changes.changed, 0);
        }
    }

    #[test]
    fn blind_counts_distinguish_unchanged_sizes_from_equal_payouts() {
        let config = support::replay_config("98", "300", "regular").unwrap();
        let stacks = StackRanges::parse("41-60,25-32").unwrap();
        let opening = OpeningSize::Fixed(BigBlinds(2.0));
        for (index, small_blind, big_blind, changes) in
            [(4, 0, 1, 0), (177, 1, 0, 0), (257, 1, 0, 1)]
        {
            let setup = stacks.deal(&config, index);
            let result = compare(&config, &setup, opening, Seating::OutOfPosition).unwrap();
            assert_eq!(result.big_blind.opportunities, big_blind);
            assert_eq!(result.big_blind.changes.changed, 0);
            assert_eq!(result.small_blind.opportunities, small_blind);
            assert_eq!(result.small_blind.changes.changed, changes);
            assert_eq!(result.small_blind.changes.payout, 0);
        }
    }
}
