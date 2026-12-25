use poker_agent::advisor::{AdviceError, Recommendation};
use poker_agent::math::legal_actions;
use poker_agent::preflop::charts::{ChartAction, OpenerGroup, Seating};
use poker_agent::preflop::sizing::{four_bet_to, use_minimum_four_bet};
use poker_agent::preflop::spot::{classify, PreflopSpot};
use poker_agent::preflop::Charts;
use poker_agent::range::HandClass;
use poker_agent::table::{Chips, Street, TableState};
use poker_sim::bots::BotKind;
use poker_sim::matchup::{MatchConfig, StartingStacks, TableFormat, BLINDS};
use poker_sim::stats::Estimate;
use poker_sim::SimError;
use rayon::prelude::*;
use std::error::Error;

pub fn capped_raise(total: Chips, stack: Chips) -> Recommendation {
    if total.0 > stack.0 / 3 {
        Recommendation::AllIn { total: stack }
    } else {
        Recommendation::RaiseTo { total }
    }
}

pub fn chart_four_bet(
    view: &TableState,
    action: Recommendation,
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
    let Some(bounds) = legal_actions(view, view.hero()).and_then(|legal| legal.raise) else {
        return Ok(action);
    };
    let chart = Charts::embedded()
        .and_then(|charts| {
            charts.versus_three_bet(OpenerGroup::of(opener), Seating::of(opener, three_bettor))
        })
        .map_err(AdviceError::from)?;
    if !HandClass::of(view.hero_cards())
        .is_some_and(|hand| chart.action_for(hand) == ChartAction::Raise)
    {
        return Ok(action);
    }
    let target = if use_minimum_four_bet(view) {
        bounds.min_to
    } else {
        four_bet_to(view.current_bet()).clamp(bounds.min_to, bounds.max_to)
    };
    Ok(capped_raise(target, bounds.max_to))
}

pub fn report(label: &str, values: impl Iterator<Item = i64>) {
    let samples: Vec<_> = values.map(|chips| chips as f64).collect();
    let estimate = Estimate::of(&samples)
        .scaled(100.0 / (TableFormat::SixMax.seat_count() as f64 * BLINDS.big.as_f64()));
    if let Some(margin) = estimate.margin_95 {
        println!("{label:<20} {:+.3} ± {margin:.3} bb/100", estimate.mean);
    }
}

pub fn settings(arguments: &[String]) -> Result<MatchConfig, Box<dyn Error>> {
    let config = replay_settings(arguments)?;
    if config
        .starting_stacks
        .seats()
        .iter()
        .any(|stack| stack.big_blinds() > 40)
    {
        return Err("Use 16 to 40 BB in each seat for the fixed-size experiments.".into());
    }
    Ok(config)
}

pub fn replay_settings(arguments: &[String]) -> Result<MatchConfig, Box<dyn Error>> {
    let [depth, seed, deals, opponent] = arguments else {
        return Err(
            "Supply one or six stack depths in BB, seed, deals and opponent (regular or nit)."
                .into(),
        );
    };
    let mut config = replay_config(seed, deals, opponent)?;
    config.starting_stacks = StartingStacks::parse(TableFormat::SixMax, depth)?;
    if config
        .starting_stacks
        .seats()
        .iter()
        .any(|stack| stack.big_blinds() < 16)
    {
        return Err("Use at least 16 BB per seat.".into());
    }
    Ok(config)
}

pub fn replay_config(
    seed: &str,
    deals: &str,
    opponent: &str,
) -> Result<MatchConfig, Box<dyn Error>> {
    let config = MatchConfig {
        hero: BotKind::Engine,
        opponent: opponent.parse()?,
        starting_stacks: StartingStacks::uniform(TableFormat::SixMax, Default::default()),
        deals: deals.parse()?,
        seed: seed.parse()?,
        shards: 12,
    };
    if !matches!(config.opponent, BotKind::Regular | BotKind::Nit) || config.deals < 2 {
        return Err("Use at least two deals and a regular or nit opponent.".into());
    }
    Ok(config)
}

pub fn run<Outcome: Send>(
    config: &MatchConfig,
    compare_deck: impl Fn(&MatchConfig, u32) -> Result<Outcome, SimError> + Sync,
) -> Result<Vec<Outcome>, Box<dyn Error>> {
    run_with_stacks(config, config.starting_stacks, compare_deck)
}

pub fn run_with_stacks<Outcome: Send>(
    config: &MatchConfig,
    stacks: impl std::fmt::Display,
    compare_deck: impl Fn(&MatchConfig, u32) -> Result<Outcome, SimError> + Sync,
) -> Result<Vec<Outcome>, Box<dyn Error>> {
    let results = (0..config.deals)
        .into_par_iter()
        .map(|index| compare_deck(config, index))
        .collect::<Result<Vec<_>, _>>()?;
    println!(
        "{} against {}, seed {}, {} deals",
        stacks, config.opponent, config.seed, config.deals
    );
    Ok(results)
}
