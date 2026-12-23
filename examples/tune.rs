//! Hill-climbs the value bot's weights: `cargo run --release --example tune -- [seconds]`.
//! Searches on one set of seeds and reports the result on another.

use hanabi_ai::bots::value::{ValueBot, Weights};
use hanabi_ai::{game::*, sim};
use rand::{RngExt, SeedableRng};
use rand_chacha::ChaCha8Rng;
use rayon::prelude::*;
use std::time::Instant;

const NAMES: [&str; 11] = [
    "play",
    "mistake",
    "lose_critical",
    "lose_useful",
    "token",
    "information",
    "save",
    "signal_play",
    "signal_save",
    "trust",
    "hurry",
];

fn to_array(w: &Weights) -> [f64; 11] {
    [
        w.play,
        w.mistake,
        w.lose_critical,
        w.lose_useful,
        w.token,
        w.information,
        w.save,
        w.signal_play,
        w.signal_save,
        w.trust,
        w.hurry,
    ]
}

fn from_array(a: [f64; 11]) -> Weights {
    let [
        play,
        mistake,
        lose_critical,
        lose_useful,
        token,
        information,
        save,
        signal_play,
        signal_save,
        trust,
        hurry,
    ] = a;
    Weights {
        play,
        mistake,
        lose_critical,
        lose_useful,
        token,
        information,
        save,
        signal_play,
        signal_save,
        trust,
        hurry,
    }
}

/// Mean score over all player counts, as a share of the maximum.
fn evaluate(w: &Weights, first_seed: u64, games: u64) -> f64 {
    let jobs: Vec<_> = [Variant::Standard, Variant::Standard, Variant::Wild]
        .into_iter()
        .enumerate()
        .flat_map(|(i, v)| {
            (2..=5).flat_map(move |p| (0..games).map(move |s| (v, p, s + i as u64 * 1_000_000)))
        })
        .collect();
    let total: f64 = jobs
        .par_iter()
        .map(|&(v, p, s)| {
            let (t, _) =
                sim::play_with(GameConfig::new(p, v), first_seed + s, |_| Box::new(ValueBot::new(w.clone())));
            t.score() as f64 / v.max_score() as f64
        })
        .sum();
    total / jobs.len() as f64
}

fn main() {
    let seconds = std::env::args().nth(1).map_or(60, |s| s.parse().expect("seconds"));
    let mut rng = ChaCha8Rng::seed_from_u64(1);
    let (tune_seed, test_seed) = (10_000_000, 500_000_000);
    let mut best = to_array(&Weights::default());
    let mut score = evaluate(&from_array(best), tune_seed, 100);
    println!("start: held-out {:.4}", evaluate(&from_array(best), test_seed, 300));
    let start = Instant::now();
    while start.elapsed().as_secs() < seconds {
        let mut next = best;
        for _ in 0..rng.random_range(1..=3) {
            // `play` stays fixed: only ratios matter.
            let i = rng.random_range(1..next.len());
            next[i] *= rng.random_range(0.6..1.6);
        }
        next[9] = next[9].min(0.98);
        let s = evaluate(&from_array(next), tune_seed, 100);
        if s > score {
            (best, score) = (next, s);
            println!("{:>4}s {s:.4}", start.elapsed().as_secs());
        }
    }
    println!("end: held-out {:.4}", evaluate(&from_array(best), test_seed, 300));
    for (n, v) in NAMES.iter().zip(best) {
        println!("    {n}: {v:.2},");
    }
}
