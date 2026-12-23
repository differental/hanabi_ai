# Hat-guessing

A clue is used as a **number** that tells every other player something about their own hand at once. The colour or number you name matters less than which clue you choose. It is very strong with 3 or more players, but takes real arithmetic. The table can switch on a **calculator** that does it for you using only what you can see.

**One wrong clue misleads the whole table.** Everyone must follow this page exactly.

## The idea

Every hand has an agreed question with a numbered answer. The person giving a clue adds up the answers of all other hands and announces the total. You can see every hand except your own and the giver's, so you subtract the answers you see. What is left is yours.

Totals wrap around, like hours on a clock. The size of the clock is 3 × (players − 1): 3, 6, 9 or 12.

## Which number a clue announces

Each hand has a *marker*: the card about which the table knows least, taking the newest if tied. For the player 1, 2, 3… seats after the giver, the clue is worth:

| Clue | Next player | 2nd player | 3rd player | 4th player |
|---|---|---|---|---|
| A **number** touching the marker | 0 | 3 | 6 | 9 |
| A **colour** touching the marker | 1 | 4 | 7 | 10 |
| Any clue **not** touching the marker | 2 | 5 | 8 | 11 |

## The question for each hand

Use only what the **whole table** knows: clues, earlier answers, played and discarded cards.

1. List the cards that might or might not be playable, likeliest first, newest first if tied. Leave out identities whose place is already known to everybody.
2. The first answers mean "the first playable card on this list is number 1", "number 2", and so on. Spare answers are used to say which card it is.
3. The last answers mean "none of them is playable", and point to the first useless card, counting from the oldest.
4. If nothing is in doubt in steps 1 and 3, the answer describes the identity of the least known card.

The exact way spare answers are shared out is fixed in `src/bots/hat.rs`; the calculator applies it.

## What to do on your turn

1. Play a card you know is playable, lowest number first.
2. Give the correct clue if it shows somebody a card to play.
3. Discard a card you know is useless.
4. Give the correct clue anyway.
5. Discard the card least likely to be needed.

If no clue has the right value, never give a wrong one. Discard or play instead.

## Limits

With 2 players the clock has only 3 numbers, so clues say little and results are much weaker.
