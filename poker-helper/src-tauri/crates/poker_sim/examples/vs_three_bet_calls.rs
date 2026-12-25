#[allow(dead_code)]
#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::{AdviceError, Recommendation};
use poker_agent::math::legal_actions;
use poker_agent::preflop::charts::{ChartAction, OpenerGroup, Seating};
use poker_agent::preflop::sizing::{four_bet_to, use_minimum_four_bet};
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::preflop::Charts;
use poker_agent::range::combo::ACE;
use poker_agent::range::HandClass;
use poker_agent::table::{PlayerAction, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bucket {
    Jacks,
    Tens,
    MediumPairs,
    SmallPairs,
    AceQueen,
    SuitedAces,
    OffsuitBroadways,
    SuitedBroadways,
    SuitedConnectors,
}

impl Bucket {
    const ALL: [Bucket; 9] = [
        Bucket::Jacks,
        Bucket::Tens,
        Bucket::MediumPairs,
        Bucket::SmallPairs,
        Bucket::AceQueen,
        Bucket::SuitedAces,
        Bucket::OffsuitBroadways,
        Bucket::SuitedBroadways,
        Bucket::SuitedConnectors,
    ];

    fn of(hand: HandClass) -> Option<Bucket> {
        match hand {
            HandClass::Pair { rank: 11 } => Some(Bucket::Jacks),
            HandClass::Pair { rank: 10 } => Some(Bucket::Tens),
            HandClass::Pair { rank: 7..=9 } => Some(Bucket::MediumPairs),
            HandClass::Pair { rank: 5..=6 } => Some(Bucket::SmallPairs),
            HandClass::Suited { high: ACE, low: 12 }
            | HandClass::Offsuit { high: ACE, low: 12 } => Some(Bucket::AceQueen),
            HandClass::Suited {
                high: ACE,
                low: 8..=11,
            } => Some(Bucket::SuitedAces),
            HandClass::Offsuit { high: ACE, low: 11 }
            | HandClass::Offsuit { high: 13, low: 12 } => Some(Bucket::OffsuitBroadways),
            HandClass::Suited {
                high: 11..=13,
                low: 10..=12,
            } => Some(Bucket::SuitedBroadways),
            HandClass::Suited {
                high: 7..=10,
                low: 6..=9,
            } => Some(Bucket::SuitedConnectors),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Bucket::Jacks => "JJ",
            Bucket::Tens => "TT",
            Bucket::MediumPairs => "99-77",
            Bucket::SmallPairs => "66-55",
            Bucket::AceQueen => "AQ",
            Bucket::SuitedAces => "AJs-A8s",
            Bucket::OffsuitBroadways => "AJo/KQo",
            Bucket::SuitedBroadways => "KQs-JTs",
            Bucket::SuitedConnectors => "T9s-76s",
        }
    }
}

#[derive(Clone, Copy)]
struct CallSpot {
    opener_group: OpenerGroup,
    seating: Seating,
    hand: HandClass,
    bucket: Bucket,
    current: Recommendation,
    call: Recommendation,
    four_bet: Recommendation,
}

fn chart_three_bet_call(
    view: &TableState,
    action: Recommendation,
    charts: &Charts,
) -> Result<Recommendation, SimError> {
    if action != Recommendation::Fold
        || view.street() != Street::Preflop
        || view.hero_seat().committed_this_street <= view.big_blind()
    {
        return Ok(action);
    }
    let PreflopSpot::FacingThreeBet {
        opener,
        three_bettor,
        hero_is_opener: true,
    } = classify(view).spot
    else {
        return Ok(action);
    };
    let Some(legal) = legal_actions(view, view.hero()) else {
        return Ok(action);
    };
    if legal.raise.is_none() {
        return Ok(action);
    }
    let chart = charts
        .versus_three_bet(OpenerGroup::of(opener), Seating::of(opener, three_bettor))
        .map_err(AdviceError::from)?;
    if HandClass::of(view.hero_cards())
        .is_some_and(|hand| chart.action_for(hand) == ChartAction::Call)
    {
        return Ok(Recommendation::Call {
            amount: legal.to_call,
        });
    }
    Ok(action)
}

fn call_spot(
    view: &TableState,
    current: Recommendation,
    chart_action: Recommendation,
    hand: HandClass,
    charts: &Charts,
) -> Option<CallSpot> {
    if view.street() != Street::Preflop || !matches!(chart_action, Recommendation::Call { .. }) {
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
    let bounds = legal.raise?;
    let opener_group = OpenerGroup::of(opener);
    let seating = Seating::of(opener, three_bettor);
    let chart = charts.versus_three_bet(opener_group, seating).ok()?;
    if chart.action_for(hand) != ChartAction::Call {
        return None;
    }
    let bucket = Bucket::of(hand)?;
    let target = if use_minimum_four_bet(view) {
        bounds.min_to
    } else {
        four_bet_to(view.current_bet()).clamp(bounds.min_to, bounds.max_to)
    };
    Some(CallSpot {
        opener_group,
        seating,
        hand,
        bucket,
        current,
        call: chart_action,
        four_bet: replay::capped_raise(target, bounds.max_to),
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
        choose: impl Fn(CallSpot) -> Recommendation,
    ) -> Result<(i64, Option<CallSpot>), SimError> {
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
            let chart_action = chart_three_bet_call(view, current, self.charts)?;
            if let Some(spot) = call_spot(view, current, chart_action, self.hand, self.charts) {
                selected = Some(spot);
                return Ok(choose(spot));
            }
            Ok(current)
        })?;
        Ok((outcome.net[self.hero.index()], selected))
    }
}

struct Change {
    spot: CallSpot,
    fold: i64,
    four_bet: i64,
}

fn compare(config: &MatchConfig, index: u32, early_ip_only: bool) -> Result<Vec<Change>, SimError> {
    let charts = Charts::embedded().expect("embedded preflop charts must parse");
    let setup = config.hand_setup(index);
    let mut changes = Vec::new();
    for (seat, cards) in setup.deal.hole_cards.iter().enumerate() {
        let Some(hand) = HandClass::of(*cards).filter(|hand| {
            if early_ip_only {
                is_early_ip_candidate(*hand)
            } else {
                Bucket::of(*hand).is_some()
            }
        }) else {
            continue;
        };
        let rotation = Rotation {
            setup: &setup,
            hero: SeatIndex(seat as u8),
            opponent: config.opponent,
            hand,
            charts,
        };
        let (baseline, selected) = rotation.play(|spot| spot.call)?;
        let Some(spot) = selected else { continue };
        let fold = rotation.play(|_| Recommendation::Fold)?.0;
        let four_bet = rotation.play(|spot| spot.four_bet)?.0;
        changes.push(Change {
            spot,
            fold: fold - baseline,
            four_bet: four_bet - baseline,
        });
    }
    Ok(changes)
}

fn report(label: &str, results: &[Vec<Change>], filter: impl Fn(CallSpot) -> bool) {
    let count = results
        .iter()
        .flatten()
        .filter(|change| filter(change.spot))
        .count();
    if count == 0 {
        return;
    }
    println!("{label} ({count} calls)");
    let filter = &filter;
    let difference = |value: fn(&Change) -> i64| {
        results.iter().map(move |deck| {
            deck.iter()
                .filter(|change| filter(change.spot))
                .map(value)
                .sum()
        })
    };
    replay::report("  Fold vs call", difference(|change| change.fold));
    replay::report("  4-bet vs call", difference(|change| change.four_bet));
}

fn is_early_ip_candidate(hand: HandClass) -> bool {
    matches!(
        hand,
        HandClass::Suited {
            high: 13,
            low: 11 | 12
        } | HandClass::Suited { high: 12, low: 11 }
            | HandClass::Suited { high: 11, low: 10 }
            | HandClass::Suited { high: 10, low: 9 }
            | HandClass::Suited {
                high: ACE,
                low: 10..=12,
            }
            | HandClass::Offsuit { high: ACE, low: 12 }
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let early_ip_only = args.iter().any(|arg| arg == "--early-ip");
    let positional: Vec<_> = args.into_iter().filter(|arg| arg != "--early-ip").collect();
    let config = replay::settings(&positional)?;
    let results = replay::run(&config, |cfg, index| compare(cfg, index, early_ip_only))?;
    if early_ip_only {
        let early_ip = |spot: CallSpot| {
            spot.opener_group == OpenerGroup::Early && spot.seating == Seating::InPosition
        };
        let weak_suited_broadways = |hand: HandClass| {
            matches!(
                hand,
                HandClass::Suited { high: 13, low: 11 }
                    | HandClass::Suited { high: 12, low: 11 }
                    | HandClass::Suited { high: 11, low: 10 }
                    | HandClass::Suited { high: 10, low: 9 }
            )
        };
        let weak_suited_all = |hand: HandClass| {
            weak_suited_broadways(hand)
                || matches!(
                    hand,
                    HandClass::Suited {
                        high: ACE,
                        low: 10 | 11
                    }
                )
        };
        let suited_and_kqs = |hand: HandClass| {
            weak_suited_all(hand) || matches!(hand, HandClass::Suited { high: 13, low: 12 })
        };
        let all_non_pair_except_aqs = |hand: HandClass| {
            suited_and_kqs(hand) || matches!(hand, HandClass::Offsuit { high: ACE, low: 12 })
        };
        report("Advisor folds", &results, |spot| {
            spot.current == Recommendation::Fold
        });
        report("Group A (KJs-T9s)", &results, |spot| {
            early_ip(spot) && weak_suited_broadways(spot.hand)
        });
        report("Group B (AJs,ATs,KJs-T9s)", &results, |spot| {
            early_ip(spot) && weak_suited_all(spot.hand)
        });
        report("Group B+KQs", &results, |spot| {
            early_ip(spot) && suited_and_kqs(spot.hand)
        });
        report("Group C (all non-pair exc AQs)", &results, |spot| {
            early_ip(spot) && all_non_pair_except_aqs(spot.hand)
        });
        return Ok(());
    }
    report("All calls", &results, |_| true);
    for bucket in Bucket::ALL {
        report(bucket.label(), &results, |spot| spot.bucket == bucket);
    }
    for (label, group, seating) in [
        ("Early IP", OpenerGroup::Early, Seating::InPosition),
        ("Early OOP", OpenerGroup::Early, Seating::OutOfPosition),
        ("Late IP", OpenerGroup::Late, Seating::InPosition),
        ("Late OOP", OpenerGroup::Late, Seating::OutOfPosition),
    ] {
        report(label, &results, |spot| {
            spot.opener_group == group && spot.seating == seating
        });
        for bucket in Bucket::ALL {
            report(&format!("{label} {}", bucket.label()), &results, |spot| {
                spot.opener_group == group && spot.seating == seating && spot.bucket == bucket
            });
        }
    }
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
                        chart_three_bet_call(view, current, charts)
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
        for (depth, bot) in [("29", "regular"), ("20", "nit")] {
            let config = replay::settings(&[depth, "122", "5000", bot].map(String::from)).unwrap();
            let mut checked_folded = 0;
            let mut checked_called = 0;
            for index in 0..config.deals {
                let changes = compare(&config, index, true).unwrap();
                if changes.is_empty() {
                    continue;
                }
                let folded: Vec<_> = changes
                    .iter()
                    .filter(|change| change.spot.current == Recommendation::Fold)
                    .collect();
                if !folded.is_empty() && checked_folded < 2 {
                    let replay_delta: i64 = folded.iter().map(|change| change.fold).sum();
                    assert_eq!(
                        replay_delta,
                        full_advisor_delta(&config, index),
                        "{depth} {bot} deck {index}"
                    );
                    checked_folded += 1;
                } else if folded.is_empty() && checked_called < 2 {
                    assert_eq!(
                        full_advisor_delta(&config, index),
                        0,
                        "{depth} {bot} deck {index}"
                    );
                    checked_called += 1;
                }
                if checked_folded == 2 && checked_called == 2 {
                    break;
                }
            }
            assert_eq!(checked_folded, 2, "{depth} {bot} folded fixtures");
            assert_eq!(checked_called, 2, "{depth} {bot} called fixtures");
        }
    }
}
