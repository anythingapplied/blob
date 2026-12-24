//! HTTP + WebSocket server for The Blob that Ate the City.
//!
//! Rooms hold a shared seed (all players roll the same dice) and per-player
//! game states. Actions arrive over WebSocket and are broadcast as snapshots
//! redacted for each viewer. SQLite persists the whole room as one JSON blob;
//! `#[serde(default)]` on new fields keeps old rooms loadable.

use axum::{
    Json, Router,
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use blob_core::{GameState, Phase};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sqlx::{Row, sqlite::SqlitePoolOptions};
use std::{collections::HashMap, net::SocketAddr, sync::Arc};
use tokio::sync::{Mutex, RwLock, broadcast, mpsc};
use tracing::{info, warn};
use uuid::Uuid;

type ConnMap = HashMap<String, broadcast::Sender<()>>;

#[derive(Clone)]
struct AppState {
    db: sqlx::SqlitePool,
    rooms: Arc<RwLock<HashMap<String, Arc<Mutex<Room>>>>>,
    conns: Arc<RwLock<ConnMap>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Player {
    token: String,
    name: String,
    connected: bool,
    state: GameState,
    #[serde(default)]
    draft: Vec<GameState>,
    #[serde(default)]
    redo: Vec<GameState>,
    #[serde(skip)]
    connections: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Room {
    id: String,
    seed: u64,
    host: String,
    players: Vec<Player>,
    spectators: usize,
    #[serde(default)]
    live_scores: bool,
    max_players: usize,
}

impl Room {
    fn new(id: String, seed: u64, host_name: String) -> Self {
        let host_token = Uuid::new_v4().to_string();
        let host = Player {
            token: host_token.clone(),
            name: host_name,
            connected: false,
            state: GameState::new_with_seed(seed),
            draft: vec![],
            redo: vec![],
            connections: 0,
        };
        Self {
            id,
            seed,
            host: host_token,
            players: vec![host],
            spectators: 0,
            live_scores: false,
            max_players: 16,
        }
    }

    fn player(&self, token: &str) -> Option<&Player> {
        self.players.iter().find(|p| p.token == token)
    }

    fn ensure_player(&mut self, name: String) -> String {
        let seed = self.seed;
        let token = Uuid::new_v4().to_string();
        self.players.push(Player {
            token: token.clone(),
            name,
            connected: false,
            state: GameState::new_with_seed(seed),
            draft: vec![],
            redo: vec![],
            connections: 0,
        });
        token
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum ClientMsg {
    Choose { place_die: u8, grow_die: u8 },
    PlaceCity { x: i16, y: i16 },
    GrowDef { x: i16, y: i16 },
    PlaceBonus { x: i16, y: i16 },
    Undo,
    Redo,
    Reset,
    Finalize { round: usize },
    Scores { live: bool },
    Ping,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum ServerMsg {
    Snapshot { room: RoomView, you: String },
    Error { message: String },
    Pong,
}

#[derive(Debug, Clone, Serialize)]
struct PlayerView {
    name: String,
    connected: bool,
    score: Option<u32>,
    blob: Vec<blob_core::Point>,
    defs: blob_core::DefGrid,
    finished: bool,
    round: usize,
    is_you: bool,
}

#[derive(Debug, Clone, Serialize)]
struct RoomView {
    id: String,
    live_scores: bool,
    can_undo: bool,
    can_redo: bool,
    ready: bool,
    base: serde_json::Value,
    players: Vec<PlayerView>,

    game: serde_json::Value,
    spectators: usize,
    is_host: bool,
}

#[derive(Debug, Deserialize)]
struct CreateBody {
    name: Option<String>,
    seed: Option<u64>,
    #[serde(default)]
    live_scores: bool,
}

#[derive(Debug, Deserialize)]
struct JoinQuery {
    token: Option<String>,
    name: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let data_dir = std::env::var("DATA_DIR").unwrap_or_else(|_| "./data".into());
    std::fs::create_dir_all(&data_dir).expect("create DATA_DIR");
    let db_path = std::path::Path::new(&data_dir)
        .join("blob.db")
        .to_string_lossy()
        .to_string();
    let url = if db_path.starts_with('/') {
        format!("sqlite://{db_path}?mode=rwc")
    } else {
        format!("sqlite://./{db_path}?mode=rwc")
    };
    let db = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await
        .expect("connect to database");
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS rooms (
            id TEXT PRIMARY KEY,
            state_json TEXT NOT NULL,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        )",
    )
    .execute(&db)
    .await
    .expect("create rooms table");

    sqlx::query(
        "CREATE VIEW IF NOT EXISTS game_history AS
         SELECT rooms.id AS game_id, rooms.created_at, rooms.updated_at,
                player.key AS seat, player.value ->> '$.name' AS name,
                player.value ->> '$.state.round' AS rounds_completed,
                player.value ->> '$.state.finished' AS finished,
                player.value ->> '$.state.score' AS score
         FROM rooms, json_each(rooms.state_json, '$.players') AS player",
    )
    .execute(&db)
    .await
    .expect("create game history view");

    let state = AppState {
        db,
        rooms: Arc::new(RwLock::new(HashMap::new())),
        conns: Arc::new(RwLock::new(HashMap::new())),
    };
    load_rooms(&state).await;

    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/rooms", post(create_room))
        .route("/api/rooms/{id}", get(room_info))
        .route("/api/rooms/{id}/ws", get(ws_handler))
        .route("/api/leaderboard", get(leaderboard));

    let app = Router::new()
        .merge(api)
        .fallback_service(tower_http::services::ServeDir::new("frontend/dist"));

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    info!("blob-api listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.with_state(state)).await.unwrap();
}

async fn health(State(s): State<AppState>) -> Json<serde_json::Value> {
    let count = s.rooms.read().await.len();
    Json(serde_json::json!({
        "status": "ok",
        "commit": std::env::var("GIT_COMMIT").unwrap_or_else(|_| "unknown".into()),
        "rooms": count,
    }))
}

async fn load_rooms(state: &AppState) {
    let rows = sqlx::query("SELECT state_json FROM rooms")
        .fetch_all(&state.db)
        .await
        .expect("load rooms");
    let mut rooms = state.rooms.write().await;
    for row in rows {
        let json: String = row.get("state_json");
        match serde_json::from_str::<Room>(&json) {
            Ok(mut room) => {
                room.spectators = 0;
                for p in &mut room.players {
                    p.connected = false;
                }
                rooms.insert(room.id.clone(), Arc::new(Mutex::new(room)));
            }
            Err(e) => warn!("skipping unparseable room: {e}"),
        }
    }
    info!("loaded {} rooms", rooms.len());
}

async fn persist_room(state: &AppState, room: &Room) -> Result<(), String> {
    let json = serde_json::to_string(room).map_err(|e| e.to_string())?;
    if let Err(e) = sqlx::query(
        "INSERT INTO rooms (id, state_json, updated_at) VALUES (?, ?, datetime('now'))
         ON CONFLICT(id) DO UPDATE SET state_json = excluded.state_json,
         updated_at = datetime('now')",
    )
    .bind(&room.id)
    .bind(&json)
    .execute(&state.db)
    .await
    {
        warn!("failed to persist room: {e}");
        return Err("Save failed. Please retry.".into());
    }
    Ok(())
}

async fn create_room(
    State(s): State<AppState>,
    Json(body): Json<CreateBody>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let id = Uuid::new_v4().to_string();
    let seed = body.seed.unwrap_or_else(|| {
        let bytes: [u8; 8] = rand::random();
        u64::from_le_bytes(bytes)
    });
    let name = body
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Blob".into());
    let mut room = Room::new(id.clone(), seed, name);
    room.live_scores = body.live_scores;
    persist_room(&s, &room)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    s.rooms
        .write()
        .await
        .insert(id.clone(), Arc::new(Mutex::new(room.clone())));

    let token = room.host.clone();
    Ok(Json(serde_json::json!({ "id": id, "token": token })))
}

async fn room_info(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let rooms = s.rooms.read().await;
    let room = rooms.get(&id).ok_or(StatusCode::NOT_FOUND)?;
    let room = room.lock().await;
    Ok(Json(serde_json::json!({
        "id": room.id,
        "players": room.players.iter().map(|p| &p.name).collect::<Vec<_>>(),
        "spectators": room.spectators,
    })))
}

#[derive(Debug, Deserialize)]
struct LeaderboardQuery {
    limit: Option<i64>,
}

async fn leaderboard(
    State(s): State<AppState>,
    Query(q): Query<LeaderboardQuery>,
) -> Json<serde_json::Value> {
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let rooms = s.rooms.read().await;
    let mut entries: Vec<serde_json::Value> = Vec::new();
    for room in rooms.values() {
        let room = room.lock().await;
        for p in &room.players {
            if p.state.finished
                && (room.live_scores || room.players.iter().all(|p| p.state.finished))
            {
                entries.push(serde_json::json!({
                    "name": p.name,
                    "score": p.state.score,
                    "round": p.state.round,
                }));
            }
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e["score"].as_u64().unwrap_or(0)));
    entries.truncate(limit as usize);
    Json(serde_json::json!(entries))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(s): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<JoinQuery>,
) -> Response {
    let exists = s.rooms.read().await.contains_key(&id);
    if !exists {
        return (StatusCode::NOT_FOUND, "room not found").into_response();
    }
    ws.on_upgrade(move |socket| handle_socket(socket, s, id, q.name, q.token))
        .into_response()
}

async fn handle_socket(
    socket: WebSocket,
    s: AppState,
    id: String,
    name: Option<String>,
    resume: Option<String>,
) {
    // Join or spectate.
    let (token, is_spectator) = {
        let rooms = s.rooms.read().await;
        let room = rooms.get(&id).unwrap();
        let mut room = room.lock().await;
        if let Some(p) = room
            .players
            .iter_mut()
            .find(|p| Some(&p.token) == resume.as_ref())
        {
            p.connections += 1;
            p.connected = true;
            (p.token.clone(), false)
        } else if room.players.len() < room.max_players {
            let token = room.ensure_player(
                name.filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "Blob".into()),
            );
            let p = room.players.last_mut().unwrap();
            p.connections = 1;
            p.connected = true;
            if persist_room(&s, &room).await.is_err() {
                room.players.pop();
                return;
            }
            (token, false)
        } else {
            room.spectators += 1;
            let token = Uuid::new_v4().to_string();
            let t = format!("spec:{token}");
            (t, true)
        }
    };

    let (tx, mut rx) = mpsc::channel::<ServerMsg>(32);

    // Register this connection in the room's broadcast map.
    let bcast = {
        let mut map = s.conns.write().await;
        let entry = map
            .entry(id.clone())
            .or_insert_with(|| broadcast::channel::<()>(32).0);
        entry.clone()
    };
    let _ = bcast.send(());
    let mut bcast_rx = bcast.subscribe();

    // Send the initial snapshot.
    if let Ok(snap) = snapshot(&s, &id, &token, is_spectator).await {
        let _ = tx.send(snap).await;
    }

    // Forwarder: messages from our own mpsc go out to the socket.
    let (mut out_tx, mut incoming) = socket.split();
    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if let Ok(text) = serde_json::to_string(&msg)
                && out_tx.send(Message::Text(text.into())).await.is_err()
            {
                break;
            }
        }
    });

    // Broadcast listener: whenever any player acts, send a fresh snapshot.
    let snap_state = s.clone();
    let snap_id = id.clone();
    let snap_token = token.clone();
    let snap_tx = tx.clone();
    let snap_task = tokio::spawn(async move {
        loop {
            let _ = bcast_rx.recv().await;
            if let Ok(snap) = snapshot(&snap_state, &snap_id, &snap_token, is_spectator).await {
                let _ = snap_tx.send(snap).await;
            }
        }
    });

    // Process incoming client messages.
    while let Some(Ok(msg)) = incoming.next().await {
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => break,
            _ => continue,
        };
        let cmd: ClientMsg = match serde_json::from_str(&text) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if matches!(cmd, ClientMsg::Ping) {
            let _ = tx.send(ServerMsg::Pong).await;
            continue;
        }
        let result = apply(&s, &id, &token, is_spectator, cmd).await;
        if let Err(e) = result {
            let _ = tx.send(ServerMsg::Error { message: e }).await;
        } else {
            let _ = bcast.send(());
        }
    }

    // Cleanup on disconnect.
    {
        let rooms = s.rooms.read().await;
        if let Some(room) = rooms.get(&id) {
            let mut room = room.lock().await;
            if !is_spectator {
                if let Some(p) = room.players.iter_mut().find(|p| p.token == token) {
                    p.connections = p.connections.saturating_sub(1);
                    p.connected = p.connections > 0;
                }
            } else {
                room.spectators = room.spectators.saturating_sub(1);
            }
        }
    }
    let _ = bcast.send(());
    snap_task.abort();
    send_task.abort();
}

async fn snapshot(
    s: &AppState,
    id: &str,
    token: &str,
    is_spectator: bool,
) -> Result<ServerMsg, String> {
    let rooms = s.rooms.read().await;
    let room = rooms.get(id).ok_or("Room not found")?;
    let room = room.lock().await;
    let you_token = if is_spectator { "" } else { token };
    let you = room
        .player(you_token)
        .or_else(|| room.players.first())
        .ok_or("No player")?;
    let show = room.live_scores || room.players.iter().all(|p| p.state.finished);
    let view = |g: &GameState| {
        let mut public = g.clone();
        if public.phase == Phase::Rolling && g.round == you.state.round && !is_spectator {
            public.roll().unwrap();
        }
        let mut v = serde_json::to_value(public).unwrap();
        let obj = v.as_object_mut().unwrap();
        for k in ["seed", "rng", "rolls"] {
            obj.remove(k);
        }
        if is_spectator && !show {
            obj.remove("score");
        }
        v
    };
    let game = you
        .draft
        .last()
        .filter(|_| !is_spectator)
        .unwrap_or(&you.state);
    Ok(ServerMsg::Snapshot {
        you: you_token.to_string(),
        room: RoomView {
            id: room.id.clone(),
            live_scores: room.live_scores,
            can_undo: !you.draft.is_empty(),
            can_redo: !you.redo.is_empty(),
            ready: game.round > you.state.round,
            base: view(&you.state),
            players: room
                .players
                .iter()
                .map(|p| PlayerView {
                    name: p.name.clone(),
                    connected: p.connected,
                    score: (show || p.token == you_token).then(|| p.state.compute_score()),
                    blob: p.state.blob.clone(),
                    defs: p.state.defs.clone(),
                    finished: p.state.finished,
                    round: p.state.round,
                    is_you: p.token == you_token,
                })
                .collect(),
            game: view(game),
            spectators: room.spectators,
            is_host: room.host == token,
        },
    })
}

async fn apply(
    s: &AppState,
    id: &str,
    token: &str,
    is_spectator: bool,
    cmd: ClientMsg,
) -> Result<(), String> {
    if is_spectator {
        return Err("Spectators cannot act".into());
    }
    let rooms = s.rooms.read().await;
    let room = rooms.get(id).ok_or("Room not found")?;
    let mut room = room.lock().await;

    let mut next = room.clone();
    if let ClientMsg::Scores { live } = cmd {
        if token != next.host {
            return Err("Only the host can change scores".into());
        }
        next.live_scores = live;
    } else {
        let player = next
            .players
            .iter_mut()
            .find(|p| p.token == token)
            .ok_or("Not a player")?;
        player.act(cmd)?;
    }
    persist_room(s, &next).await?;
    *room = next;
    Ok(())
}

impl Player {
    fn act(&mut self, cmd: ClientMsg) -> Result<(), String> {
        let mut g = self.draft.last().unwrap_or(&self.state).clone();
        match cmd {
            ClientMsg::Undo => {
                self.redo.push(self.draft.pop().ok_or("Nothing to undo")?);
                return Ok(());
            }
            ClientMsg::Redo => {
                self.draft.push(self.redo.pop().ok_or("Nothing to redo")?);
                return Ok(());
            }
            ClientMsg::Reset => {
                self.redo.extend(self.draft.drain(..).rev());
                return Ok(());
            }
            ClientMsg::Finalize { round } => {
                if round != self.state.round || g.round != round + 1 {
                    return Err("Complete this turn first".into());
                }
                self.state = g;
                self.draft.clear();
                self.redo.clear();
                return Ok(());
            }
            ClientMsg::Choose {
                place_die,
                grow_die,
            } => {
                g = self.state.clone();
                if g.phase == Phase::Rolling {
                    g.roll()?;
                }
                g.choose(place_die, grow_die)?;
            }
            ClientMsg::PlaceCity { x, y } => g.place_city(x, y)?,
            ClientMsg::GrowDef { x, y } => g.grow_def(x, y)?,
            ClientMsg::PlaceBonus { x, y } => g.place_bonus(x, y)?,
            _ => return Err("Unknown action".into()),
        }
        // Preserve the previous placement when switching dice, with bounded history.
        if self.draft.len() >= 64 {
            self.draft.remove(0);
        }
        self.redo.clear();
        self.draft.push(g);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_survives_reload_and_only_finalize_advances() {
        let mut room = Room::new("test".into(), 42, "Player".into());
        let p = &mut room.players[0];
        p.state.rolls[0] = blob_core::Roll { die_a: 1, die_b: 2 };
        p.act(ClientMsg::Choose {
            place_die: 2,
            grow_die: 1,
        })
        .unwrap();
        p.act(ClientMsg::PlaceCity { x: 10, y: 10 }).unwrap();
        p.act(ClientMsg::Choose {
            place_die: 1,
            grow_die: 2,
        })
        .unwrap();
        assert!(p.draft.last().unwrap().blob.is_empty());
        p.act(ClientMsg::PlaceCity { x: 3, y: 0 }).unwrap();
        p.act(ClientMsg::GrowDef { x: 1, y: 2 }).unwrap();
        assert!(p.act(ClientMsg::Finalize { round: 0 }).is_err());
        p.act(ClientMsg::PlaceBonus { x: 5, y: 0 }).unwrap();
        assert!(p.state.blob.is_empty());
        let mut p: Player = serde_json::from_str(&serde_json::to_string(p).unwrap()).unwrap();
        p.act(ClientMsg::Undo).unwrap();
        assert_eq!(p.draft.last().unwrap().pending_bonus, 1);
        p.act(ClientMsg::Reset).unwrap();
        assert!(p.draft.is_empty());
        for _ in 0..6 {
            p.act(ClientMsg::Redo).unwrap();
        }
        p.act(ClientMsg::Finalize { round: 0 }).unwrap();
        assert_eq!(p.state.round, 1);
        assert_eq!(p.state.blob.len(), 5);
        assert!(p.act(ClientMsg::Undo).is_err());
        assert!(p.act(ClientMsg::Finalize { round: 0 }).is_err());
    }

    #[tokio::test]
    async fn reconnect_preserves_seats_and_private_scores() {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query("CREATE TABLE rooms (id TEXT PRIMARY KEY, state_json TEXT, updated_at TEXT)")
            .execute(&db)
            .await
            .unwrap();
        let s = AppState {
            db,
            rooms: Default::default(),
            conns: Default::default(),
        };
        let mut room = Room::new("a".into(), 1, "Host".into());
        let host = room.host.clone();
        let guest = room.ensure_player("Guest".into());
        persist_room(&s, &room).await.unwrap();
        load_rooms(&s).await;
        let ServerMsg::Snapshot { room, .. } = snapshot(&s, "a", &guest, false).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(room.players.len(), 2);
        assert_eq!(room.players[0].score, None);
        assert!(room.game.get("rolls").is_none());
        assert!(
            apply(&s, "a", &guest, false, ClientMsg::Scores { live: true })
                .await
                .is_err()
        );
        apply(&s, "a", &host, false, ClientMsg::Scores { live: true })
            .await
            .unwrap();
        let ServerMsg::Snapshot { room, .. } = snapshot(&s, "a", &guest, false).await.unwrap()
        else {
            panic!()
        };
        assert_eq!(room.players[0].score, Some(4));
    }
}
