#[allow(dead_code)]
#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::Recommendation;
use poker_agent::math::legal_actions;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::table::{BigBlinds, Chips, Position, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::{MatchConfig, StartingStacks, TableFormat, BLINDS};
use poker_sim::stats::Estimate;
use poker_sim::SimError;
use rayon::prelude::*;
use std::error::Error;

fn capped(view: &TableState, target: Chips) -> Option<Recommendation> {
    let bounds = legal_actions(view, view.hero())?.raise?;
    let total = target.clamp(bounds.min_to, bounds.max_to);
    Some(replay::capped_raise(total, bounds.max_to))
}

fn play_rotation(
    setup: &HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    mut override_action: impl FnMut(&TableState, Recommendation) -> Option<Recommendation>,
) -> Result<(i64, bool), SimError> {
    let mut changed = false;
    let outcome = play_hand(setup, &mut |seat, view| {
        if seat != hero {
            return if opponent == BotKind::Nit {
                Nit.decide(view)
            } else {
                Regular.decide(view)
            };
        }
        let current = Engine.decide(view)?;
        if let Some(alt) = override_action(view, current) {
            if alt != current {
                changed = true;
                return Ok(alt);
            }
        }
        Ok(current)
    })?;
    Ok((outcome.net[hero.index()], changed))
}

struct DeckDiff {
    open_2bb: i64,
    open_3bb: i64,
    three_bet_3x: i64,
    three_bet_3_5x: i64,
}

fn compare_deck(config: &MatchConfig, index: u32) -> Result<DeckDiff, SimError> {
    let setup = config.hand_setup(index);
    let mut diff = DeckDiff {
        open_2bb: 0,
        open_3bb: 0,
        three_bet_3x: 0,
        three_bet_3_5x: 0,
    };
    for seat in 0..setup.stacks.len() {
        let hero = SeatIndex(seat as u8);
        let (baseline, _) = play_rotation(&setup, hero, config.opponent, |_, _| None)?;

        let open_override = |bb: f64| {
            move |view: &TableState, current: Recommendation| {
                if view.street() != Street::Preflop
                    || !matches!(current, Recommendation::RaiseTo { .. })
                    || !matches!(classify(view).spot, PreflopSpot::Unopened)
                {
                    return None;
                }
                capped(
                    view,
                    Chips::from_big_blinds(BigBlinds(bb), view.big_blind()),
                )
            }
        };
        let (r2, c2) = play_rotation(&setup, hero, config.opponent, open_override(2.0))?;
        if c2 {
            diff.open_2bb += r2 - baseline;
        }
        let (r3, c3) = play_rotation(&setup, hero, config.opponent, open_override(3.0))?;
        if c3 {
            diff.open_3bb += r3 - baseline;
        }

        let three_bet_override = |factor: f64| {
            move |view: &TableState, current: Recommendation| {
                if view.street() != Street::Preflop
                    || !matches!(
                        current,
                        Recommendation::RaiseTo { .. } | Recommendation::AllIn { .. }
                    )
                    || !matches!(
                        classify(view).spot,
                        PreflopSpot::FacingOpen {
                            callers: 0,
                            hero_limped: false,
                            ..
                        }
                    )
                {
                    return None;
                }
                let target = Chips((view.current_bet().as_f64() * factor).round() as u64);
                capped(view, target)
            }
        };
        let (tb3, ctb3) = play_rotation(&setup, hero, config.opponent, three_bet_override(3.0))?;
        if ctb3 {
            diff.three_bet_3x += tb3 - baseline;
        }
        let (tb35, ctb35) = play_rotation(&setup, hero, config.opponent, three_bet_override(3.5))?;
        if ctb35 {
            diff.three_bet_3_5x += tb35 - baseline;
        }
    }
    Ok(diff)
}

fn report_hu(label: &str, values: impl Iterator<Item = i64>) {
    let samples: Vec<_> = values.map(|chips| chips as f64).collect();
    let estimate = Estimate::of(&samples)
        .scaled(100.0 / (TableFormat::HeadsUp.seat_count() as f64 * BLINDS.big.as_f64()));
    if let Some(margin) = estimate.margin_95 {
        println!("{label:<20} {:+.3} ± {margin:.3} bb/100", estimate.mean);
    }
}

fn compare_deck_verify(config: &MatchConfig, index: u32) -> Result<DeckDiff, SimError> {
    let setup = config.hand_setup(index);
    let mut diff = DeckDiff {
        open_2bb: 0,
        open_3bb: 0,
        three_bet_3x: 0,
        three_bet_3_5x: 0,
    };
    let btn = setup.button;
    let bb = SeatIndex(1 - btn.0);

    let (btn_base, _) = play_rotation(&setup, btn, config.opponent, |_, _| None)?;
    let (r2, c2) = play_rotation(&setup, btn, config.opponent, |view, current| {
        if view.street() != Street::Preflop
            || !matches!(current, Recommendation::RaiseTo { .. })
            || !matches!(classify(view).spot, PreflopSpot::Unopened)
        {
            return None;
        }
        capped(
            view,
            Chips::from_big_blinds(BigBlinds(2.0), view.big_blind()),
        )
    })?;
    if c2 {
        diff.open_2bb = r2 - btn_base;
    }

    let mut bb_three_bet = false;
    let (bb_base, _) = play_rotation(&setup, bb, config.opponent, |view, current| {
        if view.street() == Street::Preflop
            && view.hero_position() == Position::BigBlind
            && matches!(current, Recommendation::RaiseTo { .. })
            && matches!(
                classify(view).spot,
                PreflopSpot::FacingOpen {
                    callers: 0,
                    hero_limped: false,
                    ..
                }
            )
        {
            bb_three_bet = true;
        }
        None
    })?;
    if bb_three_bet {
        let (tb3, ctb3) = play_rotation(&setup, bb, config.opponent, |view, current| {
            if view.street() != Street::Preflop
                || !matches!(current, Recommendation::RaiseTo { .. })
                || !matches!(
                    classify(view).spot,
                    PreflopSpot::FacingOpen {
                        callers: 0,
                        hero_limped: false,
                        ..
                    }
                )
            {
                return None;
            }
            let target = Chips((view.current_bet().as_f64() * 3.0).round() as u64);
            capped(view, target)
        })?;
        if ctb3 {
            diff.three_bet_3x = tb3 - bb_base;
        }
    }
    Ok(diff)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let verify = args.iter().any(|arg| arg == "--verify");
    let positional: Vec<_> = args.into_iter().filter(|arg| arg != "--verify").collect();
    let [depth, seed, deals, opponent] = positional.as_slice() else {
        return Err("Supply stack depth in BB, seed, deals and opponent (regular or nit).".into());
    };
    let mut config = replay::replay_config(seed, deals, opponent)?;
    config.starting_stacks = StartingStacks::parse(TableFormat::HeadsUp, depth)?;
    let results = (0..config.deals)
        .into_par_iter()
        .map(|index| {
            if verify {
                compare_deck_verify(&config, index)
            } else {
                compare_deck(&config, index)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    println!(
        "HU {} against {}, seed {}, {} deals",
        config.starting_stacks, config.opponent, config.seed, config.deals
    );
    report_hu("Open 2.0 BB", results.iter().map(|d| d.open_2bb));
    if !verify {
        report_hu("Open 3.0 BB", results.iter().map(|d| d.open_3bb));
    }
    report_hu("3-bet 3.0x", results.iter().map(|d| d.three_bet_3x));
    if !verify {
        report_hu("3-bet 3.5x", results.iter().map(|d| d.three_bet_3_5x));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_up_verify_replay_runs_cleanly_at_shallow_and_medium_depths() {
        for (depth, bot) in [("20", "regular"), ("34", "nit")] {
            let mut config = replay::replay_config("172", "32", bot).unwrap();
            config.starting_stacks = StartingStacks::parse(TableFormat::HeadsUp, depth).unwrap();
            let results: Vec<_> = (0..config.deals)
                .map(|index| compare_deck_verify(&config, index).unwrap())
                .collect();
            assert_eq!(results.len(), 32);
        }
    }
}
