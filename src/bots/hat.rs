//! Hat-guessing, after Cox et al., "How to Make the Perfect Fireworks Display". See
//! `strategies/hat.md`.
//!
//! `public` is what everyone at the table knows about each card, so all players compute the same
//! question for every hand. A clue announces the sum of all answers; each receiver subtracts the
//! answers they can see and is left with their own.

use super::*;
use crate::knowledge::*;
use serde::{Deserialize, Serialize};

pub struct HatBot {
    public: Vec<Mask>,
}

/// The agreed question about one hand. Answers run from 0 up to the number of clue values.
#[derive(Debug)]
struct Question {
    playable: Mask,
    useless: Mask,
    /// Slots checked in order for "is this the first playable one?", with the number of
    /// answers available to describe it.
    scan: Vec<(usize, usize)>,
    rest: Rest,
}

/// What the remaining answers mean when no scanned card is playable.
#[derive(Debug)]
enum Rest {
    /// "The first useless card is at this position", or none of them is.
    Useless(Vec<usize>),
    /// Splits the identities of one card into this many groups.
    Identity(usize, usize),
}

/// Group of an identity when `mask` is dealt into `groups` piles.
fn group_of(mask: Mask, groups: usize, card: Card) -> usize {
    (mask & (card.bit() - 1)).count_ones() as usize % groups
}

fn group(mask: Mask, groups: usize, g: usize) -> Mask {
    cards_in(mask).filter(|&c| group_of(mask, groups, c) == g).fold(0, |m, c| m | c.bit())
}

impl Question {
    fn answer(&self, masks: &[Mask], cards: &[Card]) -> usize {
        let mut base = 0;
        for &(s, groups) in &self.scan {
            if self.playable & cards[s].bit() != 0 {
                return base + group_of(masks[s] & self.playable, groups, cards[s]);
            }
            base += groups;
        }
        base + match &self.rest {
            Rest::Useless(slots) => {
                slots.iter().position(|&s| self.useless & cards[s].bit() != 0).unwrap_or(slots.len())
            }
            Rest::Identity(s, groups) => group_of(masks[*s], *groups, cards[*s]),
        }
    }

    /// Narrows a hand's masks to what the answer says.
    fn learn(&self, masks: &mut [Mask], mut answer: usize) {
        let original = masks.to_vec();
        for &(s, groups) in &self.scan {
            if answer < groups {
                keep(&mut masks[s], group(original[s] & self.playable, groups, answer));
                return;
            }
            answer -= groups;
            keep(&mut masks[s], !self.playable);
        }
        match &self.rest {
            Rest::Useless(slots) => {
                for (i, &s) in slots.iter().enumerate() {
                    if i == answer {
                        keep(&mut masks[s], self.useless);
                        return;
                    }
                    keep(&mut masks[s], !self.useless);
                }
            }
            Rest::Identity(s, groups) => keep(&mut masks[*s], group(original[*s], *groups, answer)),
        }
    }
}

/// Narrows a mask unless that would leave nothing (a player broke the agreement).
fn keep(mask: &mut Mask, by: Mask) {
    if *mask & by != 0 {
        *mask &= by;
    }
}

/// Help for a human playing this strategy, from what their seat can see.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Advice {
    /// Identities each own card can still be, oldest first.
    pub hand: Vec<Mask>,
    /// Clues that announce the correct value now.
    pub clues: Vec<(usize, Clue)>,
    pub value: usize,
    pub modulus: usize,
    /// The move a bot would make here, in words.
    pub suggestion: String,
}

impl HatBot {
    pub fn new(config: &GameConfig) -> Self {
        HatBot { public: vec![config.variant.all_mask(); 60] }
    }

    fn modulus(view: &PlayerView) -> usize {
        3 * (view.players() - 1)
    }

    /// Combines clue marks, earlier answers and public card counting.
    fn refresh(&mut self, view: &PlayerView) {
        let ids: Vec<usize> = view.hands.iter().flatten().map(|h| h.id).collect();
        let mut masks: Vec<Mask> = view
            .hands
            .iter()
            .flatten()
            .map(|h| if self.public[h.id] & h.mask != 0 { self.public[h.id] & h.mask } else { h.mask })
            .collect();
        refine(&mut masks, &unseen_on_table(&view.table));
        for (id, m) in ids.into_iter().zip(masks) {
            self.public[id] = m;
        }
    }

    fn masks(&self, view: &PlayerView, player: usize) -> Vec<Mask> {
        view.hands[player].iter().map(|h| self.public[h.id]).collect()
    }

    /// Public knowledge plus what `player` sees in other hands.
    fn private(&self, view: &PlayerView, player: usize) -> Vec<Mask> {
        let mut masks = self.masks(view, player);
        refine(&mut masks, &unseen_by(view, player));
        masks
    }

    /// Built from public information only, so every player gets the same question.
    fn question(&self, view: &PlayerView, player: usize) -> Question {
        let answers = Self::modulus(view);
        let masks = self.masks(view, player);
        let unseen = unseen_on_table(&view.table);
        // A playable card whose location is already public doesn't need finding twice.
        let located = view
            .hands
            .iter()
            .flatten()
            .map(|h| self.public[h.id])
            .filter(|m| m.count_ones() == 1)
            .fold(0, |a, m| a | m);
        let playable = view.playable_mask() & !located;
        let useless = view.useless_mask();

        let mut slots: Vec<usize> =
            (0..masks.len()).filter(|&s| masks[s] & playable != 0 && masks[s] & !playable != 0).collect();
        let chance = |s: usize| probability(masks[s], playable, &unseen);
        slots.sort_by(|&a, &b| chance(b).total_cmp(&chance(a)).then(b.cmp(&a)));
        slots.truncate(answers - 1);

        let mut scan: Vec<(usize, usize)> = slots.into_iter().map(|s| (s, 1)).collect();
        let doubtful: Vec<usize> =
            (0..masks.len()).filter(|&s| masks[s] & useless != 0 && masks[s] & !useless != 0).collect();
        // Share out the spare answers: more detail on the likeliest play, then on useless cards.
        let mut spare = answers - scan.len() - 1;
        let mut trash = 0;
        while spare > 0 {
            let start = spare;
            for (s, groups) in scan.iter_mut() {
                if spare > 0 && *groups < (masks[*s] & playable).count_ones() as usize {
                    *groups += 1;
                    spare -= 1;
                }
                if spare > 0 && trash < doubtful.len() {
                    trash += 1;
                    spare -= 1;
                }
            }
            if spare == start {
                break;
            }
        }
        let widest = (0..masks.len()).max_by_key(|&s| (masks[s].count_ones(), s));
        let rest = match widest {
            Some(s) if scan.is_empty() && doubtful.is_empty() => Rest::Identity(s, answers),
            _ if scan.is_empty() => Rest::Useless(doubtful.into_iter().take(answers - 1).collect()),
            _ => Rest::Useless(doubtful.into_iter().take(trash).collect()),
        };
        Question { playable, useless, scan, rest }
    }

    fn answer(&self, view: &PlayerView, player: usize) -> Option<usize> {
        let cards: Option<Vec<Card>> = view.hands[player].iter().map(|h| h.card).collect();
        Some(self.question(view, player).answer(&self.masks(view, player), &cards?))
    }

    /// The agreed card that clue classes refer to: the least known one, newest first on ties.
    fn marker(&self, view: &PlayerView, player: usize) -> usize {
        let masks = self.masks(view, player);
        (0..masks.len()).max_by_key(|&s| (masks[s].count_ones(), s)).unwrap()
    }

    /// The number a clue announces.
    fn value(&self, view: &PlayerView, giver: usize, target: usize, clue: Clue, touched: &[usize]) -> usize {
        let n = view.players();
        let class = match (touched.contains(&self.marker(view, target)), clue) {
            (true, Clue::Rank(_)) => 0,
            (true, Clue::Color(_)) => 1,
            (false, _) => 2,
        };
        3 * ((target + n - giver - 1) % n) + class
    }

    /// The number this seat should announce.
    fn wanted(&self, view: &PlayerView) -> usize {
        let sum: usize = view.others(view.me).filter_map(|p| self.answer(view, p)).sum();
        sum % Self::modulus(view)
    }

    /// Clues announcing the correct value, most informative first.
    fn correct_clues(&self, view: &PlayerView) -> Vec<(usize, Clue)> {
        let wanted = self.wanted(view);
        let mut out: Vec<_> = view
            .legal_clues()
            .into_iter()
            .filter(|(t, c, touched)| self.value(view, view.me, *t, *c, touched) == wanted)
            .map(|(t, c, touched)| (rules::information(view, t, c, &touched), t, c))
            .collect();
        out.sort_by_key(|x| std::cmp::Reverse(x.0));
        out.into_iter().map(|(_, t, c)| (t, c)).collect()
    }

    /// Players without a known play who would learn of one from a correct clue.
    fn new_plays(&self, view: &PlayerView) -> usize {
        let playable = view.playable_mask();
        let ready = |masks: &[Mask]| masks.iter().any(|&m| subset(m, playable));
        view.others(view.me)
            .filter(|&p| {
                if ready(&self.private(view, p)) {
                    return false;
                }
                let mut masks = self.masks(view, p);
                let Some(a) = self.answer(view, p) else { return false };
                self.question(view, p).learn(&mut masks, a);
                refine(&mut masks, &unseen_by(view, p));
                ready(&masks)
            })
            .count()
    }

    /// For the human calculator. Only meaningful on this seat's turn, except `hand`.
    pub fn advice(&mut self, view: &PlayerView) -> Advice {
        Advice {
            hand: self.private(view, view.me),
            clues: if view.clues > 0 { self.correct_clues(view) } else { vec![] },
            value: self.wanted(view),
            modulus: Self::modulus(view),
            suggestion: self.act(view).reason,
        }
    }
}

impl Bot for HatBot {
    fn observe(&mut self, before: &PlayerView, event: &Event, after: &PlayerView) {
        if let Event::Clue { player: giver, target, clue, touched } = event {
            self.refresh(before);
            let modulus = Self::modulus(before);
            let mut mine = self.value(before, *giver, *target, *clue, touched);
            let mut learned = vec![];
            for p in before.others(*giver).filter(|&p| p != before.me) {
                let a = self.answer(before, p).expect("other hands are visible");
                mine = (mine + modulus - a) % modulus;
                learned.push((p, a));
            }
            if *giver != before.me {
                learned.push((before.me, mine));
            }
            // All questions refer to the moment before the clue.
            let updates: Vec<_> = learned
                .into_iter()
                .map(|(p, a)| {
                    let mut masks = self.masks(before, p);
                    self.question(before, p).learn(&mut masks, a);
                    (p, masks)
                })
                .collect();
            for (p, masks) in updates {
                for (held, m) in before.hands[p].iter().zip(masks) {
                    self.public[held.id] = m;
                }
            }
        }
        self.refresh(after);
    }

    fn act(&mut self, view: &PlayerView) -> Decision {
        self.refresh(view);
        let n = view.hands[view.me].len();
        let masks = self.private(view, view.me);
        let unseen = unseen_by(view, view.me);
        let playable = view.playable_mask();
        let act = |action: Action, slot: usize, why: &str| {
            Decision::new(action, format!("{why} (card {})", position(n, slot)))
        };

        let sure = (0..n)
            .filter(|&s| subset(masks[s], playable))
            .min_by_key(|&s| (cards_in(masks[s]).map(|c| c.rank).min(), masks[s].count_ones()));
        if let Some(slot) = sure {
            return act(Action::Play { slot }, slot, "Known to be playable");
        }

        let clues = if view.clues > 0 { self.correct_clues(view) } else { vec![] };
        let clue = |why: String| {
            clues.first().map(|&(target, clue)| Decision::new(Action::Clue { target, clue }, why))
        };
        let new_plays = self.new_plays(view);
        let useless = (0..n).find(|&s| subset(masks[s], view.useless_mask()));
        let can_discard = view.clues < MAX_CLUES;
        let announce = format!("Announces {} of {}", self.wanted(view), Self::modulus(view));

        if new_plays > 0
            && let Some(d) = clue(format!("{announce}: gives {new_plays} player(s) a card to play"))
        {
            return d;
        }
        if view.deck == 0 && view.strikes + 1 < MAX_STRIKES {
            let chance = |s: usize| probability(masks[s], playable, &unseen);
            if let Some(slot) =
                (0..n).max_by(|&a, &b| chance(a).total_cmp(&chance(b))).filter(|&s| chance(s) > 0.0)
            {
                return act(Action::Play { slot }, slot, "Last chance to score, so taking a guess");
            }
        }
        if can_discard
            && view.pace() > 0
            && let Some(slot) = useless
        {
            return act(Action::Discard { slot }, slot, "Known to be useless");
        }
        if let Some(d) = clue(format!("{announce}: narrows down every hand")) {
            return d;
        }
        if can_discard {
            let slot = useless.unwrap_or_else(|| {
                let risk = |s: usize| {
                    10.0 * probability(masks[s], view.critical_mask(), &unseen)
                        + probability(masks[s], !view.useless_mask(), &unseen)
                };
                (0..n).min_by(|&a, &b| risk(a).total_cmp(&risk(b))).unwrap()
            });
            return act(Action::Discard { slot }, slot, "Least risky discard");
        }
        // All 8 tokens and no clue has the right value: a wrong one would mislead everybody.
        let chance = |s: usize| probability(masks[s], playable, &unseen);
        let slot = (0..n).max_by(|&a, &b| chance(a).total_cmp(&chance(b))).unwrap();
        act(Action::Play { slot }, slot, "No correct clue exists, so playing the likeliest card")
    }
}
