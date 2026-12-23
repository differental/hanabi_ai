use futures_util::{SinkExt, StreamExt};
use hanabi_ai::{game::*, protocol::*, server};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

struct Player {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    code: String,
    token: String,
}

async fn start_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let app = server::App::new(Duration::from_millis(1));
    tokio::spawn(async move { axum::serve(listener, server::router(app)).await.unwrap() });
    address
}

fn options(players: usize, bots: usize) -> RoomOptions {
    RoomOptions {
        players,
        bots,
        variant: Variant::Wild,
        strategy: "hat".into(),
        keep_score_on_strikeout: true,
        memory_aids: true,
        practice: false,
        calculator: true,
    }
}

impl Player {
    async fn connect(address: &str, first: ClientMessage) -> Self {
        let (ws, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        let mut p = Player { ws, code: String::new(), token: String::new() };
        p.send(first).await;
        match p.next().await {
            ServerMessage::Joined { code, token } => (p.code, p.token) = (code, token),
            m => panic!("expected to join, got {m:?}"),
        }
        p
    }
    async fn send(&mut self, m: ClientMessage) {
        self.ws.send(Message::Text(serde_json::to_string(&m).unwrap().into())).await.unwrap();
    }
    async fn next(&mut self) -> ServerMessage {
        loop {
            let m =
                tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await.expect("timely reply");
            if let Message::Text(t) = m.unwrap().unwrap() {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }
    async fn state_where(&mut self, f: impl Fn(&RoomState) -> bool) -> RoomState {
        loop {
            if let ServerMessage::State { state } = self.next().await
                && f(&state)
            {
                return *state;
            }
        }
    }
    async fn error(&mut self) -> String {
        loop {
            if let ServerMessage::Error { message } = self.next().await {
                return message;
            }
        }
    }
}

fn check_no_leak(s: &RoomState) {
    let view = s.view.as_ref().unwrap();
    assert_eq!(view.me, s.me);
    for (p, hand) in view.hands.iter().enumerate() {
        assert!(hand.iter().all(|h| h.card.is_some() == (p != s.me)));
    }
    assert!(s.log.iter().all(|l| l.reason.is_none()), "reasons are hidden outside practice mode");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_people_and_a_bot_finish_a_game_with_a_reconnect() {
    let address = start_server().await;
    let mut a =
        Player::connect(&address, ClientMessage::Create { name: "Ann".into(), options: options(3, 1) }).await;
    a.send(ClientMessage::Start).await;
    assert!(a.error().await.contains("seat"), "can't start with an open seat");
    let code = a.code.to_lowercase();
    let mut b =
        Player::connect(&address, ClientMessage::Join { code: code.clone(), name: "Bo".into() }).await;
    b.send(ClientMessage::Start).await;
    assert!(b.error().await.contains("host"));
    a.send(ClientMessage::Start).await;

    let (mut turns, mut expected) = (0, 0);
    loop {
        // Reconnects repeat a state, so wait for one that includes the last move.
        let state = a
            .state_where(|s| {
                s.log.len() >= expected
                    && (s.phase == Phase::Finished || s.view.as_ref().is_some_and(|v| v.turn < 2))
            })
            .await;
        check_no_leak(&state);
        if state.phase == Phase::Finished {
            break;
        }
        let turn = state.view.as_ref().unwrap().turn;
        let moves = state.log.len();
        expected = moves + 1;
        let mover = if turn == 0 { &mut a } else { &mut b };
        let mine = if turn == 0 {
            state
        } else {
            mover.state_where(|s| s.view.is_some() && s.log.len() == moves).await
        };
        check_no_leak(&mine);
        let advice = mine.advice.expect("calculator is on");
        assert_eq!(advice.modulus, 6);
        // Follow the calculator when it has a clue, otherwise discard or play the oldest card.
        let action = match advice.clues.first() {
            Some(&(target, clue)) => Action::Clue { target, clue },
            None if mine.view.as_ref().unwrap().clues < 8 => Action::Discard { slot: 0 },
            None => Action::Play { slot: 0 },
        };
        mover.send(ClientMessage::Act { action }).await;
        turns += 1;
        if turns == 5 {
            // Drop Bo's connection and return with the token.
            let (code, token) = (b.code.clone(), b.token.clone());
            drop(b);
            b = Player::connect(&address, ClientMessage::Resume { code, token }).await;
        }
    }
    assert!(turns > 10);
    b.send(ClientMessage::Replay).await;
    let record = loop {
        if let ServerMessage::Replay { record } = b.next().await {
            break record;
        }
    };
    assert!(record.moves.iter().any(|m| !m.reason.is_empty()), "replays include bot reasons");
    assert!(record.frames().unwrap().last().unwrap().table.over);

    a.send(ClientMessage::Start).await;
    let again = a.state_where(|s| s.phase == Phase::Playing).await;
    assert!(again.log.len() <= 1, "a rematch starts afresh");
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_aids_can_be_turned_off() {
    let address = start_server().await;
    let mut o = options(2, 1);
    (o.memory_aids, o.calculator) = (false, false);
    let mut a = Player::connect(&address, ClientMessage::Create { name: "Ann".into(), options: o }).await;
    a.send(ClientMessage::Start).await;
    for _ in 0..4 {
        let s = a.state_where(|s| s.view.as_ref().is_some_and(|v| v.turn == 0)).await;
        let view = s.view.unwrap();
        assert!(s.log.len() <= 1 && s.advice.is_none());
        assert!(
            view.hands.iter().flatten().all(|h| h.marks.is_empty() && h.mask == Variant::Wild.all_mask())
        );
        let (target, clue, _) = view.legal_clues().remove(0);
        a.send(ClientMessage::Act { action: Action::Clue { target, clue } }).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_requests_get_errors() {
    let address = start_server().await;
    let mut a =
        Player::connect(&address, ClientMessage::Create { name: "Ann".into(), options: options(2, 1) }).await;
    a.ws.send(Message::Text("{nonsense".into())).await.unwrap();
    assert!(a.error().await.contains("Unreadable"));
    a.send(ClientMessage::Replay).await;
    assert!(a.error().await.contains("after the game"));
    a.send(ClientMessage::Act { action: Action::Play { slot: 0 } }).await;
    assert!(a.error().await.contains("No game"));
    let (mut ws, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    let resume = ClientMessage::Resume { code: a.code.clone(), token: String::new() };
    ws.send(Message::Text(serde_json::to_string(&resume).unwrap().into())).await.unwrap();
    let reply = loop {
        if let Message::Text(t) = ws.next().await.unwrap().unwrap() {
            break t.to_string();
        }
    };
    assert!(reply.contains("gone"), "an empty token opens nothing: {reply}");
}
