#[allow(dead_code)]
#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::Recommendation;
use poker_agent::math::legal_actions;
use poker_agent::table::{Chips, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

#[derive(Clone, Copy)]
struct ShoveSpot {
    street: Street,
    facing_bet: bool,
    all_in: Recommendation,
    smaller: Recommendation,
    passive: Recommendation,
}

fn spot_for(view: &TableState, current: Recommendation) -> Option<ShoveSpot> {
    let street = view.street();
    if street == Street::Preflop || !matches!(current, Recommendation::AllIn { .. }) {
        return None;
    }
    let legal = legal_actions(view, view.hero())?;
    let bounds = legal.raise?;
    let facing_bet = view.current_bet() > Chips::ZERO;
    let target = if facing_bet {
        Chips(view.current_bet().0 * 3)
    } else {
        Chips((view.total_pot().as_f64() * 0.5).round() as u64)
    };
    let clamped = target.clamp(bounds.min_to, bounds.max_to);
    if clamped >= bounds.max_to {
        return None;
    }
    let smaller = if facing_bet {
        Recommendation::RaiseTo { total: clamped }
    } else {
        Recommendation::BetTo { total: clamped }
    };
    let passive = if facing_bet {
        Recommendation::Call {
            amount: legal.to_call,
        }
    } else {
        Recommendation::Check
    };
    Some(ShoveSpot {
        street,
        facing_bet,
        all_in: current,
        smaller,
        passive,
    })
}

struct Rotation<'a> {
    setup: &'a HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
}

impl Rotation<'_> {
    fn play(
        &self,
        choose: impl Fn(ShoveSpot) -> Recommendation,
    ) -> Result<(i64, Option<ShoveSpot>), SimError> {
        let mut selected = None;
        let outcome = play_hand(self.setup, &mut |seat, view| {
            if seat != self.hero {
                return if self.opponent == BotKind::Nit {
                    Nit.decide(view)
                } else {
                    Regular.decide(view)
                };
            }
            let current = Engine.decide(view)?;
            if selected.is_none() {
                if let Some(spot) = spot_for(view, current) {
                    selected = Some(spot);
                    return Ok(choose(spot));
                }
            }
            Ok(current)
        })?;
        Ok((outcome.net[self.hero.index()], selected))
    }
}

struct Change {
    spot: ShoveSpot,
    smaller: i64,
    passive: i64,
}

fn compare(config: &MatchConfig, index: u32) -> Result<Vec<Change>, SimError> {
    let setup = config.hand_setup(index);
    let mut changes = Vec::new();
    for seat in 0..setup.stacks.len() {
        let rotation = Rotation {
            setup: &setup,
            hero: SeatIndex(seat as u8),
            opponent: config.opponent,
        };
        let (baseline, selected) = rotation.play(|spot| spot.all_in)?;
        let Some(spot) = selected else { continue };
        let smaller = rotation.play(|spot| spot.smaller)?.0;
        let passive = rotation.play(|spot| spot.passive)?.0;
        changes.push(Change {
            spot,
            smaller: smaller - baseline,
            passive: passive - baseline,
        });
    }
    Ok(changes)
}

fn report(label: &str, results: &[Vec<Change>], filter: impl Fn(ShoveSpot) -> bool) {
    let count = results
        .iter()
        .flatten()
        .filter(|change| filter(change.spot))
        .count();
    if count == 0 {
        return;
    }
    println!("{label} ({count} shoves)");
    let filter = &filter;
    let difference = |value: fn(&Change) -> i64| {
        results.iter().map(move |deck| {
            deck.iter()
                .filter(|change| filter(change.spot))
                .map(value)
                .sum()
        })
    };
    replay::report("  Smaller vs shove", difference(|change| change.smaller));
    replay::report("  Passive vs shove", difference(|change| change.passive));
}

fn main() -> Result<(), Box<dyn Error>> {
    let config = replay::settings(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let results = replay::run(&config, compare)?;
    report("All postflop", &results, |_| true);
    for (name, street) in [
        ("Flop", Street::Flop),
        ("Turn", Street::Turn),
        ("River", Street::River),
    ] {
        report(&format!("{name} bet"), &results, |spot| {
            spot.street == street && !spot.facing_bet
        });
        report(&format!("{name} raise"), &results, |spot| {
            spot.street == street && spot.facing_bet
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postflop_shove_replay_finds_and_compares_shoves() {
        let config = replay::settings(&["29", "151", "200", "regular"].map(String::from)).unwrap();
        let mut found = 0;
        for index in 0..config.deals {
            let changes = compare(&config, index).unwrap();
            for change in changes {
                assert!(matches!(change.spot.all_in, Recommendation::AllIn { .. }));
                found += 1;
            }
            if found >= 2 {
                break;
            }
        }
        assert!(found >= 2, "expected postflop shove fixtures");
    }
}
