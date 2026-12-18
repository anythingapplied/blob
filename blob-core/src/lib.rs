//! The Blob that Ate the City — pure rules engine.
//!
//! No I/O, no networking. The server owns transport and persistence; this crate
//! owns what is legal and what a move does. Every state transition goes through
//! a `&mut GameState` method returning `Result<(), String>`; a rejected action
//! leaves the state exactly as it was.
//!
//! Determinism is load-bearing: a game is reproducible from
//! `(seed, RULES_VERSION, ordered actions)`. All randomness goes through
//! [`GameRng`] (SplitMix64). Bump [`RULES_VERSION`] whenever rules or the RNG
//! change.
//!
//! The shapes and city layout are a digital approximation of the print-and-play
//! game by Joe Hout (Beluga Bliss Games). Die faces pair with fixed polyominoes:
//!   1 = monomino, 2 = domino, 3 = L-tromino, 4 = O-tetromino,
//!   5 = P-pentomino, 6 = 3x2 rectangle hexomino.
//! Shapes may never be mirrored, flipped or rotated.

use serde::{Deserialize, Serialize};

/// Bump whenever rules or the deterministic RNG algorithm change.
pub const RULES_VERSION: u32 = 1;

/// Number of rounds in a game.
pub const ROUNDS: usize = 16;
/// Side length of the player's blob grid.
pub const GRID: usize = 20;
/// City grid dimensions (must fit inside the player's blob grid).
pub const CITY_W: i16 = GRID as i16;
pub const CITY_H: i16 = GRID as i16;

/// Deterministic portable PRNG (SplitMix64).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRng {
    state: u64,
}

impl Default for GameRng {
    fn default() -> Self {
        Self::new(0)
    }
}

impl GameRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform die roll 1..=6.
    pub fn roll_die(&mut self) -> u8 {
        (self.next_u64() % 6) as u8 + 1
    }

    /// Uniform index in `0..len`; `None` when empty.
    pub fn pick(&mut self, len: usize) -> Option<usize> {
        len.checked_sub(1)
            .map(|max| (self.next_u64() % (max as u64 + 1)) as usize)
    }

    /// Fisher-Yates shuffle.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.pick(i + 1).unwrap();
            slice.swap(i, j);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Point {
    pub x: i16,
    pub y: i16,
}

impl Point {
    pub fn new(x: i16, y: i16) -> Self {
        Self { x, y }
    }

    pub fn neighbours(self) -> [Point; 4] {
        [
            Point::new(self.x - 1, self.y),
            Point::new(self.x + 1, self.y),
            Point::new(self.x, self.y - 1),
            Point::new(self.x, self.y + 1),
        ]
    }
}

/// A fixed polyomino. Cells are offsets from an anchor; the only legal
/// orientation is the one stored here (no rotation or mirroring).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    pub die: u8,
    pub cells: Vec<Point>,
}

impl Shape {
    pub fn for_die(die: u8) -> Self {
        let cells = match die {
            1 => vec![Point::new(0, 0)],
            2 => vec![Point::new(0, 0), Point::new(1, 0)],
            3 => vec![Point::new(0, 0), Point::new(0, 1), Point::new(1, 1)],
            4 => vec![
                Point::new(0, 0),
                Point::new(1, 0),
                Point::new(0, 1),
                Point::new(1, 1),
            ],
            5 => vec![
                Point::new(0, 0),
                Point::new(1, 0),
                Point::new(0, 1),
                Point::new(1, 1),
                Point::new(0, 2),
            ],
            6 => vec![
                Point::new(0, 0),
                Point::new(1, 0),
                Point::new(2, 0),
                Point::new(0, 1),
                Point::new(1, 1),
                Point::new(2, 1),
            ],
            _ => panic!("die must be 1..=6"),
        };
        Self { die, cells }
    }

    pub fn size(&self) -> usize {
        self.cells.len()
    }
}

/// A city piece on the shared city grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityPiece {
    pub id: u16,
    pub label: String,
    pub cells: Vec<Point>,
    pub points: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct City {
    pub width: i16,
    pub height: i16,
    pub pieces: Vec<CityPiece>,
}

impl City {
    /// Generate a city arrangement deterministically from a seed.
    pub fn generate(rng: &mut GameRng) -> Self {
        let templates: [Vec<Point>; 8] = [
            Shape::for_die(2).cells,
            Shape::for_die(3).cells,
            Shape::for_die(4).cells,
            Shape::for_die(5).cells,
            Shape::for_die(6).cells,
            vec![
                Point::new(0, 0),
                Point::new(1, 0),
                Point::new(2, 0),
                Point::new(2, 1), // L-tetromino
            ],
            vec![
                Point::new(0, 0),
                Point::new(0, 1),
                Point::new(1, 1),
                Point::new(2, 1), // J-tetromino
            ],
            vec![
                Point::new(0, 0),
                Point::new(1, 0),
                Point::new(0, 1),
                Point::new(1, 1),
                Point::new(2, 1), // P-pentomino variant
            ],
        ];
        let labels = [
            "Cafe",
            "Park",
            "Tower",
            "Plaza",
            "Depot",
            "Market",
            "Bridge",
            "School",
        ];
        let mut pieces = Vec::new();
        let mut occupied: Vec<Point> = Vec::new();
        for (i, template) in templates.iter().enumerate() {
            for _ in 0..300 {
                let ox = rng.pick(CITY_W as usize).unwrap() as i16;
                let oy = rng.pick(CITY_H as usize).unwrap() as i16;
                let cells: Vec<Point> = template
                    .iter()
                    .map(|p| Point::new(p.x + ox, p.y + oy))
                    .collect();
                if cells.iter().any(|p| p.x < 0 || p.y < 0 || p.x >= CITY_W || p.y >= CITY_H) {
                    continue;
                }
                if cells.iter().any(|p| occupied.contains(p)) {
                    continue;
                }
                occupied.extend(cells.iter().copied());
                pieces.push(CityPiece {
                    id: i as u16,
                    label: labels[i].to_string(),
                    cells,
                    points: template.len() as u32 + 1,
                });
                break;
            }
        }
        Self {
            width: CITY_W,
            height: CITY_H,
            pieces,
        }
    }
}

/// A player's growing blob. One shared grid; each cell stores which die placed
/// it. The city is overlaid on this grid: a city piece is devoured when every
/// one of its cells is covered by the player's blob.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blob {
    pub cells: Vec<(Point, u8)>, // (position, die that placed it)
    pub bonus: u32,
}

impl Default for Blob {
    fn default() -> Self {
        Self {
            cells: Vec::new(),
            bonus: 0,
        }
    }
}

impl Blob {
    fn positions(&self) -> impl Iterator<Item = Point> + '_ {
        self.cells.iter().map(|(p, _)| *p)
    }
    fn contains(&self, p: Point) -> bool {
        self.cells.iter().any(|(c, _)| *c == p)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roll {
    pub die_a: u8,
    pub die_b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Rolling,
    Choosing,
    Eating,
    Growing,
    Bonus,
    Done,
}

/// A placement: anchor coordinates on the shared grid, and which die's shape
/// to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub die: u8,
    pub x: i16,
    pub y: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub rules_version: u32,
    pub round: usize,
    pub city: City,
    pub rolls: Vec<Roll>,
    pub phase: Phase,
    pub current_roll: Option<Roll>,
    pub eat_die: Option<u8>,
    pub grow_die: Option<u8>,
    pub blob: Blob,
    pub eaten: Vec<u16>,
    pub rng: GameRng,
    pub finished: bool,
    pub score: u32,
}

impl GameState {
    pub fn new_with_seed(seed: u64) -> Self {
        let mut rng = GameRng::new(seed);
        let rolls = (0..ROUNDS)
            .map(|_| Roll {
                die_a: rng.roll_die(),
                die_b: rng.roll_die(),
            })
            .collect();
        let city = City::generate(&mut rng);
        Self {
            rules_version: RULES_VERSION,
            round: 0,
            city,
            rolls,
            phase: Phase::Rolling,
            current_roll: None,
            eat_die: None,
            grow_die: None,
            blob: Blob::default(),
            eaten: Vec::new(),
            rng,
            finished: false,
            score: 0,
        }
    }

    pub fn new() -> Self {
        Self::new_with_seed(0)
    }

    /// Reveal this round's dice.
    pub fn roll(&mut self) -> Result<(), String> {
        if self.finished {
            return Err("Game is over".into());
        }
        if self.phase != Phase::Rolling {
            return Err("Already rolled this round".into());
        }
        self.current_roll = Some(
            self.rolls
                .get(self.round)
                .copied()
                .ok_or("No more rounds")?,
        );
        self.phase = Phase::Choosing;
        Ok(())
    }

    /// Choose which die eats and which grows.
    pub fn choose_dice(&mut self, eat: u8, grow: u8) -> Result<(), String> {
        if self.phase != Phase::Choosing {
            return Err("Must roll first".into());
        }
        let r = self.current_roll.ok_or("No roll")?;
        if eat != r.die_a && eat != r.die_b {
            return Err("Eat die is not one of the rolled dice".into());
        }
        if grow != r.die_a && grow != r.die_b {
            return Err("Grow die is not one of the rolled dice".into());
        }
        self.eat_die = Some(eat);
        self.grow_die = Some(grow);
        self.phase = Phase::Eating;
        Ok(())
    }

    /// Place the eating shape. The first placement is free; all later ones
    /// must connect orthogonally to the existing blob and not overlap it.
    pub fn place_eat(&mut self, p: Placement) -> Result<(), String> {
        if self.phase != Phase::Eating {
            return Err("Choose dice first".into());
        }
        let die = self.eat_die.ok_or("No eat die")?;
        let cells = self.validate_shape(die, p)?;
        for cell in cells {
            self.blob.cells.push((cell, die));
        }
        self.score_pieces();
        self.eat_die = None;
        self.phase = Phase::Growing;
        Ok(())
    }

    /// Grow the grow shape out of the blob. At least one cell must touch.
    pub fn place_grow(&mut self, p: Placement) -> Result<(), String> {
        if self.phase != Phase::Growing {
            return Err("Place the eating shape first".into());
        }
        let die = self.grow_die.ok_or("No grow die")?;
        let cells = self.validate_shape(die, p)?;
        for cell in cells {
            self.blob.cells.push((cell, die));
        }
        self.score_pieces();
        self.grow_die = None;
        self.phase = Phase::Bonus;
        Ok(())
    }

    /// Optionally place a free 1x1 bonus square adjacent to the blob.
    pub fn place_bonus(&mut self, p: Point) -> Result<(), String> {
        if self.phase != Phase::Bonus {
            return Err("No bonus to place".into());
        }
        if p.x < 0 || p.y < 0 || p.x >= GRID as i16 || p.y >= GRID as i16 {
            return Err("Bonus outside grid".into());
        }
        if self.blob.contains(p) {
            return Err("Bonus overlaps the blob".into());
        }
        if !p.neighbours().iter().any(|n| self.blob.contains(*n)) {
            return Err("Bonus must touch the blob".into());
        }
        self.blob.cells.push((p, 0)); // die 0 marks a bonus square
        self.blob.bonus += 1;
        self.score_pieces();
        self.phase = Phase::Bonus; // stay in bonus phase for more placements
        Ok(())
    }

    /// Finish the round (skipping any further bonus placements).
    pub fn end_round(&mut self) -> Result<(), String> {
        if self.phase != Phase::Bonus {
            return Err("No round in progress".into());
        }
        self.finish_round();
        Ok(())
    }

    fn validate_shape(&self, die: u8, p: Placement) -> Result<Vec<Point>, String> {
        if !(1..=6).contains(&die) {
            return Err("Die must be 1..=6".into());
        }
        let shape = Shape::for_die(die);
        let absolute: Vec<Point> = shape
            .cells
            .iter()
            .map(|c| Point::new(c.x + p.x, c.y + p.y))
            .collect();
        if absolute
            .iter()
            .any(|c| c.x < 0 || c.y < 0 || c.x >= GRID as i16 || c.y >= GRID as i16)
        {
            return Err("Shape outside the grid".into());
        }
        if absolute.iter().any(|c| self.blob.contains(*c)) {
            return Err("Shape overlaps the blob".into());
        }
        if !self.blob.cells.is_empty() {
            let touches = absolute.iter().any(|c| {
                c.neighbours().iter().any(|n| self.blob.contains(*n))
            });
            if !touches {
                return Err("Shape must connect to the blob".into());
            }
        }
        Ok(absolute)
    }

    fn score_pieces(&mut self) {
        for piece in &self.city.pieces {
            if !self.eaten.contains(&piece.id)
                && piece.cells.iter().all(|c| self.blob.contains(*c))
            {
                self.eaten.push(piece.id);
            }
        }
    }

    fn finish_round(&mut self) {
        self.current_roll = None;
        self.eat_die = None;
        self.grow_die = None;
        self.round += 1;
        if self.round >= ROUNDS {
            self.finish();
        } else {
            self.phase = Phase::Rolling;
        }
    }

    fn finish(&mut self) {
        self.phase = Phase::Done;
        self.finished = true;
        let devoured: u32 = self
            .city
            .pieces
            .iter()
            .filter(|p| self.eaten.contains(&p.id))
            .map(|p| p.points)
            .sum();
        self.score = devoured + self.largest_component_size() as u32;
    }

    /// Size of the largest orthogonally-connected component of the blob.
    pub fn largest_component_size(&self) -> usize {
        let all: Vec<Point> = self.blob.positions().collect();
        let mut seen: Vec<Point> = Vec::new();
        let mut best = 0;
        for &seed in all.iter() {
            if seen.contains(&seed) {
                continue;
            }
            let mut stack = vec![seed];
            let mut size = 0;
            while let Some(p) = stack.pop() {
                if seen.contains(&p) {
                    continue;
                }
                seen.push(p);
                size += 1;
                for n in p.neighbours() {
                    if all.contains(&n) && !seen.contains(&n) {
                        stack.push(n);
                    }
                }
            }
            best = best.max(size);
        }
        best
    }

    pub fn devoured_points(&self) -> u32 {
        self.city
            .pieces
            .iter()
            .filter(|p| self.eaten.contains(&p.id))
            .map(|p| p.points)
            .sum()
    }

    pub fn summary(&self) -> String {
        format!(
            "round {}/{} phase {:?} score {} (devoured {}, largest {})",
            self.round,
            ROUNDS,
            self.phase,
            self.score,
            self.devoured_points(),
            self.largest_component_size()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shapes_have_expected_sizes() {
        for die in 1..=6 {
            assert_eq!(Shape::for_die(die).size(), die as usize);
        }
    }

    #[test]
    fn same_seed_same_game() {
        let a = GameState::new_with_seed(42);
        let b = GameState::new_with_seed(42);
        assert_eq!(a.rolls, b.rolls);
        assert_eq!(a.city, b.city);
    }

    #[test]
    fn different_seed_different_rolls() {
        assert_ne!(GameState::new_with_seed(1).rolls, GameState::new_with_seed(2).rolls);
    }

    #[test]
    fn new_game_starts_rolling() {
        let g = GameState::new_with_seed(7);
        assert_eq!(g.phase, Phase::Rolling);
        assert_eq!(g.round, 0);
        assert!(!g.finished);
    }

    #[test]
    fn roll_reveals_dice() {
        let mut g = GameState::new_with_seed(3);
        g.roll().unwrap();
        assert_eq!(g.phase, Phase::Choosing);
        assert!(g.current_roll.is_some());
        assert!(g.roll().is_err());
    }

    #[test]
    fn first_placement_is_free() {
        let mut g = GameState::new_with_seed(5);
        g.roll().unwrap();
        let r = g.current_roll.unwrap();
        g.choose_dice(r.die_a, r.die_b).unwrap();
        g.place_eat(Placement { die: r.die_a, x: 2, y: 2 }).unwrap();
        assert!(!g.blob.cells.is_empty());
    }

    #[test]
    fn second_placement_must_connect() {
        let mut g = GameState::new_with_seed(8);
        g.roll().unwrap();
        let r = g.current_roll.unwrap();
        g.choose_dice(r.die_a, r.die_b).unwrap();
        g.place_eat(Placement { die: r.die_a, x: 2, y: 2 }).unwrap();
        let err = g.place_grow(Placement { die: r.die_b, x: 15, y: 15 }).unwrap_err();
        assert_eq!(err, "Shape must connect to the blob");
        assert_eq!(g.phase, Phase::Growing, "rejected move is atomic");
    }

    #[test]
    fn a_full_round_completes() {
        let mut g = GameState::new_with_seed(9);
        g.roll().unwrap();
        let r = g.current_roll.unwrap();
        g.choose_dice(r.die_a, r.die_b).unwrap();
        g.place_eat(Placement { die: r.die_a, x: 2, y: 2 }).unwrap();
        // Grow immediately to the right of the eat shape. For die > 1 this
        // may overlap, so find a valid adjacent placement by scanning.
        let die = r.die_b;
        let mut placed = false;
        for y in 0..8 {
            for x in 0..8 {
                let mut clone = g.clone();
                if clone.place_grow(Placement { die, x, y }).is_ok() {
                    g.place_grow(Placement { die, x, y }).unwrap();
                    placed = true;
                    break;
                }
            }
            if placed { break; }
        }
        assert!(placed, "some adjacent placement must be valid");
        g.end_round().unwrap();
        assert_eq!(g.round, 1);
        assert_eq!(g.phase, Phase::Rolling);
    }

    #[test]
    fn completes_16_rounds_with_deterministic_autoplay() {
        let mut g = GameState::new_with_seed(11);
        for _ in 0..ROUNDS {
            g.roll().unwrap();
            let r = g.current_roll.unwrap();
            g.choose_dice(r.die_a, r.die_b).unwrap();
            let mut placed = false;
            'outer: for y in 0..(GRID as i16 - 6) {
                for x in 0..(GRID as i16 - 6) {
                    if g.clone().place_eat(Placement { die: r.die_a, x, y }).is_ok() {
                        g.place_eat(Placement { die: r.die_a, x, y }).unwrap();
                        placed = true;
                        break 'outer;
                    }
                }
            }
            assert!(placed, "eat placement should exist");
            'outer2: for y in 0..(GRID as i16 - 6) {
                for x in 0..(GRID as i16 - 6) {
                    if g.clone().place_grow(Placement { die: r.die_b, x, y }).is_ok() {
                        g.place_grow(Placement { die: r.die_b, x, y }).unwrap();
                        break 'outer2;
                    }
                }
            }
            if g.phase == Phase::Bonus {
                g.end_round().unwrap();
            }
        }
        assert!(g.finished);
        assert_eq!(g.phase, Phase::Done);
        assert!(g.score > 0);
    }
}
