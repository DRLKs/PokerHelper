use crate::bots::{BotKind, Player};
use crate::error::SimError;
use crate::game::{play_hand, Deal, HandSetup};
use crate::stats::Estimate;
use poker_agent::opponent::PlayerId;
use poker_agent::table::{Blinds, Chips, SeatIndex, TableState};
use rand::rngs::StdRng;
use rand::SeedableRng;
use rayon::prelude::*;
use std::fmt;
use std::str::FromStr;

pub const BLINDS: Blinds = Blinds {
    small: Chips(5),
    big: Chips(10),
    ante: Chips(0),
};
pub const STACK_IN_BIG_BLINDS: u64 = 100;
const HANDS_PER_HUNDRED: f64 = 100.0;
const HERO: usize = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableFormat {
    SixMax,
    HeadsUp,
}

impl TableFormat {
    pub fn seat_count(self) -> usize {
        match self {
            TableFormat::SixMax => 6,
            TableFormat::HeadsUp => 2,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TableFormat::SixMax => "six-max",
            TableFormat::HeadsUp => "heads-up",
        }
    }
}

impl fmt::Display for TableFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl FromStr for TableFormat {
    type Err = String;

    fn from_str(text: &str) -> Result<TableFormat, String> {
        match text {
            "six-max" => Ok(TableFormat::SixMax),
            "heads-up" => Ok(TableFormat::HeadsUp),
            _ => Err(format!(
                "unknown format {text:?}, expected six-max or heads-up"
            )),
        }
    }
}

/// One hero against a table full of copies of one opponent bot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchConfig {
    pub format: TableFormat,
    pub hero: BotKind,
    pub opponent: BotKind,
    /// Decks to deal. Each deck is played once per seat with the players
    /// rotated, so every player gets every seat's cards.
    pub deals: u32,
    pub seed: u64,
    /// Independent groups of decks played in parallel, each with its own
    /// bots. With the same seed and shard count, the deals and the bots'
    /// random choices are the same on any number of threads.
    pub shards: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchResult {
    pub hands: u64,
    /// The hero's win rate in big blinds per 100 hands.
    pub big_blinds_per_100: Estimate,
}

/// Plays the match and measures the hero's win rate.
///
/// # Errors
///
/// Fails on the first hand that fails; see [`play_hand`].
pub fn run_match(config: &MatchConfig) -> Result<MatchResult, SimError> {
    let shards = config.shards.max(1);
    let per_deal_chips: Vec<Vec<f64>> = (0..shards)
        .into_par_iter()
        .map(|shard| play_shard(config, shard, shards))
        .collect::<Result<_, _>>()?;
    let samples: Vec<f64> = per_deal_chips.into_iter().flatten().collect();
    let seat_count = config.format.seat_count();
    let chips_to_big_blinds_per_100 = HANDS_PER_HUNDRED / (seat_count as f64 * BLINDS.big.as_f64());
    Ok(MatchResult {
        hands: samples.len() as u64 * seat_count as u64,
        big_blinds_per_100: Estimate::of(&samples).scaled(chips_to_big_blinds_per_100),
    })
}

/// The hero's chips won on each deck of the shard, summed over every
/// rotation of the players around the table.
fn play_shard(config: &MatchConfig, shard: u32, shards: u32) -> Result<Vec<f64>, SimError> {
    let seat_count = config.format.seat_count();
    let mut players = build_players(config, shard, seat_count);
    let names: Vec<PlayerId> = (0..seat_count)
        .map(|index| PlayerId::Named(player_name(config, index)))
        .collect();
    let mut samples = Vec::new();
    for deal_index in (shard..config.deals).step_by(shards as usize) {
        let mut deal_rng = StdRng::seed_from_u64(deal_seed(config.seed, deal_index));
        let setup = HandSetup {
            stacks: vec![Chips(BLINDS.big.0 * STACK_IN_BIG_BLINDS); seat_count],
            button: SeatIndex((deal_index as usize % seat_count) as u8),
            blinds: BLINDS,
            deal: Deal::shuffled(seat_count, &mut deal_rng),
        };
        let mut hero_chips = 0;
        for rotation in 0..seat_count {
            hero_chips += play_rotation(&setup, rotation, &mut players, &names)?;
        }
        samples.push(hero_chips as f64);
    }
    Ok(samples)
}

fn build_players(config: &MatchConfig, shard: u32, seat_count: usize) -> Vec<Box<dyn Player>> {
    (0..seat_count)
        .map(|index| {
            let kind = if index == HERO {
                config.hero
            } else {
                config.opponent
            };
            let seed = config.seed ^ (u64::from(shard) << 32) ^ index as u64;
            kind.build(seed)
        })
        .collect()
}

fn player_name(config: &MatchConfig, index: usize) -> String {
    if index == HERO {
        format!("hero-{}", config.hero)
    } else {
        format!("{}-{index}", config.opponent)
    }
}

/// SplitMix64, so that neighbouring deal numbers get unrelated seeds.
/// Source: Steele, Lea and Flood, "Fast splittable pseudorandom number
/// generators" (OOPSLA 2014).
fn deal_seed(seed: u64, deal_index: u32) -> u64 {
    let mut mixed = seed.wrapping_add(u64::from(deal_index).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// Plays the deck with player `index` in seat `(index + rotation) % seats`
/// and returns the hero's result in chips.
fn play_rotation(
    setup: &HandSetup,
    rotation: usize,
    players: &mut [Box<dyn Player>],
    names: &[PlayerId],
) -> Result<i64, SimError> {
    let seat_count = players.len();
    let player_in_seat: Vec<usize> = (0..seat_count)
        .map(|seat| (seat + seat_count - rotation) % seat_count)
        .collect();
    let seated_names: Vec<PlayerId> = player_in_seat
        .iter()
        .map(|&index| names[index].clone())
        .collect();
    for player in players.iter_mut() {
        player.sit_down(&seated_names);
    }
    let mut decide =
        |seat: SeatIndex, view: &TableState| players[player_in_seat[seat.index()]].decide(view);
    let outcome = play_hand(setup, &mut decide)?;
    for (seat, &index) in player_in_seat.iter().enumerate() {
        let view = outcome.final_state.view(SeatIndex(seat as u8))?;
        players[index].learn_from_hand(&view, &seated_names);
    }
    let hero_seat = rotation % seat_count;
    Ok(outcome.net[hero_seat])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(format: TableFormat, hero: BotKind, opponent: BotKind, deals: u32) -> MatchConfig {
        MatchConfig {
            format,
            hero,
            opponent,
            deals,
            seed: 11,
            shards: 4,
        }
    }

    #[test]
    fn duplicate_dealing_cancels_out_between_identical_bots() {
        for format in [TableFormat::HeadsUp, TableFormat::SixMax] {
            for (bot, deals) in [(BotKind::CallingStation, 200), (BotKind::Regular, 12)] {
                let result = run_match(&config(format, bot, bot, deals)).unwrap();
                assert_eq!(result.hands, u64::from(deals) * format.seat_count() as u64);
                assert_eq!(result.big_blinds_per_100.mean, 0.0);
                assert_eq!(result.big_blinds_per_100.margin_95, Some(0.0));
            }
        }
    }

    #[test]
    fn the_same_seed_deals_the_same_match() {
        let match_config = config(TableFormat::SixMax, BotKind::Nit, BotKind::Random, 120);
        let first = run_match(&match_config).unwrap();
        let second = run_match(&match_config).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn every_bot_plays_a_short_six_max_match() {
        for opponent in BotKind::ALL {
            let result = run_match(&config(
                TableFormat::SixMax,
                BotKind::EngineWithReads,
                opponent,
                4,
            ));
            assert!(result.is_ok(), "{opponent}: {result:?}");
        }
    }

    #[test]
    fn deal_seeds_differ_for_neighbouring_deals() {
        assert_ne!(deal_seed(1, 0), deal_seed(1, 1));
        assert_ne!(deal_seed(1, 0), deal_seed(2, 0));
    }
}
