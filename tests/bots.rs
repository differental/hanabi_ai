use hanabi_ai::bots::{self, Bot, hat::HatBot};
use hanabi_ai::{game::*, sim};
use rand::{RngExt, SeedableRng, seq::SliceRandom};
use rand_chacha::ChaCha8Rng;

fn c(color: u8, rank: u8) -> Card {
    Card::new(color, rank)
}

/// Builds a game with given hands (oldest card first).
fn deal(variant: Variant, hands: &[Vec<Card>]) -> Game {
    let mut deck = variant.deck();
    let mut order = vec![];
    for slot in 0..hands[0].len() {
        for h in hands {
            deck.remove(deck.iter().position(|x| *x == h[slot]).expect("card available"));
            order.push(h[slot]);
        }
    }
    deck.shuffle(&mut ChaCha8Rng::seed_from_u64(1));
    deck.extend(order.iter().rev());
    Game::with_deck(GameConfig::new(hands.len(), variant), deck)
}

struct Table {
    game: Game,
    bots: Vec<Box<dyn Bot>>,
}

impl Table {
    fn new(id: &str, game: Game) -> Self {
        let config = game.table.config;
        let bots = (0..config.players).map(|p| bots::create(id, p, &config, 1).unwrap()).collect();
        Table { game, bots }
    }
    fn apply(&mut self, action: Action) -> Event {
        let before: Vec<_> = (0..self.bots.len()).map(|p| self.game.view(p)).collect();
        let event = self.game.apply(action).unwrap();
        for (p, b) in self.bots.iter_mut().enumerate() {
            b.observe(&before[p], &event, &self.game.view(p));
        }
        event
    }
    fn decide(&mut self) -> Action {
        let turn = self.game.table.turn;
        self.bots[turn].act(&self.game.view(turn)).action
    }
}

/// Replays a real game while one seat's hidden cards are swapped for others. Its bot must not notice.
#[test]
fn bots_cannot_see_their_own_cards() {
    for s in bots::STRATEGIES {
        for seed in 0..6 {
            let players = 2 + seed as usize % 4;
            let config = GameConfig::new(players, Variant::ALL[seed as usize % 5]);
            let mut game = Game::new(config, seed);
            let mut bots: Vec<_> =
                (0..players).map(|p| bots::create(s.id, p, &config, seed).unwrap()).collect();
            let mut rng = ChaCha8Rng::seed_from_u64(seed);
            while !game.table.over {
                let turn = game.table.turn;
                let mut other = game.clone();
                let fake: Vec<Card> = game.hands()[turn]
                    .iter()
                    .map(|_| c(rng.random_range(0..5), rng.random_range(1..=5)))
                    .collect();
                other.set_hand_faces(turn, &fake);
                assert_eq!(game.view(turn), other.view(turn), "{}", s.id);
                let action = bots[turn].act(&other.view(turn)).action;
                let before: Vec<_> = (0..players).map(|p| game.view(p)).collect();
                let event = game.apply(action).unwrap();
                for (p, b) in bots.iter_mut().enumerate() {
                    b.observe(&before[p], &event, &game.view(p));
                }
            }
        }
    }
}

#[test]
fn every_strategy_and_mix_finishes_legally() {
    let mut specs: Vec<String> = bots::STRATEGIES.iter().map(|s| s.id.to_string()).collect();
    specs.extend([
        "hat+conventions".into(),
        "random+hat".into(),
        "conventions+random".into(),
        "value+piers".into(),
    ]);
    for variant in Variant::ALL {
        let cfg = sim::SimConfig {
            strategies: specs.clone(),
            players: vec![2, 3, 4, 5],
            variant,
            games: 8,
            seed: 77,
        };
        sim::run(&cfg, &Default::default(), &Default::default()).unwrap().unwrap();
    }
}

#[test]
fn strategies_beat_random_and_hat_leads_larger_tables() {
    let ids: Vec<String> = bots::STRATEGIES.iter().map(|s| s.id.to_string()).collect();
    let cfg = sim::SimConfig {
        strategies: ids,
        players: vec![2, 4, 5],
        variant: Variant::Standard,
        games: 40,
        seed: 5,
    };
    let r = sim::run(&cfg, &Default::default(), &Default::default()).unwrap().unwrap();
    let mean = |id: &str, p: usize| r.iter().find(|x| x.strategy == id && x.players == p).unwrap().mean;
    for p in [2, 4, 5] {
        for s in bots::STRATEGIES.iter().filter(|s| s.id != "random") {
            assert!(mean(s.id, p) > mean("random", p) + 5.0, "{} with {p} players", s.id);
            assert!(p == 2 || s.id == "hat" || mean("hat", p) > mean(s.id, p));
        }
    }
}

#[test]
fn simulations_are_reproducible() {
    let cfg = sim::SimConfig {
        strategies: vec!["conventions".into(), "random".into()],
        players: vec![3],
        variant: Variant::Plain,
        games: 30,
        seed: 9,
    };
    let run = || sim::run(&cfg, &Default::default(), &Default::default()).unwrap().unwrap();
    assert_eq!(run(), run());
}

// ---- Hat-guessing ----

/// In all-hat games the table's knowledge must always include the truth, which only holds if
/// every seat encodes and decodes identically.
#[test]
fn hat_clues_decode_to_the_truth() {
    for variant in Variant::ALL {
        for players in 2..=5 {
            for seed in 0..15 {
                let config = GameConfig::new(players, variant);
                let mut game = Game::new(config, seed);
                let mut bots: Vec<_> = (0..players).map(|_| HatBot::new(&config)).collect();
                while !game.table.over {
                    let turn = game.table.turn;
                    let action = bots[turn].act(&game.view(turn)).action;
                    let before: Vec<_> = (0..players).map(|p| game.view(p)).collect();
                    let event = game.apply(action).unwrap();
                    for (p, b) in bots.iter_mut().enumerate() {
                        b.observe(&before[p], &event, &game.view(p));
                        let known = b.advice(&game.view(p)).hand;
                        for (m, held) in known.iter().zip(&game.hands()[p]) {
                            assert!(m & held.card.unwrap().bit() != 0, "{variant:?} {players}p seed {seed}");
                        }
                    }
                }
            }
        }
    }
}

// ---- Conventions ----

fn junk(n: usize) -> Vec<Card> {
    // Unremarkable cards for hands that shouldn't matter.
    [c(3, 4), c(4, 4), c(3, 3), c(4, 3), c(2, 4)][..n].to_vec()
}

#[test]
fn conventions_play_clue_is_played() {
    let giver = junk(5);
    let target = vec![c(1, 4), c(1, 3), c(2, 3), c(0, 1), c(2, 4)];
    let mut t = Table::new("conventions", deal(Variant::Standard, &[giver, target]));
    t.apply(Action::Clue { target: 1, clue: Clue::Color(0) });
    assert_eq!(t.decide(), Action::Play { slot: 3 });
}

#[test]
fn conventions_save_clue_is_not_played_and_moves_the_chop() {
    let giver = junk(5);
    let target = vec![c(0, 5), c(1, 3), c(2, 3), c(0, 4), c(2, 4)];
    let mut t = Table::new("conventions", deal(Variant::Standard, &[giver, target]));
    t.apply(Action::Clue { target: 1, clue: Clue::Rank(5) });
    assert!(!matches!(t.decide(), Action::Play { .. } | Action::Discard { slot: 0 }));
}

#[test]
fn conventions_saves_a_five_on_the_next_discard() {
    let giver = junk(5);
    let target = vec![c(0, 5), c(1, 3), c(2, 3), c(0, 4), c(1, 4)];
    let mut t = Table::new("conventions", deal(Variant::Standard, &[giver, target]));
    assert_eq!(t.decide(), Action::Clue { target: 1, clue: Clue::Rank(5) });
}

#[test]
fn conventions_finesse() {
    // Red 2 is clued while red 1 is the newest card of the player in between.
    let hands = [
        junk(5),
        vec![c(1, 4), c(1, 3), c(2, 3), c(2, 4), c(0, 1)],
        vec![c(1, 4), c(1, 3), c(2, 3), c(0, 2), c(0, 4)],
    ];
    let mut t = Table::new("conventions", deal(Variant::Standard, &hands));
    t.apply(Action::Clue { target: 2, clue: Clue::Rank(2) });
    assert_eq!(t.decide(), Action::Play { slot: 4 }, "blind play of the newest card");
    t.apply(Action::Play { slot: 4 });
    assert_eq!(t.game.table.stacks[0], 1);
    // The 2 may still be several colours, so its owner needn't play yet, but must keep it.
    assert_ne!(t.decide(), Action::Discard { slot: 3 });
}

#[test]
fn conventions_finesse_by_colour_resolves() {
    let hands = [
        junk(5),
        vec![c(1, 4), c(1, 3), c(2, 3), c(2, 4), c(0, 1)],
        vec![c(1, 4), c(1, 3), c(2, 3), c(0, 2), c(2, 2)],
    ];
    let mut t = Table::new("conventions", deal(Variant::Standard, &hands));
    t.apply(Action::Clue { target: 2, clue: Clue::Color(0) });
    let blind = t.decide();
    assert_eq!(blind, Action::Play { slot: 4 });
    t.apply(blind);
    assert_eq!(t.decide(), Action::Play { slot: 3 }, "red 2 follows");
}

#[test]
fn conventions_prompt_takes_priority_over_finesse() {
    let hands = [
        vec![c(3, 4), c(4, 4), c(3, 3), c(4, 3), c(0, 1)],
        vec![c(1, 2), c(1, 3), c(2, 3), c(0, 2), c(1, 4)],
        vec![c(1, 4), c(2, 3), c(3, 3), c(0, 3), c(2, 4)],
    ];
    let mut t = Table::new("conventions", deal(Variant::Standard, &hands));
    t.apply(Action::Clue { target: 1, clue: Clue::Rank(2) }); // saves white 2, also marks red 2
    t.apply(Action::Clue { target: 0, clue: Clue::Color(0) });
    t.apply(Action::Clue { target: 0, clue: Clue::Rank(4) });
    t.apply(Action::Play { slot: 4 }); // red 1
    t.apply(Action::Discard { slot: 1 });
    t.apply(Action::Clue { target: 0, clue: Clue::Rank(3) });
    t.apply(Action::Clue { target: 2, clue: Clue::Color(0) }); // red 3 needs red 2
    assert_eq!(t.decide(), Action::Play { slot: 2 }, "the marked red 2, not the newest card");
}
