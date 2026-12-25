use poker_agent::table::TableSnapshot;
use poker_agent::vision::{Observation, TableReview};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::timeout;

const MAX_SAFE_INTEGER: u128 = (1_u128 << 53) - 1;
const VERSION: u8 = 1;
const MAX_ENCODED_BYTES: usize = 4 * 5_000_000_usize.div_ceil(3);
static READER: Mutex<()> = Mutex::const_new(());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize, Serialize)]
struct Region {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

#[derive(Deserialize, Serialize)]
struct Detection {
    card: Option<String>,
    similarity: f64,
    region: Region,
}

#[derive(Deserialize, Serialize)]
pub struct Frame {
    width: u32,
    height: u32,
    table_region: Option<Region>,
    detections: Vec<Detection>,
    raise_to: Option<String>,
    #[serde(flatten)]
    observation: Observation,
    #[serde(skip_deserializing)]
    elapsed_ms: u128,
}

#[derive(Deserialize, Serialize)]
pub struct CaptureWindow {
    id: String,
    title: String,
    width: u32,
    height: u32,
}

#[derive(Deserialize, Serialize)]
pub struct CapturedFrame {
    image: String,
    #[serde(default)]
    attempts: u32,
    #[serde(default)]
    duplicates_skipped: u32,
    #[serde(default)]
    hand_reset: bool,
    #[serde(default)]
    needs_review: bool,
    #[serde(flatten)]
    frame: Frame,
}

#[derive(Deserialize)]
struct WindowList {
    windows: Vec<CaptureWindow>,
}

#[derive(Deserialize)]
struct Response<T> {
    id: u64,
    version: u8,
    #[serde(flatten)]
    result: ReadResult<T>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum ReadResult<T> {
    Ok(Box<T>),
    Error { error: String },
}

fn parse_response<T: DeserializeOwned>(bytes: &[u8], id: u64) -> Result<T, String> {
    let response: Response<T> = serde_json::from_slice(bytes)
        .map_err(|_| "The screenshot reader returned an invalid response.")?;
    if response.version != VERSION || response.id != id {
        return Err("The reader response did not match the screenshot request.".into());
    }
    match response.result {
        ReadResult::Ok(payload) => Ok(*payload),
        ReadResult::Error { error } => Err(error),
    }
}

pub(super) fn development_sidecar() -> Result<std::process::Command, String> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../computer_vision");
    let interpreter = if cfg!(windows) {
        ".venv/Scripts/python.exe"
    } else {
        ".venv/bin/python"
    };
    let python = [
        directory.join(interpreter),
        directory.join("../..").join(interpreter),
    ]
    .into_iter()
    .find(|path| path.is_file())
    .ok_or(
        "Create a Python virtual environment in computer_vision and install requirements.txt.",
    )?;
    let mut command = std::process::Command::new(python);
    command.arg(directory.join("cv_sidecar.py"));
    Ok(command)
}

async fn send_sidecar_request(request: serde_json::Value) -> Result<Vec<u8>, String> {
    let mut child = Command::from(development_sidecar()?)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the screenshot reader.")?;
    let mut input = child
        .stdin
        .take()
        .ok_or("Could not open the screenshot reader input.")?;
    input
        .write_all(format!("{request}\n").as_bytes())
        .await
        .map_err(|_| "Could not send the screenshot. Check the Python installation.")?;
    drop(input);
    let output = child
        .wait_with_output()
        .await
        .map_err(|_| "Could not read the screenshot response.")?;
    if !output.status.success() {
        return Err(
            "The screenshot reader stopped. Check the computer_vision Python dependencies.".into(),
        );
    }
    Ok(output.stdout)
}

async fn read_frame(image: String, id: u64) -> Result<Frame, String> {
    let request =
        serde_json::json!({"type": "read_cards", "version": VERSION, "id": id, "image": image});
    let stdout = send_sidecar_request(request).await?;
    parse_response(&stdout, id)
}

#[tauri::command]
pub async fn list_capture_windows() -> Result<Vec<CaptureWindow>, String> {
    if !cfg!(debug_assertions) {
        return Err("Window capture requires a development build.".into());
    }
    let _guard = READER
        .try_lock()
        .map_err(|_| "A vision request is still running. Try again shortly.")?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let request = serde_json::json!({"type": "list_capture_windows", "version": VERSION, "id": id});
    let stdout = timeout(Duration::from_secs(10), send_sidecar_request(request))
        .await
        .map_err(|_| "Listing open windows timed out. Try again.")??;
    let payload: WindowList = parse_response(&stdout, id)?;
    Ok(payload.windows)
}

#[tauri::command]
pub async fn capture_window(window_id: String) -> Result<CapturedFrame, String> {
    if !cfg!(debug_assertions) {
        return Err("Window capture requires a development build.".into());
    }
    if window_id.trim().is_empty() {
        return Err("Select a window before capturing.".into());
    }
    let _guard = READER
        .try_lock()
        .map_err(|_| "A vision request is still running. Try again shortly.")?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let request = serde_json::json!({
        "type": "capture_window_sequence",
        "version": VERSION,
        "id": id,
        "window_id": window_id,
        "max_frames": 3,
        "interval_ms": 150,
    });
    let start = Instant::now();
    let stdout = timeout(Duration::from_secs(15), send_sidecar_request(request))
        .await
        .map_err(|_| "Capturing the window timed out. Try again.")??;
    let mut captured: CapturedFrame = parse_response(&stdout, id)?;
    captured.frame.elapsed_ms = start.elapsed().as_millis();
    Ok(captured)
}

#[tauri::command]
pub async fn read_screenshot(image: String) -> Result<Frame, String> {
    if !cfg!(debug_assertions) {
        return Err("Screenshot review requires a development build.".into());
    }
    if image.is_empty() || image.len() > MAX_ENCODED_BYTES {
        return Err("Choose a nonempty screenshot up to 5 MB.".into());
    }
    let _guard = READER
        .try_lock()
        .map_err(|_| "A screenshot is still being read. Try again shortly.")?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let start = Instant::now();
    let mut frame = timeout(Duration::from_secs(15), read_frame(image, id))
        .await
        .map_err(|_| "The screenshot reader timed out. Try again.")??;
    frame.elapsed_ms = start.elapsed().as_millis();
    Ok(frame)
}

#[tauri::command]
pub fn review_screenshot(
    observation: Observation,
    review: TableReview,
) -> Result<TableSnapshot, String> {
    let snapshot = observation.snapshot(&review)?;
    let total = snapshot
        .seats
        .iter()
        .fold(snapshot.pot.0 as u128, |total, seat| {
            total + seat.seat.stack.0 as u128 + seat.seat.committed_this_street.0 as u128
        });
    let blinds = snapshot.blinds;
    if [total, blinds.big.0 as u128, blinds.ante.0 as u128]
        .into_iter()
        .any(|amount| amount > MAX_SAFE_INTEGER)
    {
        return Err("An amount is too large for the editor to represent exactly.".into());
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use poker_agent::advisor::advise_with_seed;
    use poker_agent::opponent::TableReads;
    use poker_agent::range::MonteCarloSeed;
    use poker_agent::table::TableState;
    use serde_json::json;

    const PREFLOP: &str = include_str!("../../computer_vision/tests/tables/preflop.json");
    const REVIEW: &str = include_str!("../../computer_vision/tests/tables/preflop-review.json");

    #[test]
    fn rejects_mismatched_and_malformed_replies() {
        let reply = br#"{"version":1,"id":2,"status":"error","error":"Invalid image."}"#;
        assert_eq!(
            parse_response::<Frame>(reply, 2).err().unwrap(),
            "Invalid image."
        );
        assert!(parse_response::<Frame>(reply, 3)
            .err()
            .unwrap()
            .contains("match"));
        assert!(parse_response::<Frame>(
            br#"{"version":2,"id":2,"status":"error","error":"ignored"}"#,
            2
        )
        .err()
        .unwrap()
        .contains("match"));
        assert!(parse_response::<Frame>(b"{}", 2).is_err());
    }

    #[test]
    fn parses_window_list_and_captured_frame_responses() {
        let list_reply = br#"{"version":1,"id":5,"status":"ok","windows":[{"id":"42","title":"PokerStars","width":960,"height":700}]}"#;
        let listed: WindowList = parse_response(list_reply, 5).unwrap();
        assert_eq!(listed.windows.len(), 1);
        assert_eq!(listed.windows[0].id, "42");
        assert_eq!(listed.windows[0].title, "PokerStars");
        assert_eq!(listed.windows[0].width, 960);

        let mut frame_json: serde_json::Value = serde_json::from_str(PREFLOP).unwrap();
        let object = frame_json.as_object_mut().unwrap();
        object.insert("version".into(), json!(1));
        object.insert("id".into(), json!(6));
        object.insert("status".into(), json!("ok"));
        object.insert("image".into(), json!("AAAA"));
        object.insert("width".into(), json!(800));
        object.insert("height".into(), json!(600));
        object.insert("table_region".into(), json!(null));
        object.insert("detections".into(), json!([]));
        object.insert("raise_to".into(), json!(null));
        let bytes = serde_json::to_vec(&frame_json).unwrap();
        let captured: CapturedFrame = parse_response(&bytes, 6).unwrap();
        assert_eq!(captured.image, "AAAA");
        assert_eq!(captured.frame.width, 800);
        assert_eq!(captured.frame.height, 600);
    }

    #[test]
    fn validated_review_matches_manual_entry_and_preflop_advice() {
        let imported = review_screenshot(
            serde_json::from_str(PREFLOP).unwrap(),
            serde_json::from_str(REVIEW).unwrap(),
        )
        .unwrap();
        let manual = json!({
            "version":2, "button_seat":2, "hero_seat":3, "hero_cards":["Js","9d"], "board":[],
            "pot":0, "blinds":{"small":50, "big":100, "ante":0},
            "seats":[
                {"status":"active","stack":10902,"committed_this_street":100},
                {"status":"active","stack":18678,"committed_this_street":100},
                {"status":"folded","stack":7983,"committed_this_street":0},
                {"status":"active","stack":9850,"committed_this_street":50},
                {"status":"active","stack":7204,"committed_this_street":100},
                {"status":"folded","stack":38451,"committed_this_street":0}
            ]
        });
        let manual: TableSnapshot = serde_json::from_value(manual).unwrap();
        assert_eq!(
            serde_json::to_value(&imported).unwrap(),
            serde_json::to_value(&manual).unwrap()
        );
        let advice = |snapshot: TableSnapshot| {
            let table = TableState::new(snapshot.into_setup().unwrap()).unwrap();
            advise_with_seed(&table, &TableReads::none(), MonteCarloSeed::Fixed(17)).unwrap()
        };
        assert_eq!(advice(imported), advice(manual));
    }

    #[test]
    fn rejects_amounts_that_would_round_in_the_editor() {
        let mut reading: serde_json::Value = serde_json::from_str(PREFLOP).unwrap();
        reading["table"]["seats"][0]["stack"] = json!("9007199254740993");
        assert!(review_screenshot(
            serde_json::from_value(reading).unwrap(),
            serde_json::from_str(REVIEW).unwrap()
        )
        .unwrap_err()
        .contains("exactly"));
    }

    #[tokio::test]
    #[ignore = "requires the local vision environment and downloaded screenshot references"]
    async fn read_local_references() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../computer_vision");
        for file in [
            "preflop.jpg",
            "flop-bet.jpg",
            "flop-big-blinds.jpg",
            "river-two-color.png",
            "web-lobby.webp",
        ] {
            let path = directory.join("images/references").join(file);
            let image = STANDARD.encode(std::fs::read(path).unwrap());
            let frame = read_screenshot(image).await.unwrap();
            let result = serde_json::to_value(frame).unwrap();
            if file == "web-lobby.webp" {
                assert!(result["table"].is_null());
                continue;
            }
            let expected = directory
                .join("tests/tables")
                .join(file)
                .with_extension("json");
            let fields: serde_json::Value =
                serde_json::from_slice(&std::fs::read(expected).unwrap()).unwrap();
            for (field, value) in fields.as_object().unwrap() {
                assert_eq!(&result[field], value, "{file} {field}");
            }
            assert!(result["elapsed_ms"].as_u64().unwrap() > 0);
            assert!(result["table_region"].is_object());
        }
        assert!(read_screenshot(STANDARD.encode(b"invalid image"))
            .await
            .is_err());
    }
}
