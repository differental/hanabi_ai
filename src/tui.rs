//! Terminal client. Talks to the same server as the web page.

use crate::{bots, game::*, protocol::*, server, sim};
use crossterm::event::{Event as TermEvent, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use futures_util::{SinkExt, StreamExt};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use std::time::Duration;
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub enum Entry {
    /// `address: None` runs a private server inside this process.
    Create {
        address: Option<String>,
        options: RoomOptions,
    },
    Join {
        address: String,
        code: String,
    },
    Resume {
        address: String,
        code: String,
        token: String,
    },
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    PickPlay,
    PickDiscard,
    PickTarget,
    PickClue(usize),
    Rules(u16),
    ConfirmEnd,
    ConfirmQuit,
    /// Stepping through the finished game.
    Replay(usize),
}

struct Screen {
    state: Option<RoomState>,
    message: String,
    mode: Mode,
    replay: Option<(Vec<String>, Vec<sim::Frame>)>,
}

enum Reply {
    Nothing,
    Send(ClientMessage),
    Quit,
}

pub async fn run(entry: Entry, name: String) -> Res<()> {
    let private = matches!(&entry, Entry::Create { address: None, .. });
    let (address, first) = match entry {
        Entry::Create { address: Some(a), options } => (a, ClientMessage::Create { name, options }),
        Entry::Create { address: None, options } => {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let address = listener.local_addr()?.to_string();
            let app = server::App::new(Duration::from_millis(900));
            tokio::spawn(async move { axum::serve(listener, server::router(app)).await });
            (address, ClientMessage::Create { name, options })
        }
        Entry::Join { address, code } => (address, ClientMessage::Join { code, name }),
        Entry::Resume { address, code, token } => (address, ClientMessage::Resume { code, token }),
    };
    let host = address.trim_start_matches("http://").trim_end_matches('/').to_string();
    let (ws, _) = connect_async(format!("ws://{host}/ws"))
        .await
        .map_err(|e| format!("Can't reach a Hanabi server at {host}: {e}"))?;
    let (mut sink, mut stream) = ws.split();
    sink.send(Message::Text(serde_json::to_string(&first)?.into())).await?;

    // Report problems with the room before taking over the terminal.
    let mut seat = None;
    while seat.is_none() {
        match stream.next().await.ok_or("The server closed the connection")?? {
            Message::Text(t) => match serde_json::from_str(&t)? {
                ServerMessage::Joined { code, token } => seat = Some((code, token)),
                ServerMessage::Error { message } | ServerMessage::Gone { message } => {
                    return Err(message.into());
                }
                _ => {}
            },
            _ => continue,
        }
    }
    let (code, token) = seat.expect("set above");
    if private {
        sink.send(Message::Text(serde_json::to_string(&ClientMessage::Start)?.into())).await?;
    }

    let mut screen = Screen { state: None, message: String::new(), mode: Mode::Normal, replay: None };
    let mut terminal = ratatui::init();
    let mut keys = EventStream::new();
    let outcome: Res<()> = async {
        loop {
            terminal.draw(|f| screen.draw(f))?;
            tokio::select! {
                msg = stream.next() => match msg {
                    Some(Ok(Message::Text(t))) => match serde_json::from_str(&t)? {
                        ServerMessage::State { state } => screen.update(*state),
                        ServerMessage::Error { message } => screen.message = message,
                        ServerMessage::Gone { message } => return Err(message.into()),
                        ServerMessage::Replay { record } => {
                            screen.replay = Some((record.names.clone(), record.frames()?));
                            screen.mode = Mode::Replay(0);
                        }
                        ServerMessage::Joined { .. } => {}
                    },
                    Some(Ok(_)) => {}
                    Some(Err(_)) | None => return Err("Lost the connection to the server".into()),
                },
                key = keys.next() => match key {
                    Some(Ok(TermEvent::Key(k))) if k.kind != KeyEventKind::Release => match screen.key(k) {
                        Reply::Nothing => {}
                        Reply::Quit => return Ok(()),
                        Reply::Send(m) => sink.send(Message::Text(serde_json::to_string(&m)?.into())).await?,
                    },
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Err(e.into()),
                    None => return Ok(()),
                },
            }
        }
    }
    .await;
    ratatui::restore();
    let finished = screen.state.as_ref().is_some_and(|s| s.phase == Phase::Finished);
    if !private && !finished {
        println!("Return to your seat with:\n  hanabi play --join {host} {code} --token {token}");
    }
    outcome
}

fn suit_color(c: u8) -> Color {
    [Color::Red, Color::White, Color::Blue, Color::Green, Color::Yellow, Color::Magenta][c as usize]
}

fn suit(c: u8) -> Style {
    Style::new().fg(suit_color(c)).add_modifier(Modifier::BOLD)
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// What a card can still be: exact cards when there are few, otherwise the colours and numbers
/// that remain possible, such as "RB 234".
fn mask_text(mask: Mask) -> String {
    if mask.count_ones() <= 4 {
        let cards: Vec<_> =
            cards_in(mask).map(|c| format!("{}{}", COLOR_LETTERS[c.color as usize], c.rank)).collect();
        return cards.join(" ");
    }
    let (mut colors, mut ranks) = (0u8, 0u8);
    for c in cards_in(mask) {
        colors |= 1 << c.color;
        ranks |= 1 << c.rank;
    }
    let colors: String = (0..6).filter(|c| colors >> c & 1 == 1).map(|c| COLOR_LETTERS[c]).collect();
    let ranks: String = (1..=5).filter(|r| ranks >> r & 1 == 1).map(|r| r.to_string()).collect();
    format!("{colors} {ranks}")
}

fn marks_text(marks: &[Clue]) -> String {
    let mut out: Vec<String> = vec![];
    for m in marks {
        let t = match m {
            Clue::Color(c) => COLOR_LETTERS[*c as usize].to_string(),
            Clue::Rank(r) => r.to_string(),
        };
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out.concat()
}

impl Screen {
    fn update(&mut self, state: RoomState) {
        self.message.clear();
        if state.phase != Phase::Finished {
            self.replay = None;
            if matches!(self.mode, Mode::Replay(_)) {
                self.mode = Mode::Normal;
            }
        }
        let my_turn =
            state.view.as_ref().is_some_and(|v| v.turn == state.me) && state.phase == Phase::Playing;
        if !my_turn
            && !matches!(self.mode, Mode::Rules(_) | Mode::Replay(_) | Mode::ConfirmQuit | Mode::ConfirmEnd)
        {
            self.mode = Mode::Normal;
        }
        self.state = Some(state);
    }

    fn key(&mut self, k: KeyEvent) -> Reply {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            return Reply::Quit;
        }
        let Some(state) = &self.state else { return Reply::Nothing };
        let (me, phase, host) = (state.me, state.phase, state.me == 0);
        let view = state.view.as_ref();
        let my_turn = phase == Phase::Playing && view.is_some_and(|v| v.turn == me);
        let hand = view.map_or(0, |v| v.hands[me].len());
        let players = state.options.players;
        let clue_colors = state.options.variant.clue_colors();
        let ch = match k.code {
            KeyCode::Char(c) => c.to_ascii_lowercase(),
            KeyCode::Esc => '\x1b',
            _ => '\0',
        };
        let digit = ch.to_digit(10).map(|d| d as usize);
        self.message.clear();
        match self.mode {
            Mode::Rules(at) => {
                self.mode = match k.code {
                    KeyCode::Down | KeyCode::PageDown => {
                        Mode::Rules(at.saturating_add(if k.code == KeyCode::Down { 1 } else { 15 }))
                    }
                    KeyCode::Up => Mode::Rules(at.saturating_sub(1)),
                    KeyCode::PageUp => Mode::Rules(at.saturating_sub(15)),
                    _ => Mode::Normal,
                };
            }
            Mode::Replay(at) => {
                let last = self.replay.as_ref().map_or(0, |r| r.1.len() - 1);
                self.mode = match k.code {
                    KeyCode::Right | KeyCode::Char(' ') => Mode::Replay((at + 1).min(last)),
                    KeyCode::Left => Mode::Replay(at.saturating_sub(1)),
                    KeyCode::Home => Mode::Replay(0),
                    KeyCode::End => Mode::Replay(last),
                    KeyCode::Esc | KeyCode::Char('q') => Mode::Normal,
                    _ => self.mode,
                };
            }
            Mode::ConfirmQuit | Mode::ConfirmEnd => {
                let quitting = self.mode == Mode::ConfirmQuit;
                self.mode = Mode::Normal;
                if ch == 'y' {
                    return if quitting { Reply::Quit } else { Reply::Send(ClientMessage::End) };
                }
            }
            Mode::Normal => match ch {
                'q' => self.mode = Mode::ConfirmQuit,
                '?' => self.mode = Mode::Rules(0),
                's' if host && phase != Phase::Playing => return Reply::Send(ClientMessage::Start),
                'e' if host && phase == Phase::Playing => self.mode = Mode::ConfirmEnd,
                'r' if phase == Phase::Finished => return Reply::Send(ClientMessage::Replay),
                'p' if my_turn => self.mode = Mode::PickPlay,
                'd' if my_turn => self.mode = Mode::PickDiscard,
                'c' if my_turn => self.mode = Mode::PickTarget,
                'p' | 'd' | 'c' if phase == Phase::Playing => self.message = "It isn't your turn".into(),
                _ => {}
            },
            _ if ch == '\x1b' => self.mode = Mode::Normal,
            Mode::PickPlay | Mode::PickDiscard => {
                if let Some(pos) = digit.filter(|d| (1..=hand).contains(d)) {
                    let slot = hand - pos;
                    let play = self.mode == Mode::PickPlay;
                    self.mode = Mode::Normal;
                    let action = if play { Action::Play { slot } } else { Action::Discard { slot } };
                    return Reply::Send(ClientMessage::Act { action });
                }
            }
            Mode::PickTarget => {
                if let Some(t) = digit.filter(|&d| (1..=players).contains(&d) && d - 1 != me) {
                    self.mode = Mode::PickClue(t - 1);
                }
            }
            Mode::PickClue(target) => {
                let color = (0..clue_colors).find(|&c| COLOR_LETTERS[c as usize].to_ascii_lowercase() == ch);
                let clue = digit
                    .filter(|d| (1..=5).contains(d))
                    .map(|d| Clue::Rank(d as u8))
                    .or(color.map(Clue::Color));
                if let Some(clue) = clue {
                    self.mode = Mode::Normal;
                    return Reply::Send(ClientMessage::Act { action: Action::Clue { target, clue } });
                }
            }
        }
        Reply::Nothing
    }

    fn draw(&self, f: &mut Frame) {
        let Some(s) = &self.state else {
            f.render_widget("Connecting…", f.area());
            return;
        };
        if let Mode::Rules(at) = self.mode {
            let rules = bots::strategy(&s.options.strategy).map_or("", |s| s.rules);
            let block =
                Block::bordered().title(" Table strategy: arrows or PgUp/PgDn scroll, any other key closes ");
            f.render_widget(
                Paragraph::new(rules).wrap(Wrap { trim: false }).block(block).scroll((at, 0)),
                f.area(),
            );
            return;
        }
        let [body, help] = Layout::vertical([Constraint::Min(5), Constraint::Length(3)]).areas(f.area());
        if let (Mode::Replay(at), Some((names, frames))) = (self.mode, &self.replay) {
            self.draw_replay(f, body, names, frames, at);
        } else if let Some(view) = &s.view {
            self.draw_game(f, body, s, view);
        } else {
            self.draw_lobby(f, body, s);
        }
        let mut lines = vec![Line::from(self.prompt(s))];
        if !self.message.is_empty() {
            lines.push(Line::styled(self.message.clone(), Style::new().fg(Color::LightRed)));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), help);
    }

    fn prompt(&self, s: &RoomState) -> String {
        let host = s.me == 0;
        match self.mode {
            Mode::PickPlay => "Play which position? 1 is your newest card (left). Esc cancels.".into(),
            Mode::PickDiscard => "Discard which position? 1 is your newest card (left). Esc cancels.".into(),
            Mode::PickTarget => "Clue which player? Type their number. Esc cancels.".into(),
            Mode::PickClue(t) => {
                let letters: String =
                    (0..s.options.variant.clue_colors()).map(|c| COLOR_LETTERS[c as usize]).collect();
                format!("Clue for {}: a number 1-5 or a colour ({letters}). Esc cancels.", self.name(s, t))
            }
            Mode::ConfirmQuit => "Leave this game? y/n".into(),
            Mode::ConfirmEnd => "End the game for everyone? y/n".into(),
            Mode::Replay(_) => "Left/Right: step   Home/End: jump   Esc: close replay".into(),
            _ => match s.phase {
                Phase::Lobby if host => "s: start   ?: strategy rules   q: quit".into(),
                Phase::Lobby => "Waiting for the host to start   ?: strategy rules   q: quit".into(),
                Phase::Finished => {
                    let again = if host { "s: play again   " } else { "" };
                    format!("{again}r: replay with bot reasons   ?: strategy rules   q: quit")
                }
                Phase::Playing => {
                    let end = if host { "   e: end game" } else { "" };
                    let my_turn = s.view.as_ref().is_some_and(|v| v.turn == s.me);
                    let turn = if my_turn { "Your turn.  p: play   d: discard   c: clue   " } else { "" };
                    format!("{turn}?: strategy rules{end}   q: quit")
                }
            },
        }
    }

    fn name(&self, s: &RoomState, p: usize) -> String {
        s.seats[p].name.clone().unwrap_or_else(|| "(open)".into())
    }

    fn draw_lobby(&self, f: &mut Frame, area: Rect, s: &RoomState) {
        let o = &s.options;
        let on = |b: bool| if b { "on" } else { "off" };
        let mut lines = vec![
            Line::from(vec![
                "Room code: ".into(),
                Span::styled(s.code.clone(), Style::new().add_modifier(Modifier::BOLD)),
            ]),
            Line::from(format!("Strategy: {}   Variant: {}", o.strategy, o.variant.name())),
            Line::from(format!(
                "Memory aids: {}   Practice mode: {}   Calculator: {}",
                on(o.memory_aids),
                on(o.practice),
                on(o.calculator)
            )),
            Line::default(),
        ];
        for (i, seat) in s.seats.iter().enumerate() {
            let you = if i == s.me { " (you)" } else { "" };
            let away = if seat.name.is_some() && !seat.connected { " (disconnected)" } else { "" };
            lines.push(Line::from(format!("{}. {}{you}{away}", i + 1, self.name(s, i))));
        }
        f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Hanabi ")), area);
    }

    fn table_lines(t: &Table) -> Vec<Line<'static>> {
        let suits = t.config.variant.suits();
        let mut stacks = vec![Span::raw("Played    ")];
        let mut gone = vec![Span::raw("Discards  ")];
        for c in 0..suits {
            stacks.push(Span::styled(
                format!("{}{}  ", COLOR_LETTERS[c as usize], t.stacks[c as usize]),
                suit(c),
            ));
            let ranks: String = (1..=5)
                .flat_map(|r| {
                    std::iter::repeat_n(r.to_string(), t.discards[Card::new(c, r).index()] as usize)
                })
                .collect();
            if !ranks.is_empty() {
                gone.push(Span::styled(format!("{}:{ranks}  ", COLOR_LETTERS[c as usize]), suit(c)));
            }
        }
        let last = t.final_turns.map_or(String::new(), |n| format!("   Final turns left {n}"));
        vec![
            Line::from(format!(
                "Score {}/{}   Clues {}/8   Mistakes {}/3   Deck {}{last}",
                t.score(),
                t.config.variant.max_score(),
                t.clues,
                t.strikes,
                t.deck
            )),
            Line::from(stacks),
            Line::from(gone),
        ]
    }

    /// Two lines per hand, newest card on the left.
    fn hand_lines(
        title: Line<'static>,
        hand: &[HeldCard],
        touched: &[usize],
        aids: bool,
    ) -> Vec<Line<'static>> {
        let mut cards = vec![Span::raw("   ")];
        let mut notes = vec![Span::raw("   ")];
        for (slot, held) in hand.iter().enumerate().rev() {
            let (text, mut style) = match held.card {
                Some(c) => (format!("{}{}", COLOR_LETTERS[c.color as usize], c.rank), suit(c.color)),
                None => ("??".into(), Style::new().add_modifier(Modifier::BOLD)),
            };
            if touched.contains(&slot) {
                style = style.add_modifier(Modifier::REVERSED);
            }
            let marks = marks_text(&held.marks);
            cards.push(Span::styled(text.clone(), style));
            cards.push(Span::styled(
                format!("{:<13}", if marks.is_empty() { String::new() } else { format!(" [{marks}]") }),
                Style::new().fg(Color::Cyan),
            ));
            notes.push(Span::styled(
                format!("{:<15}", if aids { mask_text(held.mask) } else { String::new() }),
                dim(),
            ));
        }
        let mut out = vec![title, Line::from(cards)];
        if aids {
            out.push(Line::from(notes));
        }
        out
    }

    fn draw_game(&self, f: &mut Frame, area: Rect, s: &RoomState, view: &PlayerView) {
        let mut lines = Self::table_lines(&view.table);
        if s.phase == Phase::Finished {
            let how = if s.ended_early {
                "The host ended the game"
            } else if view.strikes >= MAX_STRIKES {
                "Third mistake: the fireworks are over"
            } else {
                "Game over"
            };
            let text = format!("{how}. Final score {} of {}.", view.score(), view.variant().max_score());
            lines.push(Line::styled(text, Style::new().fg(Color::LightGreen).add_modifier(Modifier::BOLD)));
        }
        let touched = |p: usize| match s.log.last().map(|l| &l.event) {
            Some(Event::Clue { target, touched, .. }) if *target == p => touched.clone(),
            _ => vec![],
        };
        for p in 0..view.players() {
            let turn = if view.turn == p && s.phase == Phase::Playing { "> " } else { "  " };
            let you = if p == s.me { " (you)" } else { "" };
            let away = if s.seats[p].connected { "" } else { " (disconnected)" };
            let title = Line::from(format!("{turn}{}. {}{you}{away}", p + 1, self.name(s, p)));
            // The calculator knows more about our cards than the clue marks alone.
            let mut hand = view.hands[p].clone();
            let advice = s.advice.as_ref().filter(|_| p == s.me);
            if let Some(a) = advice {
                hand.iter_mut().zip(&a.hand).for_each(|(h, &m)| h.mask = m);
            }
            let aids = s.options.memory_aids || advice.is_some();
            lines.extend(Self::hand_lines(title, &hand, &touched(p), aids));
        }
        if let Some(a) = s.advice.as_ref().filter(|_| view.turn == s.me) {
            lines.push(Line::styled("Calculator", Style::new().add_modifier(Modifier::BOLD)));
            let clues: Vec<String> =
                a.clues.iter().map(|(t, c)| format!("{c} to {}", self.name(s, *t))).collect();
            let clues = if clues.is_empty() { "none possible now".into() } else { clues.join(", ") };
            lines
                .push(Line::from(format!("  Announce {} of {}. Correct clues: {clues}", a.value, a.modulus)));
            lines.push(Line::from(format!("  A bot here would say: {}", a.suggestion)));
        }
        let [main, side] = Layout::horizontal([Constraint::Min(78), Constraint::Percentage(35)]).areas(area);
        f.render_widget(
            Paragraph::new(lines).block(Block::bordered().title(format!(" Hanabi {} ", s.code))),
            main,
        );

        let mut log = vec![];
        for l in s.log.iter().rev() {
            log.push(Line::from(l.text.clone()));
            if let Some(r) = &l.reason {
                log.push(Line::styled(format!("  {r}"), dim()));
            }
        }
        let title = if s.options.memory_aids { " Moves, latest first " } else { " Last move " };
        f.render_widget(
            Paragraph::new(log).wrap(Wrap { trim: false }).block(Block::bordered().title(title)),
            side,
        );
    }

    fn draw_replay(&self, f: &mut Frame, area: Rect, names: &[String], frames: &[sim::Frame], at: usize) {
        let frame = &frames[at];
        let mut lines = Self::table_lines(&frame.table);
        let mut touched = (usize::MAX, vec![]);
        lines.push(Line::styled(frame.text.clone(), Style::new().add_modifier(Modifier::BOLD)));
        lines.push(Line::styled(frame.reason.clone(), dim()));
        if let Some(Event::Clue { target, touched: t, .. }) = &frame.event {
            touched = (*target, t.clone());
        }
        for (p, hand) in frame.hands.iter().enumerate() {
            let marked: &[usize] = if touched.0 == p { &touched.1 } else { &[] };
            lines.extend(Self::hand_lines(
                Line::from(format!("  {}. {}", p + 1, names[p])),
                hand,
                marked,
                true,
            ));
        }
        let title = format!(" Replay: move {at} of {} ", frames.len() - 1);
        f.render_widget(Paragraph::new(lines).block(Block::bordered().title(title)), area);
    }
}
