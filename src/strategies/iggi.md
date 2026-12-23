# IGGI

A short, cautious rule list from published research on Hanabi-playing programs. The bot uses the first rule that applies:

1. Play a card that is certainly playable.
2. Clue a playable card whose owner doesn't yet know it is playable, starting with the next player and the newest card.
3. Discard a card that is certainly useless.
4. Discard the oldest card.
5. Give a random clue.

## Playing with it

- Clues are taken literally. It works out what is certain and never guesses what you meant.
- It needs enough clues to be **sure** a card is playable, often both number and colour.
- It discards its oldest card even if you have clued it.
