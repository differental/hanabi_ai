//! Seeded games between bots, replay records and statistics.

use crate::{bots, game::*, words};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub action: Action,
    /// The bot's explanation; empty for human moves.
    #[serde(default)]
    pub reason: String,
}

/// Everything needed to replay a game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameRecord {
    pub config: GameConfig,
    pub seed: u64,
    pub names: Vec<String>,
    pub moves: Vec<Move>,
}

/// One position of a replay, all hands face up.
#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub table: Table,
    pub hands: Vec<Vec<HeldCard>>,
    /// The move that led here; `None` for the deal.
    pub event: Option<Event>,
    pub reason: String,
    /// The move in words.
    pub text: String,
}

impl GameRecord {
    pub fn frames(&self) -> Result<Vec<Frame>, String> {
        if !(2..=5).contains(&self.config.players) || self.names.len() != self.config.players {
            return Err("The record has an invalid number of players".into());
        }
        let mut game = Game::new(self.config, self.seed);
        let frame = |g: &Game, event, reason, text| Frame {
            table: g.table.clone(),
            hands: g.hands().to_vec(),
            event,
            reason,
            text,
        };
        let mut out = vec![frame(&game, None, String::new(), "The deal".into())];
        for m in &self.moves {
            let sizes: Vec<usize> = game.hands().iter().map(Vec::len).collect();
            let event = game.apply(m.action)?;
            let text = words::describe(&event, &self.names, &sizes);
            out.push(frame(&game, Some(event), m.reason.clone(), text));
        }
        Ok(out)
    }
}

/// Strategy for each seat: "value", or a mix such as "value+hat" repeated around the table.
pub fn lineup(spec: &str, players: usize) -> Result<Vec<&'static str>, String> {
    let ids = spec
        .split('+')
        .map(|s| {
            bots::strategy(s.trim()).map(|s| s.id).ok_or_else(|| {
                let known: Vec<_> = bots::STRATEGIES.iter().map(|s| s.id).collect();
                format!("unknown strategy '{s}', expected one of {}", known.join(", "))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((0..players).map(|i| ids[i % ids.len()]).collect())
}

/// Plays one game to the end. Bots are built by `make`, so tests and tuning can inject their own.
pub fn play_with(
    config: GameConfig,
    seed: u64,
    make: impl Fn(usize) -> Box<dyn bots::Bot>,
) -> (Table, Vec<Move>) {
    let mut game = Game::new(config, seed);
    let mut seats: Vec<_> = (0..config.players).map(make).collect();
    let mut moves = vec![];
    let mut views: Vec<_> = (0..config.players).map(|p| game.view(p)).collect();
    while !game.table.over {
        let turn = game.table.turn;
        let d = seats[turn].act(&views[turn]);
        let event = game.apply(d.action).unwrap_or_else(|e| panic!("illegal bot move {:?}: {e}", d.action));
        for (p, bot) in seats.iter_mut().enumerate() {
            let after = game.view(p);
            bot.observe(&views[p], &event, &after);
            views[p] = after;
        }
        moves.push(Move { action: d.action, reason: d.reason });
    }
    (game.table, moves)
}

pub fn play_game(config: GameConfig, seed: u64, seats: &[&str]) -> (Table, GameRecord) {
    let (table, moves) =
        play_with(config, seed, |p| bots::create(seats[p], p, &config, seed).expect("validated strategy"));
    let names = seats.iter().enumerate().map(|(i, s)| format!("{s} {}", i + 1)).collect();
    (table, GameRecord { config, seed, names, moves })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimConfig {
    pub strategies: Vec<String>,
    pub players: Vec<usize>,
    pub variant: Variant,
    pub games: usize,
    pub seed: u64,
}

impl SimConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.strategies.is_empty() || self.players.is_empty() || self.games == 0 {
            return Err("Choose at least one strategy, one player count and one game".into());
        }
        if self.players.iter().any(|p| !(2..=5).contains(p)) {
            return Err("Player counts must be between 2 and 5".into());
        }
        self.strategies.iter().try_for_each(|s| lineup(s, 2).map(|_| ()))
    }
    pub fn total_games(&self) -> usize {
        self.strategies.len().saturating_mul(self.players.len()).saturating_mul(self.games)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimResult {
    pub strategy: String,
    pub players: usize,
    pub variant: Variant,
    pub games: usize,
    pub seed: u64,
    pub max_score: u8,
    /// Mean under the official rule: three mistakes score 0.
    pub mean: f64,
    /// Standard error of `mean`.
    pub stderr: f64,
    /// Mean number of cards played, ignoring strike-outs.
    pub mean_played: f64,
    /// Share of games with the maximum score.
    pub perfect: f64,
    pub strikeout: f64,
    /// Games per official score, index 0 to `max_score`.
    pub histogram: Vec<usize>,
}

/// Runs every strategy at every player count. `done` counts finished games; setting `cancel`
/// stops early and returns `None`.
pub fn run(
    cfg: &SimConfig,
    done: &AtomicUsize,
    cancel: &AtomicBool,
) -> Result<Option<Vec<SimResult>>, String> {
    cfg.validate()?;
    let mut out = vec![];
    for spec in &cfg.strategies {
        for &players in &cfg.players {
            let seats = lineup(spec, players)?;
            let config = GameConfig::new(players, cfg.variant);
            let tables: Vec<Option<(u8, u8, bool)>> = (0..cfg.games)
                .into_par_iter()
                .map(|i| {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    let (t, _) = play_game(config, cfg.seed.wrapping_add(i as u64), &seats);
                    done.fetch_add(1, Ordering::Relaxed);
                    Some((t.score(), t.played(), t.strikes >= MAX_STRIKES))
                })
                .collect();
            let Some(tables) = tables.into_iter().collect::<Option<Vec<_>>>() else { return Ok(None) };
            out.push(summarize(spec, config, cfg.seed, &tables));
        }
    }
    Ok(Some(out))
}

fn summarize(spec: &str, config: GameConfig, seed: u64, games: &[(u8, u8, bool)]) -> SimResult {
    let n = games.len() as f64;
    let max = config.variant.max_score();
    let mut histogram = vec![0; max as usize + 1];
    for g in games {
        histogram[g.0 as usize] += 1;
    }
    let mean = games.iter().map(|g| g.0 as f64).sum::<f64>() / n;
    let var = games.iter().map(|g| (g.0 as f64 - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    SimResult {
        strategy: spec.to_string(),
        players: config.players,
        variant: config.variant,
        games: games.len(),
        seed,
        max_score: max,
        mean,
        stderr: (var / n).sqrt(),
        mean_played: games.iter().map(|g| g.1 as f64).sum::<f64>() / n,
        perfect: histogram[max as usize] as f64 / n,
        strikeout: games.iter().filter(|g| g.2).count() as f64 / n,
        histogram,
    }
}

pub fn to_csv(results: &[SimResult]) -> String {
    let mut s = String::from(
        "strategy,players,variant,games,seed,max_score,mean,stderr,mean_played,perfect,strikeout\n",
    );
    for r in results {
        s += &format!(
            "{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{:.4}\n",
            r.strategy,
            r.players,
            r.variant.name(),
            r.games,
            r.seed,
            r.max_score,
            r.mean,
            r.stderr,
            r.mean_played,
            r.perfect,
            r.strikeout
        );
    }
    s
}

pub fn to_table(results: &[SimResult]) -> String {
    let mut s = format!(
        "{:<22} {:>7} {:>15} {:>8} {:>9} {:>11} {:>7}\n",
        "strategy", "players", "score", "played", "perfect", "strike-out", "games"
    );
    for r in results {
        s += &format!(
            "{:<22} {:>7} {:>8.2} ±{:>5.2} {:>8.2} {:>8.1}% {:>10.1}% {:>7}\n",
            r.strategy,
            r.players,
            r.mean,
            r.stderr,
            r.mean_played,
            r.perfect * 100.0,
            r.strikeout * 100.0,
            r.games
        );
    }
    s
}
