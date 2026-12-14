use poker_agent::advisor::WagerResponse;
use poker_agent::opponent::{OpponentBook, Population};
use poker_agent::session::{AdvisorSession, TableUpdate};
use poker_agent::table::{Chips, TableSnapshot};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::State;

const BOOK_FILE_NAME: &str = "opponents.json";

pub struct AdvisorState {
    session: Mutex<AdvisorSession>,
    book_path: Option<PathBuf>,
}

impl AdvisorState {
    /// Loads the opponent stats saved in `data_dir`, or starts with none when
    /// there is no directory or no file. A file that cannot be read is moved
    /// aside as `opponents.json.unreadable` so the next save does not erase it.
    pub fn load(data_dir: Option<PathBuf>) -> AdvisorState {
        let book_path = data_dir.map(|dir| dir.join(BOOK_FILE_NAME));
        let book = book_path
            .as_deref()
            .map(load_book_or_set_aside)
            .unwrap_or_default();
        AdvisorState {
            session: Mutex::new(AdvisorSession::new(book)),
            book_path,
        }
    }

    fn session(&self) -> Result<MutexGuard<'_, AdvisorSession>, String> {
        self.session
            .lock()
            .map_err(|_| "the advisor stopped after an earlier error; restart the app".to_string())
    }

    fn save(&self, book: &OpponentBook) -> Result<(), String> {
        let Some(path) = &self.book_path else {
            return Ok(());
        };
        save_book(path, book).map_err(|error| {
            format!(
                "could not save opponent stats to {}: {error}",
                path.display()
            )
        })
    }
}

fn load_book_or_set_aside(path: &Path) -> OpponentBook {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return OpponentBook::default(),
        Err(error) => {
            eprintln!("could not read {}: {error}", path.display());
            return OpponentBook::default();
        }
    };
    match serde_json::from_str(&text) {
        Ok(book) => book,
        Err(error) => {
            eprintln!("could not parse {}: {error}", path.display());
            let aside = path.with_extension("json.unreadable");
            if let Err(error) = fs::rename(path, &aside) {
                eprintln!("could not move {} aside: {error}", path.display());
            }
            OpponentBook::default()
        }
    }
}

/// Writes to a temporary file first so a crash never leaves half a file.
fn save_book(path: &Path, book: &OpponentBook) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(book).map_err(io::Error::other)?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, json)?;
    fs::rename(&temporary, path)
}

/// Reads one frame of the table and returns the advice for the hero, the
/// hand history and the opponents' profiles. Saves the opponent stats when
/// the frame starts a new hand.
#[tauri::command]
pub async fn observe_table(
    snapshot: TableSnapshot,
    state: State<'_, AdvisorState>,
) -> Result<TableUpdate, String> {
    let mut session = state.session()?;
    let update = session
        .observe(snapshot)
        .map_err(|error| error.to_string())?;
    if update.recorded_a_finished_hand {
        state.save(session.book())?;
    }
    Ok(update)
}

#[tauri::command]
pub async fn response_to_wager(
    opponent_total: Chips,
    state: State<'_, AdvisorState>,
) -> Result<WagerResponse, String> {
    state
        .session()?
        .response_to_wager(opponent_total)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn opponent_population(state: State<'_, AdvisorState>) -> Result<Population, String> {
    Ok(state.session()?.book().population())
}

/// Sets the population that new and lightly observed players are assumed
/// to belong to, and saves it.
#[tauri::command]
pub async fn set_opponent_population(
    population: Population,
    state: State<'_, AdvisorState>,
) -> Result<(), String> {
    let mut session = state.session()?;
    session.book_mut().set_population(population);
    state.save(session.book())
}

/// Forgets every opponent's stats, keeping the chosen population.
#[tauri::command]
pub async fn reset_opponents(state: State<'_, AdvisorState>) -> Result<(), String> {
    let mut session = state.session()?;
    let population = session.book().population();
    *session.book_mut() = OpponentBook::new(population);
    state.save(session.book())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("poker-helper-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn heads_up_observation() -> serde_json::Value {
        use serde_json::json;

        json!({"snapshot": {
            "version": 2, "button_seat": 0, "hero_seat": 1,
            "blinds": {"small": 1, "big": 2},
            "seats": [
                {"stack": 195, "committed_this_street": 0, "status": "active"},
                {"stack": 195, "committed_this_street": 0, "status": "active"}
            ],
            "hero_cards": ["7c", "7s"], "board": ["7h", "7d", "2s", "9c"], "pot": 10
        }})
    }

    fn command_payload(command: &str, inner: serde_json::Value) -> tauri::InvokePayload {
        use tauri::api::ipc::CallbackFn;

        tauri::InvokePayload {
            cmd: command.into(),
            tauri_module: None,
            callback: CallbackFn(0),
            error: CallbackFn(1),
            inner,
            invoke_key: Some(tauri::test::INVOKE_KEY.into()),
        }
    }

    #[test]
    fn exact_wager_command_uses_the_observed_table() {
        use serde_json::{json, Value};
        use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets};
        use tauri::Manager;

        let app = mock_builder()
            .manage(AdvisorState::load(None))
            .invoke_handler(tauri::generate_handler![observe_table, response_to_wager])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = app.get_window("main").unwrap();
        let query = || {
            let payload = command_payload("response_to_wager", json!({"opponentTotal": 194}));
            get_ipc_response::<Value>(&window, payload)
        };
        assert!(query().is_err());
        let observation = command_payload("observe_table", heads_up_observation());
        let update = get_ipc_response::<Value>(&window, observation).unwrap();
        let bounds = &update["advice"]["response_plan"]["wager_bounds"];
        let bet = update["advice"]["recommendation"]["total"]
            .as_u64()
            .unwrap();
        assert_eq!(bounds, &json!({"min_to": 2 * bet, "max_to": 195}));
        assert_eq!(
            query().unwrap(),
            json!({
                "after": update["advice"]["recommendation"],
                "opponent_total": 194,
                "response": "re_raise",
                "recommendation": {"kind": "all_in", "total": 195}
            })
        );
    }

    #[test]
    fn saves_and_loads_the_book() {
        let dir = scratch_dir("round-trip");
        let path = dir.join(BOOK_FILE_NAME);
        let book = OpponentBook::new(Population::Regular);
        save_book(&path, &book).unwrap();
        assert_eq!(load_book_or_set_aside(&path), book);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn moves_an_unreadable_file_aside() {
        let dir = scratch_dir("unreadable");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(BOOK_FILE_NAME);
        fs::write(&path, "not json").unwrap();
        assert_eq!(load_book_or_set_aside(&path), OpponentBook::default());
        assert!(!path.exists());
        assert!(dir.join("opponents.json.unreadable").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
