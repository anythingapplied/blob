//! The Blob that Ate the City — pure rules engine.
//!
//! Deterministic and side-effect free. A game is reproducible from
//! `(seed, RULES_VERSION, ordered actions)`. All randomness goes through
//! [`GameRng`] (SplitMix64). Bump [`RULES_VERSION`] whenever rules or the RNG
//! change.
//!
//! Model (per Joe Hout / Beluga Bliss Games sheet):
//! - Two play areas: a 21x14 *definitions* grid (top) and a 24x24 *city* grid (bottom).
//! - Six die definitions start as tetrominoes in the top grid (one per die 1-6).
//! - Each round (16 total): roll 2 dice. Choose one die to PLACE in the city using
//!   that die's current definition shape (the whole connected definition, which may
//!   have grown/merged). Then use the other die to GROW that same definition in the
//!   top grid by adding that die's fixed legend shape (orthogonally adjacent, no
//!   overlap, no rotate/flip).
//! - If a definition grows until it joins another die's definition, they become one
//!   combined shape: either die places/grows the whole thing.
//! - City placement: first anywhere legal; later must connect orthogonally to your
//!   existing blob. No overlap, no out-of-bounds, no rotate/flip. Buildings block
//!   nothing (you want to cover them). Covering a splat grants a bonus 1x1 placed
//!   immediately (normal placement rules).
//! - Scoring: sum of points for fully-covered buildings (per category) + number of
//!   squares in the largest merged definition shape in the top grid.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};

/// Bump whenever rules or the deterministic RNG algorithm change.
pub const RULES_VERSION: u32 = 3;

pub const ROUNDS: usize = 16;
pub const DEF_W: i16 = 21;
pub const DEF_H: i16 = 14;
pub const CITY_W: i16 = 24;
pub const CITY_H: i16 = 24;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Point {
    pub x: i16,
    pub y: i16,
}

impl Point {
    pub const fn new(x: i16, y: i16) -> Self {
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

fn key(p: Point) -> (i16, i16) {
    (p.x, p.y)
}

fn contains(points: &[(Point, u8)], p: Point) -> bool {
    points.iter().any(|(c, _)| *c == p)
}

fn contains_point(points: &[Point], p: Point) -> bool {
    points.contains(&p)
}

/// Fixed legend shapes used to GROW definitions (no rotation/flip).
/// As clarified by user:
/// 1: 2 horizontal, 2: 2 vertical,
/// 3: L missing upper-left, 4: L missing upper-right,
/// 5: L missing lower-right, 6: L missing lower-left.
pub fn legend_shape(die: u8) -> Vec<Point> {
    match die {
        1 => vec![Point::new(0, 0), Point::new(1, 0)],
        2 => vec![Point::new(0, 0), Point::new(0, 1)],
        3 => vec![Point::new(1, 0), Point::new(0, 1), Point::new(1, 1)], // missing upper-left
        4 => vec![Point::new(0, 0), Point::new(0, 1), Point::new(1, 1)], // missing upper-right
        5 => vec![Point::new(0, 0), Point::new(1, 0), Point::new(0, 1)], // missing lower-right
        6 => vec![Point::new(0, 0), Point::new(1, 0), Point::new(1, 1)], // missing lower-left
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roll {
    pub die_a: u8,
    pub die_b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Rolling,
    Choosing,
    PlacingCity,
    GrowingDefs,
    PlacingBonus,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundRecord {
    pub round: usize,
    pub roll: Roll,
    pub place_die: Option<u8>,
    pub grow_die: Option<u8>,
}
/// Starting die-definition tetrominoes in the 21x14 top grid.
/// Coordinates are 0-based (x=col, y=row), converted from the board description.
pub fn starting_definitions() -> Vec<(Point, u8)> {
    let mut cells = Vec::new();
    // Die 1 (top-left, T-like): Row 3,col 4; Row 4,cols 3,4,5  (1-based)
    for p in [Point::new(3, 2), Point::new(2, 3), Point::new(3, 3), Point::new(4, 3)] {
        cells.push((p, 1));
    }
    // Die 2 (top-middle, staircase): Row 3,cols 10,11; Row 4,cols 11,12
    for p in [Point::new(9, 2), Point::new(10, 2), Point::new(10, 3), Point::new(11, 3)] {
        cells.push((p, 2));
    }
    // Die 3 (top-right, reverse staircase): Row 3,cols 18,19; Row 4,cols 17,18
    for p in [Point::new(17, 2), Point::new(18, 2), Point::new(16, 3), Point::new(17, 3)] {
        cells.push((p, 3));
    }
    // Die 4 (bottom-left, 2x2): Rows 11-12, cols 3-4
    for p in [Point::new(2, 10), Point::new(3, 10), Point::new(2, 11), Point::new(3, 11)] {
        cells.push((p, 4));
    }
    // Die 5 (bottom-middle): Row 11,col 10; Row 12,cols 10,11,12
    for p in [Point::new(9, 10), Point::new(9, 11), Point::new(10, 11), Point::new(11, 11)] {
        cells.push((p, 5));
    }
    // Die 6 (bottom-right, L-like): Row 10,col 19; Row 11,col 19; Row 12,cols 18,19
    for p in [Point::new(18, 9), Point::new(18, 10), Point::new(17, 11), Point::new(18, 11)] {
        cells.push((p, 6));
    }
    cells
}

/// The top definitions grid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefGrid {
    pub width: i16,
    pub height: i16,
    /// (cell, original die owner). Merged definitions are represented by connectivity.
    pub cells: Vec<(Point, u8)>,
}

impl DefGrid {
    pub fn new() -> Self {
        Self { width: DEF_W, height: DEF_H, cells: starting_definitions() }
    }

    pub fn occupied(&self, p: Point) -> bool {
        contains(&self.cells, p)
    }

    /// All cells in the connected component that includes any cell originally owned by `die`.
    /// If the die has merged with others, this returns the whole merged shape.
    pub fn shape_for_die(&self, die: u8) -> Vec<Point> {
        let Some(start) = self.cells.iter().find(|(_, d)| *d == die).map(|(p, _)| *p) else {
            return Vec::new();
        };
        let occ: BTreeSet<(i16, i16)> = self.cells.iter().map(|(p, _)| key(*p)).collect();
        let mut seen: BTreeSet<(i16, i16)> = BTreeSet::new();
        let mut q: VecDeque<Point> = VecDeque::new();
        q.push_back(start);
        seen.insert(key(start));
        while let Some(cur) = q.pop_front() {
            for n in cur.neighbours() {
                let k = key(n);
                if occ.contains(&k) && !seen.contains(&k) {
                    seen.insert(k);
                    q.push_back(n);
                }
            }
        }
        let mut out: Vec<Point> = seen.into_iter().map(|(x, y)| Point::new(x, y)).collect();
        out.sort_by_key(|p| (p.y, p.x));
        out
    }

    /// The set of original die ids present in the same connected component as `die`.
    pub fn component_dice(&self, die: u8) -> Vec<u8> {
        let shape = self.shape_for_die(die);
        let set: BTreeSet<(i16, i16)> = shape.iter().map(|p| key(*p)).collect();
        let mut dice: Vec<u8> = self
            .cells
            .iter()
            .filter(|(p, _)| set.contains(&key(*p)))
            .map(|(_, d)| *d)
            .collect();
        dice.sort();
        dice.dedup();
        dice
    }

    /// Size of the largest connected definition component in the grid.
    pub fn largest_component_size(&self) -> usize {
        let occ: BTreeSet<(i16, i16)> = self.cells.iter().map(|(p, _)| key(*p)).collect();
        let mut seen: BTreeSet<(i16, i16)> = BTreeSet::new();
        let mut best = 0usize;
        for (p, _) in &self.cells {
            let k = key(*p);
            if seen.contains(&k) {
                continue;
            }
            let mut size = 0usize;
            let mut q: VecDeque<Point> = VecDeque::new();
            q.push_back(*p);
            seen.insert(k);
            while let Some(cur) = q.pop_front() {
                size += 1;
                for n in cur.neighbours() {
                    let nk = key(n);
                    if occ.contains(&nk) && !seen.contains(&nk) {
                        seen.insert(nk);
                        q.push_back(n);
                    }
                }
            }
            if size > best {
                best = size;
            }
        }
        best
    }
}

impl Default for DefGrid {
    fn default() -> Self {
        Self::new()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Building {
    pub id: u16,
    pub name: String,
    pub category: u32, // points awarded when fully covered (5,7,9,11,13,15,18)
    pub cells: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct City {
    pub width: i16,
    pub height: i16,
    pub buildings: Vec<Building>,
    pub splats: Vec<Point>,
}

impl City {
    /// Canonical board layout, reconstructed from the game sheet description.
    /// Coordinates are 0-based (x=col-1, y=row-1) from a 24x24 grid.
    pub fn canonical() -> Self {
        let mut buildings: Vec<Building> = Vec::new();
        let mut id: u16 = 0;
        let add_cells = |buildings: &mut Vec<Building>, id: &mut u16, name: &str, category: u32, cells: Vec<Point>| {
            buildings.push(Building { id: *id, name: name.to_string(), category, cells });
            *id += 1;
        };

        add_cells(&mut buildings, &mut id, "Garbage Truck", 7, vec![
            Point::new(1, 1), Point::new(2, 1), Point::new(3, 1), Point::new(1, 2), Point::new(2, 2), Point::new(3, 2),
        ]);
        add_cells(&mut buildings, &mut id, "Garbage Truck", 7, vec![
            Point::new(20, 1), Point::new(21, 1), Point::new(22, 1), Point::new(20, 2), Point::new(21, 2), Point::new(22, 2),
        ]);
        add_cells(&mut buildings, &mut id, "Garbage Truck", 7, vec![
            Point::new(16, 11), Point::new(17, 11), Point::new(18, 11), Point::new(16, 12), Point::new(17, 12), Point::new(18, 12),
        ]);
        add_cells(&mut buildings, &mut id, "Garbage Truck", 7, vec![
            Point::new(5, 20), Point::new(6, 20), Point::new(7, 20), Point::new(5, 21), Point::new(6, 21), Point::new(7, 21),
        ]);
        add_cells(&mut buildings, &mut id, "Shop", 13, vec![
            Point::new(6, 9), Point::new(7, 9), Point::new(8, 9), Point::new(6, 10), Point::new(7, 10), Point::new(8, 10), Point::new(6, 11), Point::new(7, 11), Point::new(8, 11),
        ]);
        add_cells(&mut buildings, &mut id, "Shop", 13, vec![
            Point::new(19, 16), Point::new(20, 16), Point::new(21, 16), Point::new(19, 17), Point::new(20, 17), Point::new(21, 17), Point::new(19, 18), Point::new(20, 18), Point::new(21, 18),
        ]);
        add_cells(&mut buildings, &mut id, "Shop", 13, vec![
            Point::new(10, 20), Point::new(11, 20), Point::new(12, 20), Point::new(10, 21), Point::new(11, 21), Point::new(12, 21), Point::new(10, 22), Point::new(11, 22), Point::new(12, 22),
        ]);
        add_cells(&mut buildings, &mut id, "Skyscraper", 18, vec![
            Point::new(6, 1), Point::new(7, 1), Point::new(6, 2), Point::new(7, 2), Point::new(6, 3), Point::new(7, 3), Point::new(6, 4), Point::new(7, 4), Point::new(6, 5), Point::new(7, 5), Point::new(6, 6), Point::new(7, 6),
        ]);
        add_cells(&mut buildings, &mut id, "Skyscraper", 18, vec![
            Point::new(21, 8), Point::new(22, 8), Point::new(21, 9), Point::new(22, 9), Point::new(21, 10), Point::new(22, 10), Point::new(21, 11), Point::new(22, 11), Point::new(21, 12), Point::new(22, 12), Point::new(21, 13), Point::new(22, 13),
        ]);
        add_cells(&mut buildings, &mut id, "Skyscraper", 18, vec![
            Point::new(1, 17), Point::new(2, 17), Point::new(1, 18), Point::new(2, 18), Point::new(1, 19), Point::new(2, 19), Point::new(1, 20), Point::new(2, 20), Point::new(1, 21), Point::new(2, 21), Point::new(1, 22), Point::new(2, 22),
        ]);
        add_cells(&mut buildings, &mut id, "Skyscraper", 18, vec![
            Point::new(15, 17), Point::new(16, 17), Point::new(15, 18), Point::new(16, 18), Point::new(15, 19), Point::new(16, 19), Point::new(15, 20), Point::new(16, 20), Point::new(15, 21), Point::new(16, 21), Point::new(15, 22), Point::new(16, 22),
        ]);
        add_cells(&mut buildings, &mut id, "Car", 5, vec![
            Point::new(11, 1), Point::new(12, 1), Point::new(10, 2), Point::new(11, 2), Point::new(12, 2),
        ]);
        add_cells(&mut buildings, &mut id, "Car", 5, vec![
            Point::new(3, 4), Point::new(4, 4), Point::new(2, 5), Point::new(3, 5), Point::new(4, 5),
        ]);
        add_cells(&mut buildings, &mut id, "Car", 5, vec![
            Point::new(2, 12), Point::new(3, 12), Point::new(1, 13), Point::new(2, 13), Point::new(3, 13),
        ]);
        add_cells(&mut buildings, &mut id, "Car", 5, vec![
            Point::new(14, 14), Point::new(15, 14), Point::new(13, 15), Point::new(14, 15), Point::new(15, 15),
        ]);
        add_cells(&mut buildings, &mut id, "Church", 9, vec![
            Point::new(16, 1), Point::new(15, 2), Point::new(16, 2), Point::new(17, 2), Point::new(15, 3), Point::new(16, 3), Point::new(17, 3),
        ]);
        add_cells(&mut buildings, &mut id, "Church", 9, vec![
            Point::new(5, 14), Point::new(4, 15), Point::new(5, 15), Point::new(6, 15), Point::new(4, 16), Point::new(5, 16), Point::new(6, 16),
        ]);
        add_cells(&mut buildings, &mut id, "Hot Dog Cart", 11, vec![
            Point::new(11, 5), Point::new(12, 5), Point::new(10, 6), Point::new(11, 6), Point::new(12, 6), Point::new(10, 7), Point::new(11, 7), Point::new(12, 7),
        ]);
        add_cells(&mut buildings, &mut id, "Hot Dog Cart", 11, vec![
            Point::new(20, 4), Point::new(21, 4), Point::new(19, 5), Point::new(20, 5), Point::new(21, 5), Point::new(19, 6), Point::new(20, 6), Point::new(21, 6),
        ]);
        add_cells(&mut buildings, &mut id, "Hot Dog Cart", 11, vec![
            Point::new(21, 20), Point::new(22, 20), Point::new(20, 21), Point::new(21, 21), Point::new(22, 21), Point::new(20, 22), Point::new(21, 22), Point::new(22, 22),
        ]);
        add_cells(&mut buildings, &mut id, "L-Building", 15, vec![
            Point::new(1, 7), Point::new(2, 7), Point::new(1, 8), Point::new(2, 8), Point::new(1, 9), Point::new(2, 9), Point::new(3, 9), Point::new(1, 10), Point::new(2, 10), Point::new(3, 10),
        ]);
        add_cells(&mut buildings, &mut id, "L-Building", 15, vec![
            Point::new(15, 5), Point::new(16, 5), Point::new(15, 6), Point::new(16, 6), Point::new(15, 7), Point::new(16, 7), Point::new(17, 7), Point::new(15, 8), Point::new(16, 8), Point::new(17, 8),
        ]);
        add_cells(&mut buildings, &mut id, "L-Building", 15, vec![
            Point::new(9, 15), Point::new(10, 15), Point::new(9, 16), Point::new(10, 16), Point::new(9, 17), Point::new(10, 17), Point::new(11, 17), Point::new(9, 18), Point::new(10, 18), Point::new(11, 18),
        ]);
        add_cells(&mut buildings, &mut id, "Statue of Liberty", 15, vec![
            Point::new(11, 9), Point::new(11, 10), Point::new(12, 10), Point::new(11, 11), Point::new(12, 11), Point::new(11, 12), Point::new(12, 12), Point::new(11, 13), Point::new(12, 13),
        ]);

        let splats = vec![
            Point::new(4, 0), Point::new(14, 0), Point::new(23, 0), Point::new(0, 4), Point::new(9, 4), Point::new(22, 5), Point::new(4, 7), Point::new(13, 7), Point::new(19, 9), Point::new(8, 13), Point::new(14, 12), Point::new(1, 15), Point::new(18, 15), Point::new(23, 15), Point::new(6, 18), Point::new(18, 20), Point::new(0, 21), Point::new(4, 23), Point::new(14, 23), Point::new(22, 23), Point::new(13, 18),
        ];

        Self { width: CITY_W, height: CITY_H, buildings, splats }
    }

    pub fn in_bounds(&self, p: Point) -> bool {
        p.x >= 0 && p.y >= 0 && p.x < self.width && p.y < self.height
    }
}

impl Default for City {
    fn default() -> Self {
        Self::canonical()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub rules_version: u32,
    pub round: usize, // number of completed rounds
    pub rolls: Vec<Roll>,
    pub phase: Phase,
    pub current_roll: Option<Roll>,
    pub place_die: Option<u8>,
    pub grow_die: Option<u8>,
    pub defs: DefGrid,
    pub city: City,
    pub blob: Vec<Point>, // squares placed in the city
    pub claimed_splats: Vec<Point>,
    pub pending_bonus: u32,
    pub round_log: Vec<RoundRecord>,
    pub finished: bool,
    /// Cached final/ongoing score.
    pub score: u32,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    rng: GameRng,
}

impl GameState {
    pub fn new() -> Self {
        Self::new_with_seed(0)
    }

    pub fn new_with_seed(seed: u64) -> Self {
        let mut rng = GameRng::new(seed);
        let mut rolls = Vec::with_capacity(ROUNDS);
        for _ in 0..ROUNDS {
            rolls.push(Roll { die_a: rng.roll_die(), die_b: rng.roll_die() });
        }
        Self {
            rules_version: RULES_VERSION,
            round: 0,
            rolls,
            phase: Phase::Rolling,
            current_roll: None,
            place_die: None,
            grow_die: None,
            defs: DefGrid::new(),
            city: City::canonical(),
            blob: Vec::new(),
            claimed_splats: Vec::new(),
            pending_bonus: 0,
            round_log: Vec::new(),
            finished: false,
            score: 4,
            seed,
            rng,
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    fn ensure_not_finished(&self) -> Result<(), String> {
        if self.finished || self.phase == Phase::Done {
            return Err("Game is finished".into());
        }
        Ok(())
    }

    fn current_roll(&self) -> Result<Roll, String> {
        self.current_roll.ok_or_else(|| "No active roll".to_string())
    }

    fn normalize_cells(cells: &[Point], ox: i16, oy: i16) -> Vec<Point> {
        let mut out: Vec<Point> = cells.iter().map(|p| Point::new(p.x + ox, p.y + oy)).collect();
        out.sort_by_key(|p| (p.y, p.x));
        out
    }

    fn blob_contains(&self, p: Point) -> bool {
        contains_point(&self.blob, p)
    }

    fn validate_city_placement_shape(&self, cells: &[Point]) -> Result<(), String> {
        if cells.is_empty() {
            return Err("Empty shape".into());
        }
        for p in cells {
            if !self.city.in_bounds(*p) {
                return Err("Outside the city".into());
            }
            if self.blob_contains(*p) {
                return Err("Overlaps an existing blob square".into());
            }
        }
        if !self.blob.is_empty() {
            let touches = cells
                .iter()
                .any(|p| p.neighbours().iter().any(|n| self.blob_contains(*n)));
            if !touches {
                return Err("Must connect orthogonally to your existing blob".into());
            }
        }
        Ok(())
    }

    fn validate_def_placement_shape(&self, cells: &[Point], target_die: u8) -> Result<(), String> {
        if cells.is_empty() {
            return Err("Empty shape".into());
        }
        for p in cells {
            if p.x < 0 || p.y < 0 || p.x >= self.defs.width || p.y >= self.defs.height {
                return Err("Outside the definitions grid".into());
            }
            if self.defs.occupied(*p) {
                return Err("Overlaps an existing definition".into());
            }
        }
        // Must touch the target die's current (possibly merged) definition component.
        let target: BTreeSet<(i16, i16)> = self
            .defs
            .shape_for_die(target_die)
            .into_iter()
            .map(key)
            .collect();
        if target.is_empty() {
            return Err("Target definition not found".into());
        }
        let touches = cells
            .iter()
            .any(|p| p.neighbours().iter().any(|n| target.contains(&key(*n))));
        if !touches {
            return Err("Growth must touch the definition you placed/grow orthogonally".into());
        }
        Ok(())
    }

    fn apply_splats(&mut self, placed: &[Point]) {
        for p in placed {
            if self.city.splats.iter().any(|s| s == p) && !self.claimed_splats.iter().any(|s| s == p) {
                self.claimed_splats.push(*p);
                self.pending_bonus += 1;
            }
        }
    }

    pub fn roll(&mut self) -> Result<Roll, String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::Rolling {
            return Err("Not time to roll".into());
        }
        if self.round >= ROUNDS {
            return Err("No rounds left".into());
        }
        let roll = self.rolls[self.round];
        self.current_roll = Some(roll);
        self.place_die = None;
        self.grow_die = None;
        self.phase = Phase::Choosing;
        Ok(roll)
    }

    /// Choose which die is used for city placement and which for growth.
    pub fn choose(&mut self, place_die: u8, grow_die: u8) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::Choosing {
            return Err("Not time to choose".into());
        }
        let roll = self.current_roll()?;
        let ok = (place_die == roll.die_a && grow_die == roll.die_b)
            || (place_die == roll.die_b && grow_die == roll.die_a);
        if !ok {
            return Err("Must use each rolled die exactly once".into());
        }
        self.place_die = Some(place_die);
        self.grow_die = Some(grow_die);
        // If city placement is impossible for this shape, allow skipping to growth.
        if self.can_place_city(place_die) {
            self.phase = Phase::PlacingCity;
        } else if self.can_grow_def(place_die, grow_die) {
            // Can't place in city; skip straight to growth (user rule).
            self.phase = Phase::GrowingDefs;
        } else if self.can_place_city(grow_die) {
            // Try switched assignment as a fallback.
            self.place_die = Some(grow_die);
            self.grow_die = Some(place_die);
            self.phase = Phase::PlacingCity;
        } else {
            // Nothing possible; record and advance the round.
            self.round_log.push(RoundRecord {
                round: self.round + 1,
                roll,
                place_die: Some(place_die),
                grow_die: Some(grow_die),
            });
            self.advance_round()?;
        }
        Ok(())
    }

    /// Switch the assignment (allowed so player can try the other way).
    pub fn switch_choice(&mut self) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::Choosing && self.phase != Phase::PlacingCity {
            return Err("Can only switch during choice/placement".into());
        }
        let place = self.place_die.ok_or("No choice made")?;
        let grow = self.grow_die.ok_or("No choice made")?;
        // Only allow switching if no city placement has happened this round yet.
        if self.phase == Phase::PlacingCity {
            // They haven't placed yet (placing transitions phase), so switching is fine.
        }
        self.place_die = Some(grow);
        self.grow_die = Some(place);
        if self.can_place_city(grow) {
            self.phase = Phase::PlacingCity;
        } else if self.can_grow_def(grow, place) {
            self.phase = Phase::GrowingDefs;
        } else {
            // switch back impossible too; stay in choosing
            self.place_die = Some(place);
            self.grow_die = Some(grow);
            return Err("Neither assignment has a legal city placement".into());
        }
        Ok(())
    }

    /// The current definition shape (in def-grid coords) for a die.
    pub fn def_shape_for_die(&self, die: u8) -> Vec<Point> {
        self.defs.shape_for_die(die)
    }

    /// Check whether the given die's definition shape can be placed anywhere in the city.
    pub fn can_place_city(&self, die: u8) -> bool {
        let shape = self.defs.shape_for_die(die);
        if shape.is_empty() { return false; }
        // normalize shape to origin
        let min_x = shape.iter().map(|p| p.x).min().unwrap_or(0);
        let min_y = shape.iter().map(|p| p.y).min().unwrap_or(0);
        let norm: Vec<Point> = shape.iter().map(|p| Point::new(p.x - min_x, p.y - min_y)).collect();
        for y in 0..self.city.height {
            for x in 0..self.city.width {
                let placed = Self::normalize_cells(&norm, x, y);
                if self.validate_city_placement_shape(&placed).is_ok() {
                    return true;
                }
            }
        }
        false
    }

    /// Check whether a legend shape for `grow_die` can be added to `place_die`'s definition.
    pub fn can_grow_def(&self, place_die: u8, grow_die: u8) -> bool {
        let legend = legend_shape(grow_die);
        if legend.is_empty() { return false; }
        // Try all positions in def grid
        for y in 0..self.defs.height {
            for x in 0..self.defs.width {
                let placed = Self::normalize_cells(&legend, x, y);
                if self.validate_def_placement_shape(&placed, place_die).is_ok() {
                    return true;
                }
            }
        }
        false
    }
    /// Place the current place_die's definition shape into the city.
    /// `x,y` is the anchor translation applied to the normalized definition shape.
    pub fn place_city(&mut self, x: i16, y: i16) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::PlacingCity {
            return Err("Not time to place in the city".into());
        }
        let place_die = self.place_die.ok_or("No place die chosen")?;
        let shape = self.defs.shape_for_die(place_die);
        if shape.is_empty() {
            return Err("Definition shape not found".into());
        }
        let min_x = shape.iter().map(|p| p.x).min().unwrap_or(0);
        let min_y = shape.iter().map(|p| p.y).min().unwrap_or(0);
        let norm: Vec<Point> = shape.iter().map(|p| Point::new(p.x - min_x, p.y - min_y)).collect();
        let placed = Self::normalize_cells(&norm, x, y);
        self.validate_city_placement_shape(&placed)?;
        // Apply placement
        for p in &placed {
            self.blob.push(*p);
        }
        self.apply_splats(&placed);
        // After city placement, grow the definition.
        let grow_die = self.grow_die.ok_or("No grow die chosen")?;
        if self.can_grow_def(place_die, grow_die) {
            self.phase = Phase::GrowingDefs;
        } else {
            // No legal growth spot; skip growth.
            self.finish_after_growth()?;
        }
        self.score = self.compute_score();
        Ok(())
    }

    /// Grow the placed die's definition in the top grid using the grow die's legend shape.
    /// `x,y` is the anchor translation for the legend shape.
    pub fn grow_def(&mut self, x: i16, y: i16) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::GrowingDefs {
            return Err("Not time to grow definitions".into());
        }
        let place_die = self.place_die.ok_or("No place die chosen")?;
        let grow_die = self.grow_die.ok_or("No grow die chosen")?;
        let legend = legend_shape(grow_die);
        if legend.is_empty() {
            return Err("Unknown grow die".into());
        }
        let placed = Self::normalize_cells(&legend, x, y);
        self.validate_def_placement_shape(&placed, place_die)?;
        // Add to definitions; owner is the place_die (original identity for tracing)
        for p in &placed {
            self.defs.cells.push((*p, place_die));
        }
        self.finish_after_growth()?;
        self.score = self.compute_score();
        Ok(())
    }

    /// Skip city placement and go directly to growth (when placement impossible).
    pub fn skip_city_placement(&mut self) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::PlacingCity {
            return Err("Not in city placement phase".into());
        }
        let place_die = self.place_die.ok_or("No place die chosen")?;
        let grow_die = self.grow_die.ok_or("No grow die chosen")?;
        if self.can_place_city(place_die) {
            return Err("City placement is possible; you must place (or switch)".into());
        }
        if self.can_grow_def(place_die, grow_die) {
            self.phase = Phase::GrowingDefs;
        } else {
            self.finish_after_growth()?;
        }
        Ok(())
    }

    fn finish_after_growth(&mut self) -> Result<(), String> {
        // Record round
        if let Some(roll) = self.current_roll {
            self.round_log.push(RoundRecord {
                round: self.round + 1,
                roll,
                place_die: self.place_die,
                grow_die: self.grow_die,
            });
        }
        if self.pending_bonus > 0 {
            self.phase = Phase::PlacingBonus;
        } else {
            self.advance_round()?;
        }
        Ok(())
    }

    /// Place a bonus 1x1 square in the city.
    pub fn place_bonus(&mut self, x: i16, y: i16) -> Result<(), String> {
        self.ensure_not_finished()?;
        if self.phase != Phase::PlacingBonus {
            return Err("No bonus to place".into());
        }
        if self.pending_bonus == 0 {
            return Err("No bonus to place".into());
        }
        let p = Point::new(x, y);
        self.validate_city_placement_shape(&[p])?;
        self.blob.push(p);
        self.apply_splats(&[p]);
        self.pending_bonus -= 1;
        if self.pending_bonus == 0 {
            self.advance_round()?;
        }
        self.score = self.compute_score();
        Ok(())
    }

    fn advance_round(&mut self) -> Result<(), String> {
        self.round += 1;
        self.current_roll = None;
        self.place_die = None;
        self.grow_die = None;
        if self.round >= ROUNDS {
            self.finished = true;
            self.phase = Phase::Done;
            self.score = self.compute_score();
        } else {
            self.phase = Phase::Rolling;
        }
        Ok(())
    }

    /// Compute score: fully-covered building points + largest definition component size.
    pub fn compute_score(&self) -> u32 {
        let mut total: u32 = 0;
        for b in &self.city.buildings {
            let covered = b.cells.iter().all(|c| self.blob_contains(*c));
            if covered {
                total += b.category;
            }
        }
        total += self.defs.largest_component_size() as u32;
        total
    }

    /// Public helper: is a building fully covered?
    pub fn building_covered(&self, building_id: u16) -> bool {
        let Some(b) = self.city.buildings.iter().find(|b| b.id == building_id) else {
            return false;
        };
        b.cells.iter().all(|c| self.blob_contains(*c))
    }
}

impl Default for GameState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn printed_sheet_matches_playable_boards() {
        let sheet: serde_json::Value = serde_json::from_str(include_str!("../../board.json")).unwrap();
        let city = City::canonical();
        assert_eq!(sheet["splats"], serde_json::json!(city.splats));
        assert_eq!(sheet["buildings"].as_array().unwrap().len(), city.buildings.len());
        for (expected, building) in sheet["buildings"].as_array().unwrap().iter().zip(city.buildings) {
            assert_eq!(expected["cells"], serde_json::json!(building.cells));
            assert_eq!(expected["category"], building.category);
            assert_eq!(expected["name"], building.name);
        }
        // Zero-based rows sampled from the printed 21 by 14 grid.
        let mut rows = [[b'.'; 21]; 14];
        for (p, die) in starting_definitions() {
            rows[p.y as usize][p.x as usize] = b'0' + die;
        }
        let mut expected = [*b"....................."; 14];
        expected[2] = *b"...1.....22......33..";
        expected[3] = *b"..111.....22....33...";
        expected[9] = *b"..................6..";
        expected[10] = *b"..44.....5........6..";
        expected[11] = *b"..44.....555.....66..";
        assert_eq!(rows, expected);
    }

    #[test]
    fn canonical_city_has_no_overlaps_touches_or_edge_contact() {
        let city = City::canonical();
        let mut owned: HashSet<(i16, i16)> = HashSet::new();
        for b in &city.buildings {
            for p in &b.cells {
                // 1-cell margin from edges
                assert!(p.x >= 1 && p.x < city.width - 1 && p.y >= 1 && p.y < city.height - 1,
                    "building {} touches edge at {:?}", b.name, p);
                assert!(owned.insert((p.x, p.y)), "overlap at {:?}", p);
            }
        }
        for (i, a) in city.buildings.iter().enumerate() {
            let aset: HashSet<(i16, i16)> = a.cells.iter().map(|p| (p.x, p.y)).collect();
            for b in city.buildings.iter().skip(i + 1) {
                for p in &b.cells {
                    for n in p.neighbours() {
                        assert!(!aset.contains(&(n.x, n.y)),
                            "{} touches {} at {:?}", a.name, b.name, n);
                    }
                }
            }
        }
        assert_eq!(city.buildings.len(), 24);
        assert_eq!(city.splats.len(), 21);
    }
}
