# Piers

IGGI's rules plus some calculated risks. The bot uses the first rule that applies:

1. If the deck is empty and a mistake wouldn't end the game, play the likeliest card.
2. Play a card with at least a 60% chance of being playable. If a mistake would end the game, it must be certain.
3. Clue a playable card whose owner doesn't yet know it is playable.
4. With fewer than 4 clue tokens, give a clue that shows somebody a card is safe to discard.
5. Discard a card that is certainly useless.
6. Discard the oldest card.
7. Give a random clue.

## Playing with it

- Clues are taken literally: 60% comes from counting cards, not from guessing your intention.
- It discards its oldest card even if you have clued it.
