mod support;

use poker_agent::advisor::Recommendation;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::table::{BigBlinds, Chips, Position, SeatIndex, Street};
use poker_sim::bots::BotKind;
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;
use support::report;

const OTHER_SIZES: [BigBlinds; 3] = [BigBlinds(2.0), BigBlinds(2.2), BigBlinds(3.0)];
const SMALL_BLIND_SIZES: [BigBlinds; 3] = [BigBlinds(2.0), BigBlinds(2.5), BigBlinds(3.5)];

struct ResultByDeck {
    baseline: i64,
    other_changes: [i64; 3],
    small_blind_changes: [i64; 3],
}

fn rotation(
    setup: &HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    candidate: Option<BigBlinds>,
) -> Result<(i64, Option<Position>), SimError> {
    let mut opened_from = None;
    let outcome = play_hand(setup, &mut |seat, view| {
        let is_hero = seat == hero;
        let action = support::reference_action(view, hero, opponent)?;
        if (!is_hero && opponent == BotKind::Nit)
            || view.street() != Street::Preflop
            || !matches!(action, Recommendation::RaiseTo { .. })
            || classify(view).spot != PreflopSpot::Unopened
        {
            return Ok(action);
        }
        let position = view.hero_position();
        let baseline = if position == Position::SmallBlind {
            BigBlinds(3.0)
        } else {
            BigBlinds(2.5)
        };
        let size = if is_hero {
            opened_from = Some(position);
            candidate.unwrap_or(baseline)
        } else {
            baseline
        };
        Ok(Recommendation::RaiseTo {
            total: Chips::from_big_blinds(size, view.big_blind()),
        })
    })?;
    Ok((outcome.net[hero.index()], opened_from))
}

fn compare_deck(config: &MatchConfig, index: u32) -> Result<ResultByDeck, SimError> {
    let setup = config.hand_setup(index);
    let mut results = ResultByDeck {
        baseline: 0,
        other_changes: [0; 3],
        small_blind_changes: [0; 3],
    };
    for seat in 0..setup.stacks.len() {
        let hero = SeatIndex(seat as u8);
        let (baseline, position) = rotation(&setup, hero, config.opponent, None)?;
        results.baseline += baseline;
        let (sizes, changes) = match position {
            None => continue,
            Some(Position::SmallBlind) => (SMALL_BLIND_SIZES, &mut results.small_blind_changes),
            Some(
                Position::UnderTheGun
                | Position::Hijack
                | Position::Cutoff
                | Position::Button
                | Position::BigBlind,
            ) => (OTHER_SIZES, &mut results.other_changes),
        };
        for (size, change) in sizes.into_iter().zip(changes) {
            let (payout, _) = rotation(&setup, hero, config.opponent, Some(size))?;
            *change += payout - baseline;
        }
    }
    Ok(results)
}

fn main() -> Result<(), Box<dyn Error>> {
    let config = support::settings(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let results = support::run(&config, compare_deck)?;
    report("Baseline", results.iter().map(|deck| deck.baseline));
    for (index, size) in OTHER_SIZES.iter().enumerate() {
        report(
            &format!("Other {size} change"),
            results.iter().map(|deck| deck.other_changes[index]),
        );
    }
    for (index, size) in SMALL_BLIND_SIZES.iter().enumerate() {
        report(
            &format!("SB {size} change"),
            results.iter().map(|deck| deck.small_blind_changes[index]),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use poker_sim::matchup::{run_match, BLINDS};
    use poker_sim::stats::Estimate;
    use support::settings;

    #[test]
    fn rejects_uncontrolled_opponents_and_out_of_scope_stacks() {
        for arguments in [
            ["20", "44", "4", "random"],
            ["15", "44", "4", "regular"],
            ["41", "44", "4", "nit"],
            ["20", "44", "1", "regular"],
        ] {
            assert!(settings(&arguments.map(String::from)).is_err());
        }
    }

    #[test]
    fn baseline_matches_the_standard_simulator_outside_the_sizing_adjustments() {
        for opponent in ["regular", "nit"] {
            let config = settings(&["22", "44", "12", opponent].map(String::from)).unwrap();
            let baseline: Vec<_> = (0..config.deals)
                .map(|index| compare_deck(&config, index).unwrap().baseline as f64)
                .collect();
            let expected = run_match(&config).unwrap().big_blinds_per_100;
            let measured = Estimate::of(&baseline).scaled(100.0 / (6.0 * BLINDS.big.as_f64()));
            assert!((measured.mean - expected.mean).abs() < 1e-10);
        }
    }

    #[test]
    fn replaying_only_changed_openings_matches_a_full_twenty_blind_match() {
        let config = settings(&["20", "47", "24", "nit"].map(String::from)).unwrap();
        let decks: Vec<_> = (0..config.deals)
            .map(|index| compare_deck(&config, index).unwrap())
            .collect();
        assert!(decks.iter().any(|deck| deck.other_changes[0] != 0));
        let payouts: Vec<_> = decks
            .iter()
            .map(|deck| (deck.baseline + deck.other_changes[0]) as f64)
            .collect();
        let expected = run_match(&config).unwrap().big_blinds_per_100;
        let measured = Estimate::of(&payouts).scaled(100.0 / (6.0 * BLINDS.big.as_f64()));
        assert!((measured.mean - expected.mean).abs() < 1e-10);
        assert!((measured.margin_95.unwrap() - expected.margin_95.unwrap()).abs() < 1e-10);
    }
}
