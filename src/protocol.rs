//! JSON messages between the server and its clients (web page and terminal).

use crate::{bots::hat::Advice, game::*, sim::GameRecord};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomOptions {
    pub players: usize,
    /// Seats filled by bots; the host and other people take the rest.
    pub bots: usize,
    pub variant: Variant,
    /// The strategy everyone agrees on, and all bots use.
    pub strategy: String,
    #[serde(default)]
    pub keep_score_on_strikeout: bool,
    #[serde(default)]
    pub memory_aids: bool,
    /// Show bots' reasons during the game. May reveal hidden information.
    #[serde(default)]
    pub practice: bool,
    /// Hat-guessing help for people.
    #[serde(default)]
    pub calculator: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Create {
        name: String,
        options: RoomOptions,
    },
    Join {
        code: String,
        name: String,
    },
    /// Return to a seat after losing the connection.
    Resume {
        code: String,
        token: String,
    },
    /// Host only: start, or play again with the same table.
    Start,
    Act {
        action: Action,
    },
    /// Host only: stop an unfinished game.
    End,
    /// Host only, before the game: free a seat.
    Remove {
        seat: usize,
    },
    Leave,
    /// After the game: ask for the record, to step through it.
    Replay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Lobby,
    Playing,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SeatInfo {
    /// `None` while the seat is open.
    pub name: Option<String>,
    pub bot: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub event: Event,
    /// The move in words.
    pub text: String,
    /// Only filled for bot moves in practice mode.
    pub reason: Option<String>,
}

/// Everything a client needs to draw the screen, limited to what its seat may know.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomState {
    pub code: String,
    pub options: RoomOptions,
    pub phase: Phase,
    pub seats: Vec<SeatInfo>,
    /// Seat 0 is the host.
    pub me: usize,
    pub view: Option<PlayerView>,
    /// Whole history with memory aids, otherwise only the last move.
    pub log: Vec<LogEntry>,
    pub advice: Option<Advice>,
    /// The host stopped the game early.
    pub ended_early: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Keep the token to resume this seat.
    Joined {
        code: String,
        token: String,
    },
    State {
        state: Box<RoomState>,
    },
    Replay {
        record: GameRecord,
    },
    Error {
        message: String,
    },
    /// The room or seat no longer exists.
    Gone {
        message: String,
    },
}
