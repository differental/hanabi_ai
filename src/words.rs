//! Plain-language descriptions of moves.

use crate::{bots::position, game::*};

/// `sizes` are the hand sizes just before the move; positions count from the newest card.
pub fn describe(event: &Event, names: &[String], sizes: &[usize]) -> String {
    let at = |p: usize, slot: usize| position(sizes[p], slot);
    match event {
        Event::Play { player, slot, card, success, .. } => {
            let result = if *success { "" } else { ": a mistake" };
            format!("{} plays {card} from position {}{result}", names[*player], at(*player, *slot))
        }
        Event::Discard { player, slot, card, .. } => {
            format!("{} discards {card} from position {}", names[*player], at(*player, *slot))
        }
        Event::Clue { player, target, clue, touched } => {
            let mut at: Vec<usize> = touched.iter().map(|&s| at(*target, s)).collect();
            at.sort();
            let at: Vec<String> = at.iter().map(usize::to_string).collect();
            let noun = if at.len() == 1 { "position" } else { "positions" };
            format!("{} clues {clue} to {}: {noun} {}", names[*player], names[*target], at.join(", "))
        }
    }
}
