//! Greedy value-based bot: gives every legal action a number and takes the highest.
//!
//! Beliefs are card counting multiplied by a per-card weight for each identity. A clue raises the
//! weight of "playable now" for the card it focuses on, because partners clue with a purpose.

use super::*;
use crate::knowledge::*;

#[derive(Clone, Debug)]
pub struct Weights {
    /// Playing a card successfully.
    pub play: f64,
    /// Making a mistake, multiplied by 1, 2 or 6 for the first, second and third.
    pub mistake: f64,
    /// Discarding the last copy of a card that is still needed.
    pub lose_critical: f64,
    /// Discarding a needed card that has another copy.
    pub lose_useful: f64,
    /// Value of a clue token when few are left; shrinks as tokens accumulate.
    pub token: f64,
    /// Ruling out one bit of uncertainty about a needed card.
    pub information: f64,
    /// Marking a critical card its owner would discard next.
    pub save: f64,
    /// How strongly a clue suggests its focus is playable.
    pub signal_play: f64,
    /// How strongly a clue on the next discard suggests that card is critical.
    pub signal_save: f64,
    /// Chance of being playable at which a partner is assumed to play.
    pub trust: f64,
    /// Discarding when no spare turns are left.
    pub hurry: f64,
}

/// Found with `examples/tune.rs`.
impl Default for Weights {
    fn default() -> Self {
        Weights {
            play: 10.0,
            mistake: 8.94,
            lose_critical: 15.87,
            lose_useful: 2.25,
            token: 6.56,
            information: 0.3,
            save: 5.31,
            signal_play: 31.9,
            signal_save: 4.42,
            trust: 0.77,
            hurry: 8.19,
        }
    }
}

type Belief = [f64; 30];

pub struct ValueBot {
    w: Weights,
    /// Identity weights by card id.
    signals: Vec<Belief>,
}

impl ValueBot {
    pub fn new(w: Weights) -> Self {
        ValueBot { w, signals: vec![[1.0; 30]; 60] }
    }

    /// Effect of a clue on the identity weights of the touched cards.
    fn signal(&self, view: &PlayerView, target: usize, touched: &[usize]) -> Vec<(usize, Belief)> {
        let hand = &view.hands[target];
        let next_discard = hand.iter().position(|c| !c.clued());
        let new = touched.iter().copied().filter(|&s| !hand[s].clued());
        let focus =
            new.clone().find(|&s| Some(s) == next_discard).or(new.max()).or(touched.iter().copied().max());
        let (playable, useless, critical) = (view.playable_mask(), view.useless_mask(), view.critical_mask());
        touched
            .iter()
            .map(|&s| {
                let mut b = self.signals[hand[s].id];
                for c in cards_in(view.variant().all_mask()) {
                    let x = &mut b[c.index()];
                    if Some(s) == focus {
                        if playable & c.bit() != 0 {
                            *x *= self.w.signal_play;
                        } else if Some(s) == next_discard && critical & c.bit() != 0 {
                            *x *= self.w.signal_save;
                        }
                    }
                    if useless & c.bit() != 0 {
                        *x *= 0.3;
                    }
                }
                (s, b)
            })
            .collect()
    }

    fn belief(mask: Mask, unseen: &[u8; 30], signal: &Belief) -> Belief {
        let mut b = [0.0; 30];
        for c in cards_in(mask) {
            b[c.index()] = unseen[c.index()] as f64 * signal[c.index()];
        }
        let total: f64 = b.iter().sum();
        if total > 0.0 {
            b.iter_mut().for_each(|x| *x /= total);
        }
        b
    }

    fn chance(b: &Belief, subset: Mask) -> f64 {
        cards_in(subset).map(|c| b[c.index()]).sum()
    }

    fn token_value(&self, clues: u8) -> f64 {
        self.w.token * (1.0 - clues as f64 / 10.0)
    }

    fn mistake_cost(&self, strikes: u8) -> f64 {
        self.w.mistake * [1.0, 2.0, 6.0][strikes.min(2) as usize]
    }

    /// Expected cost of the card leaving the game. Low ranks block more points.
    fn loss(&self, view: &PlayerView, b: &Belief) -> f64 {
        cards_in(view.variant().all_mask() & !view.useless_mask())
            .map(|c| {
                let cost = if view.is_critical(c) {
                    self.w.lose_critical * (1.0 + (view.reachable(c.color) - c.rank) as f64 * 0.4)
                } else {
                    self.w.lose_useful
                };
                b[c.index()] * cost
            })
            .sum()
    }

    fn entropy(b: &Belief) -> f64 {
        b.iter().filter(|&&p| p > 0.0).map(|p| -p * p.log2()).sum()
    }

    fn clue_value(&self, view: &PlayerView, target: usize, clue: Clue, touched: &[usize]) -> f64 {
        let hand = &view.hands[target];
        let unseen = unseen_by(view, target);
        let playable = view.playable_mask();
        let clue_mask = view.variant().clue_mask(clue);
        let next_discard = hand.iter().position(|c| !c.clued());
        let signals = self.signal(view, target, touched);
        let before = hand_masks(view, target);
        let mut after: Vec<Mask> = before
            .iter()
            .enumerate()
            .map(|(s, m)| if touched.contains(&s) { m & clue_mask } else { m & !clue_mask })
            .collect();
        refine(&mut after, &unseen);

        // Partners play their most promising card if it is promising enough.
        let mut value = 0.0;
        let (mut best_before, mut best_after) = ((0.0, 0), (0.0, 0));
        for (s, held) in hand.iter().enumerate() {
            let Some(card) = held.card else { continue };
            let old_signal = &self.signals[held.id];
            let new_signal = signals.iter().find(|x| x.0 == s).map_or(old_signal, |x| &x.1);
            let (b0, b1) =
                (Self::belief(before[s], &unseen, old_signal), Self::belief(after[s], &unseen, new_signal));
            let (p0, p1) = (Self::chance(&b0, playable), Self::chance(&b1, playable));
            if p0 > best_before.0 {
                best_before = (p0, s);
            }
            if p1 > best_after.0 {
                best_after = (p1, s);
            }
            // Smaller credit for progress on cards that won't be played right away.
            if view.is_playable(card) {
                value += self.w.play * 0.35 * (p1 - p0);
            } else {
                value -= self.mistake_cost(view.strikes) * 0.35 * (p1 - p0).max(0.0);
            }
            if !view.is_useless(card) {
                value += self.w.information * (Self::entropy(&b0) - Self::entropy(&b1));
            }
            if Some(s) == next_discard && touched.contains(&s) && view.is_critical(card) {
                value += self.w.save;
            }
        }
        let outcome = |(p, s): (f64, usize)| match hand.get(s).and_then(|h| h.card) {
            Some(c) if p >= self.w.trust && view.is_playable(c) => self.w.play,
            Some(_) if p >= self.w.trust => -self.mistake_cost(view.strikes),
            _ => 0.0,
        };
        value + outcome(best_after) - outcome(best_before)
    }
}

impl Bot for ValueBot {
    fn observe(&mut self, before: &PlayerView, event: &Event, _after: &PlayerView) {
        if let Event::Clue { target, touched, .. } = event {
            for (s, b) in self.signal(before, *target, touched) {
                self.signals[before.hands[*target][s].id] = b;
            }
        }
    }

    fn act(&mut self, view: &PlayerView) -> Decision {
        let me = view.me;
        let n = view.hands[me].len();
        let unseen = unseen_by(view, me);
        let masks = hand_masks(view, me);
        let playable = view.playable_mask();
        let mut options: Vec<(f64, Decision)> = vec![];
        for (slot, held) in view.hands[me].iter().enumerate() {
            let b = Self::belief(masks[slot], &unseen, &self.signals[held.id]);
            let p = Self::chance(&b, playable);
            let pos = position(n, slot);
            let mut missed = b;
            cards_in(playable).for_each(|c| missed[c.index()] = 0.0);
            let value =
                p * self.w.play - (1.0 - p) * self.mistake_cost(view.strikes) - self.loss(view, &missed);
            let why = format!("Play card {pos}: {:.0}% playable, value {value:.1}", p * 100.0);
            options.push((value, Decision::new(Action::Play { slot }, why)));
            if view.clues < MAX_CLUES {
                let loss = self.loss(view, &b);
                let hurry = if view.pace() <= 0 { self.w.hurry } else { 0.0 };
                // The tiny slot term keeps ties on the oldest card, as partners expect.
                let value = self.token_value(view.clues) - loss - hurry - slot as f64 * 0.01;
                let why = format!("Discard card {pos}: expected loss {loss:.1}, value {value:.1}");
                options.push((value, Decision::new(Action::Discard { slot }, why)));
            }
        }
        for (target, clue, touched) in view.legal_clues() {
            let value = self.clue_value(view, target, clue, &touched) - self.token_value(view.clues - 1);
            let why = format!("Clue {clue}: value {value:.1}");
            options.push((value, Decision::new(Action::Clue { target, clue }, why)));
        }
        options.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap().1
    }
}
