export type Phase =
  | "rolling"
  | "choosing"
  | "placing_city"
  | "growing_defs"
  | "placing_bonus"
  | "done";

export interface Point {
  x: number;
  y: number;
}
export interface Roll {
  die_a: number;
  die_b: number;
}

export interface Building {
  id: number;
  name: string;
  category: number;
  cells: Point[];
}

export interface City {
  width: number;
  height: number;
  buildings: Building[];
  splats: Point[];
}

export interface DefGrid {
  width: number;
  height: number;
  cells: [Point, number][]; // [point, original die owner]
}

export interface RoundRecord {
  round: number;
  roll: Roll;
  place_die: number | null;
  grow_die: number | null;
}

export interface GameState {
  rules_version: number;
  round: number;
  rolls?: Roll[];
  phase: Phase;
  current_roll: Roll | null;
  place_die: number | null;
  grow_die: number | null;
  defs: DefGrid;
  city: City;
  blob: Point[];
  claimed_splats: Point[];
  pending_bonus: number;
  round_log: RoundRecord[];
  finished: boolean;
  score: number;
}

export interface PlayerView {
  name: string;
  connected: boolean;
  score: number | null;
  defs: DefGrid;
  blob: Point[];
  finished: boolean;
  round: number;
  is_you: boolean;
}

export interface RoomView {
  id: string;
  base: GameState;
  ready: boolean;
  can_undo: boolean;
  can_redo: boolean;
  live_scores: boolean;
  players: PlayerView[];
  game: GameState;
  spectators: number;
  is_host: boolean;
}

export type ServerMsg =
  | { t: "snapshot"; room: RoomView; you: string }
  | { t: "error"; message: string }
  | { t: "pong" };

/** Fixed legend shapes used to GROW definitions (no rotation/flip). */
export const LEGEND_SHAPES: Record<number, Point[]> = {
  1: [
    { x: 0, y: 0 },
    { x: 1, y: 0 },
  ],
  2: [
    { x: 0, y: 0 },
    { x: 0, y: 1 },
  ],
  3: [
    { x: 1, y: 0 },
    { x: 0, y: 1 },
    { x: 1, y: 1 },
  ], // missing upper-left
  4: [
    { x: 0, y: 0 },
    { x: 0, y: 1 },
    { x: 1, y: 1 },
  ], // missing upper-right
  5: [
    { x: 0, y: 0 },
    { x: 1, y: 0 },
    { x: 0, y: 1 },
  ], // missing lower-right
  6: [
    { x: 0, y: 0 },
    { x: 1, y: 0 },
    { x: 1, y: 1 },
  ], // missing lower-left
};

export const DIE_COLORS: Record<number, string> = {
  1: "#e74c3c",
  2: "#e67e22",
  3: "#f1c40f",
  4: "#2ecc71",
  5: "#3498db",
  6: "#9b59b6",
};
