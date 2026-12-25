mod deep;
mod opener;
mod support;

use poker_agent::advisor::Recommendation;
use poker_agent::preflop::charts::Seating;
use poker_agent::preflop::sizing::three_bet_at_depth;
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::table::position::MAX_PLAYERS;
use poker_agent::table::{BigBlinds, Chips, SeatIndex, Street, TableState};
use poker_sim::bots::{BotKind, Engine, Nit, Player};
use poker_sim::game::{play_hand, HandSetup};
use poker_sim::matchup::MatchConfig;
use poker_sim::SimError;
use std::cmp::Ordering;
use std::error::Error;

#[derive(Clone, Copy, Debug)]
enum Size {
    Multiple(f64),
    AllIn,
}

const SMALLER_IN_POSITION: Size = Size::Multiple(2.5);
const IN_POSITION: [Size; 4] = [
    SMALLER_IN_POSITION,
    Size::Multiple(3.0),
    Size::Multiple(3.5),
    Size::AllIn,
];
const OUT_OF_POSITION: [Size; 4] = [
    Size::Multiple(3.0),
    Size::Multiple(3.75),
    Size::Multiple(4.5),
    Size::AllIn,
];

struct ThreeBet {
    seating: Seating,
    open: Chips,
    stack: Chips,
    action: Recommendation,
}

impl ThreeBet {
    fn from_action(view: &TableState, action: Recommendation) -> Option<Self> {
        if view.street() != Street::Preflop
            || !matches!(
                action,
                Recommendation::RaiseTo { .. } | Recommendation::AllIn { .. }
            )
        {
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
        let open = view.current_bet();
        let stack = view.hero_seat().stack_at_street_start();
        (open < stack).then_some(Self {
            seating: Seating::of(view.hero_position(), opener),
            open,
            stack,
            action,
        })
    }

    fn at_depth(&self, view: &TableState, depth: BigBlinds) -> Recommendation {
        let total = three_bet_at_depth(view, depth, self.seating, 0);
        support::capped_raise(total, self.stack)
    }

    fn table_action(&self, view: &TableState) -> Recommendation {
        let stack = view.effective_stack(view.hero());
        self.at_depth(view, stack.in_big_blinds(view.big_blind()))
    }

    fn sizes(&self) -> [Size; 4] {
        match self.seating {
            Seating::InPosition => IN_POSITION,
            Seating::OutOfPosition => OUT_OF_POSITION,
        }
    }

    fn multiple(&self, factor: f64) -> Chips {
        Chips((self.open.as_f64() * factor).round() as u64)
    }

    fn capped_size(&self, factor: f64) -> Size {
        let action = support::capped_raise(self.multiple(factor), self.stack);
        if matches!(action, Recommendation::AllIn { .. }) {
            Size::AllIn
        } else {
            Size::Multiple(factor)
        }
    }

    fn raise(&self, size: Size) -> Recommendation {
        let total = match size {
            Size::Multiple(factor) => self.multiple(factor),
            Size::AllIn => self.stack,
        };
        if total >= self.stack {
            Recommendation::AllIn { total: self.stack }
        } else {
            Recommendation::RaiseTo { total }
        }
    }
}

#[derive(Clone, Copy)]
enum OpeningSize {
    BotDefault,
    Fixed(BigBlinds),
}

impl OpeningSize {
    fn apply(self, view: &TableState, action: Recommendation) -> Recommendation {
        let Self::Fixed(size) = self else {
            return action;
        };
        if view.street() == Street::Preflop
            && matches!(action, Recommendation::RaiseTo { .. })
            && classify(view).spot == PreflopSpot::Unopened
        {
            return Recommendation::RaiseTo {
                total: Chips::from_big_blinds(size, view.big_blind()),
            };
        }
        action
    }
}

fn rotation(
    setup: &HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    opening: OpeningSize,
    candidate: Option<Size>,
) -> Result<(i64, Option<ThreeBet>), SimError> {
    replay_three_bet(setup, hero, opponent, opening, |spot| {
        candidate.map_or(spot.action, |size| spot.raise(size))
    })
}

fn replay_three_bet(
    setup: &HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    opening: OpeningSize,
    choose: impl Fn(&ThreeBet) -> Recommendation,
) -> Result<(i64, Option<ThreeBet>), SimError> {
    let mut three_bet = None;
    let outcome = play_hand(setup, &mut |seat, view| {
        let action = support::reference_action(view, hero, opponent)?;
        if seat != hero {
            return Ok(opening.apply(view, action));
        }
        let Some(spot) = ThreeBet::from_action(view, action) else {
            return Ok(action);
        };
        let chosen = choose(&spot);
        three_bet = Some(spot);
        Ok(chosen)
    })?;
    Ok((outcome.net[hero.index()], three_bet))
}

#[derive(Default)]
struct ByPosition {
    raises: usize,
    shoves: usize,
    changes: [i64; 4],
}

#[derive(Default)]
struct Deck {
    baseline: i64,
    in_position: ByPosition,
    out_of_position: ByPosition,
}

fn compare_deck(config: &MatchConfig, index: u32, opening: OpeningSize) -> Result<Deck, SimError> {
    let setup = config.hand_setup(index);
    let mut deck = Deck::default();
    for seat in 0..setup.stacks.len() {
        let hero = SeatIndex(seat as u8);
        let (baseline, spot) = rotation(&setup, hero, config.opponent, opening, None)?;
        deck.baseline += baseline;
        let Some(spot) = spot else { continue };
        let group = match spot.seating {
            Seating::InPosition => &mut deck.in_position,
            Seating::OutOfPosition => &mut deck.out_of_position,
        };
        group.raises += 1;
        group.shoves += usize::from(matches!(spot.action, Recommendation::AllIn { .. }));
        for (size, change) in spot.sizes().into_iter().zip(&mut group.changes) {
            if spot.raise(size) != spot.action {
                let (payout, _) = rotation(&setup, hero, config.opponent, opening, Some(size))?;
                *change += payout - baseline;
            }
        }
    }
    Ok(deck)
}

fn eligible_three_bets(
    seating: Seating,
    setup: &HandSetup,
    opponent: BotKind,
    opening: OpeningSize,
) -> Result<[Option<ThreeBet>; MAX_PLAYERS], SimError> {
    select_three_bets(setup, opponent, opening, |_, spot, _| {
        (spot.seating == seating).then_some(spot)
    })
}

fn select_three_bets<Selection>(
    setup: &HandSetup,
    opponent: BotKind,
    opening: OpeningSize,
    select: impl Fn(&TableState, ThreeBet, Recommendation) -> Option<Selection>,
) -> Result<[Option<Selection>; MAX_PLAYERS], SimError> {
    let mut eligible = [const { None }; MAX_PLAYERS];
    play_hand(setup, &mut |seat, view| {
        if view.street() != Street::Preflop {
            return Ok(Recommendation::Check);
        }
        let current = Engine.decide(view)?;
        let action = support::reference_raises(view, current);
        if let Some(spot) = ThreeBet::from_action(view, action) {
            eligible[seat.index()] = select(view, spot, current);
        }
        let opponent_action = if opponent == BotKind::Nit {
            Nit.decide(view)?
        } else {
            action
        };
        Ok(opening.apply(view, opponent_action))
    })?;
    Ok(eligible)
}

#[derive(Default)]
struct ActionChange {
    changed: usize,
    payout: i64,
}

#[derive(Default)]
struct CurrentComparison {
    in_position: ActionChange,
    out_of_position: ActionChange,
    shorter_opener: ActionChange,
    covering_opener: ActionChange,
}

impl ActionChange {
    fn record(&mut self, difference: i64) {
        self.changed += 1;
        self.payout += difference;
    }
}

#[derive(Clone, Copy)]
enum SizingPolicy {
    Current,
    TableDepth,
}

impl SizingPolicy {
    fn action(self, view: &TableState, spot: &ThreeBet, current: Recommendation) -> Recommendation {
        match self {
            Self::Current => current,
            Self::TableDepth => spot.table_action(view),
        }
    }
}

fn policy_payout(
    policy: SizingPolicy,
    setup: &HandSetup,
    hero: SeatIndex,
    opponent: BotKind,
    opening: OpeningSize,
) -> Result<i64, SimError> {
    let outcome = play_hand(setup, &mut |seat, view| {
        if seat == hero {
            let current = Engine.decide(view)?;
            let Some(spot) = ThreeBet::from_action(view, current) else {
                return Ok(support::reference_raises(
                    view,
                    support::chart_four_bet(view, current)?,
                ));
            };
            return Ok(policy.action(view, &spot, current));
        }
        let action = support::reference_action(view, hero, opponent)?;
        Ok(opening.apply(view, action))
    })?;
    Ok(outcome.net[hero.index()])
}

fn compare_policy(
    policy: SizingPolicy,
    config: &MatchConfig,
    index: u32,
    opening: OpeningSize,
) -> Result<CurrentComparison, SimError> {
    let setup = config.hand_setup(index);
    let changes = select_three_bets(&setup, config.opponent, opening, |view, spot, current| {
        if spot.action == policy.action(view, &spot, current) {
            return None;
        }
        let opener = classify(view).last_raiser?;
        let stack = view.seat(opener.seat)?.stack_at_street_start();
        Some((spot.seating, stack.cmp(&spot.stack)))
    })?;
    let mut result = CurrentComparison::default();
    for (seat, selected) in changes.into_iter().enumerate() {
        let Some((seating, coverage)) = selected else {
            continue;
        };
        let hero = SeatIndex(seat as u8);
        let (baseline, _) = rotation(&setup, hero, config.opponent, opening, None)?;
        let difference = policy_payout(policy, &setup, hero, config.opponent, opening)? - baseline;
        match seating {
            Seating::InPosition => result.in_position.record(difference),
            Seating::OutOfPosition => result.out_of_position.record(difference),
        }
        match coverage {
            Ordering::Less => result.shorter_opener.record(difference),
            Ordering::Equal | Ordering::Greater => result.covering_opener.record(difference),
        }
    }
    Ok(result)
}

fn report_current(results: &[CurrentComparison]) {
    let report_group = |label: &str, group: fn(&CurrentComparison) -> &ActionChange| {
        let count: usize = results.iter().map(|deck| group(deck).changed).sum();
        support::report(
            &format!("{label} ({count} changes)"),
            results.iter().map(|deck| group(deck).payout),
        );
    };
    report_group("In position", |deck| &deck.in_position);
    report_group("Out of position", |deck| &deck.out_of_position);
    report_group("Opener shorter", |deck| &deck.shorter_opener);
    report_group("Opener covers hero", |deck| &deck.covering_opener);
    support::report(
        "Combined",
        results
            .iter()
            .map(|deck| deck.in_position.payout + deck.out_of_position.payout),
    );
}

#[derive(Default)]
struct InPositionComparison {
    raises: usize,
    change: i64,
    versus_two_and_a_half: ActionChange,
    versus_three: ActionChange,
}

impl InPositionComparison {
    fn record(&mut self, spot: &ThreeBet, big_blind: Chips, change: i64) {
        self.raises += 1;
        self.change += change;
        let Recommendation::RaiseTo { total } = spot.raise(SMALLER_IN_POSITION) else {
            return;
        };
        if support::capped_raise(total, spot.stack) == spot.action {
            return;
        }
        let group = if spot.open == Chips::from_big_blinds(BigBlinds(2.5), big_blind) {
            &mut self.versus_two_and_a_half
        } else if spot.open == Chips::from_big_blinds(BigBlinds(3.0), big_blind) {
            &mut self.versus_three
        } else {
            return;
        };
        group.record(change);
    }
}

fn compare_smaller_three_bet(
    config: &MatchConfig,
    index: u32,
    opening: OpeningSize,
) -> Result<InPositionComparison, SimError> {
    let setup = config.hand_setup(index);
    let eligible = eligible_three_bets(Seating::InPosition, &setup, config.opponent, opening)?;
    let mut result = InPositionComparison::default();
    for (seat, selected) in eligible.into_iter().enumerate() {
        let Some(spot) = selected else { continue };
        let hero = SeatIndex(seat as u8);
        let (baseline, _) = rotation(&setup, hero, config.opponent, opening, None)?;
        let (smaller, _) = rotation(
            &setup,
            hero,
            config.opponent,
            opening,
            Some(SMALLER_IN_POSITION),
        )?;
        result.record(&spot, setup.blinds.big, smaller - baseline);
    }
    Ok(result)
}

const OUT_OF_POSITION_FACTORS: [f64; 4] = [3.0, 3.5, 4.0, 4.5];

#[derive(Default)]
struct OutOfPositionComparison {
    raises: usize,
    shoves: usize,
    changes: [ActionChange; OUT_OF_POSITION_FACTORS.len()],
}

impl OutOfPositionComparison {
    fn record(
        &mut self,
        spot: &ThreeBet,
        factors: &[f64],
        replay: impl Fn(Option<Size>) -> Result<i64, SimError>,
    ) -> Result<(), SimError> {
        self.raises += 1;
        self.shoves += usize::from(matches!(spot.action, Recommendation::AllIn { .. }));
        if factors
            .iter()
            .all(|&factor| spot.raise(spot.capped_size(factor)) == spot.action)
        {
            return Ok(());
        }
        let baseline = replay(None)?;
        let mut shove = None;
        for (&factor, change) in factors.iter().zip(&mut self.changes) {
            let size = spot.capped_size(factor);
            if spot.raise(size) == spot.action {
                continue;
            }
            let payout = match size {
                Size::Multiple(_) => replay(Some(size))?,
                Size::AllIn => match shove {
                    Some(payout) => payout,
                    None => *shove.insert(replay(Some(size))?),
                },
            };
            change.record(payout - baseline);
        }
        Ok(())
    }
}

fn compare_out_of_position(
    config: &MatchConfig,
    index: u32,
    opening: OpeningSize,
    factors: &[f64],
) -> Result<OutOfPositionComparison, SimError> {
    let setup = config.hand_setup(index);
    let eligible = eligible_three_bets(Seating::OutOfPosition, &setup, config.opponent, opening)?;
    let mut result = OutOfPositionComparison::default();
    for (seat, selected) in eligible.into_iter().enumerate() {
        let Some(spot) = selected else { continue };
        let hero = SeatIndex(seat as u8);
        result.record(&spot, factors, |candidate| {
            rotation(&setup, hero, config.opponent, opening, candidate).map(|(payout, _)| payout)
        })?;
    }
    Ok(result)
}

fn report_out_of_position(results: &[OutOfPositionComparison], factors: &[f64]) {
    let raises: usize = results.iter().map(|deck| deck.raises).sum();
    let shoves: usize = results.iter().map(|deck| deck.shoves).sum();
    println!("Out of position: {raises} three-bets, {shoves} all-in at baseline");
    for (index, factor) in factors.iter().enumerate() {
        let changed: usize = results.iter().map(|deck| deck.changes[index].changed).sum();
        support::report(
            &format!("{factor}x ({changed} changes)"),
            results.iter().map(|deck| deck.changes[index].payout),
        );
    }
}

fn report_position(label: &str, decks: &[Deck], group: fn(&Deck) -> &ByPosition, sizes: [Size; 4]) {
    let raises: usize = decks.iter().map(|deck| group(deck).raises).sum();
    let shoves: usize = decks.iter().map(|deck| group(deck).shoves).sum();
    println!("{label}: {raises} three-bets, {shoves} all-in at baseline");
    for (index, size) in sizes.into_iter().enumerate() {
        let name = match size {
            Size::Multiple(factor) => format!("{factor}x"),
            Size::AllIn => "All-in".to_string(),
        };
        support::report(&name, decks.iter().map(|deck| group(deck).changes[index]));
    }
}

fn report_smaller_three_bet(results: &[InPositionComparison]) {
    let raises: usize = results.iter().map(|deck| deck.raises).sum();
    println!("In position: {raises} three-bets");
    support::report("2.5x", results.iter().map(|deck| deck.change));
    let facing_two_and_a_half: usize = results
        .iter()
        .map(|deck| deck.versus_two_and_a_half.changed)
        .sum();
    let facing_three: usize = results.iter().map(|deck| deck.versus_three.changed).sum();
    println!("With the one-third all-in rule, {facing_two_and_a_half} changes facing 2.5 BB and {facing_three} facing 3 BB");
    support::report(
        "Facing 2.5 BB",
        results.iter().map(|deck| deck.versus_two_and_a_half.payout),
    );
    support::report(
        "Facing 3 BB",
        results.iter().map(|deck| deck.versus_three.payout),
    );
    support::report(
        "Both open sizes",
        results
            .iter()
            .map(|deck| deck.versus_two_and_a_half.payout + deck.versus_three.payout),
    );
}

fn take_opening(arguments: &mut Vec<String>) -> OpeningSize {
    let opening = match arguments.last().map(String::as_str) {
        Some("--open-bb=2") => OpeningSize::Fixed(BigBlinds(2.0)),
        Some("--open-bb=2.5") => OpeningSize::Fixed(BigBlinds(2.5)),
        Some("--open-bb=3") => OpeningSize::Fixed(BigBlinds(3.0)),
        _ => OpeningSize::BotDefault,
    };
    if let OpeningSize::Fixed(size) = opening {
        arguments.pop();
        println!("Opponent opening size fixed at {size}");
    }
    opening
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    let opening = take_opening(&mut arguments);
    let seating = match arguments.last().map(String::as_str) {
        Some("--deep-in-position") => Some(Seating::InPosition),
        Some("--deep-out-of-position") => Some(Seating::OutOfPosition),
        _ => None,
    };
    if let Some(seating) = seating {
        arguments.pop();
        return deep::run(&arguments, opening, seating);
    }
    if arguments
        .last()
        .is_some_and(|flag| flag == "--opener-stack")
    {
        arguments.pop();
        return opener::run(&support::replay_settings(&arguments)?, opening);
    }
    let policy = match arguments.last().map(String::as_str) {
        Some("--current") => Some(SizingPolicy::Current),
        Some("--table-depth") => Some(SizingPolicy::TableDepth),
        _ => None,
    };
    if let Some(policy) = policy {
        arguments.pop();
        let config = support::replay_settings(&arguments)?;
        let results = support::run(&config, |config, index| {
            compare_policy(policy, config, index, opening)
        })?;
        report_current(&results);
        return Ok(());
    }
    let factors = match arguments.last().map(String::as_str) {
        Some("--out-of-position") => Some(&OUT_OF_POSITION_FACTORS[..]),
        Some("--out-of-position-3x") => Some(&[3.0][..]),
        _ => None,
    };
    if let Some(factors) = factors {
        arguments.pop();
        let config = support::settings(&arguments)?;
        let results = support::run(&config, |config, index| {
            compare_out_of_position(config, index, opening, factors)
        })?;
        report_out_of_position(&results, factors);
        return Ok(());
    }
    let focused = arguments
        .last()
        .is_some_and(|flag| flag == "--in-position-2.5x");
    if focused {
        arguments.pop();
    }
    let config = support::settings(&arguments)?;
    if focused {
        let results = support::run(&config, |config, index| {
            compare_smaller_three_bet(config, index, opening)
        })?;
        report_smaller_three_bet(&results);
        return Ok(());
    }
    compare_all_sizes(&config, opening)
}

fn compare_all_sizes(config: &MatchConfig, opening: OpeningSize) -> Result<(), Box<dyn Error>> {
    let results = support::run(config, |config, index| compare_deck(config, index, opening))?;
    support::report("Baseline", results.iter().map(|deck| deck.baseline));
    report_position(
        "In position",
        &results,
        |deck| &deck.in_position,
        IN_POSITION,
    );
    report_position(
        "Out of position",
        &results,
        |deck| &deck.out_of_position,
        OUT_OF_POSITION,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use poker_sim::matchup::{run_match, BLINDS};
    use poker_sim::stats::Estimate;

    #[test]
    fn current_sizes_match_full_uneven_replays() {
        for (opponent, index) in [
            ("regular", 7),
            ("regular", 65),
            ("nit", 164),
            ("regular", 333),
            ("nit", 333),
        ] {
            let config = support::replay_settings(
                &["20,40,25,38,29,34", "85", "334", opponent].map(String::from),
            )
            .unwrap();
            let opening = OpeningSize::BotDefault;
            let setup = config.hand_setup(index);
            let mut expected = 0;
            for seat in 0..setup.stacks.len() {
                let hero = SeatIndex(seat as u8);
                let (baseline, _) = rotation(&setup, hero, config.opponent, opening, None).unwrap();
                expected += policy_payout(
                    SizingPolicy::Current,
                    &setup,
                    hero,
                    config.opponent,
                    opening,
                )
                .unwrap()
                    - baseline;
            }
            assert_ne!(expected, 0);
            let current = compare_policy(SizingPolicy::Current, &config, index, opening).unwrap();
            assert_eq!(
                current.in_position.payout + current.out_of_position.payout,
                expected
            );
            let (affected, other) = if index == 333 {
                (&current.covering_opener, &current.shorter_opener)
            } else {
                (&current.shorter_opener, &current.covering_opener)
            };
            assert_eq!(affected.payout, expected);
            assert_eq!(other.payout, 0);
            assert_eq!(
                current.in_position.changed + current.out_of_position.changed,
                current.shorter_opener.changed + current.covering_opener.changed
            );
        }
    }

    #[test]
    fn current_replay_skips_unchanged_actions_below_the_three_bet_cutoffs() {
        let config = support::replay_settings(
            &["16,18,19,20,22,24", "85", "32", "regular"].map(String::from),
        )
        .unwrap();
        for index in 0..config.deals {
            let current = compare_policy(
                SizingPolicy::Current,
                &config,
                index,
                OpeningSize::Fixed(BigBlinds(2.5)),
            )
            .unwrap();
            assert_eq!(
                current.in_position.changed + current.out_of_position.changed,
                0
            );
        }
    }

    #[test]
    fn current_replay_handles_deep_opponents_and_checks_every_stack() {
        for depths in ["20,40,25,38,29,15", "20,40,25,38,29"] {
            assert!(
                support::replay_settings(&[depths, "85", "4", "regular"].map(String::from))
                    .is_err()
            );
        }
        let depths = ["20,100,25,60,29,40", "85", "4", "regular"].map(String::from);
        assert!(support::settings(&depths).is_err());
        let config = support::replay_settings(&depths).unwrap();
        assert_eq!(config.hand_setup(1).stacks[1], Chips(1000));
    }

    #[test]
    fn baseline_matches_the_standard_simulator() {
        for depth in ["20", "22"] {
            for opponent in ["regular", "nit"] {
                let config =
                    support::settings(&[depth, "56", "12", opponent].map(String::from)).unwrap();
                let samples: Vec<_> = (0..config.deals)
                    .map(|index| {
                        compare_deck(&config, index, OpeningSize::BotDefault)
                            .unwrap()
                            .baseline as f64
                    })
                    .collect();
                let expected = run_match(&config).unwrap().big_blinds_per_100;
                let measured = Estimate::of(&samples).scaled(100.0 / (6.0 * BLINDS.big.as_f64()));
                assert!((expected.mean - measured.mean).abs() < 1e-10);
                assert!((expected.margin_95.unwrap() - measured.margin_95.unwrap()).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn combined_sizes_match_the_updated_engine_against_three_blind_opens() {
        for depth in ["29", "30", "33", "34", "35", "38", "39", "40"] {
            let config = support::settings(&[depth, "61", "32", "nit"].map(String::from)).unwrap();
            let decks: Vec<_> = (0..config.deals)
                .map(|index| compare_deck(&config, index, OpeningSize::BotDefault).unwrap())
                .collect();
            assert!(decks.iter().any(|deck| deck.in_position.changes[0] != 0));
            let samples: Vec<_> = decks
                .iter()
                .map(|deck| {
                    let out_of_position = if config.starting_stacks.seats()[0].big_blinds() >= 34 {
                        deck.out_of_position.changes[0]
                    } else {
                        0
                    };
                    (deck.baseline + deck.in_position.changes[0] + out_of_position) as f64
                })
                .collect();
            let expected = run_match(&config).unwrap().big_blinds_per_100;
            let measured = Estimate::of(&samples).scaled(100.0 / (6.0 * BLINDS.big.as_f64()));
            assert!((expected.mean - measured.mean).abs() < 1e-10);
            assert!((expected.margin_95.unwrap() - measured.margin_95.unwrap()).abs() < 1e-10);
        }
    }

    #[test]
    fn in_position_selection_matches_the_full_replay_per_deck() {
        for (depth, seed, opponent, indices, opening) in [
            ("39", "57", "regular", 120..128, OpeningSize::BotDefault),
            ("30", "61", "nit", 16..32, OpeningSize::BotDefault),
            (
                "29",
                "57",
                "regular",
                120..128,
                OpeningSize::Fixed(BigBlinds(3.0)),
            ),
            (
                "26",
                "61",
                "nit",
                16..32,
                OpeningSize::Fixed(BigBlinds(2.5)),
            ),
        ] {
            let config =
                support::settings(&[depth, seed, "128", opponent].map(String::from)).unwrap();
            let mut changed = false;
            for index in indices {
                let full = compare_deck(&config, index, opening).unwrap().in_position;
                let selected = compare_smaller_three_bet(&config, index, opening).unwrap();
                assert_eq!(selected.raises, full.raises);
                assert_eq!(selected.change, full.changes[0]);
                assert_eq!(
                    selected.versus_two_and_a_half.payout + selected.versus_three.payout,
                    full.changes[0]
                );
                if let OpeningSize::Fixed(size) = opening {
                    let matched = if size == BigBlinds(2.5) {
                        selected.versus_two_and_a_half
                    } else {
                        selected.versus_three
                    };
                    assert_eq!(matched.changed, full.raises);
                }
                changed |= selected.change != 0;
            }
            assert!(changed);
        }
    }

    #[test]
    fn out_of_position_selection_matches_the_full_replay_per_deck() {
        for (depth, opponent, open) in [("29", "regular", 2.5), ("40", "nit", 3.0)] {
            let config =
                support::settings(&[depth, "57", "256", opponent].map(String::from)).unwrap();
            let opening = OpeningSize::Fixed(BigBlinds(open));
            let (index, selected) = (0..config.deals)
                .find_map(|index| {
                    let selected =
                        compare_out_of_position(&config, index, opening, &OUT_OF_POSITION_FACTORS)
                            .unwrap();
                    (selected.changes[0].payout != 0).then_some((index, selected))
                })
                .expect("expected a deck with a non-zero out-of-position payout difference");
            let full = compare_deck(&config, index, opening)
                .unwrap()
                .out_of_position;
            assert_eq!(selected.raises, full.raises);
            assert_eq!(selected.shoves, full.shoves);
            assert_ne!(selected.changes[0].payout, 0);
            assert_eq!(selected.changes[0].payout, full.changes[0]);
            assert_eq!(selected.changes[3].payout, full.changes[3]);
            let single = compare_out_of_position(&config, index, opening, &[3.0]).unwrap();
            assert_eq!(single.changes[0].payout, full.changes[0]);
            assert_eq!(single.changes[0].changed, full.raises);
        }
    }

    #[test]
    fn out_of_position_comparison_counts_changed_actions_even_when_payouts_match() {
        let mut results = OutOfPositionComparison::default();
        for stack in [269, 270, 339] {
            let spot = ThreeBet {
                seating: Seating::OutOfPosition,
                open: Chips(30),
                stack: Chips(stack),
                action: support::capped_raise(Chips(113), Chips(stack)),
            };
            results
                .record(&spot, &OUT_OF_POSITION_FACTORS, |candidate| {
                    Ok(if matches!(candidate, Some(Size::AllIn)) {
                        20
                    } else {
                        10
                    })
                })
                .unwrap();
        }
        assert_eq!(results.raises, 3);
        assert_eq!(results.shoves, 2);
        assert_eq!(
            results.changes.each_ref().map(|change| change.changed),
            [2, 1, 1, 1]
        );
        assert_eq!(results.changes.map(|change| change.payout), [0, 0, 10, 10]);
    }

    #[test]
    fn sizing_rule_excludes_minimum_opens_and_unchanged_shoves() {
        let mut results = InPositionComparison::default();
        for (stack, open, change) in [(230, 20, 10), (220, 30, 20), (220, 25, 30), (230, 30, 40)] {
            let spot = ThreeBet {
                seating: Seating::InPosition,
                open: Chips(open),
                stack: Chips(stack),
                action: support::capped_raise(Chips(open * 3), Chips(stack)),
            };
            results.record(&spot, BLINDS.big, change);
        }
        assert_eq!(results.raises, 4);
        assert_eq!(results.change, 100);
        assert_eq!(results.versus_two_and_a_half.changed, 1);
        assert_eq!(results.versus_two_and_a_half.payout, 30);
        assert_eq!(results.versus_three.changed, 1);
        assert_eq!(results.versus_three.payout, 40);
    }

    #[test]
    fn reference_three_bet_shoves_only_above_one_third_of_the_stack() {
        assert_eq!(
            support::capped_raise(Chips(90), Chips(270)),
            Recommendation::RaiseTo { total: Chips(90) }
        );
        assert_eq!(
            support::capped_raise(Chips(90), Chips(269)),
            Recommendation::AllIn { total: Chips(269) }
        );
    }

    #[test]
    fn paired_differences_reproduce_a_full_replay_in_both_positions() {
        for (depth, candidate, in_position, out_of_position) in
            [("20", Size::Multiple(3.0), 1, 0), ("40", Size::AllIn, 3, 3)]
        {
            let config =
                support::settings(&[depth, "57", "128", "regular"].map(String::from)).unwrap();
            for index in [124, 127] {
                let deck = compare_deck(&config, index, OpeningSize::BotDefault).unwrap();
                let change = deck.in_position.changes[in_position]
                    + deck.out_of_position.changes[out_of_position];
                assert_ne!(change, 0);
                assert_eq!(
                    deck.baseline + change,
                    replay_all_seats(&config, index, candidate)
                );
            }
        }
    }

    fn replay_all_seats(config: &MatchConfig, index: u32, candidate: Size) -> i64 {
        let setup = config.hand_setup(index);
        let mut payout = 0;
        for seat in 0..setup.stacks.len() {
            let hero = SeatIndex(seat as u8);
            payout += rotation(
                &setup,
                hero,
                config.opponent,
                OpeningSize::BotDefault,
                Some(candidate),
            )
            .unwrap()
            .0;
        }
        payout
    }
}
