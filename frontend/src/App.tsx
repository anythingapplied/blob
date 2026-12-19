import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { connect, createRoom, leaderboard, type Connection } from './api'
import {
  buildingCovered,
  canGrowDef,
  canPlaceCity,
  defShapeForDie,
  largestDefComponent,
  legendShape,
  normalize,
  translate,
} from './gameLogic'
import { DIE_COLORS, type GameState, type Point, type RoomView } from './types'
import './index.css'

const key = (p: Point) => `${p.x},${p.y}`

function loadName(): string { return localStorage.getItem('blob-name') ?? '' }
function saveName(n: string) { localStorage.setItem('blob-name', n) }

type Screen = 'home' | 'game'

export default function App() {
  const [screen, setScreen] = useState<Screen>('home')
  const [name, setName] = useState(loadName)
  const [joinId, setJoinId] = useState('')
  const [room, setRoom] = useState<RoomView | null>(null)
  const [, setYou] = useState('')
  const [error, setError] = useState('')
  const [connected, setConnected] = useState(false)
  const [leaders, setLeaders] = useState<{ name: string; score: number }[]>([])
  const [hoverCity, setHoverCity] = useState<Point | null>(null)
  const [hoverDef, setHoverDef] = useState<Point | null>(null)
  const conn = useRef<Connection | null>(null)

  const openRoom = useCallback((id: string, playerName: string) => {
    conn.current?.close()
    conn.current = connect(
      id,
      playerName || null,
      (view, token) => { setRoom(view); setYou(token); setError('') },
      (msg) => setError(msg),
      setConnected,
    )
    setScreen('game')
  }, [])

  useEffect(() => { leaderboard().then(setLeaders).catch(() => {}) }, [screen])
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
    try { const { id } = await createRoom(name || 'Blob'); openRoom(id, name) }
    catch (e) { setError(String(e)) }
  }
  const handleJoin = () => {
    const id = joinId.trim()
    if (!id) return
    saveName(name); openRoom(id, name)
  }

  const send = (msg: any) => conn.current?.send(msg)
  const copyLink = () => { if (room) navigator.clipboard.writeText(`${location.origin}/room/${room.id}`) }

  const game = room?.game

  if (screen === 'home') {
    return (
      <div className="app home">
        <header className="hero">
          <h1>The Blob That Ate the City</h1>
          <p className="tag">A roll-and-write by Joe Hout / Beluga Bliss Games. Grow your blob. Devour the city.</p>
        </header>
        <div className="panel">
          <label className="field">Your name
            <input value={name} onChange={e => setName(e.target.value)} placeholder="Blob" maxLength={24} />
          </label>
          <div className="row">
            <button className="primary" onClick={handleCreate}>Create room</button>
          </div>
          <div className="row join">
            <input value={joinId} onChange={e => setJoinId(e.target.value)} placeholder="Room code" />
            <button onClick={handleJoin}>Join</button>
          </div>
          {error && <p className="error">{error}</p>}
        </div>
        {leaders.length > 0 && (
          <div className="panel">
            <h2>Leaderboard</h2>
            <ul className="leaders">
              {leaders.map((l, i) => <li key={i}><span>{l.name}</span><b>{l.score}</b></li>)}
            </ul>
          </div>
        )}
        <footer className="foot">Based on the print-and-play by Joe Hout (Beluga Bliss Games).</footer>
      </div>
    )
  }

  if (!room || !game) {
    return <div className="app"><p className="muted">Connecting…</p>{error && <p className="error">{error}</p>}</div>
  }

  return (
    <GameView
      room={room}
      game={game}
      connected={connected}
      error={error}
      hoverCity={hoverCity}
      hoverDef={hoverDef}
      setHoverCity={setHoverCity}
      setHoverDef={setHoverDef}
      send={send}
      copyLink={copyLink}
      onBack={() => { conn.current?.close(); setScreen('home'); setRoom(null) }}
    />
  )
}

function GameView(props: {
  room: RoomView
  game: GameState
  connected: boolean
  error: string
  hoverCity: Point | null
  hoverDef: Point | null
  setHoverCity: (p: Point | null) => void
  setHoverDef: (p: Point | null) => void
  send: (msg: any) => void
  copyLink: () => void
  onBack: () => void
}) {
  const { room, game, connected, error, hoverCity, hoverDef, setHoverCity, setHoverDef, send, copyLink, onBack } = props

  const placeDie = game.place_die
  const growDie = game.grow_die

  const cityShapeNorm = useMemo(() => {
    if (!placeDie) return []
    return normalize(defShapeForDie(game.defs, placeDie))
  }, [game.defs, placeDie])

  const growShapeNorm = useMemo(() => {
    if (!growDie) return []
    return normalize(legendShape(growDie))
  }, [growDie])

  const cityPreview = useMemo(() => {
    if (game.phase !== 'placing_city' || !hoverCity) return null
    const cells = translate(cityShapeNorm, hoverCity.x, hoverCity.y)
    const err = canPlaceCity(game, cells)
    return { cells, ok: !err, err }
  }, [game, hoverCity, cityShapeNorm])

  const defPreview = useMemo(() => {
    if (game.phase !== 'growing_defs' || !hoverDef || !placeDie) return null
    const cells = translate(growShapeNorm, hoverDef.x, hoverDef.y)
    const err = canGrowDef(game, placeDie, cells)
    return { cells, ok: !err, err }
  }, [game, hoverDef, growShapeNorm, placeDie])

  const bonusPreview = useMemo(() => {
    if (game.phase !== 'placing_bonus' || !hoverCity) return null
    const cells = [hoverCity]
    const err = canPlaceCity(game, cells)
    return { cells, ok: !err, err }
  }, [game, hoverCity])

  const onCityClick = (p: Point) => {
    if (game.phase === 'placing_city') {
      const cells = translate(cityShapeNorm, p.x, p.y)
      if (!canPlaceCity(game, cells)) send({ t: 'place_city', x: p.x, y: p.y })
    } else if (game.phase === 'placing_bonus') {
      const err = canPlaceCity(game, [p])
      if (!err) send({ t: 'place_bonus', x: p.x, y: p.y })
    }
  }
  const onDefClick = (p: Point) => {
    if (game.phase === 'growing_defs' && placeDie) {
      const cells = translate(growShapeNorm, p.x, p.y)
      if (!canGrowDef(game, placeDie, cells)) send({ t: 'grow_def', x: p.x, y: p.y })
    }
  }

  const roll = game.current_roll
  const largest = largestDefComponent(game.defs)

  const status = (() => {
    switch (game.phase) {
      case 'rolling': return `Round ${game.round + 1} of ${game.rolls.length}. Roll the dice.`
      case 'choosing': return `Rolled ${roll?.die_a} and ${roll?.die_b}. Choose which die places in the city and which grows the definition.`
      case 'placing_city': return `Place die ${placeDie}'s definition shape in the city. (Grow die: ${growDie})`
      case 'growing_defs': return `Grow die ${placeDie}'s definition using the legend shape for die ${growDie}.`
      case 'placing_bonus': return `Place a bonus 1x1 square (${game.pending_bonus} left).`
      case 'done': return `Game over! Score: ${game.score}`
    }
  })()

  return (
    <div className="app game">
      <div className="topbar">
        <button className="link" onClick={onBack}>← Lobby</button>
        <div className="roomtag">Room <code>{room.id}</code> <button className="small" onClick={copyLink}>Copy link</button></div>
        <div className="conn" style={{ color: connected ? '#7ee081' : '#f66' }}>{connected ? 'connected' : 'disconnected'}</div>
      </div>

      <div className="layout">
        <div className="board-col">
          <div className="panel">
            <h2>Die Definitions (top) — expand over time</h2>
            <p className="muted small">Each die owns a starting shape. When you grow a definition, add the rolled die's legend shape adjacent to it. Merged definitions become one lumpy shape.</p>
            <DefGridView game={game} hover={hoverDef} preview={defPreview} onHover={setHoverDef} onClick={onDefClick} />
            <div className="legend-row">
              <span className="muted small">Growth legend:</span>
              {[1,2,3,4,5,6].map(d => (
                <span key={d} className="legend-chip" style={{ borderColor: DIE_COLORS[d] }}>
                  <b style={{color:DIE_COLORS[d]}}>{d}</b>
                  <MiniShape cells={legendShape(d)} color={DIE_COLORS[d]} />
                </span>
              ))}
            </div>
          </div>

          <div className="panel">
            <h2>City (bottom) — place your blob here</h2>
            <p className="muted small">Place the chosen die's current definition shape. First placement anywhere legal; later must touch your blob orthogonally. Cover buildings fully to score. Cover splats for a bonus 1x1.</p>
            <CityGridView game={game} hover={hoverCity} preview={cityPreview ?? bonusPreview} onHover={setHoverCity} onClick={onCityClick} />
          </div>
        </div>

        <div className="side-col">
          <div className="panel">
            <h2>Round {Math.min(game.round + 1, 16)} / 16</h2>
            <p className="status">{status}</p>
            {error && <p className="error">{error}</p>}

            {game.phase === 'rolling' && (
              <button className="primary" onClick={() => send({ t: 'roll' })}>Roll dice</button>
            )}

            {game.phase === 'choosing' && roll && (
              <div className="choices">
                <p>Rolled: <Die n={roll.die_a} /> <Die n={roll.die_b} /></p>
                <div className="choice-buttons">
                  <button onClick={() => send({ t: 'choose', place_die: roll.die_a, grow_die: roll.die_b })}>
                    Place {roll.die_a} in city, grow with {roll.die_b}
                  </button>
                  <button onClick={() => send({ t: 'choose', place_die: roll.die_b, grow_die: roll.die_a })}>
                    Place {roll.die_b} in city, grow with {roll.die_a}
                  </button>
                </div>
              </div>
            )}

            {game.phase === 'placing_city' && (
              <div className="choices">
                <p>Placing die <Die n={placeDie ?? 0} /> (shape has {cityShapeNorm.length} squares). Grow with <Die n={growDie ?? 0} />.</p>
                <div className="row">
                  <button onClick={() => send({ t: 'switch_choice' })}>Switch dice</button>
                  <button onClick={() => send({ t: 'skip_city' })}>Skip city placement (if impossible)</button>
                </div>
              </div>
            )}

            {game.phase === 'growing_defs' && (
              <div className="choices">
                <p>Growing definition of die <Die n={placeDie ?? 0} /> using legend <Die n={growDie ?? 0} />.</p>
                <p className="muted small">Click the definitions grid to place the growth shape.</p>
              </div>
            )}

            {game.phase === 'placing_bonus' && (
              <p>Bonus 1x1s remaining: <b>{game.pending_bonus}</b>. Click the city grid.</p>
            )}

            {game.phase === 'done' && (
              <button className="primary" onClick={() => send({ t: 'new_game' })}>New game (host)</button>
            )}
          </div>

          <div className="panel">
            <h2>Score</h2>
            <div className="scoreline"><span>Buildings fully covered</span><b>{game.score - largest}</b></div>
            <div className="scoreline"><span>Largest definition area</span><b>{largest}</b></div>
            <div className="scoreline total"><span>Total</span><b>{game.score}</b></div>
            <div className="muted small" style={{marginTop:8}}>
              Category points: cars 5, trucks 7, churches 9, carts 11, shops 13, L/statue 15, skyscrapers 18. Must cover the whole object.
            </div>
          </div>

          <div className="panel">
            <h2>Round tracker</h2>
            <table className="tracker">
              <thead><tr><th>#</th><th>City</th><th>Grow</th></tr></thead>
              <tbody>
                {Array.from({length:16}, (_,i)=>{
                  const rec = game.round_log.find(r => r.round === i+1)
                  return (
                    <tr key={i} className={rec ? '' : (i===game.round ? 'current':'')}>
                      <td>{i+1}</td>
                      <td style={{color: rec?.place_die ? DIE_COLORS[rec.place_die]: undefined}}>{rec?.place_die ?? ''}</td>
                      <td style={{color: rec?.grow_die ? DIE_COLORS[rec.grow_die]: undefined}}>{rec?.grow_die ?? ''}</td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>

          <div className="panel">
            <h2>Players</h2>
            <ul className="players">
              {room.players.map((p, i) => (
                <li key={i} className={p.is_you ? 'you' : ''}>
                  <span>{p.name}{p.is_you ? ' (you)' : ''}</span>
                  <span className="muted small">r{p.round+1} · {p.score}pts {p.finished?'✓':''}</span>
                </li>
              ))}
            </ul>
            <p className="muted small">Seed fingerprint: <code>{room.seed_fingerprint}</code></p>
          </div>
        </div>
      </div>
    </div>
  )
}

function Die({ n }: { n: number }) {
  return <span className="die" style={{ background: DIE_COLORS[n] ?? '#666' }}>{n || '?'}</span>
}

function MiniShape({ cells, color }: { cells: Point[]; color: string }) {
  const norm = normalize(cells)
  const w = Math.max(0, ...norm.map(c=>c.x)) + 1
  const h = Math.max(0, ...norm.map(c=>c.y)) + 1
  const set = new Set(norm.map(key))
  return (
    <span className="mini-shape" style={{ gridTemplateColumns: `repeat(${w}, 10px)` }}>
      {Array.from({length: h*w}, (_,i)=>{
        const x=i%w, y=Math.floor(i/w)
        return <span key={i} className="mini-cell" style={{ background: set.has(key({x,y}))?color:'transparent' }} />
      })}
    </span>
  )
}

function DefGridView({ game, preview, onHover, onClick }: {
  game: GameState
  hover: Point | null
  preview: { cells: Point[]; ok: boolean; err: string | null } | null
  onHover: (p: Point | null) => void
  onClick: (p: Point) => void
}) {
  const defs = game.defs
  const cellMap = new Map(defs.cells.map(([p,d]) => [key(p), d]))
  const previewSet = new Set((preview?.cells ?? []).map(key))
  const compForPlace = game.place_die ? new Set(defShapeForDie(defs, game.place_die).map(key)) : null

  // region boundaries every 7
  return (
    <div className="grid def-grid" style={{ gridTemplateColumns: `repeat(${defs.width}, 22px)` }}
      onMouseLeave={() => onHover(null)}>
      {Array.from({length: defs.height * defs.width}, (_, i) => {
        const x = i % defs.width
        const y = Math.floor(i / defs.width)
        const k = key({x,y})
        const owner = cellMap.get(k)
        const isPreview = previewSet.has(k)
        const inTarget = compForPlace?.has(k)
        const borderRight = (x % 7 === 6) ? '2px solid #777' : '1px solid #333'
        const borderBottom = (y % 7 === 6) ? '2px solid #777' : '1px solid #333'
        const borderLeft = (x % 7 === 0) ? '2px solid #777' : '1px solid #333'
        const borderTop = (y % 7 === 0) ? '2px solid #777' : '1px solid #333'
        let bg = '#111'
        if (owner) bg = DIE_COLORS[owner] ?? '#888'
        if (isPreview) bg = preview?.ok ? 'rgba(255,255,255,0.7)' : 'rgba(255,80,80,0.7)'
        return (
          <div key={k}
            className={`cell ${inTarget ? 'target-def' : ''}`}
            style={{ background: bg, borderRight, borderBottom, borderLeft, borderTop }}
            onMouseEnter={() => onHover({x,y})}
            onClick={() => onClick({x,y})}
            title={owner ? `Die ${owner}` : `${x},${y}`}
          />
        )
      })}
    </div>
  )
}

const CATEGORY_COLORS: Record<number, string> = {
  5: '#8d6e63',   // cars
  7: '#78909c',   // trucks
  9: '#90a4ae',   // churches
  11: '#a1887f',  // carts
  13: '#b0bec5',  // shops
  15: '#ce93d8',  // L-buildings/statue
  18: '#64b5f6',  // skyscrapers
}

function CityGridView({ game, preview, onHover, onClick }: {
  game: GameState
  hover: Point | null
  preview: { cells: Point[]; ok: boolean; err: string | null } | null
  onHover: (p: Point | null) => void
  onClick: (p: Point) => void
}) {
  const { city, blob } = game
  const blobSet = new Set(blob.map(key))
  const previewSet = new Set((preview?.cells ?? []).map(key))

  const buildingByCell = new Map<string, { id: number; category: number; name: string }>()
  for (const b of city.buildings) {
    for (const c of b.cells) buildingByCell.set(key(c), { id: b.id, category: b.category, name: b.name })
  }
  const splatSet = new Set(city.splats.map(key))
  const claimedSet = new Set(game.claimed_splats.map(key))

  return (
    <div className="grid city-grid" style={{ gridTemplateColumns: `repeat(${city.width}, 22px)` }}
      onMouseLeave={() => onHover(null)}>
      {Array.from({length: city.height * city.width}, (_, i) => {
        const x = i % city.width
        const y = Math.floor(i / city.width)
        const k = key({x,y})
        const b = buildingByCell.get(k)
        const isBlob = blobSet.has(k)
        const isPreview = previewSet.has(k)
        const isSplat = splatSet.has(k)
        const isClaimed = claimedSet.has(k)

        let bg = '#1a2a1a'
        if (b) bg = CATEGORY_COLORS[b.category] ?? '#556'
        if (b && buildingCovered(game, b.id)) bg = '#4caf50'
        if (isBlob) bg = '#76ff03'
        if (isPreview) bg = preview?.ok ? 'rgba(255,255,255,0.75)' : 'rgba(255,80,80,0.75)'

        let content = ''
        if (isSplat && !isClaimed && !isBlob) content = '●'
        if (isSplat && (isClaimed || isBlob)) content = '○'
        if (b && !isBlob && !isPreview) content = ''

        return (
          <div key={k}
            className={`cell ${b ? 'building' : ''} ${isBlob ? 'blob' : ''}`}
            style={{ background: bg }}
            onMouseEnter={() => onHover({x,y})}
            onClick={() => onClick({x,y})}
            title={b ? `${b.name} (${b.category} pts)` + (buildingCovered(game,b.id)?' [COVERED]':'') : isSplat ? 'Splat (bonus 1x1)' : `${x},${y}`}
          >
            {content && <span className="splat">{content}</span>}
          </div>
        )
      })}
    </div>
  )
}
