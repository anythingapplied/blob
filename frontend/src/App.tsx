import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { connect, createRoom, leaderboard, type Connection } from './api'
import { largestComponent, shapeCells, validatePlacement } from './gameLogic'
import {
  DIE_COLORS,
  SHAPES,
  type GameState,
  type Point,
  type RoomView,
} from './types'
import './index.css'

const key = (p: Point) => `${p.x},${p.y}`
const GRID = 20

function loadName(): string {
  return localStorage.getItem('blob-name') ?? ''
}
function saveName(n: string) {
  localStorage.setItem('blob-name', n)
}

type Screen = 'home' | 'game'

function App() {
  const [screen, setScreen] = useState<Screen>('home')
  const [name, setName] = useState(loadName)
  const [joinId, setJoinId] = useState('')
  const [room, setRoom] = useState<RoomView | null>(null)
  const [you, setYou] = useState('')
  const [error, setError] = useState('')
  const [connected, setConnected] = useState(false)
  const [board, setBoard] = useState<string | null>(null)
  const [leaders, setLeaders] = useState<{ name: string; score: number }[]>([])
  const conn = useRef<Connection | null>(null)

  const openRoom = useCallback((id: string, playerName: string) => {
    conn.current?.close()
    conn.current = connect(
      id,
      playerName || null,
      (view, token) => {
        setRoom(view)
        setYou(token)
        setError('')
      },
      (msg) => setError(msg),
      setConnected,
    )
    setScreen('game')
    setBoard(null)
  }, [])

  useEffect(() => {
    leaderboard().then(setLeaders).catch(() => {})
  }, [screen === 'home'])

  useEffect(() => () => conn.current?.close(), [])

  useEffect(() => {
    const invite = sessionStorage.getItem('blob-invite')
    if (invite) {
      sessionStorage.removeItem('blob-invite')
      const n = sessionStorage.getItem('blob-invite-name') ?? ''
      sessionStorage.removeItem('blob-invite-name')
      if (n) setName(n)
      openRoom(invite, n)
    }
  }, [openRoom])

  const handleCreate = async () => {
    saveName(name)
    try {
      const { id } = await createRoom(name || 'Blob')
      openRoom(id, name)
    } catch (e) {
      setError(String(e))
    }
  }

  const handleJoin = () => {
    const id = joinId.trim().split('/').pop()?.split('?')[0] ?? ''
    if (!id) return
    saveName(name)
    openRoom(id, name)
  }

  const send = (msg: Record<string, unknown>) => conn.current?.send(msg)

  if (screen === 'home' || !room) {
    return (
      <main className="home">
        <div className="hero">
          <div className="blob-logo">🟣</div>
          <h1>The Blob<br />that Ate the City</h1>
          <p className="tagline">Roll. Draw. Grow. Devour.</p>
        </div>

        <section className="card">
          <label>
            Your name
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Blob"
              maxLength={24}
              onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
            />
          </label>
          <button className="primary" onClick={handleCreate}>New Game</button>
        </section>

        <section className="card">
          <label>
            Join a room
            <input
              value={joinId}
              onChange={(e) => setJoinId(e.target.value)}
              placeholder="Room link or code"
              onKeyDown={(e) => e.key === 'Enter' && handleJoin()}
            />
          </label>
          <button onClick={handleJoin}>Join Game</button>
        </section>

        {leaders.length > 0 && (
          <section className="card">
            <h2>Top Blobs</h2>
            <ol className="leaders">
              {leaders.slice(0, 10).map((l, i) => (
                <li key={i}><span>{l.name}</span><strong>{l.score}</strong></li>
              ))}
            </ol>
          </section>
        )}

        <details className="card rules">
          <summary>How to play</summary>
          <p>Each of 16 rounds, roll two dice. Use one die to draw its fixed shape on your grid, connected to your blob. Use the other die to grow a shape out of your blob. Cover every square of a city piece to devour it. Score devoured pieces plus one point per square in your largest blob area.</p>
          <p>Shapes may never be rotated, flipped or mirrored. The first piece can go anywhere.</p>
        </details>

        {error && <p className="error">{error}</p>}
      </main>
    )
  }

  return (
    <Game
      room={room}
      you={you}
      connected={connected}
      error={error}
      board={board}
      setBoard={setBoard}
      send={send}
      onLeave={() => {
        conn.current?.close()
        conn.current = null
        setRoom(null)
        setScreen('home')
      }}
    />
  )
}

interface GameProps {
  room: RoomView
  you: string
  connected: boolean
  error: string
  board: string | null
  setBoard: (b: string | null) => void
  send: (msg: Record<string, unknown>) => void
  onLeave: () => void
}

function Game({ room, you, connected, error, board, setBoard, send, onLeave }: GameProps) {
  const game = room.game
  const [copied, setCopied] = useState(false)

  const share = () => {
    const url = `${location.origin}/?r=${room.id}`
    navigator.clipboard?.writeText(url).then(() => {
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    }).catch(() => {})
  }

  return (
    <main className="game">
      <header className="topbar">
        <button className="icon" onClick={onLeave} aria-label="Leave">←</button>
        <div className="round-info">
          <strong>Round {Math.min(game.round + 1, 16)}/16</strong>
          <span className={connected ? 'status on' : 'status'}>{connected ? '●' : '○'}</span>
        </div>
        <button className="icon" onClick={share} aria-label="Share">{copied ? '✓' : '↗'}</button>
      </header>

      {error && <div className="banner error">{error}</div>}

      <ScoreStrip room={room} you={you} game={game} />

      <section className="board-section">
        <Board game={game} board={board} setBoard={setBoard} send={send} />
      </section>

      <Controls game={game} board={board} setBoard={setBoard} send={send} isHost={room.is_host} />

      <footer className="players-bar">
        {room.players.map((p, i) => (
          <span key={i} className={p.is_you ? 'pill you' : 'pill'}>
            {p.name} <b>{p.score}</b>{!p.connected && ' ○'}
          </span>
        ))}
        {room.spectators > 0 && <span className="pill">👁 {room.spectators}</span>}
      </footer>
    </main>
  )
}

function ScoreStrip({ room, you, game }: { room: RoomView; you: string; game: GameState }) {
  const me = room.players.find((p) => p.is_you)
  return (
    <div className="scores">
      <div className="score-box">
        <span>Score</span>
        <strong>{me?.score ?? game.score}</strong>
      </div>
      <div className="score-box">
        <span>Devoured</span>
        <strong>{game.eaten.length}/{game.city.pieces.length}</strong>
      </div>
      <div className="score-box">
        <span>Biggest blob</span>
        <strong>{largestComponent(game.blob)}</strong>
      </div>
      {room.is_host && <span className="you-tag" title={you.slice(0, 8)}>host</span>}
    </div>
  )
}

interface BoardProps {
  game: GameState
  board: string | null
  setBoard: (b: string | null) => void
  send: (msg: Record<string, unknown>) => void
}

function Board({ game, board, setBoard, send }: BoardProps) {
  const occupied = useMemo(() => {
    const m = new Map<string, number>()
    for (const [p, die] of game.blob.cells) m.set(key(p), die)
    return m
  }, [game.blob.cells])

  const cityAt = useMemo(() => {
    const m = new Map<string, number>()
    for (const piece of game.city.pieces) {
      for (const c of piece.cells) m.set(key(c), piece.id)
    }
    return m
  }, [game.city.pieces])

  const [hover, setHover] = useState<Point | null>(null)

  const preview = useMemo(() => {
    if (!board) return new Set<string>()
    if (board === 'bonus') return hover ? new Set([key(hover)]) : new Set<string>()
    const die = Number(board.split(':')[0])
    const anchor = hover ?? {
      x: Math.floor(GRID / 2) - Math.floor((SHAPES[die]?.[0]?.x ?? 0)),
      y: Math.floor(GRID / 2) - Math.floor((SHAPES[die]?.[0]?.y ?? 0)),
    }
    return new Set(shapeCells(die, anchor.x, anchor.y).map(key))
  }, [board, hover])

  const handleTap = (x: number, y: number) => {
    if (!board) return
    if (board === 'bonus') {
      send({ t: 'place_bonus', x, y })
      setBoard(null)
      setHover(null)
      return
    }
    const die = Number(board.split(':')[0])
    const err = validatePlacement(game.blob, die, x, y)
    if (err) return // keep the shape selected so the player can try elsewhere
    if (game.phase === 'Eating') {
      send({ t: 'place_eat', die, x, y })
    } else if (game.phase === 'Growing') {
      send({ t: 'place_grow', die, x, y })
    }
    setBoard(null)
    setHover(null)
  }

  return (
    <div className="board-wrap">
      <div className="board" style={{ gridTemplateColumns: `repeat(${GRID}, 1fr)` }}>
        {Array.from({ length: GRID * GRID }, (_, i) => {
          const x = i % GRID
          const y = Math.floor(i / GRID)
          const k = key({ x, y })
          const die = occupied.get(k)
          const piece = cityAt.get(k)
          const isPreview = preview.has(k)
          const eaten = piece !== undefined && game.eaten.includes(piece)
          return (
            <button
              key={k}
              className={[
                'cell',
                die !== undefined ? 'filled' : '',
                piece !== undefined ? (eaten ? 'city eaten' : 'city') : '',
                isPreview ? 'preview' : '',
              ].filter(Boolean).join(' ')}
              style={
                die !== undefined
                  ? { background: DIE_COLORS[die] ?? '#7c3aed' }
                  : isPreview
                    ? { background: '#a78bfa88' }
                    : undefined
              }
              onClick={() => handleTap(x, y)}
              onPointerMove={() => board && setHover({ x, y })}
              aria-label={`cell ${x},${y}`}
            />
          )
        })}
      </div>
    </div>
  )
}

function Controls({ game, board, setBoard, send, isHost }: BoardProps & { isHost: boolean }) {
  if (game.finished) {
    return (
      <section className="controls">
        <div className="finished">
          <h2>Game over!</h2>
          <p>You scored <strong>{game.score}</strong> points.</p>
          {isHost && <button className="primary" onClick={() => send({ t: 'new_game' })}>Play again</button>}
        </div>
      </section>
    )
  }

  if (game.phase === 'Rolling') {
    return (
      <section className="controls">
        <button className="primary big" onClick={() => send({ t: 'roll' })}>🎲 Roll dice</button>
      </section>
    )
  }

  if (game.phase === 'Choosing' && game.current_roll) {
    const { die_a, die_b } = game.current_roll
    return (
      <section className="controls">
        <p className="hint">Which die eats the city?</p>
        <div className="dice-choice">
          <DieFace die={die_a} onClick={() => send({ t: 'choose', eat: die_a, grow: die_b })} label="Eat with this" />
          <DieFace die={die_b} onClick={() => send({ t: 'choose', eat: die_b, grow: die_a })} label="Eat with this" />
        </div>
      </section>
    )
  }

  if (game.phase === 'Eating' || game.phase === 'Growing') {
    const die = game.phase === 'Eating' ? game.eat_die : game.grow_die
    const action = game.phase === 'Eating' ? 'eat' : 'grow'
    return (
      <section className="controls">
        <p className="hint">
          {game.phase === 'Eating' ? 'Place the eating shape' : 'Now grow your blob'} — tap a cell on the grid.
        </p>
        <div className="shape-preview">
          <ShapeIcon die={die ?? 1} />
          <span>{action === 'eat' ? 'Eating' : 'Growing'} with a <strong>{die}</strong></span>
        </div>
        <div className="die-grid">
          {[1, 2, 3, 4, 5, 6].map((d) => (
            <button
              key={d}
              className={board?.startsWith(`${d}`) ? 'die selected' : 'die'}
              onClick={() => setBoard(`${d}`)}
            >
              <ShapeIcon die={d} />
              <span>{d}</span>
            </button>
          ))}
        </div>
        <p className="fine">Pick a shape, then tap the grid to place it. Shapes can't be rotated.</p>
      </section>
    )
  }

  if (game.phase === 'Bonus') {
    return (
      <section className="controls">
        <p className="hint">
          {board === 'bonus'
            ? 'Tap a cell next to your blob for a bonus square.'
            : 'Place a free bonus square, or skip.'}
        </p>
        <div className="bonus-buttons">
          <button
            className={board === 'bonus' ? 'selected' : ''}
            onClick={() => setBoard(board === 'bonus' ? null : 'bonus')}
          >
            +1 bonus square
          </button>
          <button className="primary" onClick={() => { setBoard(null); send({ t: 'end_round' }) }}>
            Next round →
          </button>
        </div>
      </section>
    )
  }

  return null
}

function DieFace({ die, onClick, label }: { die: number; onClick: () => void; label: string }) {
  return (
    <button className="die-big" onClick={onClick}>
      <div className="pips">{Array.from({ length: die }, (_, i) => <span key={i} className="pip" />)}</div>
      <small>{label}</small>
    </button>
  )
}

function ShapeIcon({ die }: { die: number }) {
  const cells = SHAPES[die] ?? []
  const maxX = Math.max(...cells.map((c) => c.x)) + 1
  const maxY = Math.max(...cells.map((c) => c.y)) + 1
  return (
    <div className="shape-icon" style={{ gridTemplateColumns: `repeat(${maxX}, 8px)` }}>
      {Array.from({ length: maxX * maxY }, (_, i) => {
        const x = i % maxX
        const y = Math.floor(i / maxX)
        const on = cells.some((c) => c.x === x && c.y === y)
        return <span key={i} style={{ background: on ? DIE_COLORS[die] : 'transparent' }} />
      })}
    </div>
  )
}

export default App
