use poker_agent::table::{Chips, SeatIndex, SeatStatus, TableState};
use poker_agent::vision::{Observation, TableReview};
use serde_json::{json, Value};

const PREFLOP: &str = include_str!("../../../../computer_vision/tests/tables/preflop.json");
const REVIEW: &str = include_str!("../../../../computer_vision/tests/tables/preflop-review.json");
const FLOP: &str = include_str!("../../../../computer_vision/tests/tables/flop-bet.json");
const BIG_BLINDS: &str =
    include_str!("../../../../computer_vision/tests/tables/flop-big-blinds.json");

fn observation(value: Value) -> Observation {
    serde_json::from_value(value).unwrap()
}

fn review() -> TableReview {
    serde_json::from_str(REVIEW).unwrap()
}

fn replace_field(source: &str, path: &str, replacement: Value) -> Value {
    let mut fields: Value = serde_json::from_str(source).unwrap();
    *fields.pointer_mut(path).unwrap() = replacement;
    fields
}

#[test]
fn reviewed_preflop_keeps_each_wager_out_of_the_earlier_pot() {
    let reading: Observation = serde_json::from_str(PREFLOP).unwrap();
    let snapshot = reading.snapshot(&review()).unwrap();
    assert_eq!(snapshot.pot, Chips::ZERO);
    assert_eq!(snapshot.hero_cards, ["Js", "9d"]);
    assert_eq!(snapshot.button_seat, SeatIndex(2));
    assert_eq!(snapshot.hero_seat, SeatIndex(3));
    assert_eq!(snapshot.seats[3].seat.stack, Chips(9_850));
    assert_eq!(snapshot.seats[5].seat.status, SeatStatus::Folded);
    let table = TableState::new(snapshot.into_setup().unwrap()).unwrap();
    assert_eq!(table.total_pot(), Chips(350));
    assert_eq!(table.amount_to_call(SeatIndex(3)), Chips(50));
}

#[test]
fn verifies_the_flop_pot_even_when_the_hero_is_unknown() {
    let reading: Observation = serde_json::from_str(FLOP).unwrap();
    assert_eq!(reading.earlier_pot().unwrap(), Chips(113_400));
    for (path, value) in [
        ("/displayed_pot", json!("49,999")),
        ("/table/collected_pot", json!("113,401")),
        ("/table/seats/1/bet", Value::Null),
        ("/table/seats/0/bet", json!("5,00")),
    ] {
        let changed = observation(replace_field(FLOP, path, value));
        assert!(changed.earlier_pot().is_err(), "{path}");
    }
}

#[test]
fn rounded_big_blind_amounts_cannot_reconstruct_the_pot() {
    let reading: Observation = serde_json::from_str(BIG_BLINDS).unwrap();
    assert!(reading.earlier_pot().unwrap_err().contains("big blinds"));
}

#[test]
fn parses_cash_as_exact_cents_and_rejects_mixed_units() {
    let mut cash = replace_field(FLOP, "/displayed_pot", json!("$1,001.50"));
    cash["table"]["collected_pot"] = json!("$1,000");
    cash["table"]["seats"][0]["bet"] = json!("$1.5");
    assert_eq!(
        observation(cash.clone()).earlier_pot().unwrap(),
        Chips(100_000)
    );
    for invalid in [
        "150",
        "$1.500",
        "$1,50",
        "$-1.50",
        "$184467440737095517",
        "1.5bb",
    ] {
        cash["table"]["seats"][0]["bet"] = json!(invalid);
        assert!(
            observation(cash.clone()).earlier_pot().is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn rejects_missing_or_inconsistent_screenshot_fields() {
    for (path, value) in [
        ("/table", Value::Null),
        ("/table/hero_seat", Value::Null),
        ("/hero_candidate", Value::Null),
        ("/hero_candidate", json!(["Js", "Js"])),
        ("/table/button_seat", json!(6)),
        ("/table/button_seat", Value::Null),
        ("/table/seats/3/stack", Value::Null),
        ("/table/seats/1/stack", json!("18446744073709551615")),
        ("/table/seats/3/evidence", json!("dimmed")),
        ("/call", Value::Null),
        ("/call", json!("100")),
    ] {
        let reading = observation(replace_field(PREFLOP, path, value));
        assert!(reading.snapshot(&review()).is_err(), "{path}");
    }
}

#[test]
fn requires_a_consistent_street_ante_and_seat_review() {
    let reading: Observation = serde_json::from_str(PREFLOP).unwrap();
    for (path, value) in [
        ("/street", json!("Flop")),
        ("/blinds/ante", json!(1)),
        ("/blinds/big", json!(0)),
        ("/blinds/big", json!(200)),
        ("/blinds/small", json!(75)),
        ("/statuses/0", json!("folded")),
        ("/statuses/1", json!("all_in")),
        ("/statuses/5", json!("active")),
    ] {
        let changed = serde_json::from_value(replace_field(REVIEW, path, value)).unwrap();
        assert!(reading.snapshot(&changed).is_err(), "{path}");
    }
}

#[test]
fn antes_stay_in_the_pot_and_exclude_players_sitting_out() {
    let reading = observation(replace_field(PREFLOP, "/displayed_pot", json!("400")));
    let mut confirmed = replace_field(REVIEW, "/blinds/ante", json!(10));
    confirmed["statuses"][5] = json!("sitting_out");
    let snapshot = reading
        .snapshot(&serde_json::from_value(confirmed).unwrap())
        .unwrap();
    assert_eq!(snapshot.pot, Chips(50));
}

#[test]
fn accepts_empty_seats_and_heads_up_tables() {
    let mut raw: Value = serde_json::from_str(PREFLOP).unwrap();
    raw["displayed_pot"] = json!("150");
    raw["call"] = json!("0");
    raw["table"]["seats"][2] = json!({"stack": "7,983", "bet": "50", "evidence": "cards_visible"});
    raw["table"]["seats"][3] = json!({"stack": "9,850", "bet": "100", "evidence": "cards_visible"});
    for empty_seat in [0, 1, 4, 5] {
        raw["table"]["seats"][empty_seat] =
            json!({"stack": null, "bet": null, "evidence": "empty"});
    }
    let reading = observation(raw);
    let confirmed: TableReview = serde_json::from_value(json!({
        "street": "Preflop",
        "blinds": {"small": 50, "big": 100, "ante": 0},
        "statuses": ["empty", "empty", "active", "active", "empty", "empty"]
    }))
    .unwrap();
    let snapshot = reading.snapshot(&confirmed).unwrap();
    assert_eq!(snapshot.pot, Chips(0));
    assert_eq!(snapshot.seats[0].seat.status, SeatStatus::Empty);
    assert_eq!(snapshot.seats[0].seat.stack, Chips(0));
    assert_eq!(snapshot.seats[2].seat.committed_this_street, Chips(50));
    assert_eq!(snapshot.seats[3].seat.committed_this_street, Chips(100));

    let conflict: TableReview = serde_json::from_value(json!({
        "street": "Preflop",
        "blinds": {"small": 50, "big": 100, "ante": 0},
        "statuses": ["active", "empty", "active", "active", "empty", "empty"]
    }))
    .unwrap();
    assert!(reading.snapshot(&conflict).is_err());
}

#[test]
fn accepts_user_confirmed_unknown_seats_including_empty() {
    let mut raw: Value = serde_json::from_str(PREFLOP).unwrap();
    raw["displayed_pot"] = json!("150");
    raw["call"] = json!("0");
    raw["table"]["seats"][2] = json!({"stack": "7,983", "bet": "50", "evidence": "unknown"});
    raw["table"]["seats"][3] = json!({"stack": "9,850", "bet": "100", "evidence": "unknown"});
    for empty_seat in [0, 1, 4, 5] {
        raw["table"]["seats"][empty_seat] =
            json!({"stack": null, "bet": null, "evidence": "unknown"});
    }
    let reading = observation(raw);
    let confirmed: TableReview = serde_json::from_value(json!({
        "street": "Preflop",
        "blinds": {"small": 50, "big": 100, "ante": 0},
        "statuses": ["empty", "empty", "active", "active", "empty", "empty"]
    }))
    .unwrap();
    let snapshot = reading.snapshot(&confirmed).unwrap();
    assert_eq!(snapshot.pot, Chips(0));
    assert_eq!(snapshot.seats[1].seat.status, SeatStatus::Empty);
    assert_eq!(snapshot.seats[2].seat.committed_this_street, Chips(50));
    assert_eq!(snapshot.seats[3].seat.committed_this_street, Chips(100));
}
