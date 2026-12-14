mod regular;

pub use regular::Regular;

use crate::error::SimError;
use poker_agent::advisor::{recommend_with_seed, Recommendation};
use poker_agent::core::card::Card;
use poker_agent::core::community_cards::CommunityCards;
use poker_agent::core::hand::Hand;
use poker_agent::evaluator::decision::make_decision;
use poker_agent::evaluator::fast_eval::{card_bit, category, evaluate, CardMask, PAIR, TWO_PAIR};
use poker_agent::evaluator::game_state::{CvState, OpponentState, PokerAction};
use poker_agent::math::{legal_actions, LegalActions};
use poker_agent::opponent::{OpponentBook, PlayerId, TableReads};
use poker_agent::range::{preflop_strength_order, HandClass, MonteCarloSeed};
use poker_agent::table::{Chips, Seat, Street, TableError, TableState};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

const OLD_ENGINE_ITERATIONS: u32 = 5_000;
const NIT_OPENING_SHARE: f64 = 0.12;
const NIT_CALLING_SHARE: f64 = 0.08;
const NIT_RE_RAISING_SHARE: f64 = 0.04;
const MANIAC_RAISING_SHARE: f64 = 0.7;
const MANIAC_AGGRESSION: f64 = 0.7;
const STARTING_HAND_CLASSES: f64 = 169.0;

/// A seat at the simulated table.
pub trait Player {
    /// Picks the action for the hero of `view`.
    ///
    /// # Errors
    ///
    /// Fails when the bot cannot decide, for example when the engine fails.
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError>;

    /// Called before every hand with who sits in each seat.
    fn sit_down(&mut self, _players: &[PlayerId]) {}

    /// Called after every hand with the table from this player's seat.
    fn learn_from_hand(&mut self, _view: &TableState, _players: &[PlayerId]) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotKind {
    Random,
    CallingStation,
    Nit,
    Maniac,
    Regular,
    OldEngine,
    Engine,
    EngineWithReads,
}

impl BotKind {
    pub const ALL: [BotKind; 8] = [
        BotKind::Random,
        BotKind::CallingStation,
        BotKind::Nit,
        BotKind::Maniac,
        BotKind::Regular,
        BotKind::OldEngine,
        BotKind::Engine,
        BotKind::EngineWithReads,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BotKind::Random => "random",
            BotKind::CallingStation => "calling-station",
            BotKind::Nit => "nit",
            BotKind::Maniac => "maniac",
            BotKind::Regular => "regular",
            BotKind::OldEngine => "old-engine",
            BotKind::Engine => "engine",
            BotKind::EngineWithReads => "engine-reads",
        }
    }

    /// A new bot of this kind. `seed` drives the bots that play at random.
    pub fn build(self, seed: u64) -> Box<dyn Player> {
        match self {
            BotKind::Random => Box::new(RandomBot::new(seed)),
            BotKind::CallingStation => Box::new(CallingStation),
            BotKind::Nit => Box::new(Nit),
            BotKind::Maniac => Box::new(Maniac::new(seed)),
            BotKind::Regular => Box::new(Regular),
            BotKind::OldEngine => Box::new(OldEngine),
            BotKind::Engine => Box::new(Engine),
            BotKind::EngineWithReads => Box::new(EngineWithReads::default()),
        }
    }
}

impl fmt::Display for BotKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownBot(pub String);

impl fmt::Display for UnknownBot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = BotKind::ALL.iter().map(|kind| kind.name()).collect();
        write!(
            formatter,
            "unknown bot {:?}, expected one of {}",
            self.0,
            names.join(", ")
        )
    }
}

impl std::error::Error for UnknownBot {}

impl FromStr for BotKind {
    type Err = UnknownBot;

    fn from_str(text: &str) -> Result<BotKind, UnknownBot> {
        BotKind::ALL
            .into_iter()
            .find(|kind| kind.name() == text)
            .ok_or_else(|| UnknownBot(text.to_string()))
    }
}

/// The legal actions of the hero, who is always the player asked to act.
fn hero_legal_actions(view: &TableState) -> Result<LegalActions, SimError> {
    legal_actions(view, view.hero()).ok_or(SimError::Table(TableError::SeatOutOfRange(view.hero())))
}

fn all_in_total(hero: &Seat) -> Chips {
    hero.committed_this_street + hero.stack
}

fn check_or_call(legal: &LegalActions, hero: &Seat) -> Recommendation {
    if legal.can_check() {
        Recommendation::Check
    } else if legal.to_call == hero.stack {
        Recommendation::AllIn {
            total: all_in_total(hero),
        }
    } else {
        Recommendation::Call {
            amount: legal.to_call,
        }
    }
}

fn check_or_fold(legal: &LegalActions) -> Recommendation {
    if legal.can_check() {
        Recommendation::Check
    } else {
        Recommendation::Fold
    }
}

/// Bets or raises to `target`, kept within the legal sizes. Calls or
/// checks when raising is not allowed.
fn raise_to(view: &TableState, legal: &LegalActions, target: Chips) -> Recommendation {
    let hero = view.hero_seat();
    let Some(bounds) = legal.raise else {
        return check_or_call(legal, hero);
    };
    let total = target.clamp(bounds.min_to, bounds.max_to);
    if total == all_in_total(hero) {
        Recommendation::AllIn { total }
    } else if view.current_bet() == Chips::ZERO {
        Recommendation::BetTo { total }
    } else {
        Recommendation::RaiseTo { total }
    }
}

/// A raise to three times the current bet, or a pot-sized bet after the
/// flop when nobody has bet.
fn standard_raise(view: &TableState) -> Chips {
    let current_bet = view.current_bet();
    if current_bet == Chips::ZERO {
        view.total_pot()
    } else {
        Chips(current_bet.0 * 3)
    }
}

/// Share of starting hands at least as strong as the hero's, from 0 (aces)
/// to 1 (the weakest hand).
fn preflop_rank(cards: [Card; 2]) -> f64 {
    let Some(class) = HandClass::of(cards) else {
        return 1.0;
    };
    let position = preflop_strength_order()
        .iter()
        .position(|&ranked| ranked == class)
        .unwrap_or(preflop_strength_order().len());
    (position as f64 + 1.0) / STARTING_HAND_CLASSES
}

/// The made-hand category of the hero's cards with the board.
fn made_hand(view: &TableState) -> u32 {
    let mask: CardMask = view
        .hero_cards()
        .iter()
        .chain(view.board())
        .filter_map(card_bit)
        .fold(0, |mask, bit| mask | (1 << bit));
    category(evaluate(mask))
}

fn facing_a_raise(view: &TableState) -> bool {
    view.current_bet() > view.big_blind()
}

/// Bets or raises a random legal amount, checks, calls or folds, each with
/// the same chance. Never folds when checking is free.
pub struct RandomBot {
    rng: StdRng,
}

impl RandomBot {
    pub fn new(seed: u64) -> RandomBot {
        RandomBot {
            rng: StdRng::seed_from_u64(seed),
        }
    }
}

impl Player for RandomBot {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        let hero = view.hero_seat();
        let choice = self.rng.gen_range(0..3);
        Ok(match (choice, legal.raise) {
            (0, Some(bounds)) => {
                let pot_sized = (view.current_bet() + view.total_pot()).max(bounds.min_to);
                let target = Chips(self.rng.gen_range(bounds.min_to.0..=pot_sized.0));
                raise_to(view, &legal, target)
            }
            (1, _) if !legal.can_check() => Recommendation::Fold,
            _ => check_or_call(&legal, hero),
        })
    }
}

/// Checks or calls every bet and never raises.
pub struct CallingStation;

impl Player for CallingStation {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        Ok(check_or_call(&legal, view.hero_seat()))
    }
}

/// Plays about one hand in eight and only bets with two pair or better.
pub struct Nit;

impl Nit {
    fn preflop(view: &TableState, legal: &LegalActions) -> Recommendation {
        let rank = preflop_rank(view.hero_cards());
        let hero = view.hero_seat();
        match (facing_a_raise(view), rank) {
            (true, rank) if rank <= NIT_RE_RAISING_SHARE => {
                raise_to(view, legal, standard_raise(view))
            }
            (true, rank) if rank <= NIT_CALLING_SHARE => check_or_call(legal, hero),
            (false, rank) if rank <= NIT_OPENING_SHARE => {
                raise_to(view, legal, standard_raise(view))
            }
            _ => check_or_fold(legal),
        }
    }

    fn postflop(view: &TableState, legal: &LegalActions) -> Recommendation {
        let hand = made_hand(view);
        let small_bet = legal.to_call.0 * 2 <= view.total_pot().0;
        if hand >= TWO_PAIR {
            let three_quarters_pot = Chips(view.current_bet().0 + view.total_pot().0 * 3 / 4);
            return raise_to(view, legal, three_quarters_pot);
        }
        if hand == PAIR && small_bet {
            return check_or_call(legal, view.hero_seat());
        }
        check_or_fold(legal)
    }
}

impl Player for Nit {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        Ok(match view.street() {
            Street::Preflop => Nit::preflop(view, &legal),
            Street::Flop | Street::Turn | Street::River => Nit::postflop(view, &legal),
        })
    }
}

/// Raises most hands preflop, bets the pot most of the time after the flop
/// and almost never folds.
pub struct Maniac {
    rng: StdRng,
}

impl Maniac {
    pub fn new(seed: u64) -> Maniac {
        Maniac {
            rng: StdRng::seed_from_u64(seed),
        }
    }
}

impl Player for Maniac {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        let hero = view.hero_seat();
        let wants_to_raise = match view.street() {
            Street::Preflop => preflop_rank(view.hero_cards()) <= MANIAC_RAISING_SHARE,
            Street::Flop | Street::Turn | Street::River => self.rng.gen_bool(MANIAC_AGGRESSION),
        };
        if wants_to_raise {
            return Ok(raise_to(view, &legal, standard_raise(view)));
        }
        Ok(check_or_call(&legal, hero))
    }
}

/// `make_decision` from before the strategy engine: all-in with more than
/// 50% equity against random hands, otherwise fold (or check when free).
pub struct OldEngine;

impl Player for OldEngine {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        let opponents = view
            .opponents_in_hand(view.hero())
            .into_iter()
            .map(|_| OpponentState { opponent_bet: 0.0 })
            .collect();
        let state = CvState {
            status: "playing".to_string(),
            small_blind: view.blinds().small.as_f64(),
            pot: view.total_pot().as_f64(),
            opponents,
            hand: Hand::new(view.hero_cards()),
            community_cards: CommunityCards::new(view.board().to_vec()),
        };
        let action = make_decision(state, OLD_ENGINE_ITERATIONS).map_err(SimError::OldEngine)?;
        let hero = view.hero_seat();
        Ok(match action {
            PokerAction::Fold => check_or_fold(&legal),
            PokerAction::Check | PokerAction::Call => check_or_call(&legal, hero),
            PokerAction::Bet(_) | PokerAction::Raise(_) => {
                raise_to(view, &legal, all_in_total(hero))
            }
        })
    }
}

/// A Monte Carlo seed that depends only on what the player sees, so a
/// player in the same spot of the same deck decides the same way in every
/// rotation and on every run.
fn seed_of(view: &TableState) -> MonteCarloSeed {
    let mut hasher = DefaultHasher::new();
    view.hash(&mut hasher);
    MonteCarloSeed::Fixed(hasher.finish())
}

/// The strategy engine with no reads on the opponents.
pub struct Engine;

impl Player for Engine {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        recommend_with_seed(view, &TableReads::none(), seed_of(view)).map_err(SimError::from)
    }
}

/// The strategy engine with reads it builds from every hand it plays.
#[derive(Default)]
pub struct EngineWithReads {
    book: OpponentBook,
    players: Vec<PlayerId>,
}

impl Player for EngineWithReads {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let reads = self.book.reads(&self.players);
        recommend_with_seed(view, &reads, seed_of(view)).map_err(SimError::from)
    }

    fn sit_down(&mut self, players: &[PlayerId]) {
        self.players = players.to_vec();
    }

    fn learn_from_hand(&mut self, view: &TableState, players: &[PlayerId]) {
        self.book.record_hand(view, players);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_bot_name() {
        for kind in BotKind::ALL {
            assert_eq!(kind.name().parse::<BotKind>(), Ok(kind));
        }
        assert!("shark".parse::<BotKind>().is_err());
    }

    #[test]
    fn preflop_rank_puts_aces_first_and_seven_deuce_last() {
        let aces = [Card::new('h', 14), Card::new('d', 14)];
        let seven_deuce = [Card::new('h', 7), Card::new('d', 2)];
        assert!(preflop_rank(aces) < 0.01);
        assert!(preflop_rank(seven_deuce) > 0.95);
    }
}
