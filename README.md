# Hanabi AI

Hanabi is a popular boardgame that involves cooperation between its 2-5 players.

The project contains two parts:

- A "server" monitoring gameplay across different players
- A "client" using Hanabi AI to make decisions

The client cannot collude with the server and therefore only has access to information a normal player would have - but with unlimited memory of their own hand.

This project does not make use of deep learning. Instead, the AI is designed to greedily aim for largest "value" in each of their moves, where each known/partially-known/unknown card, each information token, and each piece of information is assigned a (potentially changing) numerical value.


