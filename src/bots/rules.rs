//! Ordered rule lists after Walton-Rivers et al., "Evaluating and Modelling Hanabi-Playing Agents"
//! (IGGI, Piers) and van den Bergh et al. The first rule that applies decides the move.

use super::*;
use crate::knowledge::*;
use rand::{SeedableRng, seq::IndexedRandom};
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug)]
pub enum Rule {
    /// Play the likeliest card if its chance is at least this. Never risks the last mistake
    /// unless the chance is 1.
    Play(f64),
    /// With an empty deck, play the likeliest card if a mistake can be afforded.
    HailMary,
    /// Clue a playable card its owner doesn't know to be playable.
    ClueUseful,
    /// With fewer than 4 tokens, clue a card its owner can then safely discard.
    ClueDispensable,
    /// Clue a useless card its owner doesn't know to be useless.
    ClueUseless,
    /// The clue that rules out the most possibilities.
    ClueMostInformation,
    ClueRandom,
    /// Discard the likeliest useless card if its chance is at least this.
    DiscardUseless(f64),
    DiscardOldest,
}

pub const IGGI: &[Rule] =
    &[Rule::Play(1.0), Rule::ClueUseful, Rule::DiscardUseless(1.0), Rule::DiscardOldest, Rule::ClueRandom];
pub const PIERS: &[Rule] = &[
    Rule::HailMary,
    Rule::Play(0.6),
    Rule::ClueUseful,
    Rule::ClueDispensable,
    Rule::DiscardUseless(1.0),
    Rule::DiscardOldest,
    Rule::ClueRandom,
];
pub const VAN_DEN_BERGH: &[Rule] = &[
    Rule::Play(0.6),
    Rule::DiscardUseless(1.0),
    Rule::ClueUseful,
    Rule::ClueUseless,
    Rule::ClueMostInformation,
    Rule::DiscardUseless(0.0),
];

pub struct RuleBot {
    rules: &'static [Rule],
    rng: ChaCha8Rng,
}

impl RuleBot {
    pub fn new(rules: &'static [Rule], seed: u64) -> Self {
        RuleBot { rules, rng: ChaCha8Rng::seed_from_u64(seed) }
    }

    fn apply(&mut self, rule: Rule, view: &PlayerView) -> Option<Decision> {
        let n = view.hands[view.me].len();
        let masks = hand_masks(view, view.me);
        let unseen = unseen_by(view, view.me);
        let likeliest = |subset: Mask| {
            let mut best: Option<(usize, f64)> = None;
            for (s, &m) in masks.iter().enumerate() {
                let p = if m & !subset == 0 { 1.0 } else { probability(m, subset, &unseen) };
                if best.is_none_or(|b| p > b.1) {
                    best = Some((s, p));
                }
            }
            best
        };
        let play = |min: f64, why: &str| {
            let (slot, p) = likeliest(view.playable_mask())?;
            (p >= min).then(|| {
                let pos = position(n, slot);
                Decision::new(
                    Action::Play { slot },
                    format!("{why}: card {pos} is playable with {:.0}% chance", p * 100.0),
                )
            })
        };
        let spare_mistake = view.strikes + 1 < MAX_STRIKES;
        match rule {
            Rule::Play(min) => play(if spare_mistake { min } else { 1.0 }, "Best play"),
            Rule::HailMary if view.deck == 0 && spare_mistake => play(0.01, "Nothing to lose at the end"),
            Rule::HailMary => None,
            Rule::ClueUseful => {
                let playable = view.playable_mask();
                self.clue_about(view, playable, playable, "it can be played now")
            }
            Rule::ClueUseless => {
                let useless = view.useless_mask();
                self.clue_about(view, useless, useless, "it is no longer needed")
            }
            Rule::ClueDispensable if view.clues < 4 => {
                let useless = view.useless_mask();
                self.clue_making_certain(view, useless)
            }
            Rule::ClueDispensable => None,
            Rule::ClueMostInformation => {
                let (target, clue, gain) = view
                    .legal_clues()
                    .into_iter()
                    .map(|(t, c, touched)| (t, c, information(view, t, c, &touched)))
                    .max_by_key(|x| x.2)?;
                Some(Decision::new(
                    Action::Clue { target, clue },
                    format!("Most informative clue: rules out {gain} possibilities"),
                ))
            }
            Rule::ClueRandom => {
                let (target, clue, _) = view.legal_clues().choose(&mut self.rng)?.clone();
                Some(Decision::new(Action::Clue { target, clue }, "Nothing better, so a random clue"))
            }
            Rule::DiscardUseless(min) if view.clues < MAX_CLUES => {
                let (slot, p) = likeliest(view.useless_mask())?;
                (p >= min).then(|| {
                    let pos = position(n, slot);
                    Decision::new(
                        Action::Discard { slot },
                        format!("Card {pos} is useless with {:.0}% chance", p * 100.0),
                    )
                })
            }
            Rule::DiscardOldest if view.clues < MAX_CLUES && n > 0 => {
                Some(Decision::new(Action::Discard { slot: 0 }, "Discarding the oldest card"))
            }
            Rule::DiscardUseless(_) | Rule::DiscardOldest => None,
        }
    }

    /// Clues a card in `interesting` whose owner isn't yet sure it lies in `known`.
    fn clue_about(
        &mut self,
        view: &PlayerView,
        interesting: Mask,
        known: Mask,
        why: &str,
    ) -> Option<Decision> {
        for target in view.others(view.me) {
            let masks = hand_masks(view, target);
            for (slot, held) in view.hands[target].iter().enumerate().rev() {
                let card = held.card?;
                if card.bit() & interesting == 0 || subset(masks[slot], known) {
                    continue;
                }
                // Prefer the half of the identity the owner is missing.
                let v = view.variant();
                let best = v
                    .clues()
                    .filter(|&c| v.touches(c, card) && masks[slot] & !v.clue_mask(c) != 0)
                    .max_by_key(|&c| {
                        let after = masks[slot] & v.clue_mask(c);
                        (subset(after, known), std::cmp::Reverse(after.count_ones()))
                    });
                if let Some(clue) = best {
                    return self.affordable(view, target, clue, format!("Points at the {card}: {why}"));
                }
            }
        }
        None
    }

    fn clue_making_certain(&mut self, view: &PlayerView, goal: Mask) -> Option<Decision> {
        let v = view.variant();
        for (target, clue, touched) in view.legal_clues() {
            let masks = hand_masks(view, target);
            if touched.iter().any(|&s| !subset(masks[s], goal) && subset(masks[s] & v.clue_mask(clue), goal))
            {
                return self.affordable(view, target, clue, "Shows a card that is safe to discard".into());
            }
        }
        None
    }

    fn affordable(&self, view: &PlayerView, target: usize, clue: Clue, why: String) -> Option<Decision> {
        (view.clues > 0).then(|| Decision::new(Action::Clue { target, clue }, why))
    }
}

/// Number of identities a clue rules out across the target's hand.
pub fn information(view: &PlayerView, target: usize, clue: Clue, touched: &[usize]) -> u32 {
    let clue_mask = view.variant().clue_mask(clue);
    hand_masks(view, target)
        .iter()
        .enumerate()
        .map(|(s, m)| {
            let after = if touched.contains(&s) { m & clue_mask } else { m & !clue_mask };
            m.count_ones() - after.count_ones()
        })
        .sum()
}

impl Bot for RuleBot {
    fn act(&mut self, view: &PlayerView) -> Decision {
        for &rule in self.rules {
            if let Some(d) = self.apply(rule, view) {
                return d;
            }
        }
        // Only reachable when no clue is possible and discarding is illegal, or vice versa.
        Decision::new(view.legal_actions().pop().unwrap(), "No rule applied")
    }
}
