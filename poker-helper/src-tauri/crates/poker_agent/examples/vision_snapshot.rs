use poker_agent::vision::{Observation, TableReview};
use std::env;
use std::fs::File;
use std::io;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = env::args_os()
        .nth(1)
        .ok_or("Supply the table review JSON file.")?;
    let review: TableReview = serde_json::from_reader(File::open(path)?)?;
    let observation: Observation = serde_json::from_reader(io::stdin().lock())?;
    let snapshot = observation.snapshot(&review)?;
    println!("{}", serde_json::to_string_pretty(&snapshot)?);
    Ok(())
}
