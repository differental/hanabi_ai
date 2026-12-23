//! Bots see only a [`PlayerView`] and public events. Each seat has its own instance.

pub mod conventions;
pub mod hat;
pub mod random;
pub mod rules;
pub mod value;

use crate::game::*;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct Decision {
    pub action: Action,
    pub reason: String,
}

impl Decision {
    pub fn new(action: Action, reason: impl Into<String>) -> Self {
        Decision { action, reason: reason.into() }
    }
}

pub trait Bot: Send {
    /// Called for every action, including the bot's own, with its view before and after.
    fn observe(&mut self, _before: &PlayerView, _event: &Event, _after: &PlayerView) {}
    fn act(&mut self, view: &PlayerView) -> Decision;
}

#[derive(Clone, Copy, Serialize)]
pub struct Strategy {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    /// Full rules in Markdown, shown to human players.
    pub rules: &'static str,
}

macro_rules! strategy {
    ($id:literal, $name:literal, $summary:literal, $file:literal) => {
        Strategy {
            id: $id,
            name: $name,
            summary: $summary,
            rules: include_str!(concat!("../strategies/", $file, ".md")),
        }
    };
}

pub const STRATEGIES: [Strategy; 7] = [
    strategy!(
        "conventions",
        "Conventions",
        "Human-style play and save clues, prompts and finesses. The best partner for people.",
        "conventions"
    ),
    strategy!("value", "Value-based", "Scores every possible move and takes the best one.", "value"),
    strategy!(
        "hat",
        "Hat-guessing",
        "Every clue carries a number that tells all other players something. Strongest with 4-5 players.",
        "hat"
    ),
    strategy!("piers", "Piers", "Simple rule list that takes some calculated risks.", "piers"),
    strategy!("iggi", "IGGI", "Simple, cautious rule list.", "iggi"),
    strategy!("vandenbergh", "Van den Bergh", "Simple rule list that gambles on 60% plays.", "vandenbergh"),
    strategy!(
        "random",
        "Random",
        "Any legal move. A baseline for simulations, not a real partner.",
        "random"
    ),
];

pub fn strategy(id: &str) -> Option<&'static Strategy> {
    STRATEGIES.iter().find(|s| s.id == id)
}

/// Creates a bot for one seat. `seed` only matters to bots that make random choices.
pub fn create(id: &str, seat: usize, config: &GameConfig, seed: u64) -> Option<Box<dyn Bot>> {
    let seed = seed.wrapping_mul(31).wrapping_add(seat as u64);
    Some(match id {
        "conventions" => Box::new(conventions::ConventionBot::new(config)),
        "value" => Box::new(value::ValueBot::new(Default::default())),
        "hat" => Box::new(hat::HatBot::new(config)),
        "piers" => Box::new(rules::RuleBot::new(rules::PIERS, seed)),
        "iggi" => Box::new(rules::RuleBot::new(rules::IGGI, seed)),
        "vandenbergh" => Box::new(rules::RuleBot::new(rules::VAN_DEN_BERGH, seed)),
        "random" => Box::new(random::RandomBot::new(seed)),
        _ => return None,
    })
}

/// Card position as shown to people: 1 is the newest card.
pub fn position(hand_len: usize, slot: usize) -> usize {
    hand_len - slot
}
