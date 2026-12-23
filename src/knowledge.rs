//! Card counting shared by the bots and the UI's memory aids.

use crate::game::*;

/// Copies of each identity that are not accounted for by the table (played or discarded).
pub fn unseen_on_table(t: &Table) -> [u8; 30] {
    let mut left = [0u8; 30];
    for c in cards_in(t.config.variant.all_mask()) {
        left[c.index()] = t.remaining(c) - (c.rank <= t.stacks[c.color as usize]) as u8;
    }
    left
}

/// Copies `player` can't locate, as far as the viewer can tell: excludes the table and every hand
/// that both of them see. With `player == view.me` this is exact.
pub fn unseen_by(view: &PlayerView, player: usize) -> [u8; 30] {
    let mut left = unseen_on_table(&view.table);
    for (p, hand) in view.hands.iter().enumerate() {
        if p != player {
            for c in hand.iter().filter_map(|h| h.card) {
                left[c.index()] = left[c.index()].saturating_sub(1);
            }
        }
    }
    left
}

/// Removes impossible identities by counting: a card can't be an identity whose copies are all
/// elsewhere, including copies pinned to other cards of the same hand.
pub fn refine(masks: &mut [Mask], unseen: &[u8; 30]) {
    loop {
        let before: Vec<Mask> = masks.to_vec();
        for (i, mask) in masks.iter_mut().enumerate() {
            let mut left = *unseen;
            for (j, m) in before.iter().enumerate() {
                if j != i && m.count_ones() == 1 {
                    let k = m.trailing_zeros() as usize;
                    left[k] = left[k].saturating_sub(1);
                }
            }
            let kept = cards_in(*mask).filter(|c| left[c.index()] > 0).fold(0, |m, c| m | c.bit());
            // Conflicting inferences (possible with mixed strategies) must not erase a card.
            if kept != 0 {
                *mask = kept;
            }
        }
        if before == masks {
            return;
        }
    }
}

/// What `player` can deduce about their own hand from clues and counting alone.
pub fn hand_masks(view: &PlayerView, player: usize) -> Vec<Mask> {
    let mut masks: Vec<Mask> = view.hands[player].iter().map(|c| c.mask).collect();
    refine(&mut masks, &unseen_by(view, player));
    masks
}

/// Share of the unseen copies allowed by `mask` that also lie in `subset`.
pub fn probability(mask: Mask, subset: Mask, unseen: &[u8; 30]) -> f64 {
    let count = |m: Mask| cards_in(m).map(|c| unseen[c.index()] as f64).sum::<f64>();
    let total = count(mask);
    if total == 0.0 { 0.0 } else { count(mask & subset) / total }
}

pub fn subset(a: Mask, b: Mask) -> bool {
    a != 0 && a & !b == 0
}
