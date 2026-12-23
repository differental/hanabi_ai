//! Home-network server: rooms in memory, one WebSocket per person, the web page and simulations.

use crate::{
    bots::{self, Bot, hat::HatBot},
    game::*,
    knowledge,
    protocol::*,
    sim::{self, GameRecord, Move, SimConfig, SimResult},
    words,
};
use axum::{
    Json, Router,
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::{SinkExt, StreamExt};
use rand::RngExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

const MAX_ROOMS: usize = 100;
const ABANDONED: Duration = Duration::from_secs(2 * 60 * 60);
/// Games per simulation started from the web page.
pub const MAX_SIM_GAMES: usize = 100_000;
/// Seeds must survive a round trip through JavaScript numbers.
const MAX_SEED: u64 = (1 << 53) - 1;

type Fail = (StatusCode, String);

fn bad(message: impl ToString) -> Fail {
    (StatusCode::BAD_REQUEST, message.to_string())
}

struct Seat {
    name: Option<String>,
    bot: bool,
    token: String,
    /// The connection id tells a stale connection apart from its replacement.
    link: Option<(u64, UnboundedSender<ServerMessage>)>,
}

impl Seat {
    fn open() -> Self {
        Seat { name: None, bot: false, token: String::new(), link: None }
    }
}

struct Room {
    code: String,
    options: RoomOptions,
    phase: Phase,
    seats: Vec<Seat>,
    game: Option<Game>,
    seed: u64,
    bots: Vec<Option<Box<dyn Bot>>>,
    /// Follows the game from each human seat, for the hat-guessing calculator.
    advisors: Vec<Option<HatBot>>,
    moves: Vec<Move>,
    /// Public events with their description.
    events: Vec<(Event, String)>,
    ended_early: bool,
    /// Counts games, so that a bot timer from an earlier game does nothing.
    round: u64,
    last_active: Instant,
}

impl Room {
    fn new(code: String, options: RoomOptions) -> Self {
        let players = options.players;
        let bot_name = bots::strategy(&options.strategy).map_or("Bot", |s| s.name);
        let seats = (0..players)
            .map(|i| {
                if i < players - options.bots {
                    return Seat::open();
                }
                let name = format!("{bot_name} bot {}", i + options.bots + 1 - players);
                Seat { name: Some(name), bot: true, ..Seat::open() }
            })
            .collect();
        Room {
            code,
            options,
            phase: Phase::Lobby,
            seats,
            game: None,
            seed: 0,
            bots: vec![],
            advisors: vec![],
            moves: vec![],
            events: vec![],
            ended_early: false,
            round: 0,
            last_active: Instant::now(),
        }
    }

    fn start(&mut self) -> Result<(), String> {
        if self.phase == Phase::Playing {
            return Err("The game has already started".into());
        }
        if self.seats.iter().any(|s| s.name.is_none()) {
            return Err("Every seat must be taken before the game can start".into());
        }
        let o = &self.options;
        let config = GameConfig {
            players: o.players,
            variant: o.variant,
            keep_score_on_strikeout: o.keep_score_on_strikeout,
        };
        self.seed = rand::rng().random_range(0..=MAX_SEED);
        // Bots get an unrelated seed, so the deck's seed stays inside the engine.
        let bot_seed = rand::rng().random();
        self.game = Some(Game::new(config, self.seed));
        let (strategy, calculator) = (o.strategy.clone(), o.calculator && o.strategy == "hat");
        self.bots = (0..o.players)
            .map(|p| if self.seats[p].bot { bots::create(&strategy, p, &config, bot_seed) } else { None })
            .collect();
        self.advisors =
            self.seats.iter().map(|s| (calculator && !s.bot).then(|| HatBot::new(&config))).collect();
        self.moves.clear();
        self.events.clear();
        self.ended_early = false;
        self.round += 1;
        self.phase = Phase::Playing;
        Ok(())
    }

    fn act(&mut self, seat: usize, action: Action, reason: String) -> Result<(), String> {
        if self.phase != Phase::Playing {
            return Err("No game is running".into());
        }
        let game = self.game.as_mut().expect("a running game");
        if game.table.turn != seat {
            return Err("It isn't your turn".into());
        }
        let players = self.options.players;
        let before: Vec<_> = (0..players).map(|p| game.view(p)).collect();
        let event = game.apply(action)?;
        for (p, view) in before.iter().enumerate() {
            let after = game.view(p);
            if let Some(b) = &mut self.bots[p] {
                b.observe(view, &event, &after);
            }
            if let Some(a) = &mut self.advisors[p] {
                a.observe(view, &event, &after);
            }
        }
        self.moves.push(Move { action, reason });
        let sizes: Vec<usize> = before[seat].hands.iter().map(Vec::len).collect();
        let names: Vec<String> = self.seats.iter().map(|s| s.name.clone().unwrap_or_default()).collect();
        let text = words::describe(&event, &names, &sizes);
        self.events.push((event, text));
        if game.table.over {
            self.phase = Phase::Finished;
        }
        Ok(())
    }

    fn state_for(&mut self, me: usize) -> RoomState {
        let aids = self.options.memory_aids;
        let mut advice = None;
        let view = self.game.as_ref().map(|g| {
            let mut view = g.view(me);
            if self.phase == Phase::Playing
                && let Some(a) = &mut self.advisors[me]
            {
                let mut help = a.advice(&view);
                if view.turn != me {
                    help.clues.clear();
                    help.suggestion.clear();
                }
                advice = Some(help);
            }
            if aids {
                let masks = knowledge::hand_masks(&view, me);
                for (held, m) in view.hands[me].iter_mut().zip(masks) {
                    held.mask = m;
                }
            } else {
                let all = view.variant().all_mask();
                for held in view.hands.iter_mut().flatten() {
                    held.mask = all;
                    held.marks.clear();
                }
            }
            view
        });
        let show_reasons = self.options.practice;
        let skip = if aids { 0 } else { self.events.len().saturating_sub(1) };
        let log = self
            .events
            .iter()
            .zip(&self.moves)
            .skip(skip)
            .map(|((event, text), m)| LogEntry {
                event: event.clone(),
                text: text.clone(),
                reason: (show_reasons && !m.reason.is_empty()).then(|| m.reason.clone()),
            })
            .collect();
        RoomState {
            code: self.code.clone(),
            options: self.options.clone(),
            phase: self.phase,
            seats: self
                .seats
                .iter()
                .map(|s| SeatInfo { name: s.name.clone(), bot: s.bot, connected: s.bot || s.link.is_some() })
                .collect(),
            me,
            view,
            log,
            advice,
            ended_early: self.ended_early,
        }
    }

    fn broadcast(&mut self) {
        self.last_active = Instant::now();
        for p in 0..self.seats.len() {
            if self.seats[p].link.is_some() {
                let state = Box::new(self.state_for(p));
                if let Some((_, tx)) = &self.seats[p].link {
                    let _ = tx.send(ServerMessage::State { state });
                }
            }
        }
    }

    fn record(&self) -> GameRecord {
        GameRecord {
            config: self.game.as_ref().expect("a finished game").table.config,
            seed: self.seed,
            names: self.seats.iter().map(|s| s.name.clone().unwrap_or_default()).collect(),
            moves: self.moves.clone(),
        }
    }
}

#[derive(Default)]
struct SimJob {
    running: bool,
    done: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
    total: usize,
    results: Option<Vec<SimResult>>,
}

pub struct App {
    rooms: Mutex<HashMap<String, Room>>,
    sim: Mutex<SimJob>,
    next_link: AtomicUsize,
    /// Pause before each bot move, so people can follow.
    bot_delay: Duration,
}

impl App {
    pub fn new(bot_delay: Duration) -> Arc<Self> {
        Arc::new(App {
            rooms: Default::default(),
            sim: Default::default(),
            next_link: AtomicUsize::new(1),
            bot_delay,
        })
    }

    fn rooms(&self) -> MutexGuard<'_, HashMap<String, Room>> {
        self.rooms.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn create_room(&self, options: RoomOptions) -> Result<String, String> {
        if !(2..=5).contains(&options.players) || options.bots >= options.players {
            return Err("A table needs 2 to 5 players, including at least one person".into());
        }
        if bots::strategy(&options.strategy).is_none() {
            return Err("Unknown strategy".into());
        }
        let mut rooms = self.rooms();
        rooms.retain(|_, r| r.seats.iter().any(|s| s.link.is_some()) || r.last_active.elapsed() < ABANDONED);
        if rooms.len() >= MAX_ROOMS {
            return Err("Too many open rooms on this server".into());
        }
        let mut rng = rand::rng();
        // Letters that are hard to confuse when read aloud or typed.
        let letters = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
        let code = loop {
            let code: String = (0..4).map(|_| letters[rng.random_range(0..letters.len())] as char).collect();
            if !rooms.contains_key(&code) {
                break code;
            }
        };
        rooms.insert(code.clone(), Room::new(code.clone(), options));
        Ok(code)
    }

    /// Lets bots move, one at a time, until a person is next.
    fn drive_bots(self: &Arc<Self>, code: &str) {
        let due = |r: &Room| {
            let turn = r.game.as_ref().map(|g| g.table.turn)?;
            (r.phase == Phase::Playing && r.seats[turn].bot).then_some((r.round, r.moves.len(), turn))
        };
        let Some(job) = self.rooms().get(code).and_then(due) else { return };
        let (app, code) = (self.clone(), code.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(app.bot_delay).await;
            {
                let mut rooms = app.rooms();
                let Some(room) = rooms.get_mut(&code) else { return };
                if due(room) != Some(job) {
                    return;
                }
                let seat = job.2;
                let view = room.game.as_ref().expect("a running game").view(seat);
                let d = room.bots[seat].as_mut().expect("a bot seat").act(&view);
                if let Err(e) = room.act(seat, d.action, d.reason) {
                    eprintln!("Bot made an illegal move in room {code}: {e}");
                    return;
                }
                room.broadcast();
            }
            app.drive_bots(&code);
        });
    }
}

/// A connected person and the seat they occupy.
struct Client {
    id: u64,
    tx: UnboundedSender<ServerMessage>,
    seat: Option<(String, usize)>,
}

fn clean_name(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(24).collect();
    if name.is_empty() { Err("Enter a name first".into()) } else { Ok(name) }
}

fn handle(app: &Arc<App>, client: &mut Client, msg: ClientMessage) -> Result<(), String> {
    match msg {
        ClientMessage::Create { name, options } => {
            let name = clean_name(&name)?;
            leave(app, client, false);
            let code = app.create_room(options)?;
            sit(app, client, &code, name)
        }
        ClientMessage::Join { code, name } => {
            let name = clean_name(&name)?;
            leave(app, client, false);
            sit(app, client, &code.trim().to_uppercase(), name)
        }
        ClientMessage::Resume { code, token } => {
            leave(app, client, false);
            let mut rooms = app.rooms();
            let found = rooms.get_mut(&code).and_then(|r| {
                let seat = r.seats.iter().position(|s| !s.token.is_empty() && s.token == token)?;
                Some((r, seat))
            });
            let Some((room, seat)) = found else {
                let _ = client.tx.send(ServerMessage::Gone { message: "That game no longer exists".into() });
                return Ok(());
            };
            if let Some((_, old)) = room.seats[seat].link.replace((client.id, client.tx.clone())) {
                let _ =
                    old.send(ServerMessage::Gone { message: "This seat was opened somewhere else".into() });
            }
            client.seat = Some((code.clone(), seat));
            let _ = client.tx.send(ServerMessage::Joined { code, token });
            room.broadcast();
            Ok(())
        }
        ClientMessage::Leave => {
            leave(app, client, true);
            Ok(())
        }
        ClientMessage::Replay => {
            let (code, _) = client.seat.as_ref().ok_or("Join a room first")?;
            let rooms = app.rooms();
            let room = rooms.get(code).filter(|r| r.phase == Phase::Finished);
            let record = room.ok_or("The replay is available after the game")?.record();
            let _ = client.tx.send(ServerMessage::Replay { record });
            Ok(())
        }
        ClientMessage::Start
        | ClientMessage::Act { .. }
        | ClientMessage::End
        | ClientMessage::Remove { .. } => {
            let (code, seat) = client.seat.clone().ok_or("Join a room first")?;
            {
                let mut rooms = app.rooms();
                let room = rooms.get_mut(&code).ok_or("That room no longer exists")?;
                // A replaced connection must not act for the seat.
                if room.seats[seat].link.as_ref().is_none_or(|l| l.0 != client.id) {
                    return Err("This seat was opened somewhere else".into());
                }
                if seat != 0 && !matches!(msg, ClientMessage::Act { .. }) {
                    return Err("Only the host can do that".into());
                }
                match msg {
                    ClientMessage::Start => room.start()?,
                    ClientMessage::Act { action } => room.act(seat, action, String::new())?,
                    ClientMessage::End if room.phase == Phase::Playing => {
                        room.phase = Phase::Finished;
                        room.ended_early = true;
                    }
                    ClientMessage::End => return Err("No game is running".into()),
                    ClientMessage::Remove { seat } => {
                        let phase = room.phase;
                        let s = room.seats.get_mut(seat).filter(|s| !s.bot).ok_or("No such person")?;
                        if phase != Phase::Lobby || seat == 0 {
                            return Err("Seats can only be freed before the game starts".into());
                        }
                        if let Some((_, tx)) = std::mem::replace(s, Seat::open()).link {
                            let _ =
                                tx.send(ServerMessage::Gone { message: "The host freed your seat".into() });
                        }
                    }
                    _ => unreachable!(),
                }
                room.broadcast();
            }
            app.drive_bots(&code);
            Ok(())
        }
    }
}

fn sit(app: &App, client: &mut Client, code: &str, name: String) -> Result<(), String> {
    let mut rooms = app.rooms();
    let room = rooms.get_mut(code).ok_or("There is no room with that code")?;
    if room.phase != Phase::Lobby {
        return Err("That game has already started".into());
    }
    if room.seats.iter().any(|s| s.name.as_ref() == Some(&name)) {
        return Err("Somebody at that table already uses this name".into());
    }
    let seat = room.seats.iter().position(|s| s.name.is_none()).ok_or("That table is full")?;
    let token = format!("{:032x}", rand::rng().random::<u128>());
    room.seats[seat] = Seat {
        name: Some(name),
        bot: false,
        token: token.clone(),
        link: Some((client.id, client.tx.clone())),
    };
    client.seat = Some((code.to_string(), seat));
    let _ = client.tx.send(ServerMessage::Joined { code: code.to_string(), token });
    room.broadcast();
    Ok(())
}

/// Disconnects a client from their seat. `for_good` also frees the seat if the game hasn't started.
fn leave(app: &App, client: &mut Client, for_good: bool) {
    let Some((code, seat)) = client.seat.take() else { return };
    let mut rooms = app.rooms();
    let Some(room) = rooms.get_mut(&code) else { return };
    if room.seats[seat].link.as_ref().is_none_or(|l| l.0 != client.id) {
        return;
    }
    room.seats[seat].link = None;
    if for_good && room.phase == Phase::Lobby {
        if seat == 0 {
            for s in &room.seats {
                if let Some((_, tx)) = &s.link {
                    let _ = tx.send(ServerMessage::Gone { message: "The host closed the room".into() });
                }
            }
            rooms.remove(&code);
            return;
        }
        room.seats[seat] = Seat::open();
    }
    room.broadcast();
}

async fn websocket(State(app): State<Arc<App>>, headers: HeaderMap, ws: WebSocketUpgrade) -> Response {
    if !same_origin(&headers) {
        return (StatusCode::FORBIDDEN, "Cross-site connections aren't allowed").into_response();
    }
    ws.max_message_size(64 * 1024).on_upgrade(move |socket| serve_client(app, socket))
}

/// Browsers send `Origin`; other web pages must not be able to use this server.
fn same_origin(headers: &HeaderMap) -> bool {
    let get = |name| headers.get(name).and_then(|v| v.to_str().ok());
    match get(header::ORIGIN) {
        None => true,
        Some(origin) => origin.split_once("://").map(|x| x.1) == get(header::HOST),
    }
}

async fn serve_client(app: Arc<App>, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = unbounded_channel::<ServerMessage>();
    let writer = tokio::spawn(async move {
        // The ping notices connections that vanished without closing.
        let mut ping = tokio::time::interval(Duration::from_secs(20));
        loop {
            let out = tokio::select! {
                m = rx.recv() => match m {
                    Some(m) => Message::Text(serde_json::to_string(&m).expect("serializable").into()),
                    None => break,
                },
                _ = ping.tick() => Message::Ping(Default::default()),
            };
            if sink.send(out).await.is_err() {
                break;
            }
        }
    });
    let id = app.next_link.fetch_add(1, Ordering::Relaxed) as u64;
    let mut client = Client { id, tx, seat: None };
    while let Ok(Some(Ok(msg))) = tokio::time::timeout(Duration::from_secs(60), stream.next()).await {
        let Message::Text(text) = msg else { continue };
        let result = serde_json::from_str(&text)
            .map_err(|e| format!("Unreadable message: {e}"))
            .and_then(|m| handle(&app, &mut client, m));
        if let Err(message) = result {
            let _ = client.tx.send(ServerMessage::Error { message });
        }
    }
    leave(&app, &mut client, false);
    drop(client);
    writer.abort();
}

// ---- HTTP ----

#[derive(Serialize)]
struct Replay {
    record: GameRecord,
    frames: Vec<sim::Frame>,
}

fn replay_of(record: GameRecord) -> Result<Json<Replay>, Fail> {
    let frames = record.frames().map_err(bad)?;
    Ok(Json(Replay { record, frames }))
}

#[derive(Deserialize)]
struct TokenQuery {
    token: String,
}

/// Replay of a finished game, for the people who played it.
async fn room_replay(
    State(app): State<Arc<App>>,
    Path(code): Path<String>,
    Query(q): Query<TokenQuery>,
) -> Result<Json<Replay>, Fail> {
    let record = {
        let rooms = app.rooms();
        let room = rooms
            .get(&code)
            .filter(|r| r.seats.iter().any(|s| !s.token.is_empty() && s.token == q.token))
            .ok_or((StatusCode::NOT_FOUND, "That game no longer exists".to_string()))?;
        if room.phase != Phase::Finished {
            return Err(bad("The replay is available after the game"));
        }
        room.record()
    };
    replay_of(record)
}

async fn file_replay(Json(record): Json<GameRecord>) -> Result<Json<Replay>, Fail> {
    replay_of(record)
}

#[derive(Deserialize)]
struct SimGame {
    strategy: String,
    players: usize,
    variant: Variant,
    seed: u64,
}

async fn sim_replay(Query(q): Query<SimGame>) -> Result<Json<Replay>, Fail> {
    if !(2..=5).contains(&q.players) || q.seed > MAX_SEED {
        return Err(bad("Invalid player count or seed"));
    }
    let seats = sim::lineup(&q.strategy, q.players).map_err(bad)?;
    let (_, record) = sim::play_game(GameConfig::new(q.players, q.variant), q.seed, &seats);
    replay_of(record)
}

#[derive(Serialize)]
struct SimStatus {
    running: bool,
    done: usize,
    total: usize,
    results: Option<Vec<SimResult>>,
}

async fn sim_status(State(app): State<Arc<App>>) -> Json<SimStatus> {
    let job = app.sim.lock().unwrap();
    Json(SimStatus {
        running: job.running,
        done: job.done.load(Ordering::Relaxed),
        total: job.total,
        results: job.results.clone(),
    })
}

async fn sim_start(State(app): State<Arc<App>>, Json(cfg): Json<SimConfig>) -> Result<StatusCode, Fail> {
    cfg.validate().map_err(bad)?;
    if cfg.total_games() > MAX_SIM_GAMES {
        return Err(bad(format!("That is {} games; the limit here is {MAX_SIM_GAMES}", cfg.total_games())));
    }
    if cfg.seed > MAX_SEED - MAX_SIM_GAMES as u64 {
        return Err(bad("That seed is too large"));
    }
    let (done, cancel) = {
        let mut job = app.sim.lock().unwrap();
        if job.running {
            return Err((StatusCode::CONFLICT, "A simulation is already running".into()));
        }
        *job = SimJob { running: true, total: cfg.total_games(), ..Default::default() };
        (job.done.clone(), job.cancel.clone())
    };
    tokio::task::spawn_blocking(move || {
        // Leave a core free for live games.
        let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() - 1).max(1));
        let results = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .ok()
            .and_then(|pool| pool.install(|| sim::run(&cfg, &done, &cancel)).ok().flatten());
        let mut job = app.sim.lock().unwrap();
        job.running = false;
        job.results = results;
    });
    Ok(StatusCode::ACCEPTED)
}

async fn sim_cancel(State(app): State<Arc<App>>) {
    app.sim.lock().unwrap().cancel.store(true, Ordering::Relaxed);
}

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Assets;

async fn page(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Assets::get(path) {
        Some(f) => ([(header::CONTENT_TYPE, f.metadata.mimetype().to_string())], f.data).into_response(),
        None if path == "index.html" => (
            StatusCode::NOT_FOUND,
            "The web page isn't built in. Run `npm ci && npm run build` in web/, then rebuild with cargo.",
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Address other devices on the home network can use. No packet is sent.
pub fn lan_address() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/ws", get(websocket))
        .route("/api/strategies", get(|| async { Json(bots::STRATEGIES) }))
        .route("/api/rooms/{code}/replay", get(room_replay))
        .route("/api/replay", get(sim_replay).post(file_replay))
        .route("/api/sim", post(sim_start).get(sim_status).delete(sim_cancel))
        .fallback(page)
        .with_state(app)
}
