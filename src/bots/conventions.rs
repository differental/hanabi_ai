//! Human-style conventions (H-Group beginner level). See `strategies/conventions.md`.
//!
//! `notes` holds what the table is assumed to have inferred about each card beyond hard facts.
//! Every bot tracks notes for all hands, so it can check how a clue will be read before giving it.

use super::*;
use crate::knowledge::*;

#[derive(Clone, Debug, PartialEq)]
struct Finesse {
    /// Player expected to play `card` on their next turn.
    player: usize,
    card: usize,
    /// The clued card that this explains, and what it must then be.
    target: usize,
    identity: Mask,
}

#[derive(Clone)]
pub struct ConventionBot {
    notes: Vec<Mask>,
    finesses: Vec<Finesse>,
}

/// How a clue looks from the giver's side.
struct Reading {
    /// Cards that will now be played.
    plays: usize,
    finesse: bool,
    saves: bool,
    /// Cards clued that aren't needed or are clued elsewhere.
    wasted: f64,
}

/// Cost of cluing an unneeded card, on a scale where getting a card played is worth 10. Owners
/// trust that clued cards are needed, so such a clue often leads to a mistake later.
const WASTE: f64 = 20.0;

impl ConventionBot {
    pub fn new(_config: &GameConfig) -> Self {
        ConventionBot { notes: vec![!0; 60], finesses: vec![] }
    }

    fn is_noted(&self, held: &HeldCard) -> bool {
        self.notes[held.id] != !0
    }

    /// Oldest card without a clue: the one this player discards next.
    fn chop(&self, view: &PlayerView, player: usize) -> Option<usize> {
        view.hands[player].iter().position(|c| !c.clued() && !self.is_noted(c))
    }

    /// What `player` believes about their hand: facts, notes, and "clued cards are needed".
    fn beliefs(&self, view: &PlayerView, player: usize) -> Vec<Mask> {
        self.infer(view, player, true)
    }

    /// With `trusting` off, a clued card may also turn out to be a useless duplicate.
    fn infer(&self, view: &PlayerView, player: usize, trusting: bool) -> Vec<Mask> {
        let useless = view.useless_mask();
        let mut elsewhere = 0;
        for (p, hand) in view.hands.iter().enumerate() {
            if p != player {
                for c in hand.iter().filter(|h| h.clued()).filter_map(|h| h.card) {
                    elsewhere |= c.bit();
                }
            }
        }
        let narrow = |m: Mask, by: Mask| if m & by != 0 { m & by } else { m };
        let mut masks = hand_masks(view, player);
        for (m, held) in masks.iter_mut().zip(&view.hands[player]) {
            *m = narrow(*m, self.notes[held.id]);
            if held.clued() && trusting {
                *m = narrow(*m, !useless);
                *m = narrow(*m, !elsewhere);
            }
        }
        refine(&mut masks, &unseen_by(view, player));
        masks
    }

    /// Stacks as they will be once every card already known to be on its way has been played.
    fn expected_stacks(&self, view: &PlayerView) -> [u8; 6] {
        let playable = view.playable_mask();
        let mut coming = 0;
        for p in 0..view.players() {
            for (m, held) in self.beliefs(view, p).into_iter().zip(&view.hands[p]) {
                if !held.clued() && !self.is_noted(held) {
                    continue;
                }
                if m.count_ones() == 1 {
                    coming |= m;
                } else if subset(m, playable) {
                    coming |= held.card.map_or(0, |c| c.bit());
                }
            }
        }
        let mut stacks = view.stacks;
        for c in 0..view.variant().suits() {
            let top = &mut stacks[c as usize];
            while *top < 5 && coming & Card::new(c, *top + 1).bit() != 0 {
                *top += 1;
            }
        }
        stacks
    }

    /// The card `player` would play if told that they hold `card`: a clued card that fits
    /// (prompt), otherwise the newest card without a clue (finesse).
    fn connector(&self, view: &PlayerView, player: usize, card: Card) -> Option<usize> {
        let hand = &view.hands[player];
        let beliefs = self.beliefs(view, player);
        let fits = |&s: &usize| beliefs[s] & card.bit() != 0;
        let prompt = (0..hand.len()).rev().filter(|&s| hand[s].clued()).find(fits);
        prompt.or_else(|| {
            (0..hand.len()).rev().find(|&s| !hand[s].clued() && !self.is_noted(&hand[s])).filter(fits)
        })
    }

    fn focus(&self, view: &PlayerView, target: usize, touched: &[usize]) -> usize {
        let hand = &view.hands[target];
        let chop = self.chop(view, target);
        let new = || touched.iter().copied().filter(|&s| !hand[s].clued());
        new().find(|&s| Some(s) == chop).or(new().max()).unwrap_or(*touched.last().unwrap())
    }

    /// Cards that a clue on the next discard can be protecting.
    fn save_mask(view: &PlayerView, clue: Clue) -> Mask {
        let v = view.variant();
        let critical = view.critical_mask() & v.clue_mask(clue);
        match clue {
            Clue::Rank(5) => critical,
            Clue::Rank(2) => v.clue_mask(clue) & !view.useless_mask(),
            Clue::Rank(_) => critical,
            Clue::Color(_) => critical & !v.clue_mask(Clue::Rank(5)),
        }
    }

    /// Updates notes for a clue. `before` is the view just before it was given.
    fn read_clue(&mut self, before: &PlayerView, giver: usize, target: usize, clue: Clue, touched: &[usize]) {
        let view = before;
        let v = view.variant();
        let focus = self.focus(view, target, touched);
        let held = &view.hands[target][focus];
        let on_chop = self.chop(view, target) == Some(focus);
        let possible = self.beliefs(view, target)[focus] & v.clue_mask(clue);
        let stacks = self.expected_stacks(view);
        let mut direct = 0;
        for c in 0..v.suits() {
            if stacks[c as usize] < 5 {
                direct |= Card::new(c, stacks[c as usize] + 1).bit();
            }
        }
        if on_chop {
            direct |= Self::save_mask(view, clue);
        }
        let mut meaning = possible & direct;

        // A card one step too early asks someone acting before the target to play the missing card.
        let explained = held.card.is_some_and(|c| direct & c.bit() != 0);
        let n = view.players();
        let between: Vec<usize> = (1..n).map(|d| (giver + d) % n).take_while(|&p| p != target).collect();
        for c in 0..v.suits() {
            let top = stacks[c as usize];
            if top > 3 {
                continue;
            }
            let (missing, later) = (Card::new(c, top + 1), Card::new(c, top + 2));
            if possible & later.bit() == 0 || held.card.is_some_and(|x| x != later) {
                continue;
            }
            let found = between.iter().filter(|&&p| p != view.me).find_map(|&p| {
                let s = self.connector(view, p, missing)?;
                (view.hands[p][s].card == Some(missing)).then_some((p, s))
            });
            let mine = || {
                let me = view.me;
                let s = between.contains(&me).then(|| self.connector(view, me, missing))??;
                // Only when I can see that nothing simpler explains the clue.
                (held.card.is_some() && !explained).then_some((me, s))
            };
            if let Some((player, slot)) = found.or_else(mine) {
                let card = view.hands[player][slot].id;
                meaning |= later.bit();
                if held.card.is_some() && !explained {
                    self.notes[card] = missing.bit();
                }
                self.finesses.push(Finesse { player, card, target: held.id, identity: later.bit() });
            }
        }
        if meaning != 0 {
            self.notes[held.id] = meaning;
        }
    }

    /// A finesse is settled when the expected player acts: either they played the card, or the
    /// clue must have meant something else.
    fn settle(&mut self, player: usize, played: Option<usize>) {
        let (due, rest) = std::mem::take(&mut self.finesses).into_iter().partition(|f| f.player == player);
        self.finesses = rest;
        for f in due as Vec<Finesse> {
            if played != Some(f.card) {
                self.notes[f.card] = !0;
                let left = self.notes[f.target] & !f.identity;
                if left != 0 {
                    self.notes[f.target] = left;
                }
            }
        }
    }

    /// Simulates how a clue will be read. `None` if it would mislead anyone.
    fn reading(&self, view: &PlayerView, target: usize, clue: Clue, touched: &[usize]) -> Option<Reading> {
        let mut after = view.clone();
        let clue_mask = view.variant().clue_mask(clue);
        for (s, held) in after.hands[target].iter_mut().enumerate() {
            if touched.contains(&s) {
                held.mask &= clue_mask;
                held.marks.push(clue);
            } else {
                held.mask &= !clue_mask;
            }
        }
        let mut sim = self.clone();
        sim.read_clue(view, view.me, target, clue, touched);

        let playable = view.playable_mask();
        let mut plays = 0;
        for p in view.others(view.me) {
            let (old, new) = (self.beliefs(view, p), sim.beliefs(&after, p));
            for (s, held) in after.hands[p].iter().enumerate() {
                let card = held.card?;
                if !held.clued() && !sim.is_noted(held) {
                    continue;
                }
                let wrong =
                    new[s] & card.bit() == 0 || (subset(new[s], playable) && playable & card.bit() == 0);
                let was_wrong = old[s] & card.bit() == 0;
                if wrong && !was_wrong {
                    return None;
                }
            }
        }
        let (old, new) = (self.expected_stacks(view), sim.expected_stacks(&after));
        plays += new.iter().sum::<u8>().saturating_sub(old.iter().sum()) as usize;

        let hand = &view.hands[target];
        let chop = self.chop(view, target);
        let mine = self.beliefs(view, view.me);
        let mut wasted = 0.0;
        for &s in touched.iter().filter(|&&s| !hand[s].clued()) {
            let card = hand[s].card?;
            let twice =
                view.hands.iter().flatten().any(|h| h.id != hand[s].id && h.card == Some(card) && h.clued())
                    || touched.iter().any(|&o| o > s && hand[o].card == Some(card));
            let maybe_mine =
                view.hands[view.me].iter().zip(&mine).any(|(h, m)| h.clued() && m & card.bit() != 0);
            wasted += if view.is_useless(card) || twice {
                1.0
            } else if maybe_mine {
                0.4
            } else {
                0.0
            };
        }
        Some(Reading {
            plays,
            finesse: sim
                .finesses
                .iter()
                .any(|f| !self.finesses.contains(f) && sim.notes[f.card] != self.notes[f.card]),
            saves: chop.is_some_and(|s| touched.contains(&s) && Self::worth_saving(view, target, s)),
            wasted,
        })
    }

    /// 5s, other last copies, and 2s with no visible twin shouldn't be discarded.
    fn worth_saving(view: &PlayerView, player: usize, slot: usize) -> bool {
        let held = &view.hands[player][slot];
        let Some(card) = held.card else { return false };
        let twin = view.hands.iter().flatten().any(|h| h.id != held.id && h.card == Some(card));
        !view.is_playable(card) && view.is_critical(card)
            || (card.rank == 2 && !view.is_useless(card) && !twin)
    }

    fn best_clue(
        &self,
        view: &PlayerView,
        accept: impl Fn(usize, &Reading) -> bool,
    ) -> Option<(f64, Decision)> {
        let mut best: Option<(f64, Decision)> = None;
        for (target, clue, touched) in view.legal_clues() {
            let Some(r) = self.reading(view, target, clue, &touched) else { continue };
            if !accept(target, &r) {
                continue;
            }
            let info = rules::information(view, target, clue, &touched) as f64;
            let score = r.plays as f64 * 10.0 + r.saves as u8 as f64 * 4.0 - r.wasted * WASTE + info * 0.05;
            if best.as_ref().is_none_or(|b| score > b.0) {
                let what = match &r {
                    r if r.finesse => "Finesse: sets up a play from another hand",
                    r if r.plays > 0 => "Play clue",
                    r if r.saves => "Save clue: protects the next discard",
                    _ => "Harmless clue to pass the turn",
                };
                best = Some((score, Decision::new(Action::Clue { target, clue }, what)));
            }
        }
        best
    }
}

impl Bot for ConventionBot {
    fn observe(&mut self, before: &PlayerView, event: &Event, _after: &PlayerView) {
        match event {
            Event::Clue { player, target, clue, touched } => {
                self.settle(*player, None);
                self.read_clue(before, *player, *target, *clue, touched);
            }
            Event::Play { player, id, .. } => self.settle(*player, Some(*id)),
            Event::Discard { player, .. } => self.settle(*player, None),
        }
    }

    fn act(&mut self, view: &PlayerView) -> Decision {
        let me = view.me;
        let hand = &view.hands[me];
        let n = hand.len();
        let beliefs = self.beliefs(view, me);
        let playable = view.playable_mask();
        let play = |slot: usize, why: &str| {
            Decision::new(Action::Play { slot }, format!("{why} (card {})", position(n, slot)))
        };

        // 1. Answer a prompt or finesse at once, so nobody misreads the delay.
        for (slot, held) in hand.iter().enumerate() {
            let asked = self.finesses.iter().any(|f| f.player == me && f.card == held.id);
            if asked && self.is_noted(held) && subset(beliefs[slot], playable) {
                return play(slot, "Someone's clue only makes sense if I hold the missing card");
            }
        }

        // 2. Protect the next player's discard when they have nothing better to do.
        let next = (me + 1) % view.players();
        let next_busy = self.beliefs(view, next).iter().any(|&m| subset(m, playable));
        let in_danger = self.chop(view, next).is_some_and(|s| Self::worth_saving(view, next, s));
        if view.clues > 0
            && !next_busy
            && in_danger
            && let Some((_, d)) = self.best_clue(view, |t, r| t == next && (r.saves || r.plays > 0))
        {
            return d;
        }

        // 3. Play a card known to be playable, lowest rank first. The last mistake ends the game,
        // so then the card must be playable even if some partner clued a duplicate.
        let beliefs = if view.strikes + 1 < MAX_STRIKES { beliefs } else { self.infer(view, me, false) };
        let sure = (0..n)
            .filter(|&s| subset(beliefs[s], playable))
            .min_by_key(|&s| cards_in(beliefs[s]).map(|c| c.rank).min());
        if let Some(slot) = sure {
            return play(slot, "The clues say this card is playable");
        }

        // 4. Get cards played with a clue.
        if view.clues > 0
            && let Some((score, d)) = self.best_clue(view, |_, r| r.plays > 0)
            && score > 0.0
        {
            return d;
        }

        // With an empty deck a wrong guess costs nothing but a mistake.
        let unseen = unseen_by(view, me);
        if view.deck == 0 && view.strikes + 1 < MAX_STRIKES {
            let chance = |s: usize| probability(beliefs[s], playable, &unseen);
            if let Some(slot) =
                (0..n).max_by(|&a, &b| chance(a).total_cmp(&chance(b))).filter(|&s| chance(s) > 0.0)
            {
                return play(slot, "Last chance to score, so taking a guess");
            }
        }

        // 5. When every turn counts, or discarding isn't allowed, pass the turn with a clue.
        let trash = (0..n).find(|&s| subset(beliefs[s], view.useless_mask()));
        let chop = self.chop(view, me);
        let stall = view.clues == MAX_CLUES || view.pace() <= 0 || (trash.is_none() && chop.is_none());
        if view.clues > 0
            && stall
            && let Some((_, d)) = self.best_clue(view, |_, _| true)
        {
            return d;
        }
        if view.clues == MAX_CLUES {
            let (target, clue, _) = view.legal_clues().swap_remove(0);
            return Decision::new(Action::Clue { target, clue }, "Must clue, and no clue reads well");
        }

        // 6. Discard: known useless, then the oldest card without a clue, then the least risky.
        let (slot, why) = if let Some(s) = trash {
            (s, "This card is no longer needed")
        } else if let Some(s) = chop {
            (s, "Oldest card without a clue")
        } else {
            let risk = |s: usize| probability(beliefs[s], view.critical_mask(), &unseen);
            let s = (0..n).min_by(|&a, &b| risk(a).total_cmp(&risk(b))).unwrap();
            (s, "Every card is clued, so discarding the least risky")
        };
        Decision::new(Action::Discard { slot }, format!("{why} (card {})", position(n, slot)))
    }
}
