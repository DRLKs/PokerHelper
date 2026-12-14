use poker_sim::bots::BotKind;
use poker_sim::matchup::{run_match, MatchConfig, MatchResult, TableFormat};
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "usage: poker_sim [--hero BOT] [--bot BOT|all] [--format six-max|heads-up] [--deals N] [--seed N] [--shards N] [--threads N]

Plays the hero against a table of one opponent bot and prints the hero's
win rate in big blinds per 100 hands with a 95% confidence interval.

Bots: random, calling-station, nit, maniac, regular, old-engine, engine, engine-reads.
Defaults: --hero engine --bot all --format six-max --deals 2000 --seed 1 --shards 12,
--threads half of the CPU cores. The engine's own simulations share these threads.";

struct Options {
    hero: BotKind,
    opponents: Vec<BotKind>,
    format: TableFormat,
    deals: u32,
    seed: u64,
    shards: u32,
    threads: usize,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            hero: BotKind::Engine,
            opponents: BotKind::ALL.to_vec(),
            format: TableFormat::SixMax,
            deals: 2_000,
            seed: 1,
            shards: 12,
            threads: half_of_the_cores(),
        }
    }
}

fn parse_options(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut remaining = arguments.iter();
    while let Some(flag) = remaining.next() {
        let mut value = || {
            remaining
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--hero" => options.hero = value()?.parse().map_err(|error| format!("{error}"))?,
            "--bot" => {
                options.opponents = match value()?.as_str() {
                    "all" => BotKind::ALL.to_vec(),
                    name => vec![name.parse().map_err(|error| format!("{error}"))?],
                }
            }
            "--format" => options.format = value()?.parse()?,
            "--deals" => options.deals = parse_number(flag, value()?)?,
            "--seed" => options.seed = parse_number(flag, value()?)?,
            "--shards" => options.shards = parse_number(flag, value()?)?,
            "--threads" => options.threads = parse_number::<usize>(flag, value()?)?.max(1),
            "--help" | "-h" => return Err(USAGE.to_string()),
            unknown => return Err(format!("unknown option {unknown}\n\n{USAGE}")),
        }
    }
    Ok(options)
}

fn half_of_the_cores() -> usize {
    std::thread::available_parallelism().map_or(1, |cores| (cores.get() / 2).max(1))
}

fn parse_number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{flag} expects a whole number, got {text:?}"))
}

fn describe(result: &MatchResult) -> String {
    let estimate = result.big_blinds_per_100;
    match estimate.margin_95 {
        Some(margin) => format!("{:>+9.1} ± {:<7.1}", estimate.mean, margin),
        None => format!("{:>+9.1} ± ?      ", estimate.mean),
    }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let options = match parse_options(&arguments) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = rayon::ThreadPoolBuilder::new()
        .num_threads(options.threads)
        .build_global()
    {
        eprintln!(
            "could not limit the simulation to {} threads: {error}",
            options.threads
        );
        return ExitCode::FAILURE;
    }
    println!(
        "{} {} against each bot, {} deals, seed {}, {} threads",
        options.hero, options.format, options.deals, options.seed, options.threads
    );
    println!(
        "{:<16} {:>9}  {:<19} {:>8}",
        "opponent", "hands", "bb/100 (95% CI)", "seconds"
    );
    for &opponent in &options.opponents {
        let config = MatchConfig {
            format: options.format,
            hero: options.hero,
            opponent,
            deals: options.deals,
            seed: options.seed,
            shards: options.shards,
        };
        let start = Instant::now();
        match run_match(&config) {
            Ok(result) => println!(
                "{:<16} {:>9}  {} {:>8.1}",
                opponent.name(),
                result.hands,
                describe(&result),
                start.elapsed().as_secs_f64()
            ),
            Err(error) => {
                eprintln!("{opponent}: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
