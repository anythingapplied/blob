# The Blob that Ate the City

A mobile-first web implementation of Joe Hout's roll-and-write game. Rust rules
engine, Rust API, React client, SQLite persistence, deployed on Fly.io.

Every player in a room rolls the same 16 pairs of dice (from one shared seed),
but places their own shapes and grows their own blob independently. Create a
room, share the link, and play together — or open it solo.

## Layout

| Path | What it is |
|---|---|
| `blob-core/` | Pure rules engine. No I/O, deterministic, reusable from other tools. |
| `blob-api/` | HTTP + WebSocket server and SQLite persistence. |
| `frontend/` | React + Vite + TypeScript client. |

## Running locally

```bash
# Backend (:3000)
cd blob-api && cargo run

# Frontend (:5173, proxies /api to the backend)
cd frontend && npm install && npm run dev
```

Or with devenv:

```bash
devenv shell
devenv shell -- npm --prefix frontend install
```

`DATA_DIR` sets where `blob.db` lives (default `./data`).

## The rules (digital adaptation)

The printed game has sheets of polyominoes keyed to die faces 1–6. This
adaptation uses fixed orientations (never rotated, flipped or mirrored):

- 1 = single square
- 2 = domino
- 3 = L-tromino
- 4 = 2×2 square
- 5 = P-pentomino
- 6 = 3×2 rectangle

Each of 16 rounds: roll two dice, choose which eats and which grows, place the
eating shape connected to your blob, then grow a shape out of it. Cover every
square of a city piece to devour it. Final score = points from devoured pieces
plus one per square in your largest connected blob area. First placement is
free; all later ones must touch the blob.

## Tests

```bash
cargo test
npm --prefix frontend test
npm --prefix frontend run build
```

## Deploying

Live at https://blob-that-ate-the-city.fly.dev/

Pushes to `main` deploy automatically once checks pass. The `FLY_API_TOKEN`
repository secret holds a deploy token scoped to this app
(`fly tokens create deploy -a blob-that-ate-the-city`).

To deploy manually:

```bash
fly deploy --build-arg GIT_COMMIT=$(git rev-parse HEAD)
```

Health check at `/api/health` reports the deployed commit.
