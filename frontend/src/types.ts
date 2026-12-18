export type Phase = 'Rolling' | 'Choosing' | 'Eating' | 'Growing' | 'Bonus' | 'Done'

export interface Point { x: number; y: number }
export interface Shape { die: number; cells: Point[] }
export interface Roll { die_a: number; die_b: number }

export interface CityPiece {
  id: number
  label: string
  cells: Point[]
  points: number
}

export interface City {
  width: number
  height: number
  pieces: CityPiece[]
}

export interface Blob {
  cells: [Point, number][]
  bonus: number
}

export interface GameState {
  rules_version: number
  round: number
  city: City
  rolls: Roll[]
  phase: Phase
  current_roll: Roll | null
  eat_die: number | null
  grow_die: number | null
  blob: Blob
  eaten: number[]
  finished: boolean
  score: number
}

export interface PlayerView {
  name: string
  connected: boolean
  score: number
  finished: boolean
  round: number
  is_you: boolean
}

export interface RoomView {
  id: string
  you: PlayerView
  players: PlayerView[]
  seed_fingerprint: string
  game: GameState
  spectators: number
  is_host: boolean
}

export type ServerMsg =
  | { t: 'snapshot'; room: RoomView; you: string }
  | { t: 'error'; message: string }
  | { t: 'pong' }

/** The six fixed polyominoes. No rotation or mirroring is ever allowed. */
export const SHAPES: Record<number, Point[]> = {
  1: [{ x: 0, y: 0 }],
  2: [{ x: 0, y: 0 }, { x: 1, y: 0 }],
  3: [{ x: 0, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }],
  4: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }],
  5: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 0, y: 1 }, { x: 1, y: 1 }, { x: 0, y: 2 }],
  6: [
    { x: 0, y: 0 }, { x: 1, y: 0 }, { x: 2, y: 0 },
    { x: 0, y: 1 }, { x: 1, y: 1 }, { x: 2, y: 1 },
  ],
}

export const DIE_COLORS: Record<number, string> = {
  0: '#fbbf24', // bonus (gold)
  1: '#ef4444',
  2: '#f97316',
  3: '#eab308',
  4: '#22c55e',
  5: '#3b82f6',
  6: '#a855f7',
}
