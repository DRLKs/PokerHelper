#[path = "support/replay.rs"]
mod replay;

use poker_agent::advisor::Recommendation;
use poker_agent::math::{legal_actions, RaiseBounds};
use poker_agent::preflop::charts::{ChartAction, OpenerGroup, Seating};
use poker_agent::preflop::sizing::four_bet_to;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::preflop::{ChartError, Charts};
use poker_agent::range::combo::COMBO_COUNT;
use poker_agent::range::Combo;
use poker_agent::table::{BigBlinds, Chips, PlayerAction, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player, Regular};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::error::Error;

const SIZES: [&str; 4] = ["Minimum", "2x", "2.2x", "2.3x"];

struct EligibleHands([bool; COMBO_COUNT]);

impl EligibleHands {
    fn from_charts(charts: &Charts) -> Result<Self, ChartError> {
        let ranges = [
            charts.cold_four_bet()?,
            charts.versus_three_bet(OpenerGroup::Early, Seating::InPosition)?,
            charts.versus_three_bet(OpenerGroup::Early, Seating::OutOfPosition)?,
            charts.versus_three_bet(OpenerGroup::Late, Seating::InPosition)?,
            charts.versus_three_bet(OpenerGroup::Late, Seating::OutOfPosition)?,
        ];
        let mut hands = [false; COMBO_COUNT];
        for combo in Combo::all() {
            hands[combo.index()] = ranges
                .iter()
                .any(|chart| chart.action_for(combo.hand_class()) == ChartAction::Raise);
        }
        Ok(Self(hands))
    }

    fn includes(&self, setup: &HandSetup, seat: usize) -> bool {
        Combo::of(setup.deal.hole_cards[seat]).is_some_and(|combo| self.0[combo.index()])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Opener { open: Chips },
    OpenerWithCallers,
    Cold,
}

#[derive(Clone, Copy)]
struct FourBet {
    role: Role,
    current: Recommendation,
    three_bet: Chips,
    bounds: RaiseBounds,
}

impl FourBet {
    fn from_action(view: &TableState, action: Recommendation) -> Option<Self> {
        if view.street() != Street::Preflop
            || !matches!(
                action,
                Recommendation::RaiseTo { .. } | Recommendation::AllIn { .. }
            )
        {
            return None;
        }
        let PreflopSpot::FacingThreeBet { hero_is_opener, .. } = classify(view).spot else {
            return None;
        };
        let bounds = legal_actions(view, view.hero())?.raise?;
        let three_bet = view.current_bet();
        let target = four_bet_to(three_bet).clamp(bounds.min_to, bounds.max_to);
        if target.0 <= bounds.max_to.0 / 3 {
            return None;
        }
        let role = if !hero_is_opener {
            Role::Cold
        } else if view
            .actions_on(Street::Preflop)
            .any(|record| matches!(record.action, PlayerAction::Call { .. }))
        {
            Role::OpenerWithCallers
        } else {
            Role::Opener {
                open: view.hero_seat().committed_this_street,
            }
        };
        Some(Self {
            role,
            current: action,
            three_bet,
            bounds,
        })
    }

    fn sizes(self) -> [Chips; SIZES.len()] {
        let multiple = |factor: f64| Chips((self.three_bet.as_f64() * factor).round() as u64);
        [
            self.bounds.min_to,
            multiple(2.0),
            multiple(2.2),
            four_bet_to(self.three_bet),
        ]
        .map(|amount| amount.clamp(self.bounds.min_to, self.bounds.max_to))
    }
}

#[derive(Clone, Copy)]
enum ThreeBetSize {
    Natural,
    Fixed(BigBlinds),
}

impl ThreeBetSize {
    fn apply(self, view: &TableState, action: Recommendation) -> Recommendation {
        let Self::Fixed(size) = self else {
            return action;
        };
        if view.street() != Street::Preflop
            || !matches!(action, Recommendation::RaiseTo { .. })
            || view.current_bet().in_big_blinds(view.big_blind()) != BigBlinds(2.5)
            || !matches!(
                classify(view).spot,
                PreflopSpot::FacingOpen {
                    callers: 0,
                    hero_limped: false,
                    ..
                }
            )
        {
            return action;
        }
        Recommendation::RaiseTo {
            total: Chips::from_big_blinds(size, view.big_blind()),
        }
    }
}

struct Rotation<'a> {
    setup: &'a HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    three_bet: ThreeBetSize,
}

impl Rotation<'_> {
    fn opponent_action(&self, view: &TableState) -> Result<Recommendation, SimError> {
        let action = if self.opponent == BotKind::Nit {
            Nit.decide(view)?
        } else {
            Regular.decide(view)?
        };
        Ok(self.three_bet.apply(view, action))
    }

    fn play(&self, target: Option<Chips>) -> Result<(i64, Option<FourBet>), SimError> {
        let mut selected = None;
        let outcome = play_hand(self.setup, &mut |seat, view| {
            if selected.is_none() && view.street() != Street::Preflop {
                return Ok(Recommendation::Check);
            }
            if seat != self.hero {
                return self.opponent_action(view);
            }
            let current = replay::chart_four_bet(view, Engine.decide(view)?)?;
            if let Some(spot) = FourBet::from_action(view, current) {
                selected = Some(spot);
                return Ok(match target {
                    None => Recommendation::AllIn {
                        total: spot.bounds.max_to,
                    },
                    Some(total) => Recommendation::RaiseTo { total },
                });
            }
            Ok(current)
        })?;
        Ok((outcome.net[self.hero.index()], selected))
    }
}

#[derive(Default)]
struct Difference {
    changed: usize,
    payout: i64,
}

impl Difference {
    fn compare_current(
        &mut self,
        rotation: &Rotation,
        spot: FourBet,
        baseline: i64,
    ) -> Result<(), SimError> {
        if let Recommendation::RaiseTo { total } = spot.current {
            self.record(rotation.play(Some(total))?.0 - baseline);
        }
        Ok(())
    }

    fn record(&mut self, difference: i64) {
        self.changed += 1;
        self.payout += difference;
    }
}

#[derive(Default)]
struct Sample {
    shoves: usize,
    capped: [Difference; SIZES.len()],
    uncapped: [Difference; SIZES.len()],
}

impl Sample {
    fn compare(
        &mut self,
        rotation: &Rotation,
        spot: FourBet,
        baseline: i64,
    ) -> Result<(), SimError> {
        self.shoves += 1;
        let mut previous = None;
        for (index, total) in spot.sizes().into_iter().enumerate() {
            if total == spot.bounds.max_to {
                continue;
            }
            let difference = match previous {
                Some((size, payout)) if size == total => payout,
                _ => rotation.play(Some(total))?.0 - baseline,
            };
            previous = Some((total, difference));
            self.uncapped[index].record(difference);
            if total.0 <= spot.bounds.max_to.0 / 3 {
                self.capped[index].record(difference);
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Deck {
    opener: Sample,
    cold: Sample,
}

fn compare_deck<Results: Default>(
    config: &MatchConfig,
    index: u32,
    hands: &EligibleHands,
    three_bet: ThreeBetSize,
    compare: fn(&mut Results, &Rotation, FourBet, i64) -> Result<(), SimError>,
) -> Result<Results, SimError> {
    let setup = config.hand_setup(index);
    let mut deck = Results::default();
    for seat in 0..setup.stacks.len() {
        if !hands.includes(&setup, seat) {
            continue;
        }
        let rotation = Rotation {
            setup: &setup,
            hero: SeatIndex(seat as u8),
            opponent: config.opponent,
            three_bet,
        };
        let (baseline, selected) = rotation.play(None)?;
        if let Some(spot) = selected {
            compare(&mut deck, &rotation, spot, baseline)?;
        }
    }
    Ok(deck)
}

impl Deck {
    fn compare(
        &mut self,
        rotation: &Rotation,
        spot: FourBet,
        baseline: i64,
    ) -> Result<(), SimError> {
        let sample = match spot.role {
            Role::Opener { .. } | Role::OpenerWithCallers => &mut self.opener,
            Role::Cold => &mut self.cold,
        };
        sample.compare(rotation, spot, baseline)
    }
}

fn report(label: &str, results: &[Deck], sample: fn(&Deck) -> &Sample) {
    let shoves: usize = results.iter().map(|deck| sample(deck).shoves).sum();
    println!("{label}: {shoves} reference shoves");
    for (index, name) in SIZES.into_iter().enumerate() {
        report_change(
            &format!("{name} capped"),
            results.iter().map(|deck| &sample(deck).capped[index]),
        );
        report_change(
            &format!("{name} uncapped"),
            results.iter().map(|deck| &sample(deck).uncapped[index]),
        );
    }
}

#[derive(Default)]
struct MinimumRaises {
    small_three_bet: Difference,
    standard_three_bet: Difference,
    blind_battle: Difference,
}

impl MinimumRaises {
    fn compare(
        &mut self,
        rotation: &Rotation,
        spot: FourBet,
        baseline: i64,
    ) -> Result<(), SimError> {
        let Role::Opener { open } = spot.role else {
            return Ok(());
        };
        if spot.bounds.min_to.0 > spot.bounds.max_to.0 / 3 {
            return Ok(());
        }
        let blind = rotation.setup.blinds.big;
        let sample = match (
            open.in_big_blinds(blind),
            spot.three_bet.in_big_blinds(blind),
        ) {
            (BigBlinds(2.5), BigBlinds(6.3)) => &mut self.small_three_bet,
            (BigBlinds(2.5), BigBlinds(7.5)) => &mut self.standard_three_bet,
            (BigBlinds(3.0), BigBlinds(7.5)) => &mut self.blind_battle,
            _ => return Ok(()),
        };
        let (payout, _) = rotation.play(Some(spot.bounds.min_to))?;
        sample.record(payout - baseline);
        Ok(())
    }
}

fn report_change<'a>(name: &str, changes: impl Iterator<Item = &'a Difference> + Clone) {
    let count: usize = changes.clone().map(|change| change.changed).sum();
    if count == 0 {
        println!("{name} had no changed decisions");
    } else {
        replay::report(
            &format!("{name} {count}"),
            changes.map(|change| change.payout),
        );
    }
}

fn report_minimum(results: &[MinimumRaises]) {
    report_change(
        "2.5 to 6.3",
        results.iter().map(|deck| &deck.small_three_bet),
    );
    report_change(
        "2.5 to 7.5",
        results.iter().map(|deck| &deck.standard_three_bet),
    );
    report_change("3 to 7.5", results.iter().map(|deck| &deck.blind_battle));
}

enum Comparison {
    Sizes,
    Current,
    Minimum(ThreeBetSize),
}

impl Comparison {
    fn parse(arguments: &mut Vec<String>) -> Self {
        let comparison = match arguments.last().map(String::as_str) {
            Some("--current") => Self::Current,
            Some("--minimum") => Self::Minimum(ThreeBetSize::Natural),
            Some("--minimum-vs-2.5x") => Self::Minimum(ThreeBetSize::Fixed(BigBlinds(6.25))),
            Some("--minimum-vs-3x") => Self::Minimum(ThreeBetSize::Fixed(BigBlinds(7.5))),
            _ => return Self::Sizes,
        };
        if let Some(mode) = arguments.pop() {
            println!("{mode}");
        }
        comparison
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    let comparison = Comparison::parse(&mut arguments);
    let config = replay::settings(&arguments)?;
    let hands = EligibleHands::from_charts(Charts::embedded()?)?;
    match comparison {
        Comparison::Sizes => {
            let results = replay::run(&config, |config, index| {
                compare_deck(config, index, &hands, ThreeBetSize::Natural, Deck::compare)
            })?;
            report("Opener", &results, |deck| &deck.opener);
            report("Cold", &results, |deck| &deck.cold);
        }
        Comparison::Minimum(three_bet) => {
            let results = replay::run(&config, |config, index| {
                compare_deck(config, index, &hands, three_bet, MinimumRaises::compare)
            })?;
            report_minimum(&results);
        }
        Comparison::Current => {
            let results = replay::run(&config, |config, index| {
                compare_deck(
                    config,
                    index,
                    &hands,
                    ThreeBetSize::Natural,
                    Difference::compare_current,
                )
            })?;
            report_change("Advisor", results.iter());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(bot: &str) -> MatchConfig {
        replay::settings(&["38", "109", "3000", bot].map(String::from)).unwrap()
    }

    fn full_replay(config: &MatchConfig, index: u32) -> i64 {
        let setup = config.hand_setup(index);
        let mut difference = 0;
        for seat in 0..setup.stacks.len() {
            let hero = SeatIndex(seat as u8);
            let rotation = Rotation {
                setup: &setup,
                hero,
                opponent: config.opponent,
                three_bet: ThreeBetSize::Natural,
            };
            let play = |use_reference: bool| {
                let outcome = play_hand(&setup, &mut |player, view| {
                    if player != hero {
                        return rotation.opponent_action(view);
                    }
                    let action = replay::chart_four_bet(view, Engine.decide(view)?)?;
                    if use_reference
                        && view.street() == Street::Preflop
                        && matches!(action, Recommendation::RaiseTo { .. })
                        && matches!(classify(view).spot, PreflopSpot::FacingThreeBet { .. })
                    {
                        return Ok(Recommendation::AllIn {
                            total: setup.stacks[seat],
                        });
                    }
                    Ok(action)
                })
                .unwrap();
                outcome.net[seat]
            };
            difference += play(false) - play(true);
        }
        difference
    }

    #[test]
    fn current_comparison_matches_six_full_rotations_even_when_the_payout_is_unchanged() {
        let hands = EligibleHands::from_charts(Charts::embedded().unwrap()).unwrap();
        for (bot, index, changed) in [
            ("regular", 31, 1),
            ("regular", 355, 1),
            ("regular", 2542, 1),
            ("nit", 1176, 1),
            ("regular", 258, 0),
            ("nit", 698, 0),
        ] {
            let config = settings(bot);
            let result = compare_deck(
                &config,
                index,
                &hands,
                ThreeBetSize::Natural,
                Difference::compare_current,
            )
            .unwrap();
            assert_eq!(result.changed, changed, "{bot} deck {index}");
            assert_eq!(
                result.payout,
                full_replay(&config, index),
                "{bot} deck {index}"
            );
            assert_eq!(result.payout == 0, index == 31 || changed == 0);
        }
    }

    #[test]
    fn minimum_comparison_excludes_cold_four_bets_and_calls_before_the_four_bet() {
        let hands = EligibleHands::from_charts(Charts::embedded().unwrap()).unwrap();
        for (bot, index, cold) in [("regular", 258, 1), ("nit", 698, 0)] {
            let config = settings(bot);
            let deck =
                compare_deck(&config, index, &hands, ThreeBetSize::Natural, Deck::compare).unwrap();
            assert_eq!(deck.cold.shoves, cold);
            assert_eq!(deck.opener.shoves, 1 - cold);
            let result = compare_deck(
                &config,
                index,
                &hands,
                ThreeBetSize::Natural,
                MinimumRaises::compare,
            )
            .unwrap();
            assert_eq!(
                result.small_three_bet.changed
                    + result.standard_three_bet.changed
                    + result.blind_battle.changed,
                0
            );
        }
    }

    #[test]
    fn only_raises_that_leave_chips_behind_count_as_alternatives() {
        let hands = EligibleHands::from_charts(Charts::embedded().unwrap()).unwrap();
        let config = settings("regular");
        let deck =
            compare_deck(&config, 355, &hands, ThreeBetSize::Natural, Deck::compare).unwrap();
        assert_eq!(
            deck.opener.capped.map(|change| change.changed),
            [1, 0, 0, 0]
        );
        assert_eq!(
            deck.opener.uncapped.map(|change| change.changed),
            [1, 1, 1, 1]
        );
        let short = replay::settings(&["16", "109", "356", "regular"].map(String::from)).unwrap();
        let deck = compare_deck(&short, 355, &hands, ThreeBetSize::Natural, Deck::compare).unwrap();
        assert_eq!(deck.opener.shoves + deck.cold.shoves, 0);
    }
}
