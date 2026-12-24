# The Blob that Ate the City (web)

A web version of **The Blob that Ate the City**, a roll-and-write game by Joe Hout / Beluga Bliss Games.

This is an unofficial fan-made digital adaptation for playtesting/convenience. It is not affiliated with or endorsed by Beluga Bliss Games. Please support the original: <https://belugablissgames.itch.io/the-blob-that-ate-the-city>.

## How it works

- **Two play areas** (matching the sheet):
  - **Top: Die Definitions (21x14).** Six dice start with their printed tetromino definitions. Over time you expand these definitions.
  - **Bottom: City (24x24).** You place blob shapes into the city to devour buildings and collect splats.
- **Each round (16 rounds):** roll 2 dice.
  1. Choose one die to **place in the city** using that die's *current definition shape* (the whole connected definition, including growth/merges).
  2. Use the other die to **grow that same definition** in the top grid by adding that die's fixed legend shape (orthogonally adjacent, no overlap, no rotate/flip).
- **Placement (city):** first placement may go anywhere legal; later placements must connect orthogonally to your existing blob. No overlap, no going outside the city, no rotate/mirror. You may place over buildings (that's the point) but not over your own blob.
- **Merging definitions:** if a definition grows until it joins another die's definition, they become one combined shape. Either die then places/grows the whole combined shape.
- **Splats:** placing over a splat gives a bonus 1x1 square, placed immediately (normal placement rules).
- **Scoring:** points for each fully covered building/object (cars 5, trucks 7, churches 9, carts 11, shops 13, L-buildings/statue 15, skyscrapers 18) + the number of squares in the largest merged definition shape in the top grid.
- **Multiplayer:** rooms share the same 16 dice rolls (same seed). Each player plays their own blob. Compare scores at the end.

The city was checked cell by cell against the included sheet. Rules version 3 corrects the starting row of dice 4–6. Previously saved boards retain their original coordinates.

## Playing and saving

Choose a pair to see its placement on the city. Dots indicate legal starting squares. Tap to preview, adjust with the arrows, then place the piece. Switching pairs starts the same roll again. Undo restores the previous draft, including after a switch. Reset returns to the start of the roll. Finalize locks the turn and reveals the next roll.

Select a player to inspect their finalized boards. Live totals default to hidden until everyone finishes. The host can change this during play. Because the boards are visible, players can still work out each other’s scores.

Each new game gets a separate room in SQLite at `$DATA_DIR/blob.db` (default `./data/blob.db`). The `rooms` table stores game state including drafts. Query `SELECT * FROM game_history ORDER BY updated_at DESC` for one row per player per game. Keep this database private because it contains seat tokens. The browser stores the tokens for resuming games and lists the eight most recently visited games. Share the invite link to add a new player. Clearing browser storage loses access to existing seats.

## Stack

- `blob-core/` — pure Rust rules engine (deterministic, no I/O)
- `blob-api/` — Axum + WebSocket + SQLite room server
- `frontend/` — React + Vite + TypeScript

## Dev

```sh
# backend
devenv shell cargo run -p blob-api
# frontend
devenv shell npm --prefix frontend install
devenv shell npm --prefix frontend run dev
```

## Tests

```sh
devenv shell cargo test --workspace
devenv shell npm --prefix frontend test
devenv shell npm --prefix frontend run build
```

## Deploy (Fly.io)

The app is configured for Fly (`fly.toml`) with a persistent SQLite volume.

```sh
fly launch --copy-config --no-deploy
fly volumes create blob_data --size 1 --region iad
fly secrets set RUST_LOG=info
fly deploy
```

Pushing to `main` runs checks and then auto-deploys (requires `FLY_API_TOKEN` repo secret).
