#[allow(dead_code)]
#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::{AdviceError, Recommendation};
use poker_agent::math::legal_actions;
use poker_agent::preflop::charts::{ChartAction, OpenerGroup, Seating};
use poker_agent::preflop::sizing::three_bet_at_depth;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::preflop::Charts;
use poker_agent::range::combo::ACE;
use poker_agent::range::HandClass;
use poker_agent::table::{Position, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Shove,
    Raise,
}

#[derive(Clone, Copy)]
struct ThreeBetBluff {
    hero: Position,
    opener: Position,
    seating: Seating,
    size: Size,
    current: Recommendation,
    three_bet: Recommendation,
    call: Recommendation,
}

fn wheel_ace_suited(hand: HandClass) -> bool {
    matches!(
        hand,
        HandClass::Suited {
            high: ACE,
            low: 2..=5
        }
    )
}

fn chart_three_bet(
    view: &TableState,
    action: Recommendation,
    charts: &Charts,
) -> Result<Recommendation, SimError> {
    if !matches!(action, Recommendation::Call { .. }) || view.street() != Street::Preflop {
        return Ok(action);
    }
    let PreflopSpot::FacingOpen {
        opener,
        callers: 0,
        hero_limped: false,
    } = classify(view).spot
    else {
        return Ok(action);
    };
    let hero = view.hero_position();
    let chart = charts
        .versus_open(hero, opener)
        .map_err(AdviceError::from)?;
    let Some(hand) = HandClass::of(view.hero_cards()) else {
        return Ok(action);
    };
    if chart.action_for(hand) != ChartAction::Raise {
        return Ok(action);
    }
    let Some(bounds) = legal_actions(view, view.hero()).and_then(|legal| legal.raise) else {
        return Ok(action);
    };
    let effective = view
        .effective_stack(view.hero())
        .in_big_blinds(view.big_blind());
    let target = three_bet_at_depth(view, effective, Seating::of(hero, opener), 0)
        .clamp(bounds.min_to, bounds.max_to);
    Ok(replay::capped_raise(target, bounds.max_to))
}

fn spot_for(
    view: &TableState,
    current: Recommendation,
    three_bet: Recommendation,
    hand: HandClass,
    charts: &Charts,
) -> Option<ThreeBetBluff> {
    if view.street() != Street::Preflop {
        return None;
    }
    let PreflopSpot::FacingOpen {
        opener,
        callers: 0,
        hero_limped: false,
    } = classify(view).spot
    else {
        return None;
    };
    let hero = view.hero_position();
    let chart = charts.versus_open(hero, opener).ok()?;
    if chart.action_for(hand) != ChartAction::Raise {
        return None;
    }
    let legal = legal_actions(view, view.hero())?;
    legal.raise?;
    let size = match three_bet {
        Recommendation::AllIn { .. } => Size::Shove,
        Recommendation::RaiseTo { .. } => Size::Raise,
        _ => return None,
    };
    Some(ThreeBetBluff {
        hero,
        opener,
        seating: Seating::of(hero, opener),
        size,
        current,
        three_bet,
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
    charts: &'a Charts,
}

impl Rotation<'_> {
    fn play(
        &self,
        choose: impl Fn(ThreeBetBluff) -> Recommendation,
    ) -> Result<(i64, Option<ThreeBetBluff>), SimError> {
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
            let three_bet = chart_three_bet(view, current, self.charts)?;
            if let Some(spot) = spot_for(view, current, three_bet, self.hand, self.charts) {
                selected = Some(spot);
                return Ok(choose(spot));
            }
            Ok(current)
        })?;
        Ok((outcome.net[self.hero.index()], selected))
    }
}

struct Change {
    spot: ThreeBetBluff,
    fold: i64,
    call: i64,
}

fn compare(
    config: &MatchConfig,
    index: u32,
    early_blinds_only: bool,
) -> Result<Vec<Change>, SimError> {
    let charts = Charts::embedded().expect("embedded preflop charts must parse");
    let setup = config.hand_setup(index);
    let mut changes = Vec::new();
    for (seat, cards) in setup.deal.hole_cards.iter().enumerate() {
        let Some(hand) = HandClass::of(*cards).filter(|hand| {
            if early_blinds_only {
                matches!(
                    *hand,
                    HandClass::Suited {
                        high: ACE,
                        low: 4 | 5
                    }
                )
            } else {
                wheel_ace_suited(*hand)
            }
        }) else {
            continue;
        };
        if early_blinds_only {
            let offset = (seat + setup.stacks.len() - setup.button.index()) % setup.stacks.len();
            if offset != 1 && offset != 2 {
                continue;
            }
        }
        let rotation = Rotation {
            setup: &setup,
            hero: SeatIndex(seat as u8),
            opponent: config.opponent,
            hand,
            charts,
        };
        let (baseline, selected) = rotation.play(|spot| spot.three_bet)?;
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

fn report(label: &str, results: &[Vec<Change>], filter: impl Fn(ThreeBetBluff) -> bool) {
    let count = results
        .iter()
        .flatten()
        .filter(|change| filter(change.spot))
        .count();
    if count == 0 {
        return;
    }
    println!("{label} ({count} bluffs)");
    let filter = &filter;
    let difference = |value: fn(&Change) -> i64| {
        results.iter().map(move |deck| {
            deck.iter()
                .filter(|change| filter(change.spot))
                .map(value)
                .sum()
        })
    };
    replay::report("  Fold vs 3-bet", difference(|change| change.fold));
    replay::report("  Call vs 3-bet", difference(|change| change.call));
    replay::report(
        "  Call vs fold",
        difference(|change| change.call - change.fold),
    );
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let early_blinds_only = args.iter().any(|arg| arg == "--early-blinds");
    let positional: Vec<_> = args
        .into_iter()
        .filter(|arg| arg != "--early-blinds")
        .collect();
    let config = replay::settings(&positional)?;
    let results = replay::run(&config, |cfg, index| compare(cfg, index, early_blinds_only))?;
    let early = |spot: ThreeBetBluff| OpenerGroup::of(spot.opener) == OpenerGroup::Early;
    if early_blinds_only {
        report("Advisor calls", &results, |spot| {
            matches!(spot.current, Recommendation::Call { .. })
        });
        report("vs Early Blinds Shove", &results, |spot| {
            early(spot)
                && matches!(spot.hero, Position::SmallBlind | Position::BigBlind)
                && spot.size == Size::Shove
        });
        report("vs Early SB Shove", &results, |spot| {
            early(spot) && spot.hero == Position::SmallBlind && spot.size == Size::Shove
        });
        report("vs Early BB Shove", &results, |spot| {
            early(spot) && spot.hero == Position::BigBlind && spot.size == Size::Shove
        });
        report("vs Early BB Raise", &results, |spot| {
            early(spot) && spot.hero == Position::BigBlind && spot.size == Size::Raise
        });
        return Ok(());
    }
    report("All", &results, |_| true);
    report("Shove", &results, |spot| spot.size == Size::Shove);
    report("Raise", &results, |spot| spot.size == Size::Raise);
    report("vs Early (UTG/HJ)", &results, early);
    report("vs Late (CO/BTN/SB)", &results, |spot| !early(spot));
    report("vs Early IP", &results, |spot| {
        early(spot) && spot.seating == Seating::InPosition
    });
    report("vs Early SB", &results, |spot| {
        early(spot) && spot.hero == Position::SmallBlind
    });
    report("vs Early BB", &results, |spot| {
        early(spot) && spot.hero == Position::BigBlind
    });
    report("vs Late IP", &results, |spot| {
        !early(spot) && spot.seating == Seating::InPosition
    });
    report("vs Late SB", &results, |spot| {
        !early(spot) && spot.hero == Position::SmallBlind
    });
    report("vs Late BB", &results, |spot| {
        !early(spot) && spot.hero == Position::BigBlind
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_advisor_delta(config: &MatchConfig, index: u32) -> i64 {
        let charts = Charts::embedded().expect("embedded preflop charts must parse");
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
                        chart_three_bet(view, current, charts)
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
    fn advisor_call_comparison_matches_full_six_seat_replays() {
        for (depth, bot) in [("20", "regular"), ("29", "nit")] {
            let config = replay::settings(&[depth, "131", "5000", bot].map(String::from)).unwrap();
            let mut checked_called = 0;
            for index in 0..config.deals {
                let changes = compare(&config, index, true).unwrap();
                let called: Vec<_> = changes
                    .iter()
                    .filter(|change| matches!(change.spot.current, Recommendation::Call { .. }))
                    .collect();
                if !called.is_empty() {
                    let replay_delta: i64 = called.iter().map(|change| change.call).sum();
                    assert_eq!(
                        replay_delta,
                        full_advisor_delta(&config, index),
                        "{depth} {bot} deck {index}"
                    );
                    checked_called += 1;
                    if checked_called == 3 {
                        break;
                    }
                }
            }
            assert_eq!(checked_called, 3, "{depth} {bot} called fixtures");
        }
    }
}
