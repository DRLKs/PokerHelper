#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod advisor_commands;
mod replay;
mod storage;
mod vision_commands;

use advisor_commands::AdvisorState;
use tauri::Manager;

use poker_agent::core::card::Card;
use poker_agent::core::community_cards::CommunityCards;
use poker_agent::core::hand::Hand;
use poker_agent::probability::calculate_equity;

const ITERATIONS: u32 = 50_000;
const VENV_PYTHON: &str = "../../.venv/bin/python";
const SIDECAR_SCRIPT: &str = "../computer_vision/cv_sidecar.py";

fn parse_card(card_str: &str) -> Result<Card, String> {
    if card_str.len() < 2 || card_str.len() > 3 {
        return Err(format!("Invalid card string length: {}", card_str));
    }

    let (rank_str, suit_char) = if card_str.len() == 3 {
        (&card_str[0..2], card_str.chars().nth(2).unwrap())
    } else {
        (&card_str[0..1], card_str.chars().nth(1).unwrap())
    };

    let rank = match rank_str {
        "2" => 2,
        "3" => 3,
        "4" => 4,
        "5" => 5,
        "6" => 6,
        "7" => 7,
        "8" => 8,
        "9" => 9,
        "10" | "T" => 10,
        "J" => 11,
        "Q" => 12,
        "K" => 13,
        "A" => 14,
        _ => return Err(format!("Invalid rank: {}", rank_str)),
    };

    let suit = match suit_char {
        'h' | 'd' | 'c' | 's' => suit_char,
        _ => return Err(format!("Invalid suit: {}", suit_char)),
    };

    Ok(Card::new(suit, rank))
}

#[tauri::command]
async fn calculate_equity_command(
    my_cards: Vec<String>,
    community_cards: Vec<String>,
    num_opponents: u8,
) -> Result<f64, String> {
    if my_cards.len() != 2 {
        return Err("Hand must have exactly 2 cards".to_string());
    }

    let card1 = parse_card(&my_cards[0])?;
    let card2 = parse_card(&my_cards[1])?;
    let hand = Hand::new([card1, card2]);

    let mut community_cards_vec = Vec::new();
    for card_str in community_cards {
        community_cards_vec.push(parse_card(&card_str)?);
    }
    let community = CommunityCards::new(community_cards_vec);

    calculate_equity(hand, community, num_opponents, ITERATIONS)
}

use std::process::{Command, Stdio};
use std::io::{Write, BufReader, BufRead};
use std::sync::Mutex;
use tauri::State;

struct SidecarState {
    child: Mutex<Option<std::process::Child>>,
}

#[tauri::command]
async fn start_sidecar(state: State<'_, SidecarState>) -> Result<String, String> {
    let mut child_guard = state.child.lock().map_err(|e| e.to_string())?;

    if let Some(child) = child_guard.as_mut() {
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_none()
        {
            return Ok("Sidecar already running".to_string());
        }
    }

    let mut command = if cfg!(debug_assertions) {
        vision_commands::development_sidecar()?
    } else {
        let python = if std::path::Path::new(VENV_PYTHON).exists() {
            VENV_PYTHON
        } else {
            "python3"
        };
        let mut command = Command::new(python);
        command.arg(SIDECAR_SCRIPT);
        command
    };
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn sidecar: {}", e))?;

    *child_guard = Some(child);
    Ok("Sidecar started".to_string())
}

#[tauri::command]
async fn list_windows(state: State<'_, SidecarState>) -> Result<Vec<String>, String> {
    let mut child_guard = state.child.lock().map_err(|e| e.to_string())?;
    
    if let Some(child) = child_guard.as_mut() {
        let stdin = child.stdin.as_mut().ok_or("Failed to open stdin")?;
        let msg = serde_json::json!({ "type": "list_windows" }).to_string();
        writeln!(stdin, "{}", msg).map_err(|e| e.to_string())?;

        let stdout = child.stdout.as_mut().ok_or("Failed to open stdout")?;
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;

        let response: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        
        if let Some(windows) = response.get("windows") {
             let w: Vec<String> = serde_json::from_value(windows.clone()).unwrap_or_default();
             return Ok(w);
        }
        Err("Invalid response from sidecar".to_string())
    } else {
        Err("Sidecar not running".to_string())
    }
}

fn main() {
    tauri::Builder::default()
        .manage(SidecarState { child: Mutex::new(None) })
        .setup(|app| {
            let data_dir = app.path_resolver().app_data_dir();
            app.manage(AdvisorState::load(data_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            calculate_equity_command,
            start_sidecar,
            list_windows,
            vision_commands::read_screenshot,
            vision_commands::review_screenshot,
            vision_commands::list_capture_windows,
            vision_commands::capture_window,
            advisor_commands::observe_table,
            advisor_commands::replay_history,
            advisor_commands::response_to_wager,
            advisor_commands::opponent_population,
            advisor_commands::set_opponent_population,
            advisor_commands::reset_opponents
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
