# Value-based

There are no secret agreements. On each turn the bot gives every possible move a number and takes the highest.

## How moves are valued

- **Play:** chance that the card is playable times the value of a point, minus the chance of a mistake times its cost. The third mistake costs far more than the first.
- **Discard:** value of the clue token gained, minus the expected loss. Losing the last copy of a needed card is expensive, and more so for low numbers because they block the cards above them. Tokens are worth less when you have many.
- **Clue:** how much closer the clue brings partners to playing the right cards, saving important cards, and knowing useful cards, minus the value of the token spent.

## How the bot reads your clues

It assumes that you clue for a reason:

- The clue is mostly about your target's **oldest card without a clue**, if touched, otherwise the **newest newly touched card**.
- That card is much more likely to be **playable right now**.
- If it was the target's next discard, it may instead be the last copy of a needed card.
- Touched cards are less likely to be useless.

These are only odds. The bot combines them with card counting and plays when the odds are good enough.

## Playing with it

- Clue cards that can be played now, ideally so that the playable card is the newest touched one.
- Protect important cards when they become the oldest card without a clue.
- Expect it to discard its oldest card when nothing is known.
- It assumes you will play a card once you can be about 75% sure of it.
