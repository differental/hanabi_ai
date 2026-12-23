# Hanabi AI

Hanabi for 2-5 players: play with friends on your home network, play with bots, or let bots play thousands of games against each other.

## Set up

You need Rust and Node.js.

```sh
(cd web && npm ci && npm run build)
cargo build --release
```

The result is one program, `target/release/hanabi`, with the web page built in. Build the web page first.

## Play

```sh
hanabi serve          # web page at http://localhost:7777, this computer only
hanabi serve --lan    # also lets friends on your network connect
```

Create a game, share the room code, and fill the other seats with friends or bots. Games live in memory and are lost when the server stops. There are no accounts, so only use `--lan` on a network you trust.

In the terminal:

```sh
hanabi play                                      # private game with two bots
hanabi play --players 4 --strategy value
hanabi play --host 192.168.1.5:7777 --bots 1     # open a room on a server
hanabi play --join 192.168.1.5:7777 ABCD --name Ann
```

`hanabi play --help` lists all options. A terminal at least 120 columns wide works best.

## Rules

Standard rules: three 1s, two each of 2-4 and one 5 per suit; 8 clue tokens; the game ends at the third mistake, at the maximum score, or one round after the last card is drawn. Positions count from the newest card (1).

| Deck | Cards | Best score | Rainbow cards |
|---|---|---|---|
| `standard` | 50 | 25 | none |
| `wild` / `wild-short` | 60 / 55 | 30 | touched by every colour clue; can't be named in a clue |
| `plain` / `plain-short` | 60 / 55 | 30 | an ordinary sixth colour |

The `short` decks have one rainbow card of each number. Three mistakes score 0, unless the table chooses to keep its points. Rainbow is shown as M.

## Strategies

Players may agree on a strategy before the game. During it, clues are the only communication, so a table picks one strategy, all its bots use it, and people can read its rules on the page, with `?` in the terminal, or with `hanabi strategies <name>`.

- **conventions**: play clues, save clues, prompts and simple finesses. The best partner for people.
- **value**: gives every possible move a number and takes the best. No deep learning; its weights were tuned with `cargo run --release --example tune`.
- **hat**: every clue is a number that tells all other players something. People can switch on a calculator.
- **iggi**, **piers**, **vandenbergh**: short rule lists based on published research.
- **random**: a baseline.

Bots only receive what their seat can see. A test swaps their hidden cards and checks that they act the same.

**Meta-gaming** (reading hesitation, habits or play style) is allowed between people. Bots neither do it nor notice it. Teaching them to would be much harder, and is left for later.

## Simulations

Use the Simulations page, or:

```sh
hanabi sim --games 1000 --csv results.csv --json results.json
hanabi sim --strategies value+hat --players 4    # mixed table
hanabi replay --strategy hat --players 4 --seed 7
```

The same seed always gives the same game.

Average scores over 1,000 games each (`--seed 1000000`), where three mistakes score 0. The standard error is at most 0.12.

| Standard deck, of 25 | 2 players | 3 | 4 | 5 |
|---|---|---|---|---|
| hat | 20.6 | **24.6** | **24.7** | **24.6** |
| conventions | **22.0** | 22.5 | 22.2 | 21.2 |
| value | 21.9 | 22.1 | 21.5 | 19.9 |
| piers | 16.8 | 17.2 | 16.8 | 16.3 |
| iggi | 17.0 | 17.0 | 16.5 | 15.5 |
| vandenbergh | 14.4 | 17.3 | 17.0 | 16.2 |

Hat-guessing gets a perfect score in 69-78% of games with 3-5 players, but only 3% with two. Conventions lose 1-2% of standard games to a third mistake, and up to 5% with rainbow cards.

## Development

`cargo test --release` runs all Rust tests, and `npm run check` in `web/` checks the page. For live reloading, run `hanabi serve` and `npm run dev` side by side.

| Path | Contents |
|---|---|
| `src/game.rs`, `src/knowledge.rs` | rules, player views, card counting |
| `src/bots/`, `src/strategies/` | bots and the rules shown to people |
| `src/sim.rs` | simulations and replays |
| `src/server.rs`, `src/protocol.rs` | rooms and messages |
| `src/tui.rs`, `web/` | terminal and web clients |

## Sources

- Cox et al., [How to Make the Perfect Fireworks Display](https://quuxplusone.github.io/blog/images/how-to-make-the-perfect-fireworks-display.pdf) (hat-guessing)
- [H-Group conventions](https://hanabi.github.io/beginner)
- Walton-Rivers et al., [Evaluating and Modelling Hanabi-Playing Agents](https://arxiv.org/pdf/1704.07069) (IGGI, Piers, Van den Bergh)
