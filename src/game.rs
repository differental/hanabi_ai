//! Rules engine. Only [`Game`] holds the full state; bots and clients get a [`PlayerView`].

use rand::{SeedableRng, seq::SliceRandom};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

pub const MAX_CLUES: u8 = 8;
pub const MAX_STRIKES: u8 = 3;
pub const RAINBOW: u8 = 5;
pub const COLOR_NAMES: [&str; 6] = ["red", "white", "blue", "green", "yellow", "rainbow"];
pub const COLOR_LETTERS: [char; 6] = ['R', 'W', 'B', 'G', 'Y', 'M'];

/// A set of card identities, one bit per [`Card::index`].
pub type Mask = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Card {
    pub color: u8,
    /// 1 to 5.
    pub rank: u8,
}

impl Card {
    pub fn new(color: u8, rank: u8) -> Self {
        Card { color, rank }
    }
    pub fn index(self) -> usize {
        self.color as usize * 5 + self.rank as usize - 1
    }
    pub fn from_index(i: usize) -> Self {
        Card::new((i / 5) as u8, (i % 5) as u8 + 1)
    }
    pub fn bit(self) -> Mask {
        1 << self.index()
    }
}

impl std::fmt::Display for Card {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", COLOR_NAMES[self.color as usize], self.rank)
    }
}

/// Iterates over the cards in a mask.
pub fn cards_in(mut mask: Mask) -> impl Iterator<Item = Card> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        Some(Card::from_index(i))
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    /// Five suits, 50 cards.
    #[default]
    Standard,
    /// Ten rainbow cards, touched by every colour clue.
    Wild,
    /// Five rainbow cards (one of each), touched by every colour clue.
    WildShort,
    /// Ten rainbow cards behaving as an ordinary sixth colour.
    Plain,
    /// Five rainbow cards (one of each) behaving as an ordinary sixth colour.
    PlainShort,
}

impl Variant {
    pub const ALL: [Variant; 5] =
        [Variant::Standard, Variant::Wild, Variant::WildShort, Variant::Plain, Variant::PlainShort];
    pub fn suits(self) -> u8 {
        if self == Variant::Standard { 5 } else { 6 }
    }
    pub fn is_wild(self) -> bool {
        matches!(self, Variant::Wild | Variant::WildShort)
    }
    /// Number of colours that may be named in a clue.
    pub fn clue_colors(self) -> u8 {
        if self.is_wild() { 5 } else { self.suits() }
    }
    pub fn max_score(self) -> u8 {
        self.suits() * 5
    }
    pub fn copies(self, card: Card) -> u8 {
        if card.color >= self.suits() {
            return 0;
        }
        let short = matches!(self, Variant::WildShort | Variant::PlainShort);
        match card.rank {
            _ if short && card.color == RAINBOW => 1,
            1 => 3,
            5 => 1,
            _ => 2,
        }
    }
    pub fn all_mask(self) -> Mask {
        (1 << (self.suits() as u32 * 5)) - 1
    }
    pub fn deck(self) -> Vec<Card> {
        cards_in(self.all_mask()).flat_map(|c| std::iter::repeat_n(c, self.copies(c) as usize)).collect()
    }
    pub fn touches(self, clue: Clue, card: Card) -> bool {
        match clue {
            Clue::Rank(r) => card.rank == r,
            Clue::Color(c) => card.color == c || (self.is_wild() && card.color == RAINBOW),
        }
    }
    pub fn clue_mask(self, clue: Clue) -> Mask {
        cards_in(self.all_mask()).filter(|&c| self.touches(clue, c)).fold(0, |m, c| m | c.bit())
    }
    pub fn clues(self) -> impl Iterator<Item = Clue> {
        (1..=5).map(Clue::Rank).chain((0..self.clue_colors()).map(Clue::Color))
    }
    pub fn name(self) -> &'static str {
        match self {
            Variant::Standard => "standard",
            Variant::Wild => "wild",
            Variant::WildShort => "wild-short",
            Variant::Plain => "plain",
            Variant::PlainShort => "plain-short",
        }
    }
}

impl std::str::FromStr for Variant {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        Variant::ALL.into_iter().find(|v| v.name() == s).ok_or_else(|| {
            let names: Vec<_> = Variant::ALL.iter().map(|v| v.name()).collect();
            format!("unknown variant '{s}', expected one of {}", names.join(", "))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clue {
    Color(u8),
    Rank(u8),
}

impl std::fmt::Display for Clue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Clue::Color(c) => write!(f, "{}", COLOR_NAMES[*c as usize]),
            Clue::Rank(r) => write!(f, "{r}"),
        }
    }
}

/// Slots count from the oldest card (0) to the newest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Play { slot: usize },
    Discard { slot: usize },
    Clue { target: usize, clue: Clue },
}

/// Public result of an action, visible to every player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Play { player: usize, slot: usize, id: usize, card: Card, success: bool },
    Discard { player: usize, slot: usize, id: usize, card: Card },
    Clue { player: usize, target: usize, clue: Clue, touched: Vec<usize> },
}

impl Event {
    pub fn player(&self) -> usize {
        match self {
            Event::Play { player, .. } | Event::Discard { player, .. } | Event::Clue { player, .. } => {
                *player
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub players: usize,
    pub variant: Variant,
    /// Count the cards played even after the third mistake, instead of scoring 0.
    #[serde(default)]
    pub keep_score_on_strikeout: bool,
}

impl GameConfig {
    pub fn new(players: usize, variant: Variant) -> Self {
        GameConfig { players, variant, keep_score_on_strikeout: false }
    }
    pub fn hand_size(&self) -> usize {
        if self.players <= 3 { 5 } else { 4 }
    }
}

/// Everything visible to all players: the table minus the faces of cards in hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub config: GameConfig,
    /// Highest rank played per suit.
    pub stacks: [u8; 6],
    /// Discarded or misplayed copies, by [`Card::index`].
    pub discards: Vec<u8>,
    pub clues: u8,
    pub strikes: u8,
    pub deck: usize,
    pub turn: usize,
    /// Turns left once the deck is empty.
    pub final_turns: Option<usize>,
    pub over: bool,
}

impl Table {
    pub fn played(&self) -> u8 {
        self.stacks.iter().sum()
    }
    pub fn score(&self) -> u8 {
        if self.strikes >= MAX_STRIKES && !self.config.keep_score_on_strikeout { 0 } else { self.played() }
    }
    pub fn is_playable(&self, c: Card) -> bool {
        self.stacks[c.color as usize] + 1 == c.rank
    }
    /// Already played, or unreachable because a lower rank is gone.
    pub fn is_useless(&self, c: Card) -> bool {
        c.rank <= self.stacks[c.color as usize] || c.rank > self.reachable(c.color)
    }
    /// Highest rank this suit can still get to.
    pub fn reachable(&self, color: u8) -> u8 {
        let mut top = self.stacks[color as usize];
        while top < 5 && self.remaining(Card::new(color, top + 1)) > 0 {
            top += 1;
        }
        top
    }
    /// Copies not yet discarded (counts any copy on the stack as remaining).
    pub fn remaining(&self, c: Card) -> u8 {
        self.config.variant.copies(c) - self.discards[c.index()]
    }
    /// Useful, and the last copy.
    pub fn is_critical(&self, c: Card) -> bool {
        !self.is_useless(c) && self.remaining(c) == 1
    }
    pub fn mask_where(&self, f: impl Fn(Card) -> bool) -> Mask {
        cards_in(self.config.variant.all_mask()).filter(|&c| f(c)).fold(0, |m, c| m | c.bit())
    }
    pub fn playable_mask(&self) -> Mask {
        self.mask_where(|c| self.is_playable(c))
    }
    pub fn useless_mask(&self) -> Mask {
        self.mask_where(|c| self.is_useless(c))
    }
    pub fn critical_mask(&self) -> Mask {
        self.mask_where(|c| self.is_critical(c))
    }
    /// Best score still reachable given the discards.
    pub fn best_possible(&self) -> u8 {
        (0..self.config.variant.suits()).map(|c| self.reachable(c)).sum()
    }
    /// Discards that can still happen before the maximum score runs out of turns.
    pub fn pace(&self) -> i32 {
        self.played() as i32 + self.deck as i32 + self.config.players as i32 - self.best_possible() as i32
    }
}

/// A card in hand as one player sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldCard {
    /// Order in which the card left the deck; identifies the physical card, reveals nothing.
    pub id: usize,
    /// `None` for the viewer's own cards.
    pub card: Option<Card>,
    /// Identities allowed by the clues this card has received (and not received).
    pub mask: Mask,
    /// Clues that touched the card, in order.
    pub marks: Vec<Clue>,
}

impl HeldCard {
    pub fn clued(&self) -> bool {
        !self.marks.is_empty()
    }
}

/// What one player can legitimately see.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub me: usize,
    pub table: Table,
    /// Oldest card first.
    pub hands: Vec<Vec<HeldCard>>,
}

impl std::ops::Deref for PlayerView {
    type Target = Table;
    fn deref(&self) -> &Table {
        &self.table
    }
}

impl PlayerView {
    pub fn players(&self) -> usize {
        self.table.config.players
    }
    pub fn variant(&self) -> Variant {
        self.table.config.variant
    }
    /// The other players, in turn order starting after `from`.
    pub fn others(&self, from: usize) -> impl Iterator<Item = usize> + use<> {
        let n = self.players();
        (1..n).map(move |d| (from + d) % n)
    }
    /// Slots of a visible hand touched by a clue.
    pub fn touched(&self, target: usize, clue: Clue) -> Vec<usize> {
        let v = self.variant();
        (0..self.hands[target].len())
            .filter(|&s| self.hands[target][s].card.is_some_and(|c| v.touches(clue, c)))
            .collect()
    }
    /// Legal clues with the slots they touch.
    pub fn legal_clues(&self) -> Vec<(usize, Clue, Vec<usize>)> {
        if self.table.clues == 0 {
            return vec![];
        }
        let mut out = vec![];
        for target in self.others(self.me) {
            for clue in self.variant().clues() {
                let touched = self.touched(target, clue);
                if !touched.is_empty() {
                    out.push((target, clue, touched));
                }
            }
        }
        out
    }
    pub fn legal_actions(&self) -> Vec<Action> {
        let slots = 0..self.hands[self.me].len();
        let mut out: Vec<Action> = slots.clone().map(|slot| Action::Play { slot }).collect();
        if self.table.clues < MAX_CLUES {
            out.extend(slots.map(|slot| Action::Discard { slot }));
        }
        out.extend(self.legal_clues().into_iter().map(|(target, clue, _)| Action::Clue { target, clue }));
        out
    }
}

#[derive(Clone, Debug)]
pub struct Game {
    pub table: Table,
    /// Remaining cards, drawn from the end.
    deck: Vec<Card>,
    /// Every card is visible here (`card` is always `Some`).
    hands: Vec<Vec<HeldCard>>,
    next_id: usize,
}

impl Game {
    pub fn new(config: GameConfig, seed: u64) -> Self {
        let mut deck = config.variant.deck();
        deck.shuffle(&mut ChaCha8Rng::seed_from_u64(seed));
        Game::with_deck(config, deck)
    }

    /// Starts from a given deck, drawn from the end.
    pub fn with_deck(config: GameConfig, deck: Vec<Card>) -> Self {
        assert!((2..=5).contains(&config.players), "Hanabi needs 2 to 5 players");
        let mut game = Game {
            table: Table {
                config,
                stacks: [0; 6],
                discards: vec![0; 30],
                clues: MAX_CLUES,
                strikes: 0,
                deck: deck.len(),
                turn: 0,
                final_turns: None,
                over: false,
            },
            deck,
            hands: vec![vec![]; config.players],
            next_id: 0,
        };
        for _ in 0..config.hand_size() {
            for p in 0..config.players {
                game.draw(p);
            }
        }
        game
    }

    fn draw(&mut self, player: usize) {
        let Some(card) = self.deck.pop() else { return };
        self.hands[player].push(HeldCard {
            id: self.next_id,
            card: Some(card),
            mask: self.table.config.variant.all_mask(),
            marks: vec![],
        });
        self.next_id += 1;
        self.table.deck = self.deck.len();
    }

    /// All hands face up. Never send this to a player during a game.
    pub fn hands(&self) -> &[Vec<HeldCard>] {
        &self.hands
    }

    pub fn view(&self, me: usize) -> PlayerView {
        let mut hands = self.hands.clone();
        for c in &mut hands[me] {
            c.card = None;
        }
        PlayerView { me, table: self.table.clone(), hands }
    }

    pub fn check(&self, action: Action) -> Result<(), String> {
        let t = &self.table;
        if t.over {
            return Err("The game is over".into());
        }
        let check_slot = |slot: usize| {
            if slot < self.hands[t.turn].len() { Ok(()) } else { Err("No card in that position".to_string()) }
        };
        match action {
            Action::Play { slot } => check_slot(slot),
            Action::Discard { slot } => {
                if t.clues >= MAX_CLUES {
                    return Err("You can't discard while all 8 clue tokens are available".into());
                }
                check_slot(slot)
            }
            Action::Clue { target, clue } => {
                let v = t.config.variant;
                if t.clues == 0 {
                    return Err("No clue tokens left".into());
                }
                if target >= t.config.players || target == t.turn {
                    return Err("Choose another player to clue".into());
                }
                if !v.clues().any(|c| c == clue) {
                    return Err("That clue isn't allowed in this variant".into());
                }
                if !self.hands[target].iter().any(|c| v.touches(clue, c.card.unwrap())) {
                    return Err("A clue must match at least one card".into());
                }
                Ok(())
            }
        }
    }

    pub fn apply(&mut self, action: Action) -> Result<Event, String> {
        self.check(action)?;
        let player = self.table.turn;
        let deck_was_empty = self.deck.is_empty();
        let event = match action {
            Action::Play { slot } => {
                let HeldCard { id, card, .. } = self.hands[player].remove(slot);
                let card = card.unwrap();
                let success = self.table.is_playable(card);
                if success {
                    self.table.stacks[card.color as usize] += 1;
                    if card.rank == 5 && self.table.clues < MAX_CLUES {
                        self.table.clues += 1;
                    }
                } else {
                    self.table.discards[card.index()] += 1;
                    self.table.strikes += 1;
                }
                self.draw(player);
                Event::Play { player, slot, id, card, success }
            }
            Action::Discard { slot } => {
                let HeldCard { id, card, .. } = self.hands[player].remove(slot);
                let card = card.unwrap();
                self.table.discards[card.index()] += 1;
                self.table.clues += 1;
                self.draw(player);
                Event::Discard { player, slot, id, card }
            }
            Action::Clue { target, clue } => {
                self.table.clues -= 1;
                let v = self.table.config.variant;
                let clue_mask = v.clue_mask(clue);
                let mut touched = vec![];
                for (s, c) in self.hands[target].iter_mut().enumerate() {
                    if v.touches(clue, c.card.unwrap()) {
                        c.mask &= clue_mask;
                        c.marks.push(clue);
                        touched.push(s);
                    } else {
                        c.mask &= !clue_mask;
                    }
                }
                Event::Clue { player, target, clue, touched }
            }
        };
        let t = &mut self.table;
        if deck_was_empty {
            t.final_turns = t.final_turns.map(|n| n - 1);
        } else if self.deck.is_empty() {
            t.final_turns = Some(t.config.players);
        }
        t.over = t.strikes >= MAX_STRIKES
            || t.played() == t.config.variant.max_score()
            || t.final_turns == Some(0);
        t.turn = (player + 1) % t.config.players;
        Ok(event)
    }

    /// Reassigns the hidden cards of one hand. For tests that check nothing leaks.
    #[doc(hidden)]
    pub fn set_hand_faces(&mut self, player: usize, cards: &[Card]) {
        for (held, c) in self.hands[player].iter_mut().zip(cards) {
            held.card = Some(*c);
        }
    }
}
