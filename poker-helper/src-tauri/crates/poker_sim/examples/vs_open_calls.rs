#[allow(dead_code)]
#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::Recommendation;
use poker_agent::math::legal_actions;
use poker_agent::preflop::charts::{ChartAction, OpenerGroup, Seating};
use poker_agent::preflop::sizing::three_bet_at_depth;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::preflop::Charts;
use poker_agent::range::HandClass;
use poker_agent::table::{Position, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bucket {
    Pairs22To44,
    Pairs55To66,
    SuitedConnectors54To87,
    SuitedConnectors98ToT9,
    SuitedGappers,
}

impl Bucket {
    const ALL: [Bucket; 5] = [
        Bucket::Pairs22To44,
        Bucket::Pairs55To66,
        Bucket::SuitedConnectors54To87,
        Bucket::SuitedConnectors98ToT9,
        Bucket::SuitedGappers,
    ];

    fn of(hand: HandClass) -> Option<Bucket> {
        match hand {
            HandClass::Pair { rank: 2..=4 } => Some(Bucket::Pairs22To44),
            HandClass::Pair { rank: 5..=6 } => Some(Bucket::Pairs55To66),
            HandClass::Suited { high, low } if high == low + 1 && (5..=8).contains(&high) => {
                Some(Bucket::SuitedConnectors54To87)
            }
            HandClass::Suited { high, low } if high == low + 1 && (9..=10).contains(&high) => {
                Some(Bucket::SuitedConnectors98ToT9)
            }
            HandClass::Suited { high, low }
                if (high == low + 2 && (5..=11).contains(&high)) || (high == 4 && low == 3) =>
            {
                Some(Bucket::SuitedGappers)
            }
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Bucket::Pairs22To44 => "22-44",
            Bucket::Pairs55To66 => "55-66",
            Bucket::SuitedConnectors54To87 => "87s-54s",
            Bucket::SuitedConnectors98ToT9 => "T9s-98s",
            Bucket::SuitedGappers => "Gappers/43s",
        }
    }
}

#[derive(Clone, Copy)]
struct CallSpot {
    hero: Position,
    opener_group: OpenerGroup,
    seating: Seating,
    bucket: Bucket,
    call: Recommendation,
    three_bet: Recommendation,
}

fn spot_for(
    view: &TableState,
    current: Recommendation,
    hand: HandClass,
    charts: &Charts,
) -> Option<CallSpot> {
    if view.street() != Street::Preflop || !matches!(current, Recommendation::Call { .. }) {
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
    if chart.action_for(hand) != ChartAction::Call {
        return None;
    }
    let bucket = Bucket::of(hand)?;
    let legal = legal_actions(view, view.hero())?;
    let bounds = legal.raise?;
    let seating = Seating::of(hero, opener);
    let effective = view
        .effective_stack(view.hero())
        .in_big_blinds(view.big_blind());
    let target =
        three_bet_at_depth(view, effective, seating, 0).clamp(bounds.min_to, bounds.max_to);
    Some(CallSpot {
        hero,
        opener_group: OpenerGroup::of(opener),
        seating,
        bucket,
        call: current,
        three_bet: replay::capped_raise(target, bounds.max_to),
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
            if let Some(spot) = spot_for(view, current, self.hand, self.charts) {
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
    three_bet: i64,
}

fn compare(
    config: &MatchConfig,
    index: u32,
    connectors_only: bool,
) -> Result<Vec<Change>, SimError> {
    let charts = Charts::embedded().expect("embedded preflop charts must parse");
    let setup = config.hand_setup(index);
    let mut changes = Vec::new();
    for (seat, cards) in setup.deal.hole_cards.iter().enumerate() {
        let Some(hand) = HandClass::of(*cards).filter(|hand| {
            if connectors_only {
                Bucket::of(*hand) == Some(Bucket::SuitedConnectors98ToT9)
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
        let three_bet = rotation.play(|spot| spot.three_bet)?.0;
        changes.push(Change {
            spot,
            fold: fold - baseline,
            three_bet: three_bet - baseline,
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
    replay::report("  3-bet vs call", difference(|change| change.three_bet));
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let connectors_only = args.iter().any(|arg| arg == "--ip-connectors");
    let positional: Vec<_> = args
        .into_iter()
        .filter(|arg| arg != "--ip-connectors")
        .collect();
    let config = replay::settings(&positional)?;
    let results = replay::run(&config, |cfg, index| compare(cfg, index, connectors_only))?;
    if connectors_only {
        report("IP T9s-98s", &results, |spot| {
            spot.seating == Seating::InPosition && spot.bucket == Bucket::SuitedConnectors98ToT9
        });
        report("IP T9s-98s vs Early", &results, |spot| {
            spot.seating == Seating::InPosition
                && spot.opener_group == OpenerGroup::Early
                && spot.bucket == Bucket::SuitedConnectors98ToT9
        });
        report("IP T9s-98s vs Late", &results, |spot| {
            spot.seating == Seating::InPosition
                && spot.opener_group == OpenerGroup::Late
                && spot.bucket == Bucket::SuitedConnectors98ToT9
        });
        return Ok(());
    }
    for (pos_label, pos_filter) in [
        (
            "IP",
            (|s: CallSpot| s.seating == Seating::InPosition) as fn(CallSpot) -> bool,
        ),
        ("SB", |s: CallSpot| s.hero == Position::SmallBlind),
        ("BB", |s: CallSpot| s.hero == Position::BigBlind),
    ] {
        report(pos_label, &results, pos_filter);
        for bucket in Bucket::ALL {
            report(
                &format!("{pos_label} {}", bucket.label()),
                &results,
                |spot| pos_filter(spot) && spot.bucket == bucket,
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_comparison_matches_direct_play_for_both_bots() {
        for (depth, bot) in [("20", "regular"), ("29", "nit")] {
            let config = replay::settings(&[depth, "141", "2000", bot].map(String::from)).unwrap();
            let mut verified = 0;
            for index in 0..config.deals {
                let changes = compare(&config, index, true).unwrap();
                if let Some(first) = changes.first() {
                    let setup = config.hand_setup(index);
                    assert!(matches!(first.spot.call, Recommendation::Call { .. }));
                    assert_eq!(setup.stacks.len(), 6);
                    verified += 1;
                    if verified == 2 {
                        break;
                    }
                }
            }
            assert_eq!(verified, 2, "{depth} {bot} call fixtures");
        }
    }
}
