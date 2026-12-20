# Handoff — The Blob that Ate the City (web)

Status as of commit `79c8a96` (working tree clean, checks + deploy successful).

## 1. Goal and source material

Build a faithful, mobile-first web adaptation of **The Blob that Ate the City** (roll-and-write by Joe Hout / Beluga Bliss Games), hosted on Fly.io, with solo play and multiplayer rooms.

- Repo: <https://github.com/anythingapplied/blob>
- Live app: <https://blob-that-ate-the-city.fly.dev/>
- Health (reports deployed commit): <https://blob-that-ate-the-city.fly.dev/api/health>
- Original source images in this folder: `The_Blob_that_ate_the_city_Final.png`, `the-blob-that-ate-the-city-rules.webp`
- `AGENT.md` contains the original brief and the workflow rule: **commit and push each feature with a concise message**.

Unofficial fan adaptation; README includes the attribution/disclaimer.

## 2. Current state

- `git status` clean; HEAD = `79c8a96 fix: bake editor-saved board layout into the engine`.
- `/api/health` reports `commit: 79c8a96f75106d108b9fffffbebbcdee2c808106`, `status: ok`.
- Auto-deploy verified: push -> `checks` workflow -> `deploy` workflow (~2-4 min).
- Tests all pass: Rust workspace tests, frontend Vitest (11 tests), frontend production build.

## 3. Architecture

Rust workspace + React/Vite client:

- **`blob-core/`** — pure deterministic rules engine, no I/O. A game is reproducible from `(seed, RULES_VERSION, ordered actions)`. SplitMix64 PRNG. `RULES_VERSION = 2` (bump whenever rules or RNG change).
- **`blob-api/`** — Axum HTTP + WebSocket server. Rooms hold one shared seed (everyone rolls the same dice) and one `GameState` per player. Room state persisted as a single JSON blob in SQLite. Snapshots are redacted per viewer. `#[serde(default)]` on `seed`/`rng` keeps older persisted rooms loadable.
- **`frontend/`** — React + Vite + TypeScript. Home screen (create/join room, leaderboard), game screen, authoritative server state via WebSocket; client-side helpers in `gameLogic.ts` are used only for hover previews/validation — the Rust core is authoritative.

### API surface

- `GET /api/health` — status, deployed commit (`GIT_COMMIT`), room count
- `POST /api/rooms` — create room, optional name/seed; returns `{id, token}`
- `GET /api/rooms/{id}` — room info
- `GET /api/rooms/{id}/ws?name=...` — WebSocket
- `GET /api/leaderboard?limit=...` — finished players by score
- WS client messages (`t` tag): `set_name`, `roll`, `choose`, `switch_choice`, `place_city`, `grow_def`, `skip_city`, `place_bonus`, `new_game`, `ping`
- WS server messages: `snapshot`, `error`, `pong`

### Routes / static files

`frontend/dist` is served by the API via `ServeDir` fallback. The Docker image copies only `frontend/dist`, so `tools/board-editor.html` is **never deployed** (it is a local-only markup tool).

## 4. Authoritative rules (as corrected by the user)

Two play areas:
- **Top: die definitions**, 21x14. Six dice start as tetrominoes at fixed coordinates in `starting_definitions()` (`blob-core/src/lib.rs`).
- **Bottom: city**, 24x24. This is where the blob is placed.

Flow, 16 rounds:
1. Roll 2 dice from the shared seed.
2. Choose one die for **city placement** and the other for **growth**. Both dice must be used exactly once; record both in the round log (first box = city die). `switch_choice` swaps them before placing.
3. Place the chosen die's **current definition** — the entire connected component, including merged definitions — into the city:
   - first placement anywhere legal;
   - later placements must touch the existing blob orthogonally;
   - no overlaps, no out-of-bounds, no rotation/flip;
   - buildings do not block placement (covering them is the goal);
   - may not cover your own blob.
4. Grow that same definition in the top grid using the other die's **fixed legend shape** (no rotation/flip), placed orthogonally adjacent, no overlap:
   - 1 = horizontal domino; 2 = vertical domino;
   - 3 = L missing upper-left; 4 = L missing upper-right; 5 = L missing lower-right; 6 = L missing lower-left.
   - If growth joins another die's definition, they merge into one lumpy shape; either die then places/grows the whole thing.
5. Covering a splat grants a **bonus 1x1 square**, placed immediately under normal city-placement rules; one bonus per splat; bonus squares count as blob and can trigger further splats.
6. If city placement is impossible, the player can switch dice or skip to growth only. If growth is impossible after placement, growth is skipped.

**Scoring** (no other bonuses/penalties): fully covered objects — cars/taxis 5, trucks 7, churches 9, carts 11, shops 13, L-buildings/statue 15, skyscrapers 18 — **plus** the number of squares in the largest connected definition component in the top grid.

Important implementation detail: `phase` is `rolling | choosing | placing_city | growing_defs | placing_bonus | done`; `place_city()` normalizes the definition shape to its top-left before applying `x,y`.

## 5. Board layout and the local editor

- `board.json` is the **user-saved authoritative layout**: 24 buildings, 21 splats. No building overlaps, no orthogonal touches, 1-cell margin from every grid edge.
- It is baked into `blob-core/src/lib.rs` in `City::canonical()` as explicit `add_cells(...)` calls plus the splat vector. A regression test in `layout_tests` asserts the counts and invariants (24 buildings, 21 splats, no overlaps/touches/edge contact).
- `tools/board-editor.html` is a standalone, local-only HTML page for marking up positions. It is served locally, not by Fly:
  ```sh
  cd /home/dan/Projects/anythingapplied/blob
  devenv shell python -m http.server 8080 --directory tools --bind 0.0.0.0
  # http://localhost:8080/board-editor.html
  ```
  It persists to browser localStorage, validates conflicts live, and exports JSON / Rust. Its default layout was updated to match `board.json`.
- Changing the layout means editing `board.json` + the baked core constants, then committing/pushing (the editor is not wired into the running app).

## 6. Key files

| Path | Purpose |
| --- | --- |
| `blob-core/src/lib.rs` | Rules engine, legend shapes, starting definitions, canonical city layout, scoring, layout test |
| `blob-api/src/main.rs` | HTTP routes, WebSocket room handling, SQLite persistence, health/leaderboard |
| `blob-api/migrations/20261218000000_create_rooms.sql` | Early migration; currently **unused** — table is created inline in `main.rs` |
| `frontend/src/App.tsx` | Home/lobby/game views, roll/choose/place/grow/bonus UI, round tracker, score panel |
| `frontend/src/types.ts` | Shared client types, phase, legend shapes, die colors |
| `frontend/src/gameLogic.ts` | Client-side mirrors of core validation, component finding, scoring helpers (previews only) |
| `frontend/src/api.ts` | HTTP + WebSocket client |
| `frontend/src/index.css` | Styling; has 400px and 1100px responsive breakpoints, horizontal board scroll |
| `frontend/unit/gameLogic.test.ts` | 11 frontend unit tests |
| `board.json` | Authoritative saved layout |
| `tools/board-editor.html` | Local-only temporary board editor (not deployed) |
| `Dockerfile`, `fly.toml` | Multi-stage build; volume `blob_data` mounted at `/data` |
| `.github/workflows/checks.yml` | Rust test+clippy, frontend build+test |
| `.github/workflows/deploy.yml` | Auto-deploy on successful `checks` for `main`, using `FLY_API_TOKEN` |

## 7. Commands

```sh
# all from repo root
devenv shell cargo test --workspace
devenv shell cargo clippy --workspace --all-targets --locked
devenv shell npm --prefix frontend test
devenv shell npm --prefix frontend run build

# local dev
devenv shell cargo run -p blob-api
devenv shell npm --prefix frontend run dev
```

Fly: app `blob-that-ate-the-city`, region `iad`, volume `blob_data` at `/data`, repo secret `FLY_API_TOKEN`. Deploy with `fly deploy` if needed; otherwise push to `main`.

## 8. Where to find the full history

- Git history: `git log --oneline -20` (see especially `5a95fdb` rules rebuild, `9518ec0` test fixes, `2c71432` conflict-free layout, `79c8a96` saved layout baked in).
- Full uncompressed chat transcript: SQLite DB `~/.local/share/opencode/opencode.db`, table `session_message`, session id `ses_d75cf3e36ffeWLG3r0SwcxsBkQ` (title "Blob city game on fly.io"). There's no `sqlite3` CLI; use Python's `sqlite3` module in read-only URI mode. It contains the original user corrections and two compaction summaries (the second is the checkpoint given to the current agent). Some older message rows were pruned during compaction, so sequence numbers have gaps, but all later user turns are present.
- The original board/rules images are still in this folder and can be viewed directly.

## 9. Known gaps / things to verify or improve

1. **Layout fidelity:** `board.json` came from the user's edits in the local editor and is internally consistent, but it has not been pixel-verified against `The_Blob_that_ate_the_city_Final.png`. If the user reports a mismatch, use the local editor and re-bake.
2. **Starting definition coordinates:** the six tetromino positions in `starting_definitions()` are approximations derived from the sheet description; the user confirmed the *shapes*/legend but never explicitly confirmed exact top-grid coordinates. Verify against the image if fidelity is questioned.
3. **Mobile-first:** requested in `AGENT.md`; CSS has breakpoints at 400px/1100px and horizontally scrollable boards, but no real device testing has been done.
4. **Test coverage:** only one Rust test (layout invariants) plus frontend helper tests. There are no end-to-end rules tests for merging definitions, splat bonus chains, or skip/switch flows — a good next area to harden.
5. **Persisted rooms:** rooms created before a rules/layout change keep their old serialized state. `RULES_VERSION` exists but is currently informational; `new_game` recreates state with the current rules.
6. **Unused migration file** and minor dead-code risk (check clippy after rule edits).
7. **Leaderboard** is in-memory/DB-derived from current rooms only; no historical archive.

## 10. Working agreement with the user

- Keep changes committed and pushed to `main` per feature; confirm CI passes.
- Verify live behavior against `/api/health` (commit hash) — apparent "old version" reports in the past were caused by a failing CI check, not a stale server.
- Keep the board editor strictly local/temporary; never add it to the deployed frontend.
