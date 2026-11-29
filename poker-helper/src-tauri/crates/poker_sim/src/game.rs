use crate::error::SimError;
use poker_agent::advisor::Recommendation;
use poker_agent::core::card::{Card, CLUBS, DIAMONDS, HEARTS, SPADES};
use poker_agent::evaluator::fast_eval::{card_bit, evaluate, CardMask};
use poker_agent::math::{legal_actions, LegalActions};
use poker_agent::table::{
    Blinds, Chips, PlayerAction, Position, RecordedAction, Seat, SeatIndex, SeatStatus, Street,
    TableError, TableSetup, TableState,
};
use rand::seq::SliceRandom;
use rand::Rng;

const BOARD_SIZE: usize = 5;
const STREETS: [Street; 4] = [Street::Preflop, Street::Flop, Street::Turn, Street::River];

/// The cards of one hand: two for every seat and the five board cards,
/// revealed street by street.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deal {
    pub hole_cards: Vec<[Card; 2]>,
    pub board: [Card; BOARD_SIZE],
}

impl Deal {
    pub fn shuffled(seat_count: usize, rng: &mut impl Rng) -> Deal {
        let mut deck = full_deck();
        deck.shuffle(rng);
        let hole_cards = (0..seat_count)
            .map(|seat| [deck[2 * seat], deck[2 * seat + 1]])
            .collect();
        let board_start = 2 * seat_count;
        let mut board = [deck[board_start]; BOARD_SIZE];
        board.copy_from_slice(&deck[board_start..board_start + BOARD_SIZE]);
        Deal { hole_cards, board }
    }
}

fn full_deck() -> Vec<Card> {
    [HEARTS, DIAMONDS, CLUBS, SPADES]
        .into_iter()
        .flat_map(|suit| (2..=14).map(move |rank| Card::new(suit, rank)))
        .collect()
}

/// Everything needed to play one hand. Every seat is dealt in.
#[derive(Clone, Debug)]
pub struct HandSetup {
    pub stacks: Vec<Chips>,
    pub button: SeatIndex,
    pub blinds: Blinds,
    pub deal: Deal,
}

/// Chooses the action for the seat whose view of the table it receives.
pub type Decide<'a> = dyn FnMut(SeatIndex, &TableState) -> Result<Recommendation, SimError> + 'a;

#[derive(Clone, Debug)]
pub struct HandOutcome {
    /// Chips won (positive) or lost (negative) by every seat.
    pub net: Vec<i64>,
    /// The table as it was when the hand ended, before the pot was paid.
    pub final_state: HandState,
}

/// Plays one hand of No-Limit Hold'em from the forced bets to the payout.
///
/// # Errors
///
/// Fails when the setup is not a valid table, when `decide` fails or picks
/// an action the rules do not allow, or when the payout does not add up.
pub fn play_hand(setup: &HandSetup, decide: &mut Decide<'_>) -> Result<HandOutcome, SimError> {
    let mut hand = HandState::start(setup)?;
    for street in STREETS {
        if street != Street::Preflop {
            hand.reveal(street);
        }
        hand.play_betting_round(street, decide)?;
        if hand.players_in_hand() == 1 {
            break;
        }
    }
    let net = hand.settle(&setup.stacks)?;
    Ok(HandOutcome {
        net,
        final_state: hand,
    })
}

/// The table during a hand, from no one's point of view.
#[derive(Clone, Debug)]
pub struct HandState {
    seats: Vec<Seat>,
    button: SeatIndex,
    blinds: Blinds,
    hole_cards: Vec<[Card; 2]>,
    dealt_board: [Card; BOARD_SIZE],
    board: Vec<Card>,
    pot_from_previous_streets: Chips,
    history: Vec<RecordedAction>,
    contributed: Vec<Chips>,
}

enum Applied {
    BetUnchanged,
    BetIncreased,
}

impl HandState {
    /// The table as `seat` sees it, with its own cards as the hero's.
    pub fn view(&self, seat: SeatIndex) -> Result<TableState, TableError> {
        let hero_cards = *self
            .hole_cards
            .get(seat.index())
            .ok_or(TableError::SeatOutOfRange(seat))?;
        TableState::new(TableSetup {
            seats: self.seats.clone(),
            button: self.button,
            hero: seat,
            hero_cards,
            board: self.board.clone(),
            blinds: self.blinds,
            pot_from_previous_streets: self.pot_from_previous_streets,
            history: self.history.clone(),
        })
    }

    pub fn history(&self) -> &[RecordedAction] {
        &self.history
    }

    pub fn seat_count(&self) -> usize {
        self.seats.len()
    }

    fn start(setup: &HandSetup) -> Result<HandState, SimError> {
        let seats = setup
            .stacks
            .iter()
            .map(|&stack| Seat {
                stack,
                committed_this_street: Chips::ZERO,
                status: SeatStatus::Active,
            })
            .collect();
        let mut hand = HandState {
            seats,
            button: setup.button,
            blinds: setup.blinds,
            hole_cards: setup.deal.hole_cards.clone(),
            dealt_board: setup.deal.board,
            board: Vec::with_capacity(BOARD_SIZE),
            pot_from_previous_streets: Chips::ZERO,
            history: Vec::new(),
            contributed: vec![Chips::ZERO; setup.stacks.len()],
        };
        hand.post_forced_bets()?;
        Ok(hand)
    }

    fn post_forced_bets(&mut self) -> Result<(), SimError> {
        let table = self.view(self.button)?;
        let small_blind_seat =
            seat_in_position(&table, Position::SmallBlind).unwrap_or(self.button);
        let big_blind_seat =
            seat_in_position(&table, Position::BigBlind).ok_or(TableError::WrongPlayerCount(1))?;
        for index in 0..self.seats.len() {
            let ante = self.take_from_stack(SeatIndex(index as u8), self.blinds.ante);
            self.pot_from_previous_streets += ante;
        }
        self.commit(small_blind_seat, self.blinds.small);
        self.commit(big_blind_seat, self.blinds.big);
        Ok(())
    }

    fn take_from_stack(&mut self, seat: SeatIndex, amount: Chips) -> Chips {
        let player = &mut self.seats[seat.index()];
        let paid = amount.min(player.stack);
        player.stack = player.stack - paid;
        if player.stack == Chips::ZERO {
            player.status = SeatStatus::AllIn;
        }
        self.contributed[seat.index()] += paid;
        paid
    }

    fn commit(&mut self, seat: SeatIndex, amount: Chips) {
        let paid = self.take_from_stack(seat, amount);
        self.seats[seat.index()].committed_this_street += paid;
    }

    fn current_bet(&self) -> Chips {
        self.seats
            .iter()
            .map(|seat| seat.committed_this_street)
            .max()
            .unwrap_or(Chips::ZERO)
    }

    fn players_in_hand(&self) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.status.is_in_hand())
            .count()
    }

    fn reveal(&mut self, street: Street) {
        let pot_this_street: Chips = self
            .seats
            .iter()
            .map(|seat| seat.committed_this_street)
            .sum();
        self.pot_from_previous_streets += pot_this_street;
        for seat in &mut self.seats {
            seat.committed_this_street = Chips::ZERO;
        }
        let revealed = self.board.len();
        self.board
            .extend_from_slice(&self.dealt_board[revealed..street.board_len()]);
    }

    fn needs_to_act(&self, seat: SeatIndex, has_acted: &[bool]) -> bool {
        let player = &self.seats[seat.index()];
        if !player.status.can_act() {
            return false;
        }
        let owes_chips = player.committed_this_street < self.current_bet();
        let someone_else_can_act = self
            .seats
            .iter()
            .enumerate()
            .any(|(index, other)| index != seat.index() && other.status.can_act());
        match (owes_chips, someone_else_can_act) {
            (true, _) => true,
            (false, true) => !has_acted[seat.index()],
            (false, false) => false,
        }
    }

    fn play_betting_round(
        &mut self,
        street: Street,
        decide: &mut Decide<'_>,
    ) -> Result<(), SimError> {
        let order: Vec<SeatIndex> = self
            .view(self.button)?
            .seats_in_action_order(street)
            .into_iter()
            .map(|(seat, _)| seat)
            .collect();
        let mut has_acted = vec![false; self.seats.len()];
        loop {
            let mut someone_acted = false;
            for &seat in &order {
                if self.players_in_hand() == 1 {
                    return Ok(());
                }
                if !self.needs_to_act(seat, &has_acted) {
                    continue;
                }
                let view = self.view(seat)?;
                let legal = legal_actions(&view, seat).ok_or(TableError::SeatOutOfRange(seat))?;
                let recommendation = decide(seat, &view)?;
                let applied = self.apply(seat, street, recommendation, &legal)?;
                if let Applied::BetIncreased = applied {
                    has_acted.fill(false);
                }
                has_acted[seat.index()] = true;
                someone_acted = true;
            }
            if !someone_acted {
                return Ok(());
            }
        }
    }

    fn apply(
        &mut self,
        seat: SeatIndex,
        street: Street,
        recommendation: Recommendation,
        legal: &LegalActions,
    ) -> Result<Applied, SimError> {
        let illegal = SimError::IllegalAction {
            seat,
            recommendation,
            legal: *legal,
        };
        let player = self.seats[seat.index()];
        let all_in_to = player.committed_this_street + player.stack;
        let current_bet = self.current_bet();
        let action = match recommendation {
            Recommendation::Fold => {
                self.seats[seat.index()].status = SeatStatus::Folded;
                PlayerAction::Fold
            }
            Recommendation::Check if legal.can_check() => PlayerAction::Check,
            Recommendation::Check => return Err(illegal),
            Recommendation::Call { amount } if !legal.can_check() && amount == legal.to_call => {
                self.commit(seat, amount);
                PlayerAction::Call {
                    to: self.seats[seat.index()].committed_this_street,
                }
            }
            Recommendation::Call { .. } => return Err(illegal),
            Recommendation::BetTo { total } if current_bet == Chips::ZERO => {
                self.raise_to(seat, total, legal).ok_or(illegal)?;
                PlayerAction::Bet { to: total }
            }
            Recommendation::RaiseTo { total } if current_bet > Chips::ZERO => {
                self.raise_to(seat, total, legal).ok_or(illegal)?;
                PlayerAction::Raise { to: total }
            }
            Recommendation::BetTo { .. } | Recommendation::RaiseTo { .. } => return Err(illegal),
            Recommendation::AllIn { total } if total != all_in_to => return Err(illegal),
            Recommendation::AllIn { total } if total <= current_bet => {
                self.commit(seat, legal.to_call);
                PlayerAction::Call { to: total }
            }
            Recommendation::AllIn { total } => {
                self.raise_to(seat, total, legal).ok_or(illegal)?;
                aggressive_action(current_bet, total)
            }
        };
        self.history.push(RecordedAction {
            seat,
            street,
            action,
        });
        Ok(if self.current_bet() > current_bet {
            Applied::BetIncreased
        } else {
            Applied::BetUnchanged
        })
    }

    fn raise_to(&mut self, seat: SeatIndex, total: Chips, legal: &LegalActions) -> Option<()> {
        let bounds = legal.raise?;
        if total < bounds.min_to || total > bounds.max_to {
            return None;
        }
        let committed = self.seats[seat.index()].committed_this_street;
        self.commit(seat, total - committed);
        Some(())
    }

    fn settle(&self, starting_stacks: &[Chips]) -> Result<Vec<i64>, SimError> {
        let winnings = if self.players_in_hand() == 1 {
            self.pay_last_player()
        } else {
            self.pay_showdown()
        };
        let net: Vec<i64> = self
            .seats
            .iter()
            .zip(&winnings)
            .zip(starting_stacks)
            .map(|((seat, won), start)| (seat.stack + *won).0 as i64 - start.0 as i64)
            .collect();
        let difference: i64 = net.iter().sum();
        if difference != 0 {
            return Err(SimError::ChipsNotConserved { difference });
        }
        Ok(net)
    }

    fn pay_last_player(&self) -> Vec<Chips> {
        let pot: Chips = self.contributed.iter().copied().sum();
        self.seats
            .iter()
            .map(|seat| {
                if seat.status.is_in_hand() {
                    pot
                } else {
                    Chips::ZERO
                }
            })
            .collect()
    }

    /// Splits the pot into a main pot and side pots, one for each distinct
    /// amount put in by a player still in the hand, and gives each to the
    /// best hand among the players who paid into all of it.
    fn pay_showdown(&self) -> Vec<Chips> {
        let strengths: Vec<Option<u32>> = self
            .seats
            .iter()
            .zip(&self.hole_cards)
            .map(|(seat, cards)| {
                seat.status
                    .is_in_hand()
                    .then(|| evaluate(mask_of(cards) | mask_of(&self.dealt_board)))
            })
            .collect();
        let mut levels: Vec<Chips> = self
            .contributed
            .iter()
            .zip(&strengths)
            .filter(|(_, strength)| strength.is_some())
            .map(|(contributed, _)| *contributed)
            .collect();
        levels.sort_unstable();
        levels.dedup();

        let mut winnings = vec![Chips::ZERO; self.seats.len()];
        let mut previous_level = Chips::ZERO;
        for level in levels {
            let pot: Chips = self
                .contributed
                .iter()
                .map(|contributed| (*contributed).min(level).saturating_sub(previous_level))
                .sum();
            let best = (0..self.seats.len())
                .filter(|&index| self.contributed[index] >= level)
                .filter_map(|index| strengths[index])
                .max();
            let winners: Vec<usize> = self
                .seats_from_left_of_button()
                .filter(|&index| self.contributed[index] >= level)
                .filter(|&index| best.is_some() && strengths[index] == best)
                .collect();
            share_pot(pot, &winners, &mut winnings);
            previous_level = level;
        }
        winnings
    }

    fn seats_from_left_of_button(&self) -> impl Iterator<Item = usize> + '_ {
        let count = self.seats.len();
        (1..=count).map(move |offset| (self.button.index() + offset) % count)
    }
}

/// Splits `pot` evenly; the odd chips go one each to the first winners
/// clockwise from the button.
fn share_pot(pot: Chips, winners: &[usize], winnings: &mut [Chips]) {
    if winners.is_empty() {
        return;
    }
    let count = winners.len() as u64;
    let share = pot.0 / count;
    let odd_chips = (pot.0 % count) as usize;
    for (position, &winner) in winners.iter().enumerate() {
        let odd_chip = u64::from(position < odd_chips);
        winnings[winner] += Chips(share + odd_chip);
    }
}

fn aggressive_action(current_bet: Chips, total: Chips) -> PlayerAction {
    if current_bet == Chips::ZERO {
        PlayerAction::Bet { to: total }
    } else {
        PlayerAction::Raise { to: total }
    }
}

fn seat_in_position(table: &TableState, position: Position) -> Option<SeatIndex> {
    table
        .seats_in_action_order(Street::Preflop)
        .into_iter()
        .find(|&(_, seat_position)| seat_position == position)
        .map(|(seat, _)| seat)
}

fn mask_of(cards: &[Card]) -> CardMask {
    cards
        .iter()
        .map(|card| 1 << card_bit(card).expect("dealt cards come from the 52-card deck"))
        .fold(0, |mask, bit| mask | bit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    fn cards(text: &str) -> Vec<Card> {
        text.split_whitespace()
            .map(|card| card.parse().unwrap())
            .collect()
    }

    fn deal(hole_cards: &[&str], board: &str) -> Deal {
        Deal {
            hole_cards: hole_cards
                .iter()
                .map(|pair| {
                    let pair = cards(pair);
                    [pair[0], pair[1]]
                })
                .collect(),
            board: cards(board).try_into().unwrap(),
        }
    }

    fn setup(stacks: &[u64], button: u8, deal: Deal) -> HandSetup {
        HandSetup {
            stacks: stacks.iter().map(|&stack| Chips(stack)).collect(),
            button: SeatIndex(button),
            blinds: Blinds {
                small: Chips(5),
                big: Chips(10),
                ante: Chips::ZERO,
            },
            deal,
        }
    }

    fn check_or_call(_: SeatIndex, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = legal_actions(view, view.hero()).unwrap();
        Ok(if legal.can_check() {
            Recommendation::Check
        } else {
            Recommendation::Call {
                amount: legal.to_call,
            }
        })
    }

    fn shove_or_call(_: SeatIndex, view: &TableState) -> Result<Recommendation, SimError> {
        let legal = legal_actions(view, view.hero()).unwrap();
        Ok(match legal.raise {
            Some(bounds) => Recommendation::AllIn {
                total: bounds.max_to,
            },
            None if legal.can_check() => Recommendation::Check,
            None => Recommendation::Call {
                amount: legal.to_call,
            },
        })
    }

    const THREE_HANDS: [&str; 3] = ["Ah Ad", "Kh Kd", "Qh Qd"];
    const DRY_BOARD: &str = "2c 7s 9d Jc 3h";

    #[test]
    fn everyone_folding_gives_the_blinds_to_the_big_blind() {
        let mut fold = |_: SeatIndex, _: &TableState| Ok(Recommendation::Fold);
        let hand = setup(&[1000, 1000, 1000], 0, deal(&THREE_HANDS, DRY_BOARD));
        let outcome = play_hand(&hand, &mut fold).unwrap();
        assert_eq!(outcome.net, [0, -5, 5]);
        assert_eq!(outcome.final_state.history().len(), 2);
    }

    #[test]
    fn heads_up_the_button_posts_the_small_blind_and_acts_first() {
        let mut first_actor = None;
        let mut fold = |seat: SeatIndex, _: &TableState| {
            first_actor.get_or_insert(seat);
            Ok(Recommendation::Fold)
        };
        let hand = setup(&[1000, 1000], 1, deal(&THREE_HANDS[..2], DRY_BOARD));
        let outcome = play_hand(&hand, &mut fold).unwrap();
        assert_eq!(first_actor, Some(SeatIndex(1)));
        assert_eq!(outcome.net, [5, -5]);
    }

    #[test]
    fn checking_down_goes_to_showdown_and_the_best_hand_wins() {
        let hand = setup(&[1000, 1000, 1000], 0, deal(&THREE_HANDS, DRY_BOARD));
        let outcome = play_hand(&hand, &mut check_or_call).unwrap();
        assert_eq!(outcome.net, [20, -10, -10]);
        assert_eq!(
            outcome.final_state.view(SeatIndex(0)).unwrap().street(),
            Street::River
        );
    }

    #[test]
    fn side_pots_pay_each_player_only_what_they_covered() {
        let hand = setup(
            &[300, 100, 200],
            0,
            deal(&["Qh Qd", "Ah Ad", "Kh Kd"], DRY_BOARD),
        );
        let outcome = play_hand(&hand, &mut shove_or_call).unwrap();
        assert_eq!(outcome.net, [-200, 200, 0]);
    }

    #[test]
    fn a_split_pot_gives_the_odd_chip_left_of_the_button() {
        let blinds = Blinds {
            small: Chips(5),
            big: Chips(10),
            ante: Chips(1),
        };
        let mut hand = setup(
            &[1000, 1000, 1000],
            0,
            deal(&["2h 3d", "4h 5d", "4c 5s"], "6c 7d 8s Kh 2c"),
        );
        hand.blinds = blinds;
        let outcome = play_hand(&hand, &mut check_or_call).unwrap();
        assert_eq!(outcome.net, [-11, 6, 5]);
    }

    #[test]
    fn rejects_a_raise_below_the_minimum() {
        let mut min_raise_minus_one = |_: SeatIndex, view: &TableState| {
            let bounds = legal_actions(view, view.hero()).unwrap().raise.unwrap();
            Ok(Recommendation::RaiseTo {
                total: Chips(bounds.min_to.0 - 1),
            })
        };
        let hand = setup(&[1000, 1000, 1000], 0, deal(&THREE_HANDS, DRY_BOARD));
        let error = play_hand(&hand, &mut min_raise_minus_one).unwrap_err();
        assert!(matches!(error, SimError::IllegalAction { .. }));
    }

    #[test]
    fn random_play_always_conserves_chips() {
        let mut rng = StdRng::seed_from_u64(7);
        for hand_number in 0..300 {
            let seat_count = 2 + hand_number % 5;
            let stacks: Vec<u64> = (0..seat_count).map(|_| rng.gen_range(20..2000)).collect();
            let mut hand = setup(
                &stacks,
                (hand_number % seat_count) as u8,
                Deal::shuffled(seat_count, &mut rng),
            );
            hand.blinds.ante = Chips((hand_number % 3) as u64);
            let mut decision_rng = StdRng::seed_from_u64(hand_number as u64);
            let mut random =
                |_: SeatIndex, view: &TableState| Ok(random_legal_action(view, &mut decision_rng));
            let outcome = play_hand(&hand, &mut random).unwrap();
            assert_eq!(outcome.net.iter().sum::<i64>(), 0);
        }
    }

    fn random_legal_action(view: &TableState, rng: &mut StdRng) -> Recommendation {
        let legal = legal_actions(view, view.hero()).unwrap();
        let hero = view.hero_seat();
        let all_in_to = hero.committed_this_street + hero.stack;
        match (rng.gen_range(0..4), legal.raise) {
            (0, _) if !legal.can_check() => Recommendation::Fold,
            (1, Some(bounds)) => {
                let total = Chips(rng.gen_range(bounds.min_to.0..=bounds.max_to.0));
                if total == all_in_to {
                    Recommendation::AllIn { total }
                } else if view.current_bet() == Chips::ZERO {
                    Recommendation::BetTo { total }
                } else {
                    Recommendation::RaiseTo { total }
                }
            }
            _ if legal.can_check() => Recommendation::Check,
            _ if legal.to_call == hero.stack => Recommendation::AllIn { total: all_in_to },
            _ => Recommendation::Call {
                amount: legal.to_call,
            },
        }
    }
}
