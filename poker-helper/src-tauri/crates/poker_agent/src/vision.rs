use crate::table::{
    snapshot::SNAPSHOT_VERSION, Blinds, Chips, Position, Seat, SeatIndex, SeatStatus, SnapshotSeat,
    Street, TableSnapshot, TableState,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Observation {
    table: Option<SixSeatTable>,
    hero_candidate: Option<[String; 2]>,
    board_candidate: Option<Vec<String>>,
    displayed_pot: Option<String>,
    call: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SixSeatTable {
    seats: [SeatReading; 6],
    hero_seat: Option<SeatIndex>,
    button_seat: Option<SeatIndex>,
    collected_pot: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SeatReading {
    stack: Option<String>,
    bet: Option<String>,
    evidence: Evidence,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Evidence {
    CardsVisible,
    Occupied,
    Dimmed,
    Empty,
    Unknown,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableReview {
    street: Street,
    blinds: Blinds,
    statuses: [SeatStatus; 6],
}

#[derive(Clone, Copy)]
enum Unit {
    Chips,
    Cents,
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn whole_amount(text: &str) -> Option<u64> {
    let mut groups = text.split(',');
    let first = groups.next()?;
    if !digits(first) || (text.contains(',') && first.len() > 3) {
        return None;
    }
    if !groups.all(|group| group.len() == 3 && digits(group)) {
        return None;
    }
    text.replace(',', "").parse().ok()
}

impl Unit {
    fn parse(self, text: &str) -> Option<Chips> {
        if text == "0" {
            return Some(Chips::ZERO);
        }
        match self {
            Self::Chips => whole_amount(text).map(Chips),
            Self::Cents => {
                let dollars = text.strip_prefix('$')?;
                let (whole, fraction) = match dollars.split_once('.') {
                    None => (dollars, 0),
                    Some((whole, part)) if digits(part) && part.len() <= 2 => {
                        let amount = part.parse::<u64>().ok()?;
                        (whole, if part.len() == 1 { amount * 10 } else { amount })
                    }
                    Some(_) => return None,
                };
                whole_amount(whole)?
                    .checked_mul(100)?
                    .checked_add(fraction)
                    .map(Chips)
            }
        }
    }

    fn amount(self, text: Option<&str>, field: &str) -> Result<Chips, String> {
        let value = text.ok_or_else(|| format!("Missing {field}."))?;
        if value.ends_with("bb") {
            return Err(format!(
                "The {field} in big blinds can be rounded. Use exact chip amounts."
            ));
        }
        self.parse(value)
            .ok_or_else(|| format!("Invalid amount or inconsistent units for {field}."))
    }
}

impl SeatReading {
    fn reviewed(&self, unit: Unit, status: SeatStatus) -> Result<SnapshotSeat, String> {
        if status == SeatStatus::Empty
            && matches!(self.evidence, Evidence::Empty | Evidence::Unknown)
        {
            return Ok(SnapshotSeat {
                seat: Seat {
                    stack: Chips::ZERO,
                    committed_this_street: Chips::ZERO,
                    status: SeatStatus::Empty,
                },
                name: None,
            });
        }
        let compatible = match self.evidence {
            Evidence::Unknown => true,
            Evidence::CardsVisible => matches!(status, SeatStatus::Active | SeatStatus::AllIn),
            Evidence::Dimmed => matches!(status, SeatStatus::Folded | SeatStatus::SittingOut),
            Evidence::Occupied => status != SeatStatus::Empty,
            Evidence::Empty => false,
        };
        if !compatible {
            return Err("The seat status conflicts with the screenshot.".into());
        }
        let stack = unit.amount(self.stack.as_deref(), "stack")?;
        let committed_this_street = unit.amount(self.bet.as_deref(), "bet")?;
        if (status == SeatStatus::AllIn) != (stack == Chips::ZERO)
            || (status == SeatStatus::SittingOut && committed_this_street != Chips::ZERO)
        {
            return Err("Check the seat status, stack and bet.".into());
        }
        Ok(SnapshotSeat {
            seat: Seat {
                stack,
                committed_this_street,
                status,
            },
            name: None,
        })
    }
}

impl Observation {
    fn table(&self) -> Result<&SixSeatTable, String> {
        self.table
            .as_ref()
            .ok_or_else(|| "No supported six-seat layout.".into())
    }

    fn unit(&self) -> Unit {
        match self.displayed_pot.as_deref() {
            Some(amount) if amount.starts_with('$') => Unit::Cents,
            _ => Unit::Chips,
        }
    }

    fn earlier_pot_for_statuses(
        &self,
        statuses: Option<&[SeatStatus; 6]>,
    ) -> Result<Chips, String> {
        let table = self.table()?;
        let unit = self.unit();
        let mut pot = unit.amount(self.displayed_pot.as_deref(), "displayed pot")?;
        for (index, reading) in table.seats.iter().enumerate() {
            let confirmed_empty = statuses.is_some_and(|list| list[index] == SeatStatus::Empty);
            if (reading.evidence == Evidence::Empty || confirmed_empty) && reading.bet.is_none() {
                continue;
            }
            let bet = unit.amount(
                reading.bet.as_deref(),
                &format!("bet at seat {}", index + 1),
            )?;
            pot = Chips(
                pot.0
                    .checked_sub(bet.0)
                    .ok_or("Bets exceed the displayed pot.")?,
            );
        }
        if let Some(collected) = &table.collected_pot {
            if unit.amount(Some(collected), "collected pot")? != pot {
                return Err("The collected pot disagrees with the displayed pot and bets.".into());
            }
        }
        Ok(pot)
    }

    pub fn earlier_pot(&self) -> Result<Chips, String> {
        self.earlier_pot_for_statuses(None)
    }

    pub fn snapshot(&self, review: &TableReview) -> Result<TableSnapshot, String> {
        let table = self.table()?;
        let pot = self.earlier_pot_for_statuses(Some(&review.statuses))?;
        let board = self.board_candidate.clone().unwrap_or_default();
        if board.len() != review.street.board_len() {
            return Err("The detected board does not match the confirmed street.".into());
        }
        let seats = table
            .seats
            .iter()
            .zip(review.statuses)
            .enumerate()
            .map(|(index, (reading, status))| {
                reading
                    .reviewed(self.unit(), status)
                    .map_err(|error| format!("Seat {}. {error}", index + 1))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let snapshot = TableSnapshot {
            version: SNAPSHOT_VERSION,
            button_seat: table.button_seat.ok_or("Missing dealer button.")?,
            hero_seat: table.hero_seat.ok_or("Missing hero seat.")?,
            hero_cards: self.hero_candidate.clone().ok_or("Missing hero cards.")?,
            blinds: review.blinds,
            seats,
            board,
            pot,
        };
        self.validate(&snapshot, review.street)?;
        Ok(snapshot)
    }

    fn validate(&self, snapshot: &TableSnapshot, street: Street) -> Result<(), String> {
        let setup = snapshot
            .clone()
            .into_setup()
            .map_err(|error| error.to_string())?;
        let table = TableState::new(setup).map_err(|error| {
            use crate::table::TableError;
            match error {
                TableError::ButtonNotDealtIn(_) => "The dealer must be dealt in.".to_string(),
                TableError::HeroNotDealtIn(_) => "Your seat must be dealt in.".to_string(),
                TableError::SeatOutOfRange(_) => "Choose a seat from 1 to 6.".to_string(),
                TableError::InvalidBlinds(_)
                | TableError::InvalidBoardSize(_)
                | TableError::InvalidCard(_)
                | TableError::DuplicateCard(_)
                | TableError::WrongPlayerCount(_) => error.to_string(),
            }
        })?;
        if table.hero_seat().status != SeatStatus::Active {
            return Err("The hero must be active.".into());
        }
        let total = table.total_pot().0;
        table.seats().iter().try_fold(total, |sum, seat| {
            sum.checked_add(seat.stack.0)
                .ok_or("Table chip total exceeds the supported range.")
        })?;
        if street == Street::Preflop {
            validate_forced_bets(&table)?;
        }
        let call = self.unit().amount(self.call.as_deref(), "call price")?;
        if call != table.amount_to_call(snapshot.hero_seat) {
            return Err("The call price disagrees with the seat bets.".into());
        }
        Ok(())
    }
}

fn validate_forced_bets(table: &TableState) -> Result<(), String> {
    let blinds = table.blinds();
    let antes = blinds
        .ante
        .0
        .checked_mul(table.dealt_in_player_count() as u64);
    if antes != Some(table.pot_from_previous_streets().0) {
        return Err("The preflop pot does not match the confirmed antes.".into());
    }
    for (index, seat) in table.seats().iter().enumerate() {
        let minimum = match table.position_of(SeatIndex(index as u8)) {
            Some(Position::BigBlind) => blinds.big,
            Some(Position::SmallBlind) => blinds.small,
            Some(Position::Button) if table.is_heads_up() => blinds.small,
            Some(
                Position::Button | Position::UnderTheGun | Position::Hijack | Position::Cutoff,
            )
            | None => continue,
        };
        if seat.committed_this_street < minimum && seat.status != SeatStatus::AllIn {
            return Err(format!(
                "Seat {} has committed less than its blind.",
                index + 1
            ));
        }
    }
    Ok(())
}
