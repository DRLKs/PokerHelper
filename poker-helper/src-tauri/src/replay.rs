use crate::storage::save_json;
use poker_agent::advisor::Advice;
use poker_agent::session::TableUpdate;
use poker_agent::table::{RecordedAction, Street, TableSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const HAND_LIMIT: usize = 20;
const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
struct ReplayStep {
    table: TableSnapshot,
    street: Street,
    history: Vec<RecordedAction>,
    advice: Option<Advice>,
    advice_error: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct ReplayHand {
    id: u64,
    steps: Vec<ReplayStep>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Archive {
    version: u32,
    hands: VecDeque<ReplayHand>,
}

impl Archive {
    fn empty() -> Self {
        Self {
            version: FORMAT_VERSION,
            hands: VecDeque::new(),
        }
    }

    fn read(path: &Path) -> io::Result<Self> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::empty()),
            Err(error) => return Err(error),
        };
        let mut archive: Self = serde_json::from_slice(&bytes)?;
        archive.validate()?;
        archive.hands.truncate(HAND_LIMIT);
        Ok(archive)
    }

    fn validate(&self) -> io::Result<()> {
        if self.version != FORMAT_VERSION {
            return Err(io::Error::other("unsupported replay version"));
        }
        let mut previous = u64::MAX;
        for hand in &self.hands {
            if hand.steps.is_empty() || hand.id == 0 || hand.id >= previous {
                return Err(io::Error::other("invalid replay hand"));
            }
            previous = hand.id;
            for step in &hand.steps {
                step.table
                    .ensure_supported_version()
                    .map_err(io::Error::other)?;
                if step.table.board.len() != step.street.board_len() {
                    return Err(io::Error::other("board does not match the recorded street"));
                }
                step.table.clone().into_setup().map_err(io::Error::other)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Serialize)]
pub struct ReplayHistory {
    #[serde(flatten)]
    archive: Archive,
    has_current_hand: bool,
    warning: Option<String>,
}

pub struct ReplayStore {
    path: Option<PathBuf>,
    history: ReplayHistory,
}

impl ReplayStore {
    pub fn load(directory: Option<&Path>) -> Self {
        let path = directory.map(|dir| dir.join("replay.json"));
        let loaded = path.as_deref().map(Archive::read);
        let (path, archive, warning) = match loaded {
            Some(Ok(archive)) => (path, archive, None),
            Some(Err(error)) => (None, Archive::empty(), Some(format!(
                "Could not load replay.json ({error}). The file is unchanged. New hands are available only in this session."
            ))),
            None => (None, Archive::empty(), Some(
                "No app data directory is available. Replay lasts only for this session.".to_string()
            )),
        };
        Self {
            path,
            history: ReplayHistory {
                archive,
                has_current_hand: false,
                warning,
            },
        }
    }

    pub fn history(&self) -> &ReplayHistory {
        &self.history
    }

    pub fn record(&mut self, table: TableSnapshot, update: &TableUpdate) {
        let step = ReplayStep {
            table,
            street: update.street,
            history: update.history.clone(),
            advice: update.advice.clone(),
            advice_error: update.advice_error.clone(),
        };
        self.append(step, update.recorded_a_finished_hand);
        if let Some(path) = &self.path {
            self.history.warning = save_json(path, &self.history.archive).err().map(|error| {
                format!("Could not save replay.json ({error}). Recent steps may be lost when you close the app.")
            });
        }
    }

    fn append(&mut self, step: ReplayStep, previous_hand_finished: bool) {
        let hands = &mut self.history.archive.hands;
        match hands.front_mut() {
            Some(current) if self.history.has_current_hand && !previous_hand_finished => {
                current.steps.push(step);
            }
            previous => {
                let id = previous.map_or(1, |hand| hand.id + 1);
                hands.push_front(ReplayHand {
                    id,
                    steps: vec![step],
                });
                hands.truncate(HAND_LIMIT);
                self.history.has_current_hand = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use poker_agent::table::{Chips, PlayerAction, SeatIndex};

    fn test_directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("poker-replay-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn table() -> TableSnapshot {
        TableSnapshot::from_json(
            r#"{
            "version":2, "button_seat":0, "hero_seat":1, "blinds":{"small":1,"big":2},
            "seats":[
              {"stack":195,"committed_this_street":0,"status":"active","name":"Alex"},
              {"stack":195,"committed_this_street":0,"status":"folded"}
            ],
            "hero_cards":["7c","7s"], "pot":10
        }"#,
        )
        .unwrap()
    }

    fn update() -> TableUpdate {
        TableUpdate {
            street: Street::Preflop,
            history: vec![RecordedAction {
                seat: SeatIndex(0),
                street: Street::Preflop,
                action: PlayerAction::Raise { to: Chips(5) },
            }],
            advice: None,
            advice_error: None,
            opponents: Vec::new(),
            recorded_a_finished_hand: false,
        }
    }

    #[test]
    fn retention_counts_whole_hands_across_restarts() {
        let dir = test_directory("limit");
        let mut store = ReplayStore::load(Some(&dir));
        let next_hand = TableUpdate {
            recorded_a_finished_hand: true,
            ..update()
        };
        for _ in 0..HAND_LIMIT {
            store.record(table(), &next_hand);
            store.record(
                table(),
                &TableUpdate {
                    advice_error: Some("No range".into()),
                    ..update()
                },
            );
        }
        let mut restored = ReplayStore::load(Some(&dir));
        restored.record(table(), &update());
        let saved = ReplayStore::load(Some(&dir));
        let hands = &saved.history.archive.hands;
        assert_eq!(hands.len(), 20);
        assert_eq!(hands[0].id, 21);
        assert_eq!(hands[0].steps.len(), 1);
        assert_eq!(hands[19].id, 2);
        for hand in hands.iter().skip(1) {
            assert_eq!(hand.steps.len(), 2);
            assert_eq!(hand.steps[0].history, update().history);
            assert!(hand.steps[0].advice.is_none());
            assert_eq!(hand.steps[1].advice_error.as_deref(), Some("No range"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unreadable_or_unsupported_archives_are_never_overwritten() {
        let dir = test_directory("invalid");
        let path = dir.join("replay.json");
        for contents in [
            "bad json",
            r#"{"version":2,"hands":[]}"#,
            r#"{"version":1,"hands":[{"id":1,"steps":[]}]}"#,
        ] {
            fs::write(&path, contents).unwrap();
            let mut store = ReplayStore::load(Some(&dir));
            store.record(table(), &update());
            assert!(store.history.warning.is_some());
            assert_eq!(store.history.archive.hands.len(), 1);
            assert_eq!(fs::read_to_string(&path).unwrap(), contents);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_write_preserves_the_previous_file_and_retries_with_all_steps() {
        let dir = test_directory("retry");
        let mut store = ReplayStore::load(Some(&dir));
        store.record(table(), &update());
        let temporary = dir.join("replay.json.tmp");
        fs::create_dir(&temporary).unwrap();
        store.record(table(), &update());
        assert!(store.history.warning.is_some());
        assert_eq!(
            ReplayStore::load(Some(&dir)).history.archive.hands[0]
                .steps
                .len(),
            1
        );
        fs::remove_dir(temporary).unwrap();
        store.record(table(), &update());
        assert!(store.history.warning.is_none());
        assert_eq!(
            ReplayStore::load(Some(&dir)).history.archive.hands[0]
                .steps
                .len(),
            3
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
