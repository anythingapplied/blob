import type { GameState, Point, DefGrid } from './types'
import { LEGEND_SHAPES } from './types'

const key = (p: Point) => `${p.x},${p.y}`
const neighbors = (p: Point): Point[] => [
  { x: p.x - 1, y: p.y },
  { x: p.x + 1, y: p.y },
  { x: p.x, y: p.y - 1 },
  { x: p.x, y: p.y + 1 },
]

export function normalize(cells: Point[]): Point[] {
  if (cells.length === 0) return []
  const minX = Math.min(...cells.map(c => c.x))
  const minY = Math.min(...cells.map(c => c.y))
  return cells.map(c => ({ x: c.x - minX, y: c.y - minY })).sort((a,b)=>a.y-b.y||a.x-b.x)
}

export function translate(cells: Point[], dx: number, dy: number): Point[] {
  return cells.map(c => ({ x: c.x + dx, y: c.y + dy }))
}

export function defShapeForDie(defs: DefGrid, die: number): Point[] {
  const start = defs.cells.find(([, d]) => d === die)
  if (!start) return []
  const occ = new Set(defs.cells.map(([p]) => key(p)))
  const seen = new Set<string>()
  const q: Point[] = [start[0]]
  seen.add(key(start[0]))
  while (q.length) {
    const cur = q.shift()!
    for (const n of neighbors(cur)) {
      const k = key(n)
      if (occ.has(k) && !seen.has(k)) { seen.add(k); q.push(n) }
    }
  }
  return [...seen].map(k => {
    const [x,y] = k.split(',').map(Number); return {x,y}
  }).sort((a,b)=>a.y-b.y||a.x-b.x)
}

export function largestDefComponent(defs: DefGrid): number {
  const occ = new Set(defs.cells.map(([p]) => key(p)))
  const seen = new Set<string>()
  let best = 0
  for (const [p] of defs.cells) {
    const k0 = key(p)
    if (seen.has(k0)) continue
    let size = 0
    const q: Point[] = [p]
    seen.add(k0)
    while (q.length) {
      const cur = q.shift()!
      size++
      for (const n of neighbors(cur)) {
        const k = key(n)
        if (occ.has(k) && !seen.has(k)) { seen.add(k); q.push(n) }
      }
    }
    if (size > best) best = size
  }
  return best
}

export function cityBlobSet(game: GameState): Set<string> {
  return new Set(game.blob.map(key))
}

export function canPlaceCity(game: GameState, cells: Point[]): string | null {
  if (cells.length === 0) return 'Empty shape'
  const blob = cityBlobSet(game)
  for (const p of cells) {
    if (p.x < 0 || p.y < 0 || p.x >= game.city.width || p.y >= game.city.height) return 'Outside the city'
    if (blob.has(key(p))) return 'Overlaps an existing blob square'
  }
  if (game.blob.length > 0) {
    const touches = cells.some(p => neighbors(p).some(n => blob.has(key(n))))
    if (!touches) return 'Must connect orthogonally to your existing blob'
  }
  return null
}

export function canGrowDef(game: GameState, placeDie: number, cells: Point[]): string | null {
  if (cells.length === 0) return 'Empty shape'
  const occ = new Set(game.defs.cells.map(([p]) => key(p)))
  for (const p of cells) {
    if (p.x < 0 || p.y < 0 || p.x >= game.defs.width || p.y >= game.defs.height) return 'Outside the definitions grid'
    if (occ.has(key(p))) return 'Overlaps an existing definition'
  }
  const target = new Set(defShapeForDie(game.defs, placeDie).map(key))
  if (target.size === 0) return 'Target definition not found'
  const touches = cells.some(p => neighbors(p).some(n => target.has(key(n))))
  if (!touches) return 'Growth must touch the definition orthogonally'
  return null
}

export function legendShape(die: number): Point[] {
  return LEGEND_SHAPES[die] ?? []
}

export function buildingCovered(game: GameState, buildingId: number): boolean {
  const b = game.city.buildings.find(x => x.id === buildingId)
  if (!b) return false
  const blob = cityBlobSet(game)
  return b.cells.every(c => blob.has(key(c)))
}

export function splatCovered(game: GameState, p: Point): boolean {
  return game.claimed_splats.some(s => s.x === p.x && s.y === p.y)
}
