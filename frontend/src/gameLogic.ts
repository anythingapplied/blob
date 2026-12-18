import type { GameState, Point, Blob } from './types'
import { SHAPES } from './types'

const GRID = 20

const key = (p: Point) => `${p.x},${p.y}`

function neighbours(p: Point): Point[] {
  return [
    { x: p.x - 1, y: p.y },
    { x: p.x + 1, y: p.y },
    { x: p.x, y: p.y - 1 },
    { x: p.x, y: p.y + 1 },
  ]
}

export function shapeCells(die: number, x: number, y: number): Point[] {
  return (SHAPES[die] ?? []).map((c) => ({ x: c.x + x, y: c.y + y }))
}

/** Mirror of the engine's placement validation. Returns an error or null. */
export function validatePlacement(
  blob: Blob,
  die: number,
  x: number,
  y: number,
): string | null {
  const cells = shapeCells(die, x, y)
  if (cells.length === 0) return 'Unknown die'
  if (cells.some((c) => c.x < 0 || c.y < 0 || c.x >= GRID || c.y >= GRID)) {
    return 'Outside the grid'
  }
  const occupied = new Set(blob.cells.map(([p]) => key(p)))
  if (cells.some((c) => occupied.has(key(c)))) return 'Overlaps the blob'
  if (blob.cells.length > 0) {
    const touches = cells.some((c) =>
      neighbours(c).some((n) => occupied.has(key(n))),
    )
    if (!touches) return 'Must touch the blob'
  }
  return null
}

/** True when a city piece would be devoured by this blob. */
export function pieceCovered(game: GameState, pieceId: number): boolean {
  const piece = game.city.pieces.find((p) => p.id === pieceId)
  if (!piece) return false
  const occupied = new Set(game.blob.cells.map(([p]) => key(p)))
  return piece.cells.every((c) => occupied.has(key(c)))
}

/** Largest orthogonally connected component of the blob. */
export function largestComponent(blob: Blob): number {
  const all = blob.cells.map(([p]) => key(p))
  const set = new Set(all)
  const seen = new Set<string>()
  let best = 0
  for (const start of all) {
    if (seen.has(start)) continue
    let size = 0
    const stack = [start]
    while (stack.length) {
      const k = stack.pop()!
      if (seen.has(k)) continue
      seen.add(k)
      size++
      const [x, y] = k.split(',').map(Number)
      for (const n of neighbours({ x, y })) {
        const nk = key(n)
        if (set.has(nk) && !seen.has(nk)) stack.push(nk)
      }
    }
    best = Math.max(best, size)
  }
  return best
}
