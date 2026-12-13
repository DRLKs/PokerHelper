use super::{check_or_call, hero_legal_actions, raise_to, standard_raise, Engine, Player};
use crate::error::SimError;
use poker_agent::advisor::Recommendation;
use poker_agent::core::card::Card;
use poker_agent::evaluator::fast_eval::{card_bit, evaluate, CardMask};
use poker_agent::math::price::required_equity;
use poker_agent::postflop::narrowing::STRONG_DRAW_OUTS;
use poker_agent::postflop::reading::outs;
use poker_agent::range::combo::DECK_SIZE;
use poker_agent::range::Combo;
use poker_agent::table::{Chips, Street, TableState};
use std::cmp::Ordering;

const HALF_POT_CALL_PRICE: f64 = 0.25;

pub struct Regular;

struct Thresholds {
    call: f64,
    bet: f64,
    raise: f64,
}

impl Player for Regular {
    fn decide(&mut self, view: &TableState) -> Result<Recommendation, SimError> {
        let thresholds = match view.street() {
            Street::Preflop => return Engine.decide(view),
            Street::Flop => Thresholds {
                call: 0.40,
                bet: 0.65,
                raise: 0.90,
            },
            Street::Turn => Thresholds {
                call: 0.52,
                bet: 0.75,
                raise: 0.95,
            },
            Street::River => Thresholds {
                call: 0.62,
                bet: 0.83,
                raise: 0.98,
            },
        };
        thresholds.decide(view)
    }
}

impl Thresholds {
    fn decide(&self, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = hero_legal_actions(view)?;
        let hole = mask(&view.hero_cards());
        let board = mask(view.board());
        let rank = HandRank::on_board(hole, board);
        let draw_outs = outs(hole, board);
        let opponents = view
            .seats()
            .iter()
            .filter(|seat| seat.status.is_in_hand())
            .count()
            - 1;
        let multiway_strength = rank.percentile.powi(opponents as i32);

        if legal.can_check() {
            let semi_bluff = opponents == 1 && draw_outs >= STRONG_DRAW_OUTS;
            if multiway_strength >= self.bet || semi_bluff {
                return Ok(raise_to(view, &legal, Chips(view.total_pot().0 * 2 / 3)));
            }
            return Ok(Recommendation::Check);
        }

        let price = required_equity(legal.to_call, view.total_pot()).fraction();
        let facing_raise = view.hero_seat().committed_this_street > Chips::ZERO;
        if multiway_strength >= self.raise && !facing_raise {
            return Ok(raise_to(view, &legal, standard_raise(view)));
        }
        if view.street() == Street::River && rank.losses == 0 {
            return Ok(check_or_call(&legal, view.hero_seat()));
        }
        let base = if facing_raise { self.bet } else { self.call };
        let call_threshold = (base + price - HALF_POT_CALL_PRICE).min(self.raise);
        let draw_chance = f64::from(draw_outs)
            / (DECK_SIZE - view.board().len() - view.hero_cards().len()) as f64;
        if multiway_strength >= call_threshold || draw_chance >= price {
            return Ok(check_or_call(&legal, view.hero_seat()));
        }
        Ok(Recommendation::Fold)
    }
}

fn mask(cards: &[Card]) -> CardMask {
    cards
        .iter()
        .filter_map(card_bit)
        .fold(0, |mask, bit| mask | (1 << bit))
}

struct HandRank {
    percentile: f64,
    losses: u32,
}

impl HandRank {
    fn on_board(hole: CardMask, board: CardMask) -> Self {
        let known = hole | board;
        let strength = evaluate(known);
        let mut wins = 0;
        let mut ties = 0;
        let mut losses = 0;
        for opponent in Combo::all().map(Combo::mask) {
            if opponent & known != 0 {
                continue;
            }
            match strength.cmp(&evaluate(board | opponent)) {
                Ordering::Greater => wins += 1,
                Ordering::Equal => ties += 1,
                Ordering::Less => losses += 1,
            }
        }
        let points = f64::from(wins) + 0.5 * f64::from(ties);
        Self {
            percentile: points / f64::from(wins + ties + losses),
            losses,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matchup::BLINDS;
    use poker_agent::table::{Seat, SeatIndex, SeatStatus, TableSetup};

    fn seat(committed: u64) -> Seat {
        Seat {
            stack: Chips(1000 - committed),
            committed_this_street: Chips(committed),
            status: SeatStatus::Active,
        }
    }

    #[test]
    fn opens_king_eight_offsuit_on_the_button_but_folds_under_the_gun() {
        let mut setup = TableSetup {
            seats: vec![seat(0), seat(5), seat(10), seat(0), seat(0), seat(0)],
            hero: SeatIndex(3),
            button: SeatIndex(0),
            hero_cards: [Card::new('h', 13), Card::new('s', 8)],
            board: Vec::new(),
            blinds: BLINDS,
            pot_from_previous_streets: Chips::ZERO,
            history: Vec::new(),
        };
        let early = TableState::new(setup.clone()).unwrap();
        assert_eq!(Regular.decide(&early).unwrap(), Recommendation::Fold);
        setup.hero = SeatIndex(0);
        for seat in &mut setup.seats[3..] {
            seat.status = SeatStatus::Folded;
        }
        let button = TableState::new(setup).unwrap();
        assert!(matches!(
            Regular.decide(&button).unwrap(),
            Recommendation::RaiseTo { .. }
        ));
    }

    fn postflop(hole: [&str; 2], board: &str, bet: u64) -> Recommendation {
        let view = TableState::new(TableSetup {
            seats: vec![seat(0), seat(bet)],
            hero: SeatIndex(0),
            button: SeatIndex(0),
            hero_cards: hole.map(|card| card.parse().unwrap()),
            board: board
                .split_whitespace()
                .map(|card| card.parse().unwrap())
                .collect(),
            blinds: BLINDS,
            pot_from_previous_streets: Chips(120),
            history: Vec::new(),
        })
        .unwrap();
        Regular.decide(&view).unwrap()
    }

    #[test]
    fn pocket_fives_slow_down_as_overcards_arrive() {
        let hole = ["5h", "5d"];
        assert_eq!(
            postflop(hole, "Kc 8d 2s", 0),
            Recommendation::BetTo { total: Chips(80) }
        );
        assert_eq!(postflop(hole, "Kc 8d 2s Qh", 0), Recommendation::Check);
        assert_eq!(
            postflop(hole, "Kc 8d 2s Qh", 60),
            Recommendation::Call { amount: Chips(60) }
        );
        assert_eq!(postflop(hole, "Kc 8d 2s Qh 9c", 60), Recommendation::Fold);
    }

    #[test]
    fn semi_bluffs_a_flush_draw_and_only_calls_at_a_good_price() {
        let hole = ["6h", "5h"];
        let board = "Kh 9h 2s Js";
        assert_eq!(
            postflop(hole, board, 0),
            Recommendation::BetTo { total: Chips(80) }
        );
        assert_eq!(
            postflop(hole, board, 20),
            Recommendation::Call { amount: Chips(20) }
        );
        assert_eq!(postflop(hole, board, 120), Recommendation::Fold);
        assert_eq!(postflop(hole, "Kh 9h 2s Js 3c", 0), Recommendation::Check);
    }

    #[test]
    fn raises_with_the_nuts_and_calls_a_forced_split() {
        assert_eq!(
            postflop(["Ah", "Kh"], "Qh Jh Th 2s 3d", 60),
            Recommendation::RaiseTo { total: Chips(180) }
        );
        assert_eq!(
            postflop(["2s", "3d"], "Qh Jh Th Kh Ah", 600),
            Recommendation::Call { amount: Chips(600) }
        );
    }
}
