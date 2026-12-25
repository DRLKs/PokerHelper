#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::Recommendation;
use poker_agent::math::legal_actions;
use poker_agent::preflop::charts::{OpenerGroup, Seating};
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::range::combo::ACE;
use poker_agent::range::HandClass;
use poker_agent::table::{PlayerAction, Position, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Shove,
    Minimum,
}

#[derive(Clone, Copy)]
struct Bluff {
    opener: Position,
    seating: Seating,
    size: Size,
    hand: HandClass,
    current: Recommendation,
    four_bet: Recommendation,
    call: Recommendation,
}

fn suited_ace(hand: HandClass) -> bool {
    matches!(
        hand,
        HandClass::Suited {
            high: ACE,
            low: 3..=5
        }
    )
}

fn bluff(
    view: &TableState,
    current: Recommendation,
    four_bet: Recommendation,
    hand: HandClass,
) -> Option<Bluff> {
    if view.street() != Street::Preflop {
        return None;
    }
    let PreflopSpot::FacingThreeBet {
        opener,
        three_bettor,
        hero_is_opener: true,
    } = classify(view).spot
    else {
        return None;
    };
    if view
        .actions_on(Street::Preflop)
        .any(|record| matches!(record.action, PlayerAction::Call { .. }))
    {
        return None;
    }
    let legal = legal_actions(view, view.hero())?;
    legal.raise?;
    let size = match four_bet {
        Recommendation::AllIn { .. } => Size::Shove,
        Recommendation::RaiseTo { .. } => Size::Minimum,
        _ => return None,
    };
    Some(Bluff {
        opener,
        seating: Seating::of(opener, three_bettor),
        size,
        hand,
        current,
        four_bet,
        call: Recommendation::Call {
            amount: legal.to_call,
        },
    })
}

struct Rotation<'a> {
    setup: &'a HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    hand: HandClass,
}

impl Rotation<'_> {
    fn play(
        &self,
        choose: impl Fn(Bluff) -> Recommendation,
    ) -> Result<(i64, Option<Bluff>), SimError> {
        let mut selected = None;
        let outcome = play_hand(self.setup, &mut |seat, view| {
            if selected.is_none() && view.street() != Street::Preflop {
                return Ok(Recommendation::Check);
            }
            if seat != self.hero {
                return if self.opponent == BotKind::Nit {
                    Nit.decide(view)
                } else {
                    Regular.decide(view)
                };
            }
            let current = Engine.decide(view)?;
            let chart = replay::chart_four_bet(view, current)?;
            if let Some(spot) = bluff(view, current, chart, self.hand) {
                selected = Some(spot);
                return Ok(choose(spot));
            }
            Ok(current)
        })?;
        Ok((outcome.net[self.hero.index()], selected))
    }
}

struct Change {
    spot: Bluff,
    fold: i64,
    call: i64,
}

fn compare(config: &MatchConfig, index: u32) -> Result<Vec<Change>, SimError> {
    let setup = config.hand_setup(index);
    let mut changes = Vec::new();
    for (seat, cards) in setup.deal.hole_cards.iter().enumerate() {
        let Some(hand) = HandClass::of(*cards).filter(|hand| suited_ace(*hand)) else {
            continue;
        };
        let rotation = Rotation {
            setup: &setup,
            hero: SeatIndex(seat as u8),
            opponent: config.opponent,
            hand,
        };
        let (baseline, selected) = rotation.play(|spot| spot.four_bet)?;
        let Some(spot) = selected else { continue };
        let fold = rotation.play(|_| Recommendation::Fold)?.0;
        let call = rotation.play(|spot| spot.call)?.0;
        changes.push(Change {
            spot,
            fold: fold - baseline,
            call: call - baseline,
        });
    }
    Ok(changes)
}

fn report(label: &str, results: &[Vec<Change>], filter: impl Fn(Bluff) -> bool) {
    let count = results
        .iter()
        .flatten()
        .filter(|change| filter(change.spot))
        .count();
    println!("{label} {count} bluffs");
    if count == 0 {
        return;
    }
    let filter = &filter;
    let difference = |value: fn(&Change) -> i64| {
        results.iter().map(move |deck| {
            deck.iter()
                .filter(|change| filter(change.spot))
                .map(value)
                .sum()
        })
    };
    replay::report("Fold", difference(|change| change.fold));
    replay::report("Call", difference(|change| change.call));
    replay::report(
        "Call vs fold",
        difference(|change| change.call - change.fold),
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let config = replay::settings(&std::env::args().skip(1).collect::<Vec<_>>())?;
    let results = replay::run(&config, compare)?;
    report("Advisor folds", &results, |spot| {
        spot.current == Recommendation::Fold
    });
    let early = |spot: Bluff| OpenerGroup::of(spot.opener) == OpenerGroup::Early;
    report("Early", &results, early);
    report("Late", &results, |spot| !early(spot));
    for position in [Position::UnderTheGun, Position::Hijack] {
        for low in [4, 5] {
            let hand = HandClass::Suited { high: ACE, low };
            report(
                &format!("{} {hand}", position.short_name()),
                &results,
                |spot| spot.opener == position && spot.hand == hand,
            );
        }
    }
    report("Early IP", &results, |spot| {
        early(spot) && spot.seating == Seating::InPosition
    });
    report("Early OOP", &results, |spot| {
        early(spot) && spot.seating == Seating::OutOfPosition
    });
    report("Early minimum", &results, |spot| {
        early(spot) && spot.size == Size::Minimum
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_advisor_delta(config: &MatchConfig, index: u32) -> i64 {
        let setup = config.hand_setup(index);
        let mut difference = 0;
        for seat in 0..setup.stacks.len() {
            let hero = SeatIndex(seat as u8);
            let play = |use_chart: bool| {
                let outcome = play_hand(&setup, &mut |player, view| {
                    if player != hero {
                        return if config.opponent == BotKind::Nit {
                            Nit.decide(view)
                        } else {
                            Regular.decide(view)
                        };
                    }
                    let current = Engine.decide(view)?;
                    if use_chart {
                        replay::chart_four_bet(view, current)
                    } else {
                        Ok(current)
                    }
                })
                .unwrap();
                outcome.net[seat]
            };
            difference += play(false) - play(true);
        }
        difference
    }

    #[test]
    fn advisor_fold_comparison_matches_full_six_seat_replays() {
        for (depth, bot, index, advisor_folds, size) in [
            ("38", "regular", 107, 0, Size::Minimum),
            ("38", "regular", 1623, 1, Size::Minimum),
            ("29", "nit", 602, 0, Size::Shove),
            ("29", "nit", 1623, 1, Size::Shove),
            ("20", "regular", 1623, 1, Size::Shove),
            ("20", "regular", 4785, 0, Size::Shove),
        ] {
            let config = replay::settings(&[depth, "115", "5000", bot].map(String::from)).unwrap();
            let changes = compare(&config, index).unwrap();
            assert_eq!(changes.len(), 1, "{depth} {bot} deck {index}");
            assert!(changes[0].spot.size == size, "{depth} {bot} deck {index}");
            let folded: Vec<_> = changes
                .iter()
                .filter(|change| change.spot.current == Recommendation::Fold)
                .collect();
            assert_eq!(folded.len(), advisor_folds, "{depth} {bot} deck {index}");
            let replay_delta: i64 = folded.iter().map(|change| change.fold).sum();
            assert_eq!(
                replay_delta,
                full_advisor_delta(&config, index),
                "{depth} {bot} deck {index}"
            );
        }
    }
}
