import { useEffect, useMemo, useRef, useState } from "react";
import type { GameState, Point, RoomView } from "./types";
import {
  connect,
  createRoom,
  leaderboard,
  type Connection,
  type Send,
} from "./api";
import {
  buildingCovered,
  canGrowDef,
  canPlaceCity,
  defShapeForDie,
  largestDefComponent,
  legendShape,
  normalize,
  translate,
} from "./gameLogic";
import sheet from "../../The_Blob_that_ate_the_city_Final.png";
import "./index.css";

const invite = new URLSearchParams(location.search).get("r");
const colors = [
  "",
  "#d95b42",
  "#9560c0",
  "#2466ac",
  "#bc7400",
  "#21826d",
  "#bd4676",
];
const origin = { x: 0, y: 0 };
function Brand() {
  return (
    <a className="brand" href="/">
      <svg viewBox="30 10 470 380">
        <image href={sheet} width="2329" height="3237" />
      </svg>
      <strong>
        The Blob <small>that ate the city</small>
      </strong>
    </a>
  );
}
function Lobby({ start }: { start: (id: string) => void }) {
  const [name, setName] = useState(localStorage.getItem("blob-name") || "");
  const [live, setLive] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [leaders, setLeaders] = useState<{ name: string; score: number }[]>([]);
  useEffect(() => {
    leaderboard()
      .then(setLeaders)
      .catch(() => {});
  }, []);
  const recent = Object.keys(localStorage)
    .filter((k) => k.startsWith("played-"))
    .sort((a, b) => Number(localStorage[b]) - Number(localStorage[a]))
    .slice(0, 8);
  return (
    <main className="lobby">
      <Brand />
      <div className="panel">
        <h1>{invite ? "Join the table" : "Eat the city."}</h1>
        <p>16 rounds. Two dice. One hungry blob.</p>
        <form
          onSubmit={async (e) => {
            e.preventDefault();
            setBusy(true);
            localStorage.setItem("blob-name", name.trim());
            try {
              if (invite) {
                start(invite);
                return;
              }
              const { id, token } = await createRoom(
                name.trim() || "Blob",
                live,
              );
              localStorage.setItem("seat-" + id, token);
              start(id);
            } catch {
              setError("Could not start a game. Try again.");
              setBusy(false);
            }
          }}
        >
          <label>
            Your name
            <input
              maxLength={24}
              placeholder="Blob"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          {!invite && (
            <label>
              <input
                type="checkbox"
                checked={live}
                onChange={(e) => setLive(e.target.checked)}
              />{" "}
              Show everyone’s scores during play
            </label>
          )}
          <button className="primary" disabled={busy}>
            {invite ? "Join game" : "Start game"} →
          </button>
          {error}
        </form>
        {!invite && <p>Play solo or invite friends after you start.</p>}
        {recent.length > 0 && (
          <details>
            <summary>Recent games</summary>
            {recent.map((k) => (
              <a className="row" key={k} href={"/?r=" + k.slice(7)}>
                {new Date(Number(localStorage[k])).toLocaleString()} ↗
              </a>
            ))}
          </details>
        )}
        {leaders.length > 0 && (
          <details>
            <summary>High scores</summary>
            {leaders.map((l, i) => (
              <div className="row" key={i}>
                {l.name} · {l.score} pts
              </div>
            ))}
          </details>
        )}
      </div>
      <footer>
        Game by Joe Hout · Beluga Bliss Games
        <br />
        Unofficial adaptation · Icons from thenounproject.com
      </footer>
    </main>
  );
}
export default function App() {
  const [id, start] = useState(
    invite && localStorage.getItem("seat-" + invite) ? invite : "",
  );
  const [room, setRoom] = useState<RoomView>();
  const [error, setError] = useState("");
  const ref = useRef<Connection | null>(null);
  useEffect(() => {
    if (!id) return;
    history.replaceState(null, "", "/?r=" + encodeURIComponent(id));
    let closed = false;
    let timer: number | undefined;
    let retries = 0;
    function open() {
      ref.current = connect(
        id,
        localStorage.getItem("blob-name"),
        (r, token) => {
          if (closed) return;
          if (token) {
            localStorage.setItem("seat-" + id, token);
            localStorage.setItem("played-" + id, String(Date.now()));
          }
          retries = 0;
          setRoom(r);
          setError("");
        },
        setError,
        (ok) => {
          if (!ok && !closed && timer === undefined) {
            if (retries >= 5) {
              setError("Room unavailable. Reload to retry.");
              return;
            }
            setError("Reconnecting…");
            timer = window.setTimeout(() => {
              timer = undefined;
              ref.current?.close();
              open();
            }, 1000 * ++retries);
          }
        },
      );
    }
    open();
    return () => {
      closed = true;
      window.clearTimeout(timer);
      ref.current?.close();
    };
  }, [id]);
  if (!id) return <Lobby start={start} />;
  return (
    <main>
      {error && (
        <div role="alert">
          {error} <a href={location.href}>Reload</a>
        </div>
      )}
      {room ? (
        <Table room={room} send={(m) => ref.current?.send(m)} />
      ) : (
        <>
          <Brand />
          <p>Opening game…</p>
        </>
      )}
    </main>
  );
}
function Shape({ cells, color }: { cells: Point[]; color: string }) {
  const w = Math.max(...cells.map((p) => p.x)) + 1,
    h = Math.max(...cells.map((p) => p.y)) + 1;
  return (
    <svg className="shape" viewBox={`0 0 ${Math.max(w, 3)} ${Math.max(h, 3)}`}>
      {cells.map(({ x, y }) => (
        <rect
          key={x + "," + y}
          x={x + Math.max(0, 3 - w) / 2}
          y={y + Math.max(0, 3 - h) / 2}
          width=".95"
          height=".95"
          rx=".14"
          fill={color}
        />
      ))}
    </svg>
  );
}
function Dice({
  base,
  selected,
  send,
}: {
  base: GameState;
  selected?: number;
  send: Send;
}) {
  const roll = base.current_roll;
  if (!roll) return null;
  const { die_a: a, die_b: b } = roll;
  return (
    <div className="choices">
      {[...new Set([a, b])].map((d) => {
        const other = d === a ? b : a;
        return (
          <button
            key={d}
            aria-pressed={selected === d}
            disabled={selected === d}
            onClick={() => send({ t: "choose", place_die: d, grow_die: other })}
          >
            <span>
              City <b style={{ background: colors[d] }}>{d}</b>
              <Shape
                cells={normalize(defShapeForDie(base.defs, d))}
                color={colors[d]}
              />
            </span>
            <i>→</i>
            <span>
              Grow <b style={{ background: colors[other] }}>{other}</b>
              <Shape cells={legendShape(other)} color={colors[other]} />
            </span>
          </button>
        );
      })}
    </div>
  );
}
function Table({ room: r, send }: { room: RoomView; send: Send }) {
  const [watch, setWatch] = useState(-1);
  const [copy, setCopy] = useState("");
  const me = r.players.findIndex((p) => p.is_you);
  const other = r.players[watch] ?? (me < 0 ? r.players[0] : undefined);
  const base = r.base,
    g = other ? { ...base, defs: other.defs, blob: other.blob } : r.game;
  const score = other
    ? other.score
    : g.city.buildings.reduce(
        (n, b) => n + (buildingCovered(g, b.id) ? b.category : 0),
        largestDefComponent(g.defs),
      );
  const selected =
    g.place_die ?? (r.ready ? g.round_log.at(-1)?.place_die : null);
  const grow = g.phase === "growing_defs";
  const done = base.finished;
  const editable = !other && !done;
  const choosing = g.phase === "choosing";
  const title = other
    ? other.name + "’s board"
    : done
      ? "Game complete"
      : r.ready
        ? "Review your turn"
        : choosing
          ? "Choose a pair"
          : grow
            ? "Grow die " + selected
            : g.phase === "placing_bonus"
              ? "Place bonus · " + g.pending_bonus
              : "Place in the city";
  return (
    <>
      <header>
        <Brand />
        <button
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(location.href);
              setCopy("Copied!");
              setTimeout(() => setCopy(""), 2000);
            } catch {
              prompt("Share this link", location.href);
            }
          }}
        >
          {copy || "Invite + "}
        </button>
      </header>
      <nav>
        {r.players.map((p, i) => (
          <button
            key={i}
            aria-pressed={other ? p === other : p.is_you}
            onClick={() => setWatch(p.is_you ? -1 : i)}
          >
            {p.is_you ? "You" : p.name} ·{" "}
            {p.finished ? "✓" : "R" + (p.round + 1)}{" "}
            {p.score !== null && <strong>{p.score} pts</strong>}
          </button>
        ))}
      </nav>
      <div className="layout">
        <section className="panel controls">
          <div className="meta">
            <span>
              Round {Math.min(16, (other?.round ?? base.round) + 1)} / 16
            </span>
            <span>
              {score == null ? "Score hidden" : score + " pts"}
              {editable && r.can_undo ? " · draft" : ""}
            </span>
          </div>
          <h2>{title}</h2>
          {editable ? (
            <>
              <Dice base={base} selected={selected ?? undefined} send={send} />
              <p>
                {choosing
                  ? "Pick the city shape and the piece that will grow it."
                  : r.ready
                    ? "Finalize to lock in your placements."
                    : grow
                      ? "Touch the highlighted group along an edge."
                      : g.blob.length
                        ? "Connect along an edge of your blob."
                        : "Start anywhere. Cover a star for a bonus."}
              </p>
              <div className="actions">
                <button
                  disabled={!r.can_undo}
                  onClick={() => send({ t: "undo" })}
                >
                  ↶ Undo
                </button>
                <button
                  disabled={!r.can_redo}
                  onClick={() => send({ t: "redo" })}
                >
                  ↷ Redo
                </button>
                <button
                  disabled={!r.can_undo}
                  onClick={() => send({ t: "reset" })}
                >
                  Reset
                </button>
              </div>
              {r.ready && (
                <button
                  className="primary"
                  onClick={() => send({ t: "finalize", round: base.round })}
                >
                  Finalize turn {base.round + 1} ✓
                </button>
              )}
            </>
          ) : other ? (
            me >= 0 ? (
              <button className="primary" onClick={() => setWatch(-1)}>
                Back to my turn
              </button>
            ) : (
              <p>Spectating</p>
            )
          ) : (
            <a href="/" className="row">
              Start another game →
            </a>
          )}
        </section>
        {(["city", "growth"] as const).map((kind) => (
          <Board
            key={[kind, watch, g.round, g.phase, selected, g.blob.length].join(
              "-",
            )}
            g={g}
            growth={kind === "growth"}
            active={
              editable && !r.ready && !choosing && grow === (kind === "growth")
            }
            send={send}
          />
        ))}
        <section className="panel info">
          <details>
            <summary>Score guide</summary>
            <p>
              Fully cover an object to score. Each square in your largest
              connected growth group adds one point.
            </p>
            {[5, 7, 9, 11, 13, 15, 18].map((n) => {
              const bs = g.city.buildings.filter((b) => b.category === n);
              return (
                <div className="row" key={n}>
                  {n === 15 ? "L-building / Statue" : bs[0].name} · {n} pts{" "}
                  <strong>
                    {bs.filter((b) => buildingCovered(g, b.id)).length} /{" "}
                    {bs.length}
                  </strong>
                </div>
              );
            })}
            <div className="row">
              Largest group <strong>{largestDefComponent(g.defs)}</strong>
            </div>
          </details>
          <details>
            <summary>How to play</summary>
            <p>
              Everyone gets the same rolls. Place the whole city shape, then
              attach the smaller piece to that die on the growth board. Join
              groups to use the combined shape on future turns. No turning,
              flipping or overlapping.
            </p>
            <p>
              Tap to preview, adjust with arrows and confirm each piece. Pick
              the other pair to restart with swapped dice. A splat earns a free
              square. Impossible steps are skipped.
            </p>
          </details>
          {r.is_host && (
            <label>
              <input
                type="checkbox"
                checked={r.live_scores}
                onChange={(e) => send({ t: "scores", live: e.target.checked })}
              />{" "}
              Show live scores to everyone
            </label>
          )}
          <a href="/">Leave game</a>
        </section>
      </div>
    </>
  );
}
function Board({
  g,
  growth,
  active,
  send,
}: {
  g: GameState;
  growth: boolean;
  active: boolean;
  send: Send;
}) {
  const [pos, set] = useState<Point>();
  const [hover, peek] = useState<Point>();
  const { width: w, height: h } = growth ? g.defs : g.city;
  const bonus = g.phase === "placing_bonus";
  const shape = !active
    ? []
    : growth
      ? legendShape(g.grow_die!)
      : bonus
        ? [origin]
        : normalize(defShapeForDie(g.defs, g.place_die!));
  // A dot marks the first filled square, including for pieces with an empty corner.
  const hints = useMemo(() => {
    if (!active || (!growth && !g.blob.length)) return [];
    const points: Point[] = [];
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const placed = translate(shape, x, y);
        if (
          !(growth
            ? canGrowDef(g, g.place_die!, placed)
            : canPlaceCity(g, placed))
        )
          points.push(placed[0]);
      }
    return points;
  }, [g, active, growth, w, h]);
  const anchor = pos ?? hover;
  const cells = anchor ? translate(shape, anchor.x, anchor.y) : [];
  const invalid =
    anchor &&
    (growth ? canGrowDef(g, g.place_die!, cells) : canPlaceCity(g, cells));
  const target = new Set(
    active && growth
      ? defShapeForDie(g.defs, g.place_die!).map((p) => p.y * w + p.x)
      : [],
  );
  function point(e: React.MouseEvent<SVGSVGElement>) {
    const box = e.currentTarget.getBoundingClientRect();
    return {
      x: Math.floor(((e.clientX - box.left) * w) / box.width) - shape[0].x,
      y: Math.floor(((e.clientY - box.top) * h) / box.height) - shape[0].y,
    };
  }
  function move(x: number, y: number) {
    set({
      x: Math.max(-2, Math.min(w - 1, (pos?.x ?? Math.floor(w / 2)) + x)),
      y: Math.max(-2, Math.min(h - 1, (pos?.y ?? Math.floor(h / 2)) + y)),
    });
  }
  return (
    <section
      className={
        "panel board " +
        (growth ? "growth" : "city") +
        (active ? " active" : "")
      }
    >
      <div className="meta">
        {growth ? "Growth board" : "City"}
        <span>
          {active
            ? pos
              ? "Adjust placement"
              : "Tap to preview"
            : growth
              ? "21 × 14"
              : "24 × 24"}
        </span>
      </div>
      <svg
        className="grid"
        viewBox={`0 0 ${w} ${h}`}
        onPointerMove={(e) => {
          if (active && e.pointerType === "mouse") peek(point(e));
        }}
        onPointerLeave={() => peek(undefined)}
        onClick={(e) => {
          if (active) set(point(e));
        }}
      >
        {growth ? (
          <>
            <defs>
              <pattern
                id="lines"
                width="1"
                height="1"
                patternUnits="userSpaceOnUse"
              >
                <path
                  d="M1 0H0V1"
                  stroke="#acc4bb"
                  fill="none"
                  strokeWidth=".055"
                />
              </pattern>
            </defs>
            <rect width={w} height={h} fill="url(#lines)" />
            {g.defs.cells.map(([p, d], i) => (
              <g
                key={i}
                opacity={active && !target.has(p.y * w + p.x) ? 0.38 : 1}
              >
                <rect
                  {...p}
                  width=".99"
                  height=".99"
                  rx=".12"
                  fill={colors[d]}
                />
                {g.defs.cells.findIndex(([, n]) => n === d) === i && (
                  <text
                    x={p.x + 0.5}
                    y={p.y + 0.78}
                    fontSize=".8"
                    fontWeight="bold"
                    fill="white"
                    textAnchor="middle"
                  >
                    {d}
                  </text>
                )}
              </g>
            ))}
          </>
        ) : (
          <>
            <svg width="24" height="24" viewBox="601 1373 1648 1648">
              <image href={sheet} width="2329" height="3237" opacity=".68" />
            </svg>
            {g.city.splats.map((p, i) => (
              <text
                key={i}
                x={p.x + 0.5}
                y={p.y + 0.86}
                fontSize="1.08"
                textAnchor="middle"
                fill="#c25400"
                stroke="#fff5c2"
                strokeWidth=".06"
              >
                ★
              </text>
            ))}
            {g.blob.map((p, i) => (
              <rect
                key={i}
                {...p}
                width=".99"
                height=".99"
                rx=".14"
                fill="#086c60"
                opacity=".84"
              />
            ))}
          </>
        )}
        {!pos &&
          hints.map(({ x, y }) => (
            <circle
              key={x + "," + y}
              cx={x + 0.5}
              cy={y + 0.5}
              r=".19"
              fill="#076052"
              stroke="white"
              strokeWidth=".06"
            />
          ))}
        {cells.map((p, i) => (
          <rect
            {...p}
            key={i}
            width="1"
            height="1"
            rx=".12"
            fill={invalid ? "#ff655a" : "#bded49"}
            fillOpacity=".8"
            stroke={invalid ? "#aa231f" : "#163d32"}
            strokeWidth=".07"
          />
        ))}
      </svg>
      {active && (
        <>
          <div className="adjust">
            {["←", "↑", "↓", "→"].map((a, i) => (
              <button
                key={a}
                aria-label={"Move " + ["left", "up", "down", "right"][i]}
                onClick={() => move([-1, 0, 0, 1][i], [0, -1, 1, 0][i])}
              >
                {a}
              </button>
            ))}
            <button
              className="primary"
              disabled={!pos || !!invalid}
              onClick={() =>
                send({
                  t: growth ? "grow_def" : bonus ? "place_bonus" : "place_city",
                  ...pos,
                })
              }
            >
              {growth ? "Grow" : "Place"}
            </button>
          </div>
          <small role="status">
            {invalid ||
              (pos
                ? "Tap another spot or use arrows to adjust."
                : hints.length
                  ? "Dots show legal starting squares."
                  : "Tap a square to position your piece.")}
          </small>
        </>
      )}
    </section>
  );
}
