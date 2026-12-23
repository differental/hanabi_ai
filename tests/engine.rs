use hanabi_ai::{bots, game::*, sim};
use rand::{SeedableRng, seq::IndexedRandom};
use rand_chacha::ChaCha8Rng;

/// Deck that deals `first` in dealing order (one card per player in turn), then the rest.
fn stacked(config: GameConfig, first: &[Card]) -> Game {
    let mut rest = config.variant.deck();
    for c in first {
        rest.remove(rest.iter().position(|x| x == c).expect("card available"));
    }
    rest.extend(first.iter().rev());
    Game::with_deck(config, rest)
}

fn c(color: u8, rank: u8) -> Card {
    Card::new(color, rank)
}

#[test]
fn deck_sizes() {
    let sizes: Vec<_> = Variant::ALL.iter().map(|v| (v.deck().len(), v.max_score())).collect();
    assert_eq!(sizes, [(50, 25), (60, 30), (55, 30), (60, 30), (55, 30)]);
    assert_eq!(Variant::WildShort.copies(c(RAINBOW, 1)), 1);
    assert_eq!(Variant::Wild.copies(c(RAINBOW, 1)), 3);
}

#[test]
fn rainbow_clue_modes() {
    for v in [Variant::Wild, Variant::WildShort] {
        assert!((0..5).all(|x| v.touches(Clue::Color(x), c(RAINBOW, 3))));
        assert!(!v.clues().any(|x| x == Clue::Color(RAINBOW)));
    }
    for v in [Variant::Plain, Variant::PlainShort] {
        assert!((0..5).all(|x| !v.touches(Clue::Color(x), c(RAINBOW, 3))));
        assert!(v.touches(Clue::Color(RAINBOW), c(RAINBOW, 3)));
        assert!(v.clues().any(|x| x == Clue::Color(RAINBOW)));
    }
}

#[test]
fn hand_sizes() {
    for (players, size) in [(2, 5), (3, 5), (4, 4), (5, 4)] {
        let g = Game::new(GameConfig::new(players, Variant::Standard), 3);
        assert!(g.hands().iter().all(|h| h.len() == size));
        assert_eq!(g.table.deck, 50 - players * size);
    }
}

#[test]
fn illegal_actions_are_rejected() {
    let deal = [c(0, 1), c(1, 1), c(0, 1), c(1, 1), c(0, 2), c(1, 2), c(0, 2), c(1, 3), c(0, 3), c(1, 3)];
    let mut g = stacked(GameConfig::new(2, Variant::Standard), &deal);
    assert!(g.apply(Action::Discard { slot: 0 }).is_err(), "8 tokens");
    assert!(g.apply(Action::Play { slot: 5 }).is_err(), "no such card");
    assert!(g.apply(Action::Clue { target: 0, clue: Clue::Rank(1) }).is_err(), "own hand");
    assert!(g.apply(Action::Clue { target: 2, clue: Clue::Rank(1) }).is_err(), "no such player");
    assert!(g.apply(Action::Clue { target: 1, clue: Clue::Rank(5) }).is_err(), "touches nothing");
    assert!(g.apply(Action::Clue { target: 1, clue: Clue::Color(5) }).is_err(), "no rainbow here");
    assert_eq!(g.table.turn, 0, "rejected actions change nothing");
    for i in 0..8 {
        let target = 1 - i % 2;
        g.apply(Action::Clue { target, clue: Clue::Rank(1) }).unwrap();
    }
    assert!(g.apply(Action::Clue { target: 1, clue: Clue::Rank(1) }).is_err(), "no tokens");
}

#[test]
fn clue_marks_every_match_and_records_negatives() {
    let deal = [c(0, 1), c(1, 1), c(0, 1), c(2, 1), c(0, 2), c(1, 2), c(0, 2), c(1, 3), c(0, 3), c(3, 3)];
    let mut g = stacked(GameConfig::new(2, Variant::Standard), &deal);
    let e = g.apply(Action::Clue { target: 1, clue: Clue::Color(1) }).unwrap();
    assert_eq!(e, Event::Clue { player: 0, target: 1, clue: Clue::Color(1), touched: vec![0, 2, 3] });
    let white = Variant::Standard.clue_mask(Clue::Color(1));
    assert_eq!(g.hands()[1][0].mask, white);
    assert_eq!(g.hands()[1][1].mask & white, 0);
    assert_eq!(g.table.clues, 7);
}

#[test]
fn five_returns_a_token_and_strikeout_scores() {
    // Player 0 holds red 1-5, player 1 useless repeats.
    let deal = [c(0, 1), c(1, 2), c(0, 2), c(1, 2), c(0, 3), c(2, 2), c(0, 4), c(2, 2), c(0, 5), c(3, 2)];
    for keep in [false, true] {
        let config = GameConfig { keep_score_on_strikeout: keep, ..GameConfig::new(2, Variant::Standard) };
        let mut g = stacked(config, &deal);
        for i in 0..5 {
            g.apply(Action::Play { slot: 0 }).unwrap();
            if i < 4 {
                g.apply(Action::Clue { target: 0, clue: Clue::Rank(5) }).unwrap();
            }
        }
        assert_eq!((g.table.stacks[0], g.table.clues), (5, 5), "four clues given, one token back");
        // Player 1's 2s are all unplayable.
        let mut strikes = 0;
        while !g.table.over {
            if g.table.turn == 1 {
                g.apply(Action::Play { slot: 0 }).unwrap();
                strikes += 1;
            } else {
                g.apply(Action::Clue { target: 1, clue: Clue::Rank(2) }).unwrap();
            }
        }
        assert_eq!((strikes, g.table.played()), (3, 5));
        assert_eq!(g.table.score(), if keep { 5 } else { 0 });
    }
}

#[test]
fn everyone_gets_one_turn_after_the_last_draw() {
    for players in 2..=5 {
        let mut g = Game::new(GameConfig { ..GameConfig::new(players, Variant::Standard) }, 9);
        let mut after = 0;
        while !g.table.over {
            let empty = g.table.deck == 0;
            let turn = g.table.turn;
            // Clue and discard in turn, so nobody makes a mistake.
            let action = if g.table.clues == MAX_CLUES {
                let (target, clue, _) = g.view(turn).legal_clues().remove(0);
                Action::Clue { target, clue }
            } else {
                Action::Discard { slot: 0 }
            };
            g.apply(action).unwrap();
            after += empty as usize;
        }
        assert_eq!(after, players);
    }
}

#[test]
fn random_play_keeps_the_deck_consistent() {
    for variant in Variant::ALL {
        for players in 2..=5 {
            for seed in 0..250 {
                let mut g = Game::new(GameConfig::new(players, variant), seed);
                let mut rng = ChaCha8Rng::seed_from_u64(seed);
                let mut turns = 0;
                while !g.table.over {
                    let v = g.view(g.table.turn);
                    let legal = v.legal_actions();
                    assert!(legal.iter().all(|&a| g.check(a).is_ok()));
                    g.apply(*legal.choose(&mut rng).unwrap()).unwrap();
                    let held: usize = g.hands().iter().map(Vec::len).sum();
                    let gone: usize = g.table.discards.iter().map(|&d| d as usize).sum();
                    assert_eq!(held + gone + g.table.played() as usize + g.table.deck, variant.deck().len());
                    assert!(g.table.clues <= MAX_CLUES);
                    assert!(g.hands().iter().flatten().all(|h| h.mask & h.card.unwrap().bit() != 0));
                    turns += 1;
                    assert!(turns < 500);
                }
            }
        }
    }
}

#[test]
fn views_hide_only_the_viewers_cards() {
    let g = Game::new(GameConfig::new(4, Variant::Wild), 5);
    for me in 0..4 {
        for (p, hand) in g.view(me).hands.iter().enumerate() {
            assert!(hand.iter().all(|h| h.card.is_none() == (p == me)));
        }
    }
}

#[test]
fn replays_reproduce_the_game() {
    for s in bots::STRATEGIES {
        let config = GameConfig::new(4, Variant::WildShort);
        let (table, record) = sim::play_game(config, 11, &[s.id; 4]);
        let json = serde_json::to_string(&record).unwrap();
        let back: sim::GameRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back.frames().unwrap().last().unwrap().table, table);
        assert_eq!(sim::play_game(config, 11, &[s.id; 4]).1, record, "same seed, same game");
    }
}
