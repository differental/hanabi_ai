use clap::{Args, Parser, Subcommand};
use hanabi_ai::{bots, game::*, protocol::RoomOptions, server, sim, tui};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about = "Hanabi for people and bots")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Host games and the web page
    Serve(ServeArgs),
    /// Play in the terminal: a private game against bots, or --join a server
    Play(PlayArgs),
    /// Run bot-only games and print statistics
    Sim(SimArgs),
    /// Show a game move by move, from a saved record or by re-running a simulated game
    Replay(ReplayArgs),
    /// List the bot strategies, or print one strategy's rules
    Strategies { id: Option<String> },
}

#[derive(Args)]
struct ServeArgs {
    /// Let other devices on your network connect
    #[arg(long)]
    lan: bool,
    #[arg(long, default_value_t = 7777)]
    port: u16,
    /// Pause before each bot move, in milliseconds
    #[arg(long, default_value_t = 900)]
    bot_delay: u64,
}

#[derive(Args)]
struct PlayArgs {
    #[arg(long, default_value = "Player")]
    name: String,
    /// Join a room on a server
    #[arg(long, num_args = 2, value_names = ["ADDRESS", "CODE"])]
    join: Option<Vec<String>>,
    /// Return to your seat, using the token printed when you left
    #[arg(long, requires = "join")]
    token: Option<String>,
    /// Open a new room on a server instead of a private game
    #[arg(long, value_name = "ADDRESS", conflicts_with = "join")]
    host: Option<String>,
    #[arg(short, long, default_value_t = 3)]
    players: usize,
    /// Bot seats; defaults to everyone but you
    #[arg(short, long)]
    bots: Option<usize>,
    #[arg(short, long, default_value = "conventions")]
    strategy: String,
    #[arg(short, long, default_value = "standard")]
    variant: Variant,
    /// Keep the points already scored after the third mistake
    #[arg(long)]
    keep_score: bool,
    /// Hide clue marks, deductions and history
    #[arg(long)]
    no_memory_aids: bool,
    /// Show bots' reasons during the game (may reveal hidden information)
    #[arg(long)]
    practice: bool,
    /// Work out hat-guessing clues for people
    #[arg(long)]
    calculator: bool,
}

#[derive(Args)]
struct SimArgs {
    /// Strategies to test, comma separated. Mix them around a table with '+', as in value+hat
    #[arg(
        short,
        long,
        value_delimiter = ',',
        default_value = "conventions,value,hat,piers,iggi,vandenbergh"
    )]
    strategies: Vec<String>,
    /// Player counts, comma separated
    #[arg(short, long, value_delimiter = ',', default_value = "2,3,4,5")]
    players: Vec<usize>,
    /// standard, wild, wild-short, plain or plain-short
    #[arg(short, long, default_value = "standard")]
    variant: Variant,
    /// Games per strategy and player count
    #[arg(short, long, default_value_t = 1000)]
    games: usize,
    /// First seed; game number i uses seed + i
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Also write results as CSV
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Also write results, with score distributions, as JSON
    #[arg(long)]
    json: Option<PathBuf>,
}

#[derive(Args)]
struct ReplayArgs {
    /// Game record saved from the web page or with --save
    file: Option<PathBuf>,
    #[arg(short, long, default_value = "conventions", conflicts_with = "file")]
    strategy: String,
    #[arg(short, long, default_value_t = 3, conflicts_with = "file")]
    players: usize,
    #[arg(short, long, default_value = "standard", conflicts_with = "file")]
    variant: Variant,
    #[arg(long, default_value_t = 1, conflicts_with = "file")]
    seed: u64,
    /// Write the game record as JSON
    #[arg(long)]
    save: Option<PathBuf>,
}

type Res = Result<(), Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Serve(a) => serve(a),
        Command::Play(a) => play(a),
        Command::Sim(a) => simulate(a),
        Command::Replay(a) => replay(a),
        Command::Strategies { id } => strategies(id),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(a: ServeArgs) -> Res {
    let ip = if a.lan { [0, 0, 0, 0] } else { [127, 0, 0, 1] };
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = tokio::net::TcpListener::bind(SocketAddr::from((ip, a.port))).await?;
        println!("Hanabi is running at http://localhost:{}", a.port);
        match server::lan_address().filter(|_| a.lan) {
            Some(ip) => println!("Friends on your network can open http://{ip}:{}", a.port),
            None if a.lan => {
                println!("Friends on your network can use this computer's address, port {}", a.port)
            }
            None => println!("Only this computer can connect. Add --lan to let friends join."),
        }
        let app = server::App::new(std::time::Duration::from_millis(a.bot_delay));
        axum::serve(listener, server::router(app)).await?;
        Ok(())
    })
}

fn play(a: PlayArgs) -> Res {
    let options = RoomOptions {
        players: a.players,
        bots: a.bots.unwrap_or(a.players.saturating_sub(1)),
        variant: a.variant,
        strategy: a.strategy,
        keep_score_on_strikeout: a.keep_score,
        memory_aids: !a.no_memory_aids,
        practice: a.practice,
        calculator: a.calculator,
    };
    let entry = match (a.join, a.token) {
        (Some(j), Some(token)) => {
            tui::Entry::Resume { address: j[0].clone(), code: j[1].to_uppercase(), token }
        }
        (Some(j), None) => tui::Entry::Join { address: j[0].clone(), code: j[1].clone() },
        (None, _) => tui::Entry::Create { address: a.host, options },
    };
    tokio::runtime::Runtime::new()?.block_on(tui::run(entry, a.name))
}

fn simulate(a: SimArgs) -> Res {
    let cfg = sim::SimConfig {
        strategies: a.strategies,
        players: a.players,
        variant: a.variant,
        games: a.games,
        seed: a.seed,
    };
    let results = sim::run(&cfg, &Default::default(), &Default::default())?.expect("never cancelled");
    print!("{}", sim::to_table(&results));
    if let Some(path) = a.csv {
        std::fs::write(path, sim::to_csv(&results))?;
    }
    if let Some(path) = a.json {
        std::fs::write(path, serde_json::to_string_pretty(&results)?)?;
    }
    Ok(())
}

fn replay(a: ReplayArgs) -> Res {
    let record: sim::GameRecord = match a.file {
        Some(path) => serde_json::from_str(&std::fs::read_to_string(path)?)?,
        None => {
            if !(2..=5).contains(&a.players) {
                return Err("Player count must be between 2 and 5".into());
            }
            sim::play_game(
                GameConfig::new(a.players, a.variant),
                a.seed,
                &sim::lineup(&a.strategy, a.players)?,
            )
            .1
        }
    };
    let frames = record.frames()?;
    for (i, f) in frames.iter().enumerate().skip(1) {
        println!("{i:>3}. {}", f.text);
        if !f.reason.is_empty() {
            println!("       {}", f.reason);
        }
    }
    let t = &frames.last().unwrap().table;
    println!(
        "Score {} of {} ({} played, {} mistakes)",
        t.score(),
        t.config.variant.max_score(),
        t.played(),
        t.strikes
    );
    if let Some(path) = a.save {
        std::fs::write(path, serde_json::to_string_pretty(&record)?)?;
    }
    Ok(())
}

fn strategies(id: Option<String>) -> Res {
    match id {
        Some(id) => println!("{}", bots::strategy(&id).ok_or(format!("unknown strategy '{id}'"))?.rules),
        None => bots::STRATEGIES.iter().for_each(|s| println!("{:<12} {}", s.id, s.summary)),
    }
    Ok(())
}
