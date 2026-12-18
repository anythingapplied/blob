//! HTTP + WebSocket server for The Blob that Ate the City.
//!
//! Rooms hold a shared seed (all players roll the same dice) and per-player
//! game states. Actions arrive over WebSocket and are broadcast as snapshots
//! redacted for each viewer. SQLite persists the whole room as one JSON blob;
//! `#[serde(default)]` on new fields keeps old rooms loadable.

use axum::{
    Json, Router,
    extract::{Path, Query, State, WebSocketUpgrade, ws::{Message, WebSocket}},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use blob_core::{GameState, Placement};
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sqlx::{Row, sqlite::SqlitePoolOptions};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Arc,
};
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Room {
    id: String,
    seed: u64,
    host: String,
    players: Vec<Player>,
    spectators: usize,
    max_players: usize,
}

impl Room {
    fn new(id: String, seed: u64, host_name: String) -> Self {
        let host_token = Uuid::new_v4().to_string();
        let host = Player {
            token: host_token.clone(),
            name: host_name,
            connected: true,
            state: GameState::new_with_seed(seed),
        };
        Self {
            id,
            seed,
            host: host_token,
            players: vec![host],
            spectators: 0,
            max_players: 16,
        }
    }

    fn player(&self, token: &str) -> Option<&Player> {
        self.players.iter().find(|p| p.token == token)
    }

    fn ensure_player(&mut self, name: String) -> String {
        let seed = self.seed;
        if let Some(i) = self.players.iter().position(|p| !p.connected) {
            let p = &mut self.players[i];
            p.connected = true;
            p.name = name;
            p.state = GameState::new_with_seed(seed);
            return p.token.clone();
        }
        let token = Uuid::new_v4().to_string();
        self.players.push(Player {
            token: token.clone(),
            name,
            connected: true,
            state: GameState::new_with_seed(seed),
        });
        token
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum ClientMsg {
    SetName { name: String },
    Roll,
    Choose { eat: u8, grow: u8 },
    PlaceEat { die: u8, x: i16, y: i16 },
    PlaceGrow { die: u8, x: i16, y: i16 },
    PlaceBonus { x: i16, y: i16 },
    EndRound,
    NewGame,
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
    score: u32,
    finished: bool,
    round: usize,
    is_you: bool,
}

#[derive(Debug, Clone, Serialize)]
struct RoomView {
    id: String,
    you: PlayerView,
    players: Vec<PlayerView>,
    seed_fingerprint: String,
    game: GameState,
    spectators: usize,
    is_host: bool,
}

#[derive(Debug, Deserialize)]
struct CreateBody {
    name: Option<String>,
    seed: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct JoinQuery {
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
            Ok(room) => {
                rooms.insert(room.id.clone(), Arc::new(Mutex::new(room)));
            }
            Err(e) => warn!("skipping unparseable room: {e}"),
        }
    }
    info!("loaded {} rooms", rooms.len());
}

async fn persist_room(state: &AppState, room: &Room) {
    let json = match serde_json::to_string(room) {
        Ok(j) => j,
        Err(e) => {
            warn!("failed to serialize room: {e}");
            return;
        }
    };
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
    }
}

async fn create_room(
    State(s): State<AppState>,
    Json(body): Json<CreateBody>,
) -> Json<serde_json::Value> {
    let id = Uuid::new_v4().to_string();
    let seed = body.seed.unwrap_or_else(|| {
        let bytes: [u8; 8] = rand::random();
        u64::from_le_bytes(bytes)
    });
    let name = body.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Blob".into());
    let room = Room::new(id.clone(), seed, name);
    s.rooms.write().await.insert(id.clone(), Arc::new(Mutex::new(room.clone())));
    persist_room(&s, &room).await;
    let token = room.host.clone();
    Json(serde_json::json!({ "id": id, "token": token }))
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
            if p.state.finished {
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
    ws.on_upgrade(move |socket| handle_socket(socket, s, id, q.name))
        .into_response()
}

async fn handle_socket(socket: WebSocket, s: AppState, id: String, name: Option<String>) {
    // Join or spectate.
    let (token, is_spectator) = {
        let rooms = s.rooms.read().await;
        let room = rooms.get(&id).unwrap();
        let mut room = room.lock().await;
        if room.players.iter().filter(|p| p.connected).count() < room.max_players {
            let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Blob".into());
            let token = room.ensure_player(name);
            let room_clone = room.clone();
            drop(room);
            drop(rooms);
            persist_room(&s, &room_clone).await;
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
                    p.connected = false;
                }
            } else {
                room.spectators = room.spectators.saturating_sub(1);
            }
            let snapshot_room = room.clone();
            drop(room);
            drop(rooms);
            persist_room(&s, &snapshot_room).await;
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
    let you_token = if is_spectator {
        ""
    } else {
        token
    };
    let you = room
        .player(you_token)
        .or_else(|| room.players.first())
        .ok_or("No player")?;
    let fingerprint = format!("{:016x}", {
        // A one-way fingerprint of the seed; the seed itself never reaches clients.
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(room.seed.to_le_bytes());
        let bytes = h.finalize();
        u64::from_le_bytes(bytes[..8].try_into().unwrap())
    });
    Ok(ServerMsg::Snapshot {
        you: you_token.to_string(),
        room: RoomView {
            id: room.id.clone(),
            you: PlayerView {
                name: you.name.clone(),
                connected: you.connected,
                score: you.state.score,
                finished: you.state.finished,
                round: you.state.round,
                is_you: true,
            },
            players: room
                .players
                .iter()
                .map(|p| PlayerView {
                    name: p.name.clone(),
                    connected: p.connected,
                    score: p.state.score,
                    finished: p.state.finished,
                    round: p.state.round,
                    is_you: p.token == you_token,
                })
                .collect(),
            seed_fingerprint: fingerprint,
            game: you.state.clone(),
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
    let player = room
        .players
        .iter_mut()
        .find(|p| p.token == token)
        .ok_or("Not a player")?;
    let g = &mut player.state;
    match cmd {
        ClientMsg::SetName { name } => {
            let n = name.trim();
            if n.is_empty() || n.len() > 24 {
                return Err("Name must be 1-24 characters".into());
            }
            player.name = n.to_string();
        }
        ClientMsg::Roll => g.roll()?,
        ClientMsg::Choose { eat, grow } => g.choose_dice(eat, grow)?,
        ClientMsg::PlaceEat { die, x, y } => {
            g.place_eat(Placement { die, x, y })?
        }
        ClientMsg::PlaceGrow { die, x, y } => {
            g.place_grow(Placement { die, x, y })?
        }
        ClientMsg::PlaceBonus { x, y } => {
            g.place_bonus(blob_core::Point::new(x, y))?
        }
        ClientMsg::EndRound => g.end_round()?,
        ClientMsg::NewGame => {
            if room.host != token {
                return Err("Only the host can start a new game".into());
            }
            let seed = {
                let bytes: [u8; 8] = rand::random();
                u64::from_le_bytes(bytes)
            };
            room.seed = seed;
            for p in &mut room.players {
                p.state = GameState::new_with_seed(seed);
            }
        }
        ClientMsg::Ping => {}
    }
    let snapshot_room = room.clone();
    drop(room);
    drop(rooms);
    persist_room(s, &snapshot_room).await;
    Ok(())
}
