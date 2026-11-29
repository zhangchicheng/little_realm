//! Deterministic simulation, independent of rendering and input.
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

pub const MAP_SIZE: i32 = 11;
pub const LAST_WAVE: u32 = 8;
// Indexed by the upcoming wave minus one; later attacks leave less recovery time.
const WAVE_PREPARATION_SECONDS: [f32; LAST_WAVE as usize] =
    [60., 55., 50., 45., 40., 35., 30., 25.];
pub const MELEE_REACH: f32 = 0.28;
pub const MELEE_WINDUP: f32 = 0.32;
pub const ARCHER_WINDUP: f32 = 0.40;
pub const ARCHER_MIN_RANGE: f32 = 1.;
const ARCHER_RETREAT_DISTANCE: f32 = 1.35;
pub const ATTACK_DURATION: f32 = 0.80;
const BUILDING_REACH: f32 = 0.65;
const UNIT_SPACING: f32 = 0.36;
const BANK_CLEARANCE: f32 = 0.18;
// Bridges cross along map X; only the central strip is a painted deck.
const BRIDGE_HALF_WIDTH: f32 = 0.26;
pub const CIVILIAN_HP: f32 = 65.;
pub const GUARD_REGEN_RATE: f32 = 1.;
pub const GUARD_REGEN_DELAY: f32 = 5.;
pub type Pos = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell(pub i32, pub i32);
impl Cell {
    pub fn pos(self) -> Pos {
        [self.0 as f32, self.1 as f32]
    }
    pub fn inside(self) -> bool {
        (0..MAP_SIZE).contains(&self.0) && (0..MAP_SIZE).contains(&self.1)
    }
}
pub const KEEP: Cell = Cell(5, 5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Land {
    Meadow,
    Forest,
    Stone,
    Wheat,
    Water,
    Bridge,
}
// Entry points identify the western, southeastern and northeastern approaches;
// there are no fixed paths between them
// and the settlement. Every unit navigates the current terrain to its target.
pub const ENEMY_ENTRIES: [Cell; 3] = [Cell(0, 3), Cell(10, 7), Cell(10, 1)];
pub const THIRD_FRONT_WAVE: u32 = 6;
fn default_wave_entries() -> [usize; ENEMY_ENTRIES.len()] {
    std::array::from_fn(|i| i)
}
/// Winding channels meet below the settlement. The off-map endpoints keep
/// edge tiles connected to the stream beyond the visible map.
const RIVER_MAIN: &[Cell] = &[
    Cell(2, -1),
    Cell(2, 0),
    Cell(2, 1),
    Cell(1, 1),
    Cell(1, 2),
    Cell(1, 3),
    Cell(1, 4),
    Cell(1, 5),
    Cell(1, 6),
    Cell(1, 7),
    Cell(1, 8),
    Cell(2, 8),
    Cell(3, 8),
    Cell(3, 9),
    Cell(4, 9),
    Cell(5, 9),
    Cell(5, 8),
    Cell(6, 8),
    Cell(7, 8),
    Cell(8, 8),
    Cell(9, 8),
    Cell(9, 9),
    Cell(10, 9),
    Cell(11, 9),
];
const RIVER_TRIBUTARY: &[Cell] = &[
    Cell(7, -1),
    Cell(7, 0),
    Cell(7, 1),
    Cell(8, 1),
    Cell(9, 1),
    Cell(9, 2),
    Cell(9, 3),
    Cell(8, 3),
    Cell(8, 4),
    Cell(8, 5),
    Cell(8, 6),
    Cell(8, 7),
    Cell(8, 8),
];
/// Units cross only at bridges; water itself is not walkable/buildable.
pub const BRIDGES: [Cell; 3] = [Cell(1, 3), Cell(8, 7), Cell(9, 2)];
fn river_cell(c: Cell) -> bool {
    RIVER_MAIN.contains(&c) || RIVER_TRIBUTARY.contains(&c)
}
pub fn is_river(c: Cell) -> bool {
    c.inside() && river_cell(c)
}
/// Bits identify connected map directions: +X, -X, +Y, -Y.
pub fn river_connections(c: Cell) -> u8 {
    [
        Cell(c.0 + 1, c.1),
        Cell(c.0 - 1, c.1),
        Cell(c.0, c.1 + 1),
        Cell(c.0, c.1 - 1),
    ]
    .into_iter()
    .enumerate()
    .fold(0, |mask, (i, neighbor)| {
        mask | (u8::from(river_cell(neighbor)) << i)
    })
}
pub fn walkable(c: Cell) -> bool {
    c.inside() && terrain(c) != Land::Water
}
pub fn navigation_path(start: Cell, goal: Cell) -> Vec<Cell> {
    use std::collections::VecDeque;
    if !walkable(start) || !walkable(goal) {
        return Vec::new();
    }
    let index = |c: Cell| (c.1 * MAP_SIZE + c.0) as usize;
    let mut previous = [None; (MAP_SIZE * MAP_SIZE) as usize];
    let mut queue = VecDeque::from([start]);
    previous[index(start)] = Some(start);
    while let Some(c) = queue.pop_front() {
        if c == goal {
            let mut path = vec![goal];
            let mut cursor = goal;
            while cursor != start {
                cursor = previous[index(cursor)].unwrap();
                path.push(cursor);
            }
            path.reverse();
            return path;
        }
        let neighbors = [
            Cell(c.0 + 1, c.1),
            Cell(c.0 - 1, c.1),
            Cell(c.0, c.1 + 1),
            Cell(c.0, c.1 - 1),
        ];
        for next in neighbors {
            if walkable(next) && previous[index(next)].is_none() {
                previous[index(next)] = Some(c);
                queue.push_back(next);
            }
        }
    }
    Vec::new()
}
pub fn walking_target(from: Pos, target: Pos) -> Pos {
    let target = nearest_dry_position(target);
    let start = Cell(from[0].round() as i32, from[1].round() as i32);
    let end = Cell(target[0].round() as i32, target[1].round() as i32);
    if start == end {
        return if clear_segment(from, target) {
            target
        } else {
            start.pos()
        };
    }
    let next = navigation_path(start, end)
        .get(1)
        .map_or(from, |cell| cell.pos());
    navigation_waypoint(from, start, next)
}

fn navigation_waypoint(from: Pos, start: Cell, next: Pos) -> Pos {
    // Off-center formations must turn around river corners via dry ground.
    if clear_segment(from, next) {
        next
    } else {
        let next_cell = Cell(next[0].round() as i32, next[1].round() as i32);
        if terrain(next_cell) == Land::Bridge {
            // Align with the narrow deck at the current bank position. Retreating
            // toward the cell center lets the queue behind push this unit back
            // to the same corner every frame, permanently blocking the bridge.
            let aligned = [from[0], next[1]];
            if clear_segment(from, aligned) {
                return aligned;
            }
        }
        start.pos()
    }
}

pub fn navigable(pos: Pos) -> bool {
    [-BANK_CLEARANCE, 0., BANK_CLEARANCE].into_iter().all(|x| {
        [-BANK_CLEARANCE, 0., BANK_CLEARANCE].into_iter().all(|y| {
            let cell = Cell((pos[0] + x).round() as i32, (pos[1] + y).round() as i32);
            walkable(cell)
                && (terrain(cell) != Land::Bridge
                    || (pos[1] + y - cell.1 as f32).abs() <= BRIDGE_HALF_WIDTH)
        })
    })
}

fn nearest_dry_position(pos: Pos) -> Pos {
    if navigable(pos) {
        return pos;
    }
    let mut closest = KEEP.pos();
    let mut best = f32::INFINITY;
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            if !walkable(Cell(x, y)) {
                continue;
            }
            let radius = 0.5 - BANK_CLEARANCE - 0.005;
            let mut candidate = [
                pos[0].clamp(x as f32 - radius, x as f32 + radius),
                pos[1].clamp(y as f32 - radius, y as f32 + radius),
            ];
            if terrain(Cell(x, y)) == Land::Bridge {
                let deck_radius = BRIDGE_HALF_WIDTH - BANK_CLEARANCE - 0.005;
                candidate[1] = pos[1].clamp(y as f32 - deck_radius, y as f32 + deck_radius);
            }
            let d = distance(pos, candidate);
            if d < best && navigable(candidate) {
                best = d;
                closest = candidate;
            }
        }
    }
    closest
}

fn clear_segment(from: Pos, to: Pos) -> bool {
    // Sampling alone can skip the tiny forbidden corner at a bridge entrance:
    // a long route appears clear but every short movement step is blocked.
    // Sweep the body against both deck shoulders before the general land test.
    for bridge in BRIDGES {
        let [x, y] = bridge.pos();
        let outer = 0.5 + BANK_CLEARANCE;
        let inner = BRIDGE_HALF_WIDTH - BANK_CLEARANCE;
        if segment_intersects_box(from, to, [x - outer, y - outer], [x + outer, y - inner])
            || segment_intersects_box(from, to, [x - outer, y + inner], [x + outer, y + outer])
        {
            return false;
        }
    }
    let steps = (distance(from, to) / 0.035).ceil().max(1.) as usize;
    (1..=steps).all(|i| {
        let t = i as f32 / steps as f32;
        navigable([
            from[0] + (to[0] - from[0]) * t,
            from[1] + (to[1] - from[1]) * t,
        ])
    })
}

/// Intersect the open interior, so touching the edge does not block a safe path.
fn segment_intersects_box(from: Pos, to: Pos, min: Pos, max: Pos) -> bool {
    let mut enter: f32 = 0.;
    let mut exit: f32 = 1.;
    for axis in 0..2 {
        let delta = to[axis] - from[axis];
        if delta.abs() < 0.000001 {
            if from[axis] <= min[axis] || from[axis] >= max[axis] {
                return false;
            }
        } else {
            let a = (min[axis] - from[axis]) / delta;
            let b = (max[axis] - from[axis]) / delta;
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
    }
    enter < exit
}

fn walk_toward(from: Pos, target: Pos, step: f32) -> Pos {
    let from = nearest_dry_position(from);
    let next = walking_target(from, target);
    let candidate = toward(from, next, step);
    if clear_segment(from, candidate) {
        candidate
    } else {
        from
    }
}

/// Local evasive steps only: never route through a closer enemy or jump across
/// water to a distant safe cell. If boxed in, an archer has to hold position.
fn archer_retreat_step(
    from: Pos,
    enemies: &[Enemy],
    buildings: &[Building],
    allies: &[(u64, Pos)],
    id: u64,
    step: f32,
) -> Pos {
    let clearance = |pos| {
        enemies
            .iter()
            .filter(|enemy| enemy.hp > 0.)
            .map(|enemy| distance(pos, enemy.pos))
            .fold(f32::INFINITY, f32::min)
    };
    let mut best = from;
    let mut best_distance = clearance(from);
    for direction in 0..16 {
        let angle = direction as f32 * std::f32::consts::TAU / 16.;
        let next = [from[0] + angle.cos() * step, from[1] + angle.sin() * step];
        let gap = clearance(next);
        if gap <= best_distance + 0.0001 || !clear_segment(from, next) {
            continue;
        }
        if buildings.iter().any(|building| {
            building.hp() > 0.
                && distance(next, building.cell.pos()) < BUILDING_REACH
                && distance(next, building.cell.pos()) < distance(from, building.cell.pos())
        }) || allies.iter().any(|&(other, pos)| {
            other != id
                && distance(next, pos) < UNIT_SPACING
                && distance(next, pos) < distance(from, pos)
        }) {
            continue;
        }
        best = next;
        best_distance = gap;
    }
    best
}

fn formation_positions(anchor: Pos, count: usize) -> Vec<Pos> {
    let mut positions = Vec::with_capacity(count);
    if count == 0 {
        return positions;
    }
    for ring in 0_i32..=MAP_SIZE * 3 {
        for y in -ring..=ring {
            for x in -ring..=ring {
                if x.abs().max(y.abs()) != ring {
                    continue;
                }
                let pos = [anchor[0] + x as f32 * 0.48, anchor[1] + y as f32 * 0.48];
                if navigable(pos) {
                    positions.push(pos);
                    if positions.len() == count {
                        return positions;
                    }
                }
            }
        }
    }
    positions
}

fn path_distance(from: Pos, to: Pos) -> Option<f32> {
    let to = nearest_dry_position(to);
    let path = navigation_path(
        Cell(from[0].round() as i32, from[1].round() as i32),
        Cell(to[0].round() as i32, to[1].round() as i32),
    );
    match path.len() {
        0 => None,
        1 => Some(distance(from, to)),
        len => {
            let waypoint = navigation_waypoint(from, path[0], path[1].pos());
            let first = distance(from, waypoint) + distance(waypoint, path[1].pos());
            Some(first + (len - 2) as f32 + distance(path[len - 1].pos(), to))
        }
    }
}

/// Resolve local crowding gradually. Dry-ground checks keep a shove from
/// pushing a unit through water or off the map, including on narrow bridges.
fn separate_positions(positions: &mut [Pos], dt: f32) {
    for _ in 0..4 {
        for i in 0..positions.len() {
            for j in i + 1..positions.len() {
                let a = positions[i];
                let b = positions[j];
                let d = distance(a, b);
                if d >= UNIT_SPACING - 0.001 {
                    continue;
                }
                let bridge_queue = BRIDGES.iter().any(|bridge| {
                    [a, b].into_iter().all(|pos| {
                        (pos[0] - bridge.0 as f32).abs() < 1.25
                            && (pos[1] - bridge.1 as f32).abs() < 0.5
                    })
                });
                let direction = if bridge_queue {
                    // At a narrow deck, queue along the crossing instead of
                    // pushing sideways into the river or blocking its entrance.
                    [if a[0] + 0.0001 >= b[0] { 1. } else { -1. }, 0.]
                } else if d > 0.0001 {
                    [(a[0] - b[0]) / d, (a[1] - b[1]) / d]
                } else {
                    let angle = ((i * 5 + j * 3) % 8) as f32 * std::f32::consts::FRAC_PI_4;
                    [angle.cos(), angle.sin()]
                };
                let shift = ((UNIT_SPACING - d) * 0.5).min(dt * 0.8);
                for (index, sign) in [(i, 1.), (j, -1.)] {
                    let from = positions[index];
                    let to = [
                        from[0] + direction[0] * shift * sign,
                        from[1] + direction[1] * shift * sign,
                    ];
                    if clear_segment(from, to) {
                        positions[index] = to;
                    }
                }
            }
        }
    }
}

pub fn terrain(c: Cell) -> Land {
    if is_river(c) {
        return if BRIDGES.contains(&c) {
            Land::Bridge
        } else {
            Land::Water
        };
    }
    if [
        Cell(0, 0),
        Cell(2, 0),
        Cell(8, 1),
        Cell(9, 1),
        Cell(10, 2),
        Cell(1, 6),
        Cell(2, 6),
        Cell(1, 7),
        Cell(2, 7),
        Cell(3, 7),
        Cell(4, 1),
        Cell(5, 1),
        Cell(6, 0),
        Cell(8, 9),
        Cell(9, 9),
        Cell(3, 2),
        Cell(4, 3),
        Cell(2, 5),
        Cell(6, 7),
        Cell(10, 6),
    ]
    .contains(&c)
    {
        return Land::Forest;
    }
    if [
        Cell(0, 1),
        Cell(1, 1),
        Cell(0, 2),
        Cell(7, 0),
        Cell(9, 0),
        Cell(10, 0),
        Cell(10, 5),
    ]
    .contains(&c)
    {
        return Land::Stone;
    }
    if [
        Cell(6, 3),
        Cell(6, 2),
        Cell(7, 2),
        Cell(8, 3),
        Cell(3, 6),
        Cell(4, 6),
        Cell(6, 4),
        Cell(9, 6),
    ]
    .contains(&c)
    {
        return Land::Wheat;
    }
    Land::Meadow
}

/// A quarry occupies free ground beside a deposit, including diagonal neighbors.
pub fn quarry_site(c: Cell) -> bool {
    c.inside()
        && matches!(terrain(c), Land::Meadow | Land::Wheat)
        && (-1..=1).any(|x| {
            (-1..=1).any(|y| {
                let neighbor = Cell(c.0 + x, c.1 + y);
                (x != 0 || y != 0) && neighbor.inside() && terrain(neighbor) == Land::Stone
            })
        })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stock {
    pub wood: i32,
    pub food: i32,
    pub stone: i32,
}
impl Stock {
    pub const fn new(wood: i32, food: i32, stone: i32) -> Self {
        Self { wood, food, stone }
    }
    pub fn covers(self, cost: Self) -> bool {
        self.wood >= cost.wood && self.food >= cost.food && self.stone >= cost.stone
    }
    pub fn add(&mut self, n: Self) {
        self.wood += n.wood;
        self.food += n.food;
        self.stone += n.stone;
    }
    pub fn pay(&mut self, n: Self) {
        self.wood -= n.wood;
        self.food -= n.food;
        self.stone -= n.stone;
    }
    pub fn label(self) -> String {
        let mut s = Vec::new();
        if self.wood > 0 {
            s.push(format!("Wood {}", self.wood));
        }
        if self.food > 0 {
            s.push(format!("Food {}", self.food));
        }
        if self.stone > 0 {
            s.push(format!("Stone {}", self.stone));
        }
        s.join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingKind {
    Keep,
    Lumber,
    Farm,
    Quarry,
    House,
    Tower,
    Depot,
}
impl BuildingKind {
    pub const BUILDABLE: [Self; 6] = [
        Self::Lumber,
        Self::Farm,
        Self::Quarry,
        Self::House,
        Self::Tower,
        Self::Depot,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Keep => "Town Center",
            Self::Lumber => "Lumber Camp",
            Self::Farm => "Windmill",
            Self::Quarry => "Quarry",
            Self::House => "House",
            Self::Tower => "Watchtower",
            Self::Depot => "Small Castle",
        }
    }
    pub fn cost(self) -> Stock {
        match self {
            Self::Keep => Stock::default(),
            Self::Lumber => Stock::new(45, 0, 0),
            Self::Farm => Stock::new(60, 0, 0),
            Self::Quarry => Stock::new(60, 0, 0),
            Self::House => Stock::new(55, 0, 15),
            Self::Tower => Stock::new(65, 0, 45),
            Self::Depot => Stock::new(65, 0, 35),
        }
    }
    pub fn workers(self) -> u32 {
        match self {
            Self::Lumber | Self::Farm | Self::Quarry => 1,
            _ => 0,
        }
    }
    pub fn image(self, _level: u32) -> &'static str {
        match self {
            Self::Keep => "Environment/Buildings/Castle Big/env_buildings_castle_big.png",
            Self::Depot => "Environment/Buildings/Castle Small/env_buildings_castle_small.png",
            Self::Lumber => "Environment/Buildings/House Small/env_buildings_house_small.png",
            Self::Farm => "Environment/Buildings/Mill/env_buildings_mill.png",
            Self::Quarry => "Environment/Buildings/Village/env_buildings_village.png",
            Self::House => "Environment/Buildings/House Big/env_buildings_house_big.png",
            Self::Tower => "Environment/Buildings/Tower/env_buildings_tower.png",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub id: u64,
    pub cell: Cell,
    pub kind: BuildingKind,
    pub level: u32,
    pub construction: f32,
    pub cooldown: f32,
    /// Accumulated damage defaults to zero for saves made before tower combat.
    #[serde(default)]
    pub damage: f32,
}
impl Building {
    pub fn range(&self) -> f32 {
        let base = if self.kind == BuildingKind::Keep {
            3.
        } else {
            2.55
        };
        base + (self.level - 1) as f32 * 0.4
    }
    pub fn max_hp(&self) -> f32 {
        let base = match self.kind {
            BuildingKind::Keep => return 700. + (self.level - 1) as f32 * 250.,
            BuildingKind::Tower => 300.,
            BuildingKind::Depot => 400.,
            BuildingKind::Quarry => 260.,
            BuildingKind::House | BuildingKind::Farm => 220.,
            BuildingKind::Lumber => 180.,
        };
        base + (self.level - 1) as f32 * 125.
    }
    pub fn hp(&self) -> f32 {
        (self.max_hp() - self.damage).max(0.)
    }
    fn production(&self, age: u32) -> Stock {
        let k = (self.level + age - 1) as i32;
        match self.kind {
            BuildingKind::Lumber => Stock::new(12 * k, 0, 0),
            BuildingKind::Farm => Stock::new(0, 10 * k, 0),
            BuildingKind::Quarry => Stock::new(0, 0, 8 * k),
            _ => Stock::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Planning,
    Battle,
    Won,
    Lost,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TroopKind {
    #[default]
    Knight,
    Archer,
}
impl TroopKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Knight => "Knight",
            Self::Archer => "Archer",
        }
    }
    pub fn cost(self) -> Stock {
        match self {
            Self::Knight => Stock::new(15, 45, 0),
            Self::Archer => Stock::new(35, 35, 0),
        }
    }
    pub fn max_hp(self) -> f32 {
        match self {
            Self::Knight => 120.,
            Self::Archer => 70.,
        }
    }
    pub fn range(self) -> f32 {
        match self {
            Self::Knight => MELEE_REACH,
            Self::Archer => 2.7,
        }
    }
    fn in_attack_range(self, distance: f32) -> bool {
        distance <= self.range() && (self != Self::Archer || distance >= ARCHER_MIN_RANGE)
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum AttackTarget {
    Enemy(u64),
    Guard(u64),
    #[serde(alias = "Tower")]
    Building(u64),
    Civilian(u64),
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CivilianState {
    Working,
    Fleeing,
    Sheltered,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Civilian {
    pub id: u64,
    pub home: u64,
    pub pos: Pos,
    pub hp: f32,
    pub heading: Pos,
    pub moving: bool,
    pub hit_flash: f32,
    pub state: CivilianState,
    pub to_keep: bool,
    pub wait: f32,
    pub safe_time: f32,
    /// Uncollected production at this worker's workplace, not shared stock.
    #[serde(default)]
    pub stockpile: Stock,
    #[serde(default)]
    pub cargo: Stock,
    #[serde(default)]
    pub dropoff: Option<u64>,
}
fn accepts_delivery(building: &Building) -> bool {
    matches!(building.kind, BuildingKind::Keep | BuildingKind::Depot)
        && building.construction <= 0.
        && building.hp() > 0.
}
fn nearest_dropoff(buildings: &[Building], from: Pos) -> Option<&Building> {
    buildings
        .iter()
        .filter(|b| accepts_delivery(b))
        .filter_map(|b| path_distance(from, b.cell.pos()).map(|distance| (b, distance)))
        .min_by(|(a, da), (b, db)| da.total_cmp(db).then(a.id.cmp(&b.id)))
        .map(|(b, _)| b)
}
impl Civilian {
    fn new(building: &Building) -> Self {
        Self {
            id: building.id,
            home: building.id,
            pos: building.cell.pos(),
            hp: CIVILIAN_HP,
            heading: [1., 0.],
            moving: false,
            hit_flash: 0.,
            state: CivilianState::Working,
            to_keep: false,
            wait: 0.,
            safe_time: 0.,
            stockpile: Stock::default(),
            cargo: Stock::default(),
            dropoff: None,
        }
    }
    pub fn visible(&self) -> bool {
        self.hp > 0. && self.state != CivilianState::Sheltered
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attack {
    pub target: AttackTarget,
    pub elapsed: f32,
    pub released: bool,
}
impl Attack {
    fn new(target: AttackTarget) -> Self {
        Self {
            target,
            elapsed: 0.,
            released: false,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Enemy {
    /// Off-map arrivals follow this dry bank entrance before joining normal AI.
    #[serde(default)]
    pub approach: Option<Pos>,
    pub id: u64,
    pub pos: Pos,
    pub lane: usize,
    // Kept for save compatibility; movement no longer uses route waypoints.
    pub waypoint: usize,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub cooldown: f32,
    pub elite: bool,
    pub runner: bool,
    pub heading: Pos,
    #[serde(default)]
    pub attack: Option<Attack>,
    #[serde(default)]
    pub hit_flash: f32,
    #[serde(default)]
    pub moving: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoveOrder {
    pub destination: Pos,
    pub travelling: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Guard {
    pub id: u64,
    pub pos: Pos,
    pub hp: f32,
    pub cooldown: f32,
    pub heading: Pos,
    pub fighting: bool,
    #[serde(default)]
    pub kind: TroopKind,
    #[serde(default)]
    pub attack: Option<Attack>,
    #[serde(default)]
    pub hit_flash: f32,
    #[serde(default)]
    pub moving: bool,
    #[serde(default)]
    pub order: Option<MoveOrder>,
    #[serde(default)]
    pub regen_delay: f32,
    #[serde(default)]
    pub retreating: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bolt {
    pub id: u64,
    pub pos: Pos,
    pub target: u64,
    pub damage: f32,
    #[serde(default)]
    pub origin: Pos,
    #[serde(default = "arrow_height")]
    pub start_height: f32,
    #[serde(default)]
    pub aim: Pos,
}
fn arrow_height() -> f32 {
    10.
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectKind {
    #[default]
    Pulse,
    Hit,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Effect {
    pub id: u64,
    pub pos: Pos,
    pub age: f32,
    pub text: String,
    pub good: bool,
    #[serde(default)]
    pub kind: EffectKind,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Casualty {
    pub id: u64,
    pub pos: Pos,
    pub age: f32,
    pub heading: Pos,
    /// None identifies an enemy; Some identifies a friendly troop.
    pub kind: Option<TroopKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatSound {
    Arrow,
    Sword,
}
#[derive(Clone, Copy, Debug)]
pub struct SoundCue {
    pub kind: CombatSound,
    pub pos: Pos,
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub stock: Stock,
    pub buildings: Vec<Building>,
    pub enemies: Vec<Enemy>,
    pub guards: Vec<Guard>,
    #[serde(default)]
    pub civilians: Vec<Civilian>,
    pub bolts: Vec<Bolt>,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub casualties: Vec<Casualty>,
    /// Events from this simulation step; never replay them when loading a save.
    #[serde(skip)]
    pub sound_cues: Vec<SoundCue>,
    pub phase: Phase,
    pub wave: u32,
    /// A shuffled permutation; the first 1, 2 or 3 entries serve this entire wave.
    /// Identity order preserves the current wave of saves made before random entry selection.
    #[serde(default = "default_wave_entries")]
    pub wave_entries: [usize; ENEMY_ENTRIES.len()],
    /// Persist the generator state so loading cannot reroll future waves.
    #[serde(default)]
    pub wave_rng: u64,
    pub age: u32,
    pub keep_hp: f32,
    pub countdown: f32,
    pub spawn_left: u32,
    pub spawn_clock: f32,
    pub economy_clock: f32,
    pub elapsed: f32,
    pub kills: u32,
    pub next_id: u64,
    pub rally: Pos,
    pub note: String,
    pub note_time: f32,
}
impl Default for Game {
    fn default() -> Self {
        let mut g = Self {
            stock: Stock::new(180, 120, 100),
            buildings: vec![],
            enemies: vec![],
            guards: vec![],
            civilians: vec![],
            bolts: vec![],
            effects: vec![],
            casualties: vec![],
            sound_cues: vec![],
            phase: Phase::Planning,
            wave: 0,
            wave_entries: default_wave_entries(),
            wave_rng: 0,
            age: 1,
            keep_hp: 700.,
            countdown: WAVE_PREPARATION_SECONDS[0],
            spawn_left: 0,
            spawn_clock: 0.,
            economy_clock: 0.,
            elapsed: 0.,
            kills: 0,
            next_id: 1,
            rally: [4.3, 5.0],
            note: "Build a quarry, then defend the settlement.".into(),
            note_time: 12.,
        };
        for (cell, kind) in [
            (KEEP, BuildingKind::Keep),
            (Cell(2, 6), BuildingKind::Lumber),
            (Cell(6, 3), BuildingKind::Farm),
            (Cell(2, 4), BuildingKind::Tower),
            (Cell(7, 6), BuildingKind::House),
        ] {
            let id = g.id();
            g.buildings.push(Building {
                id,
                cell,
                kind,
                level: 1,
                construction: 0.,
                cooldown: 0.,
                damage: 0.,
            });
        }
        g.ensure_civilians();
        g
    }
}
pub fn distance(a: Pos, b: Pos) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
pub fn toward(a: Pos, b: Pos, step: f32) -> Pos {
    let d = distance(a, b);
    if d <= step || d < 0.0001 {
        b
    } else {
        [
            a[0] + (b[0] - a[0]) * step / d,
            a[1] + (b[1] - a[1]) * step / d,
        ]
    }
}
impl Game {
    /// Player-created campaigns get fresh randomness; Default is reproducible for simulation tests.
    pub fn new() -> Self {
        Self {
            wave_rng: fastrand::u64(..),
            ..Self::default()
        }
    }

    fn wave_front_count(&self) -> usize {
        if self.wave >= THIRD_FRONT_WAVE {
            ENEMY_ENTRIES.len()
        } else if self.wave >= 4 {
            2
        } else {
            1
        }
    }

    pub fn ensure_civilians(&mut self) {
        for building in self
            .buildings
            .iter()
            .filter(|b| b.kind.workers() > 0 && b.construction <= 0.)
        {
            if !self.civilians.iter().any(|c| c.home == building.id) {
                self.civilians.push(Civilian::new(building));
            }
        }
    }

    fn update_civilians(&mut self, dt: f32) {
        self.ensure_civilians();
        for civilian in &mut self.civilians {
            civilian.moving = false;
            civilian.hit_flash = (civilian.hit_flash - dt).max(0.);
            if civilian.hp <= 0. {
                continue;
            }
            civilian.pos = nearest_dry_position(civilian.pos);
            let home = self.buildings.iter().find(|b| b.id == civilian.home);
            let threatened = self.enemies.iter().any(|enemy| {
                enemy.hp > 0.
                    && distance(enemy.pos, civilian.pos) < 1.5
                    && path_distance(enemy.pos, civilian.pos).is_some_and(|d| d < 1.5)
            });
            if civilian.state == CivilianState::Working && (threatened || home.is_none()) {
                civilian.state = CivilianState::Fleeing;
                civilian.wait = 0.;
            }
            if civilian.state == CivilianState::Sheltered {
                let safe = home.is_some_and(|home| {
                    !self.enemies.iter().any(|enemy| {
                        enemy.hp > 0.
                            && (path_distance(enemy.pos, KEEP.pos()).is_some_and(|d| d < 3.5)
                                || path_distance(enemy.pos, home.cell.pos())
                                    .is_some_and(|d| d < 2.5))
                    })
                });
                civilian.safe_time = if safe { civilian.safe_time + dt } else { 0. };
                civilian.hp = (civilian.hp + dt * 3.).min(CIVILIAN_HP);
                if civilian.safe_time < 6. {
                    continue;
                }
                civilian.state = CivilianState::Working;
                civilian.to_keep = false;
                civilian.wait = 0.;
            }
            let fleeing = civilian.state == CivilianState::Fleeing;
            if home.is_none() {
                civilian.stockpile = Stock::default();
            }
            let target = if fleeing {
                civilian.dropoff = None;
                KEEP.pos()
            } else if civilian.to_keep {
                let destination = self
                    .buildings
                    .iter()
                    .find(|b| Some(b.id) == civilian.dropoff && accepts_delivery(b))
                    .or_else(|| nearest_dropoff(&self.buildings, civilian.pos));
                civilian.dropoff = destination.map(|b| b.id);
                destination.map_or(KEEP.pos(), |b| b.cell.pos())
            } else {
                home.map_or(KEEP.pos(), |b| b.cell.pos())
            };
            if fleeing && distance(civilian.pos, target) < 0.18 {
                self.stock.add(std::mem::take(&mut civilian.cargo));
                civilian.pos = target;
                civilian.state = CivilianState::Sheltered;
                civilian.safe_time = 0.;
                continue;
            }
            if civilian.wait > 0. {
                civilian.wait = (civilian.wait - dt).max(0.);
                continue;
            }
            if !fleeing && distance(civilian.pos, target) < 0.03 {
                if civilian.to_keep {
                    // Count each load only after reaching an intact, completed
                    // castle. The shared HUD shows delivered resources only.
                    self.stock.add(std::mem::take(&mut civilian.cargo));
                    civilian.to_keep = false;
                    civilian.dropoff = None;
                } else {
                    if civilian.stockpile == Stock::default() {
                        civilian.wait = 0.2;
                        continue;
                    }
                    civilian.cargo = std::mem::take(&mut civilian.stockpile);
                    civilian.to_keep = true;
                    civilian.dropoff = nearest_dropoff(&self.buildings, civilian.pos).map(|b| b.id);
                }
                civilian.wait = 1.;
                continue;
            }
            let next = walk_toward(civilian.pos, target, dt * if fleeing { 1.15 } else { 0.6 });
            if distance(next, civilian.pos) > 0.0001 {
                civilian.heading = [next[0] - civilian.pos[0], next[1] - civilian.pos[1]];
                civilian.pos = next;
                civilian.moving = true;
            }
        }
    }

    fn id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    pub fn notify(&mut self, s: impl Into<String>) {
        self.note = s.into();
        self.note_time = 6.;
    }
    pub fn finished(&self) -> bool {
        matches!(self.phase, Phase::Won | Phase::Lost)
    }
    pub fn max_hp(&self) -> f32 {
        700. + (self.age - 1) as f32 * 250.
    }
    pub fn building_health(&self, cell: Cell) -> Option<(f32, f32)> {
        self.building_at(cell).map(|building| {
            if building.kind == BuildingKind::Keep {
                (self.keep_hp, self.max_hp())
            } else {
                (building.hp(), building.max_hp())
            }
        })
    }
    pub fn capacity(&self) -> u32 {
        5 + self
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::House && b.construction <= 0.)
            .count() as u32
            * 3
    }
    pub fn used(&self) -> u32 {
        self.guards.len() as u32
            + self.civilians.iter().filter(|c| c.hp > 0.).count() as u32
            + self
                .buildings
                .iter()
                .filter(|b| b.kind.workers() > 0 && !self.civilians.iter().any(|c| c.home == b.id))
                .count() as u32
    }
    pub fn building_at(&self, c: Cell) -> Option<&Building> {
        self.buildings.iter().find(|b| b.cell == c)
    }
    fn enemy_spawn_position(&self, lane: usize) -> Pos {
        use std::collections::VecDeque;
        let entry = ENEMY_ENTRIES[lane];
        let mut queue = VecDeque::from([entry]);
        let mut visited = [false; (MAP_SIZE * MAP_SIZE) as usize];
        visited[(entry.1 * MAP_SIZE + entry.0) as usize] = true;
        while let Some(cell) = queue.pop_front() {
            if self.building_at(cell).is_none() {
                return cell.pos();
            }
            // A former road entrance can now hold a building. Arrive beside
            // it on the same bank, never inside it or across a bridge.
            for next in [
                Cell(cell.0, cell.1 + 1),
                Cell(cell.0, cell.1 - 1),
                Cell(cell.0 + 1, cell.1),
                Cell(cell.0 - 1, cell.1),
            ] {
                if !walkable(next) || terrain(next) == Land::Bridge {
                    continue;
                }
                let index = (next.1 * MAP_SIZE + next.0) as usize;
                if !visited[index] {
                    visited[index] = true;
                    queue.push_back(next);
                }
            }
        }
        entry.pos()
    }
    #[cfg(test)]
    pub fn income(&self) -> Stock {
        let mut n = Stock::default();
        for b in self.buildings.iter().filter(|b| b.construction <= 0.) {
            if b.kind.workers() > 0
                && self
                    .civilians
                    .iter()
                    .any(|c| c.home == b.id && (c.hp <= 0. || c.state != CivilianState::Working))
            {
                continue;
            }
            n.add(b.production(self.age));
        }
        n
    }
    /// Placement requirements, independent of population and resource stocks.
    pub fn build_requirements(&self, kind: BuildingKind, c: Cell) -> Result<(), &'static str> {
        if self.finished() {
            return Err("The campaign is over. Press R to restart.");
        }
        if !c.inside() {
            return Err("Build within the settlement.");
        }
        if kind == BuildingKind::Keep {
            return Err("Only one town center is allowed.");
        }
        if self.building_at(c).is_some() {
            return Err("This tile is occupied.");
        }
        let land = terrain(c);
        let fits = match kind {
            BuildingKind::Lumber => land == Land::Forest,
            BuildingKind::Quarry => quarry_site(c),
            _ => matches!(land, Land::Meadow | Land::Wheat),
        };
        if !fits {
            return Err(match kind {
                BuildingKind::Lumber => "Lumber camps need a forest tile.",
                BuildingKind::Quarry => "Build on meadow or field beside a stone deposit.",
                _ => "Choose a meadow or field. Keep rivers and bridges clear.",
            });
        }
        Ok(())
    }
    pub fn can_build(&self, kind: BuildingKind, c: Cell) -> Result<(), &'static str> {
        self.build_requirements(kind, c)?;
        if kind.workers() > 0 && self.used() + kind.workers() > self.capacity() {
            return Err("Not enough population. Build a house.");
        }
        if !self.stock.covers(kind.cost()) {
            return Err("Not enough resources.");
        }
        Ok(())
    }
    pub fn build(&mut self, kind: BuildingKind, c: Cell) -> Result<(), &'static str> {
        self.can_build(kind, c)?;
        self.stock.pay(kind.cost());
        let id = self.id();
        self.buildings.push(Building {
            id,
            cell: c,
            kind,
            level: 1,
            construction: 3.5,
            cooldown: 0.,
            damage: 0.,
        });
        self.notify(format!("Building {}.", kind.name()));
        Ok(())
    }
    pub fn upgrade_cost(&self, c: Cell) -> Stock {
        if c == KEEP {
            if self.age == 1 {
                Stock::new(140, 120, 70)
            } else {
                Stock::new(240, 220, 150)
            }
        } else {
            let level = self.building_at(c).map_or(1, |b| b.level);
            Stock::new(45 * level as i32, 0, 35 * level as i32)
        }
    }
    /// Structural requirements also determine whether the upgrade button exists.
    /// An affordable stock is deliberately not required to show the button.
    pub fn upgrade_requirements(&self, c: Cell) -> Result<(), &'static str> {
        if self.finished() {
            return Err("The campaign is over.");
        }
        let Some(b) = self.building_at(c) else {
            return Err("Select a building first.");
        };
        if b.construction > 0. {
            return Err("Wait for construction to finish.");
        }
        if b.kind == BuildingKind::House {
            return Err("Build more houses to increase population.");
        }
        if b.level >= 3 {
            return Err("Already at maximum level.");
        }
        if c != KEEP && b.level >= self.age {
            return Err("Advance your town center to unlock this upgrade.");
        }
        Ok(())
    }
    pub fn upgrade(&mut self, c: Cell) -> Result<(), &'static str> {
        self.upgrade_requirements(c)?;
        let cost = self.upgrade_cost(c);
        if !self.stock.covers(cost) {
            return Err("Not enough resources to upgrade.");
        }
        self.stock.pay(cost);
        let b = self.buildings.iter_mut().find(|b| b.cell == c).unwrap();
        b.level += 1;
        if c == KEEP {
            self.age += 1;
            self.keep_hp = (self.keep_hp + 350.).min(self.max_hp());
            self.notify("A new age: production and tower damage increased.");
        } else {
            self.notify("Building upgraded.");
        }
        Ok(())
    }
    pub fn demolish(&mut self, c: Cell) -> Result<(), &'static str> {
        if self.finished() {
            return Err("The campaign is over.");
        }
        let Some(b) = self.building_at(c) else {
            return Err("Select a building first.");
        };
        if b.kind == BuildingKind::Keep {
            return Err("The town center cannot be demolished.");
        }
        if b.kind == BuildingKind::House
            && b.construction <= 0.
            && self.used() > self.capacity() - 3
        {
            return Err("This house is still occupied.");
        }
        let cst = b.kind.cost();
        self.stock.add(Stock::new(
            cst.wood * 3 / 5,
            cst.food * 3 / 5,
            cst.stone * 3 / 5,
        ));
        self.buildings.retain(|b| b.cell != c);
        self.notify("Building demolished. 60% of its cost refunded.");
        Ok(())
    }
    pub fn recruit_troop(&mut self, kind: TroopKind) -> Result<(), &'static str> {
        if self.finished() {
            return Err("The campaign is over.");
        }
        if self.used() >= self.capacity() {
            return Err("Population limit reached.");
        }
        let cost = kind.cost();
        if !self.stock.covers(cost) {
            return Err("Not enough resources to recruit this troop.");
        }
        self.stock.pay(cost);
        let id = self.id();
        let pos = formation_positions([5., 5.65], self.guards.len() * 2 + 1)
            .into_iter()
            .find(|&pos| {
                self.guards
                    .iter()
                    .all(|guard| distance(guard.pos, pos) >= UNIT_SPACING)
            })
            .unwrap_or([5., 5.65]);
        self.guards.push(Guard {
            id,
            pos,
            hp: kind.max_hp(),
            cooldown: 0.,
            heading: [0., 1.],
            fighting: false,
            kind,
            attack: None,
            hit_flash: 0.,
            moving: false,
            order: None,
            regen_delay: 0.,
            retreating: false,
        });
        self.notify(format!(
            "{} recruited. Select troops, then right-click to move.",
            kind.name()
        ));
        Ok(())
    }
    pub fn move_guards(&mut self, selected: &[u64], destination: Cell) -> Result<(), &'static str> {
        if !walkable(destination) || self.building_at(destination).is_some() {
            return Err("Choose open ground or a bridge.");
        }
        let count = self
            .guards
            .iter()
            .filter(|g| g.hp > 0. && selected.contains(&g.id))
            .count();
        if count == 0 {
            return Err("Select troops first.");
        }
        let mut slots: Vec<_> = formation_positions(destination.pos(), self.guards.len() * 8 + 16)
            .into_iter()
            .filter(|pos| {
                self.building_at(Cell(pos[0].round() as i32, pos[1].round() as i32))
                    .is_none()
                    && self
                        .guards
                        .iter()
                        .filter(|g| !selected.contains(&g.id))
                        .all(|g| distance(g.pos, *pos) >= UNIT_SPACING)
            })
            .take(count)
            .collect();
        if slots.len() != count {
            return Err("Not enough room for those troops.");
        }
        for guard in self
            .guards
            .iter_mut()
            .filter(|g| g.hp > 0. && selected.contains(&g.id))
        {
            let nearest = slots
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    distance(guard.pos, **a).total_cmp(&distance(guard.pos, **b))
                })
                .unwrap()
                .0;
            guard.order = Some(MoveOrder {
                destination: slots.remove(nearest),
                travelling: true,
            });
            guard.attack = None;
            guard.fighting = false;
            guard.retreating = false;
        }
        Ok(())
    }
    pub fn repair_requirements(&self, cell: Cell) -> Result<(), &'static str> {
        if self.finished() {
            return Err("The campaign is over.");
        }
        if cell == KEEP {
            return if self.keep_hp >= self.max_hp() {
                Err("The town center is undamaged.")
            } else {
                Ok(())
            };
        }
        let Some(building) = self.building_at(cell) else {
            return Err("Select a building first.");
        };
        if building.construction > 0. {
            return Err("Wait for construction to finish.");
        }
        if building.damage <= 0. {
            return Err("This building is undamaged.");
        }
        Ok(())
    }
    pub fn repair_at(&mut self, cell: Cell) -> Result<(), &'static str> {
        self.repair_requirements(cell)?;
        let cost = Stock::new(40, 0, 25);
        if !self.stock.covers(cost) {
            return Err("Repairs cost 40 wood and 25 stone.");
        }
        self.stock.pay(cost);
        if cell == KEEP {
            self.keep_hp = (self.keep_hp + 200.).min(self.max_hp());
            self.notify("Restored 200 town center health.");
        } else {
            let building = self.buildings.iter_mut().find(|b| b.cell == cell).unwrap();
            building.damage = (building.damage - 200.).max(0.);
            self.notify("Restored 200 building health.");
        }
        Ok(())
    }
    pub fn start_wave(&mut self) {
        if self.phase != Phase::Planning {
            return;
        }
        self.wave += 1;
        let mut rng = fastrand::Rng::with_seed(self.wave_rng);
        self.wave_entries = default_wave_entries();
        rng.shuffle(&mut self.wave_entries);
        self.wave_rng = rng.get_seed();
        self.phase = Phase::Battle;
        self.spawn_left = 5 + self.wave * 2;
        self.spawn_clock = 0.;
        self.notify(if self.wave == 4 {
            "Raiders are approaching from two directions.".into()
        } else if self.wave == THIRD_FRONT_WAVE {
            "Raiders are approaching from all three directions.".into()
        } else if self.wave == LAST_WAVE {
            "Final wave. Armored raiders are approaching.".into()
        } else {
            format!("Wave {} is approaching.", self.wave)
        });
    }
    fn effect(&mut self, pos: Pos, text: String, good: bool) {
        let id = self.id();
        self.effects.push(Effect {
            id,
            pos,
            age: 0.,
            text,
            good,
            kind: EffectKind::Pulse,
        });
    }
    pub fn tick(&mut self, dt: f32) {
        self.sound_cues.clear();
        for casualty in &mut self.casualties {
            casualty.age += dt;
        }
        self.casualties.retain(|casualty| casualty.age < 0.95);
        if self.finished() {
            return;
        }
        self.elapsed += dt;
        self.note_time = (self.note_time - dt).max(0.);
        for effect in &mut self.effects {
            effect.age += dt;
        }
        self.effects.retain(|e| {
            e.age
                < if e.kind == EffectKind::Hit {
                    0.22
                } else {
                    1.15
                }
        });
        for b in &mut self.buildings {
            b.construction = (b.construction - dt).max(0.);
        }
        for guard in &mut self.guards {
            guard.pos = nearest_dry_position(guard.pos);
        }
        for enemy in &mut self.enemies {
            if enemy.approach.is_none() {
                enemy.pos = nearest_dry_position(enemy.pos);
            }
        }
        self.update_civilians(dt);
        self.economy_clock += dt;
        if self.economy_clock >= 5. {
            self.economy_clock -= 5.;
            for civilian in &mut self.civilians {
                if civilian.hp > 0.
                    && civilian.state == CivilianState::Working
                    && let Some(home) = self
                        .buildings
                        .iter()
                        .find(|b| b.id == civilian.home && b.construction <= 0. && b.hp() > 0.)
                {
                    civilian.stockpile.add(home.production(self.age));
                }
            }
        }
        if self.phase == Phase::Planning {
            self.countdown -= dt;
            if self.countdown <= 0. {
                self.start_wave();
            }
        }
        if self.phase == Phase::Battle && self.spawn_left > 0 {
            self.spawn_clock -= dt;
            if self.spawn_clock <= 0. {
                let lane = self.wave_entries[self.spawn_left as usize % self.wave_front_count()];
                let elite = self.wave == LAST_WAVE && self.spawn_left <= 2;
                let runner = self.wave >= 3 && self.spawn_left.is_multiple_of(4) && !elite;
                let hp = if elite {
                    480.
                } else {
                    (42. + self.wave as f32 * 12.) * if runner { 0.75 } else { 1. }
                };
                let id = self.id();
                let entry = self.enemy_spawn_position(lane);
                let pos = [if lane == 0 { -2. } else { MAP_SIZE as f32 + 1. }, entry[1]];
                self.enemies.push(Enemy {
                    approach: Some(entry),
                    id,
                    pos,
                    lane,
                    waypoint: 1,
                    hp,
                    max_hp: hp,
                    speed: if elite {
                        0.23
                    } else if runner {
                        0.63
                    } else {
                        0.34
                    },
                    cooldown: 0.,
                    elite,
                    runner,
                    heading: [1., 0.],
                    attack: None,
                    hit_flash: 0.,
                    moving: true,
                });
                self.spawn_left -= 1;
                self.spawn_clock = if self.wave >= 6 { 0.85 } else { 1.25 };
            }
        }
        let age = self.age;
        let mut shots = Vec::new();
        let mut hits = Vec::new();
        for b in &mut self.buildings {
            if !matches!(b.kind, BuildingKind::Tower | BuildingKind::Keep)
                || b.construction > 0.
                || b.hp() <= 0.
            {
                continue;
            }
            b.cooldown -= dt;
            if b.cooldown <= 0.
                && let Some(e) = self
                    .enemies
                    .iter()
                    .filter(|e| e.hp > 0. && distance(e.pos, b.cell.pos()) <= b.range())
                    .min_by(|a, e| {
                        distance(a.pos, b.cell.pos()).total_cmp(&distance(e.pos, b.cell.pos()))
                    })
            {
                let keep = b.kind == BuildingKind::Keep;
                shots.push((
                    b.cell.pos(),
                    e.id,
                    e.pos,
                    if keep {
                        18. + (b.level - 1) as f32 * 9. + (age - 1) as f32 * 4.
                    } else {
                        22. + (b.level - 1) as f32 * 13. + (age - 1) as f32 * 5.
                    },
                    if keep { 60. } else { 48. },
                ));
                b.cooldown = if keep { 1.4 } else { 0.95 };
            }
        }
        let formation = formation_positions(self.rally, self.guards.len());
        let mut ally_positions: Vec<_> = self
            .guards
            .iter()
            .filter(|g| g.hp > 0.)
            .map(|g| (g.id, g.pos))
            .collect();
        for (slot, guard) in self.guards.iter_mut().enumerate() {
            guard.cooldown -= dt;
            guard.hit_flash = (guard.hit_flash - dt).max(0.);
            guard.moving = false;
            guard.fighting = guard.attack.is_some();
            if guard.hp <= 0. {
                continue;
            }
            guard.regen_delay = (guard.regen_delay - dt).max(0.);
            if guard.attack.is_some() {
                guard.regen_delay = GUARD_REGEN_DELAY;
            }
            if guard.regen_delay <= 0. && guard.hp < guard.kind.max_hp() {
                guard.hp = (guard.hp + GUARD_REGEN_RATE * dt).min(guard.kind.max_hp());
            }
            if let Some(order) = &mut guard.order {
                order.destination = nearest_dry_position(order.destination);
                if order.travelling {
                    guard.retreating = false;
                    let next = walk_toward(guard.pos, order.destination, dt * 0.9);
                    if distance(guard.pos, next) > 0.0001 {
                        guard.heading = [next[0] - guard.pos[0], next[1] - guard.pos[1]];
                        guard.moving = true;
                    }
                    guard.pos = next;
                    if distance(guard.pos, order.destination) < 0.005 {
                        order.travelling = false;
                    }
                    continue;
                }
            }
            let home = guard
                .order
                .as_ref()
                .map(|order| order.destination)
                .unwrap_or_else(|| formation.get(slot).copied().unwrap_or(self.rally));
            let patrol_center = if guard.order.is_some() {
                home
            } else {
                self.rally
            };
            if guard.kind == TroopKind::Archer {
                let nearest = self
                    .enemies
                    .iter()
                    .filter(|enemy| enemy.hp > 0.)
                    .map(|enemy| distance(guard.pos, enemy.pos))
                    .min_by(f32::total_cmp);
                let retreat_limit = if guard.retreating {
                    ARCHER_RETREAT_DISTANCE
                } else {
                    ARCHER_MIN_RANGE
                };
                if nearest.is_some_and(|gap| gap < retreat_limit) {
                    guard.retreating = true;
                    guard.attack = None;
                    guard.fighting = false;
                    guard.regen_delay = GUARD_REGEN_DELAY;
                    let next = archer_retreat_step(
                        guard.pos,
                        &self.enemies,
                        &self.buildings,
                        &ally_positions,
                        guard.id,
                        dt * 0.9,
                    );
                    if distance(guard.pos, next) > 0.0001 {
                        guard.heading = [next[0] - guard.pos[0], next[1] - guard.pos[1]];
                        guard.moving = true;
                        guard.pos = next;
                        if let Some((_, pos)) =
                            ally_positions.iter_mut().find(|(id, _)| *id == guard.id)
                        {
                            *pos = next;
                        }
                    }
                    continue;
                }
                guard.retreating = false;
            }
            if let Some(attack) = &mut guard.attack {
                attack.elapsed += dt;
                let target = match attack.target {
                    AttackTarget::Enemy(id) => {
                        self.enemies.iter().find(|e| e.id == id && e.hp > 0.)
                    }
                    _ => None,
                };
                if let Some(enemy) = target {
                    guard.heading = [enemy.pos[0] - guard.pos[0], enemy.pos[1] - guard.pos[1]];
                    let windup = if guard.kind == TroopKind::Archer {
                        ARCHER_WINDUP
                    } else {
                        MELEE_WINDUP
                    };
                    if !attack.released && attack.elapsed >= windup {
                        attack.released = true;
                        // Check reach at impact, not only when the swing began.
                        if guard.kind.in_attack_range(distance(guard.pos, enemy.pos)) {
                            if guard.kind == TroopKind::Archer {
                                shots.push((
                                    guard.pos,
                                    enemy.id,
                                    enemy.pos,
                                    18. + (age - 1) as f32 * 4.,
                                    10.,
                                ));
                            } else {
                                hits.push((
                                    AttackTarget::Enemy(enemy.id),
                                    24. + (age - 1) as f32 * 6.,
                                ));
                                self.sound_cues.push(SoundCue {
                                    kind: CombatSound::Sword,
                                    pos: guard.pos,
                                });
                            }
                        }
                    }
                }
                if attack.elapsed >= ATTACK_DURATION || target.is_none() {
                    guard.attack = None;
                    guard.fighting = false;
                }
                continue;
            }
            let enemy = self
                .enemies
                .iter()
                .filter(|e| {
                    let local_range = if guard.kind == TroopKind::Archer {
                        guard.kind.range()
                    } else {
                        1.
                    };
                    e.hp > 0.
                        && (distance(e.pos, patrol_center) < 3.2
                            || distance(e.pos, guard.pos) <= local_range)
                })
                .min_by(|a, b| distance(a.pos, guard.pos).total_cmp(&distance(b.pos, guard.pos)));
            let target = if let Some(enemy) = enemy {
                if guard.kind.in_attack_range(distance(guard.pos, enemy.pos)) {
                    guard.heading = [enemy.pos[0] - guard.pos[0], enemy.pos[1] - guard.pos[1]];
                    if guard.cooldown <= 0. {
                        guard.attack = Some(Attack::new(AttackTarget::Enemy(enemy.id)));
                        guard.regen_delay = GUARD_REGEN_DELAY;
                        guard.fighting = true;
                        guard.cooldown = if guard.kind == TroopKind::Archer {
                            1.35
                        } else {
                            0.95
                        };
                    }
                    continue;
                }
                enemy.pos
            } else {
                home
            };
            let next = walking_target(guard.pos, target);
            if distance(guard.pos, next) > 0.005 {
                guard.heading = [next[0] - guard.pos[0], next[1] - guard.pos[1]];
                guard.pos = walk_toward(guard.pos, target, dt * 0.9);
                guard.moving = true;
            }
        }
        for enemy in &mut self.enemies {
            enemy.cooldown -= dt;
            enemy.hit_flash = (enemy.hit_flash - dt).max(0.);
            enemy.moving = false;
            if enemy.hp <= 0. {
                continue;
            }
            if let Some(entry) = enemy.approach {
                let next = toward(enemy.pos, entry, dt * enemy.speed);
                enemy.heading = [next[0] - enemy.pos[0], next[1] - enemy.pos[1]];
                enemy.moving = distance(enemy.pos, next) > 0.0001;
                enemy.pos = next;
                if navigable(next) {
                    enemy.approach = None;
                }
                continue;
            }
            if let Some(attack) = &mut enemy.attack {
                attack.elapsed += dt;
                let target = match attack.target {
                    AttackTarget::Guard(id) => self
                        .guards
                        .iter()
                        .find(|g| g.id == id && g.hp > 0.)
                        .map(|g| g.pos),
                    AttackTarget::Keep => Some(KEEP.pos()),
                    AttackTarget::Building(id) => self
                        .buildings
                        .iter()
                        .find(|b| b.id == id && b.hp() > 0.)
                        .map(|b| b.cell.pos()),
                    AttackTarget::Civilian(id) => self
                        .civilians
                        .iter()
                        .find(|c| c.id == id && c.visible())
                        .map(|c| c.pos),
                    _ => None,
                };
                if let Some(target) = target {
                    enemy.heading = [target[0] - enemy.pos[0], target[1] - enemy.pos[1]];
                    if !attack.released && attack.elapsed >= MELEE_WINDUP {
                        attack.released = true;
                        let attacking_building = matches!(
                            attack.target,
                            AttackTarget::Keep | AttackTarget::Building(_)
                        );
                        let reach = match attack.target {
                            AttackTarget::Keep => 0.75,
                            AttackTarget::Building(_) => BUILDING_REACH + 0.03,
                            _ => MELEE_REACH,
                        };
                        if distance(enemy.pos, target) <= reach && clear_segment(enemy.pos, target)
                        {
                            let damage = if attacking_building {
                                if enemy.elite {
                                    65.
                                } else {
                                    16. + self.wave as f32 * 2.
                                }
                            } else if enemy.elite {
                                32.
                            } else {
                                9. + self.wave as f32
                            };
                            hits.push((attack.target, damage));
                            self.sound_cues.push(SoundCue {
                                kind: CombatSound::Sword,
                                pos: enemy.pos,
                            });
                        }
                    }
                }
                if attack.elapsed >= ATTACK_DURATION || target.is_none() {
                    enemy.attack = None;
                }
                continue;
            }
            // Choose from the current world, never return to a stale lane waypoint
            // after a detour. Compare walking distance, including bridge crossings.
            let buildings = self.buildings.iter().filter(|b| b.hp() > 0.).map(|b| {
                (
                    if b.kind == BuildingKind::Keep {
                        AttackTarget::Keep
                    } else {
                        AttackTarget::Building(b.id)
                    },
                    b.cell.pos(),
                    if b.kind == BuildingKind::Keep {
                        0.72
                    } else {
                        BUILDING_REACH
                    },
                )
            });
            let civilians = self
                .civilians
                .iter()
                .filter(|c| c.visible())
                .map(|c| (AttackTarget::Civilian(c.id), c.pos, MELEE_REACH));
            let defenders = self
                .guards
                .iter()
                .filter(|g| g.hp > 0. && distance(g.pos, enemy.pos) < 0.9)
                .map(|g| (AttackTarget::Guard(g.id), g.pos, MELEE_REACH));
            let target = defenders
                .chain(civilians)
                .chain(buildings)
                .filter_map(|(key, pos, reach)| {
                    path_distance(enemy.pos, pos).map(|d| (key, pos, reach, (d - reach).max(0.)))
                })
                .min_by(|a, b| a.3.total_cmp(&b.3));
            if let Some((key, target, reach, _)) = target {
                if distance(enemy.pos, target) <= reach && clear_segment(enemy.pos, target) {
                    enemy.heading = [target[0] - enemy.pos[0], target[1] - enemy.pos[1]];
                    if enemy.cooldown <= 0. {
                        enemy.attack = Some(Attack::new(key));
                        enemy.cooldown =
                            if matches!(key, AttackTarget::Building(_) | AttackTarget::Keep) {
                                1.2
                            } else {
                                1.
                            };
                    }
                } else {
                    let next = walk_toward(enemy.pos, target, dt * enemy.speed);
                    enemy.heading = [next[0] - enemy.pos[0], next[1] - enemy.pos[1]];
                    enemy.moving = distance(enemy.pos, next) > 0.0001;
                    enemy.pos = next;
                }
            }
        }
        for (pos, target, aim, damage, start_height) in shots {
            self.sound_cues.push(SoundCue {
                kind: CombatSound::Arrow,
                pos,
            });
            let id = self.id();
            self.bolts.push(Bolt {
                id,
                pos,
                target,
                damage,
                origin: pos,
                start_height,
                aim,
            });
        }
        for bolt in &mut self.bolts {
            if let Some(enemy) = self
                .enemies
                .iter()
                .find(|e| e.id == bolt.target && e.hp > 0.)
            {
                bolt.aim = enemy.pos;
            }
            bolt.pos = toward(bolt.pos, bolt.aim, dt * 3.2);
            if distance(bolt.pos, bolt.aim) < 0.035 {
                if let Some(enemy) = self
                    .enemies
                    .iter()
                    .find(|e| e.id == bolt.target && e.hp > 0.)
                    && distance(bolt.pos, enemy.pos) < 0.07
                {
                    hits.push((AttackTarget::Enemy(enemy.id), bolt.damage));
                }
                bolt.damage = 0.;
            }
        }
        self.bolts.retain(|b| b.damage > 0.);
        let mut impacts = Vec::new();
        for (target, damage) in hits {
            match target {
                AttackTarget::Enemy(id) => {
                    if let Some(enemy) = self.enemies.iter_mut().find(|e| e.id == id && e.hp > 0.) {
                        enemy.hp -= damage;
                        enemy.hit_flash = 0.14;
                        impacts.push(enemy.pos);
                    }
                }
                AttackTarget::Guard(id) => {
                    if let Some(guard) = self.guards.iter_mut().find(|g| g.id == id && g.hp > 0.) {
                        guard.hp -= damage;
                        guard.regen_delay = GUARD_REGEN_DELAY;
                        guard.hit_flash = 0.14;
                        impacts.push(guard.pos);
                    }
                }
                AttackTarget::Keep => {
                    self.keep_hp = (self.keep_hp - damage).max(0.);
                }
                AttackTarget::Building(id) => {
                    if let Some(tower) = self
                        .buildings
                        .iter_mut()
                        .find(|b| b.id == id && b.hp() > 0.)
                    {
                        tower.damage = (tower.damage + damage).min(tower.max_hp());
                    }
                }
                AttackTarget::Civilian(id) => {
                    if let Some(civilian) = self
                        .civilians
                        .iter_mut()
                        .find(|c| c.id == id && c.visible())
                    {
                        civilian.hp = (civilian.hp - damage).max(0.);
                        civilian.hit_flash = 0.14;
                        civilian.state = CivilianState::Fleeing;
                        civilian.wait = 0.;
                        impacts.push(civilian.pos);
                    }
                }
            }
        }
        for pos in impacts {
            let id = self.id();
            self.effects.push(Effect {
                id,
                pos,
                age: 0.,
                text: String::new(),
                good: false,
                kind: EffectKind::Hit,
            });
        }
        let destroyed: Vec<_> = self
            .buildings
            .iter()
            .filter(|b| b.kind != BuildingKind::Keep && b.hp() <= 0.)
            .map(|b| b.cell.pos())
            .collect();
        self.buildings
            .retain(|b| b.kind == BuildingKind::Keep || b.hp() > 0.);
        for pos in destroyed {
            self.effect(pos, String::new(), false);
            self.notify("A building has been destroyed.");
        }
        let dead: Vec<_> = self
            .enemies
            .iter()
            .filter(|e| e.hp <= 0.)
            .cloned()
            .collect();
        for enemy in dead {
            self.kills += 1;
            let reward = if enemy.elite { 20 } else { 3 };
            self.stock.food += reward;
            self.effect(enemy.pos, format!("+{reward} food"), true);
            self.casualties.push(Casualty {
                id: enemy.id,
                pos: enemy.pos,
                age: 0.,
                heading: enemy.heading,
                kind: None,
            });
        }
        for guard in self.guards.iter().filter(|g| g.hp <= 0.) {
            self.casualties.push(Casualty {
                id: guard.id,
                pos: guard.pos,
                age: 0.,
                heading: guard.heading,
                kind: Some(guard.kind),
            });
        }
        self.enemies.retain(|e| e.hp > 0.);
        self.guards.retain(|g| g.hp > 0.);
        let mut positions: Vec<_> = self.guards.iter().map(|g| g.pos).collect();
        separate_positions(&mut positions, dt);
        for (guard, pos) in self.guards.iter_mut().zip(positions) {
            guard.moving |= guard.attack.is_none() && distance(guard.pos, pos) > 0.005;
            guard.pos = pos;
        }
        let mut positions: Vec<_> = self
            .enemies
            .iter()
            .filter(|e| e.approach.is_none())
            .map(|e| e.pos)
            .collect();
        separate_positions(&mut positions, dt);
        for (enemy, pos) in self
            .enemies
            .iter_mut()
            .filter(|e| e.approach.is_none())
            .zip(positions)
        {
            enemy.moving |= enemy.attack.is_none() && distance(enemy.pos, pos) > 0.005;
            enemy.pos = pos;
        }
        if self.keep_hp <= 0. {
            self.phase = Phase::Lost;
            self.notify("The settlement has fallen.");
        } else if self.phase == Phase::Battle && self.spawn_left == 0 && self.enemies.is_empty() {
            if self.wave == LAST_WAVE {
                self.phase = Phase::Won;
                self.notify("All raiders defeated. Greybrook is safe.");
            } else {
                self.phase = Phase::Planning;
                self.countdown = WAVE_PREPARATION_SECONDS[self.wave as usize];
                self.stock.add(Stock::new(30, 25, 20));
                self.notify("Wave cleared. Supplies: 30 wood, 25 food, 20 stone.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_squads_keep_independent_orders_and_cross_bridges() {
        let mut game = Game {
            stock: Stock::new(9999, 9999, 9999),
            countdown: 10_000.,
            ..Game::default()
        };
        for kind in [TroopKind::Knight, TroopKind::Archer, TroopKind::Knight] {
            game.recruit_troop(kind).unwrap();
        }
        advance(&mut game, 15.);
        let selected = [game.guards[0].id, game.guards[1].id];
        let unselected_pos = game.guards[2].pos;
        for destination in [Cell(0, 3), Cell(10, 7)] {
            game.move_guards(&selected, destination).unwrap();
            game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
            for _ in 0..1800 {
                game.tick(0.025);
                assert!(game.guards.iter().all(|guard| navigable(guard.pos)));
            }
            for guard in &game.guards[..2] {
                let order = guard.order.as_ref().unwrap();
                assert!(
                    !order.travelling,
                    "Troop {} stalled at {:?}, goal {:?}",
                    guard.id, guard.pos, order.destination
                );
                assert!(distance(guard.pos, order.destination) < 0.04);
                assert!(distance(guard.pos, destination.pos()) < 1.5);
            }
            assert!(game.guards[2].order.is_none());
            assert!(distance(game.guards[2].pos, unselected_pos) < 0.01);
            assert_troops_spaced(&game, UNIT_SPACING - 0.01);
        }
        let prior = serde_json::to_value(&game).unwrap();
        assert!(game.move_guards(&selected, Cell(1, 4)).is_err());
        assert!(game.move_guards(&selected, KEEP).is_err());
        assert_eq!(serde_json::to_value(&game).unwrap(), prior);
        let mut restored: Game = serde_json::from_value(prior).unwrap();
        advance(&mut restored, 2.);
        assert!(distance(restored.guards[0].pos, game.guards[0].pos) < 0.01);
    }

    #[test]
    fn a_move_order_interrupts_combat_until_the_troop_reaches_its_destination() {
        let mut game = duel(TroopKind::Knight, 0.2);
        game.tick(0.025);
        assert!(game.guards[0].attack.is_some());
        let id = game.guards[0].id;
        game.move_guards(&[id], Cell(6, 4)).unwrap();
        assert!(game.guards[0].attack.is_none());
        let enemy_hp = game.enemies[0].hp;
        advance(&mut game, 1.);
        assert!(game.guards[0].order.as_ref().unwrap().travelling);
        assert!(game.guards[0].pos[0] > 3.5);
        assert!(game.guards[0].attack.is_none());
        assert_eq!(game.enemies[0].hp, enemy_hp);
    }

    #[test]
    fn troops_regenerate_slowly_after_combat_without_overhealing_or_reviving() {
        let mut game = Game {
            stock: Stock::new(9999, 9999, 9999),
            countdown: 10_000.,
            ..Game::default()
        };
        for kind in [TroopKind::Knight, TroopKind::Archer] {
            game.recruit_troop(kind).unwrap();
        }
        for guard in &mut game.guards {
            guard.hp -= 10.;
            guard.regen_delay = GUARD_REGEN_DELAY;
        }
        advance(&mut game, 4.);
        assert!(game.guards.iter().all(|g| g.hp == g.kind.max_hp() - 10.));
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        advance(&mut game, 3.);
        advance(&mut restored, 3.);
        for (guard, loaded) in game.guards.iter().zip(&restored.guards) {
            assert!((guard.hp - (guard.kind.max_hp() - 8.)).abs() < 0.1);
            assert_eq!(guard.hp, loaded.hp);
        }
        advance(&mut game, 20.);
        assert!(game.guards.iter().all(|g| g.hp == g.kind.max_hp()));
        game.guards[0].hp = 0.;
        let dead_id = game.guards[0].id;
        game.tick(0.025);
        assert!(!game.guards.iter().any(|g| g.id == dead_id));
        let mut combat = duel(TroopKind::Knight, 0.2);
        combat.guards[0].hp = 80.;
        combat.guards[0].regen_delay = GUARD_REGEN_DELAY;
        advance(&mut combat, 1.);
        assert!(combat.guards[0].hp < 80.);
        assert!(combat.guards[0].regen_delay > 4.);
    }

    #[test]
    fn all_movement_keeps_feet_clear_of_water_at_bridge_corners() {
        for bridge in BRIDGES {
            assert!(navigable(bridge.pos()));
            let off_deck = [bridge.0 as f32, bridge.1 as f32 - 0.2];
            assert!(!navigable(off_deck));
            assert!(navigable(nearest_dry_position(off_deck)));
        }
        for (from, goal) in [
            ([0.3, 2.7], [2.2, 5.]),
            ([2.3, 3.4], [0., 1.]),
            ([7.3, 6.4], [9.3, 7.3]),
            ([9.3, 7.3], [6.2, 5.]),
            ([10., 1.], [6.2, 3.1]),
            ([7.8, 2.1], [10., 3.]),
        ] {
            let mut pos = from;
            assert!(navigable(pos));
            for _ in 0..700 {
                let next = walk_toward(pos, goal, 0.04);
                assert!(
                    navigable(next) && clear_segment(pos, next),
                    "Unsafe crossing: {pos:?} -> {next:?}"
                );
                pos = next;
                if distance(pos, goal) < 0.01 {
                    break;
                }
            }
            assert!(
                distance(pos, goal) < 0.01,
                "Navigation stalled at {pos:?} towards {goal:?}"
            );
        }
    }

    #[test]
    fn bridge_corner_routes_never_skip_a_blocked_short_step() {
        // Captured from the frozen leading raiders in the crowd regression.
        for (from, goal) in [
            ([8.683598, 6.9185166], KEEP.pos()),
            ([9.681058, 2.0831032], KEEP.pos()),
        ] {
            assert!(navigable(from));
            let mut pos = from;
            for _ in 0..200 {
                let next = walk_toward(pos, goal, 0.025 * 0.45);
                assert!(navigable(next) && clear_segment(pos, next));
                pos = next;
            }
            assert!(pos[0] < from[0] - 1., "Bridge leader stalled at {pos:?}");
        }
    }

    #[test]
    fn crowds_clear_every_bridge_from_offset_approaches() {
        for bridge in BRIDGES {
            for direction in [-1., 1.] {
                let goal =
                    nearest_dry_position([bridge.0 as f32 + direction * 3., bridge.1 as f32 + 1.]);
                let mut positions: Vec<_> = (0..16)
                    .map(|i| {
                        nearest_dry_position([
                            bridge.0 as f32 - direction * (0.9 + (i % 4) as f32 * 0.13),
                            bridge.1 as f32 + (i / 4) as f32 * 0.19 - 0.28,
                        ])
                    })
                    .collect();
                for _ in 0..2400 {
                    for (i, pos) in positions.iter_mut().enumerate() {
                        let next = walk_toward(*pos, goal, 0.025 * (0.45 + (i % 3) as f32 * 0.15));
                        assert!(clear_segment(*pos, next));
                        *pos = next;
                    }
                    separate_positions(&mut positions, 0.025);
                    assert!(positions.iter().all(|p| navigable(*p)));
                    // Let units that reached the far bank leave the crossing,
                    // rather than testing sixteen bodies parked on one point.
                    positions.retain(|p| (p[0] - bridge.0 as f32) * direction <= 0.85);
                    if positions.is_empty() {
                        break;
                    }
                }
                assert!(
                    positions.is_empty(),
                    "Crowd stuck at {bridge:?}, direction {direction}: {positions:?}"
                );
            }
        }
    }

    #[test]
    fn mixed_speed_raiders_cross_all_three_bridges_and_continue_attacking() {
        for (bridge, direction) in [(BRIDGES[0], 1.), (BRIDGES[1], -1.), (BRIDGES[2], -1.)] {
            let mut game = tower_raid();
            game.buildings.retain(|b| b.kind == BuildingKind::Keep);
            game.buildings[0].cooldown = 10_000.;
            game.keep_hp = 100_000.;
            for civilian in &mut game.civilians {
                civilian.state = CivilianState::Sheltered;
                civilian.pos = KEEP.pos();
            }
            let prototype = game.enemies[0].clone();
            game.enemies = (0..16)
                .map(|i| Enemy {
                    id: 100 + i,
                    pos: nearest_dry_position([
                        bridge.0 as f32 - direction * (0.9 + (i % 4) as f32 * 0.13),
                        bridge.1 as f32 + (i / 4) as f32 * 0.19 - 0.28,
                    ]),
                    speed: 0.45 + (i % 3) as f32 * 0.15,
                    ..prototype.clone()
                })
                .collect();
            for _ in 0..1800 {
                game.tick(0.025);
                assert!(game.enemies.iter().all(|e| navigable(e.pos)));
            }
            assert_eq!(game.enemies.len(), 16);
            assert!(
                game.enemies
                    .iter()
                    .all(|e| (e.pos[0] - bridge.0 as f32) * direction > 0.7),
                "Enemies must clear {bridge:?}: {:?}",
                game.enemies.iter().map(|e| e.pos).collect::<Vec<_>>()
            );
            assert!(
                game.keep_hp < 100_000.,
                "Raiders must resume attacking after crossing"
            );
        }
    }

    #[test]
    fn a_crowd_does_not_return_to_the_bridge_after_its_tower_is_destroyed() {
        let mut game = tower_raid();
        game.buildings.retain(|b| b.kind == BuildingKind::Keep);
        for civilian in &mut game.civilians {
            civilian.state = CivilianState::Sheltered;
            civilian.pos = KEEP.pos();
        }
        game.keep_hp = 100_000.;
        let original = game.enemies[0].clone();
        game.enemies = (0..12)
            .map(|i| Enemy {
                id: 100 + i,
                pos: [1.80 + (i % 3) as f32 * 0.38, 3. + (i / 3) as f32 * 0.38],
                waypoint: 1,
                speed: 0.65,
                ..original.clone()
            })
            .collect();
        for frame in 0..800 {
            let previous: Vec<_> = game.enemies.iter().map(|e| e.pos).collect();
            game.tick(0.025);
            for (enemy, before) in game.enemies.iter().zip(previous) {
                assert!(navigable(enemy.pos) && clear_segment(before, enemy.pos));
                assert!(
                    frame < 400 || enemy.pos[0] >= 1.68,
                    "Destroyed objectives must not send raiders back onto the bridge: {:?}",
                    enemy.pos
                );
            }
        }
        assert!(
            game.enemies
                .iter()
                .all(|enemy| enemy.pos[0] + enemy.pos[1] > 8.),
            "The entire crowd must advance away from the bridge"
        );
        assert!(game.keep_hp < 100_000.);
    }

    #[test]
    fn raiders_attack_the_nearest_economic_building_too() {
        let mut game = tower_raid();
        for civilian in &mut game.civilians {
            civilian.state = CivilianState::Sheltered;
            civilian.pos = KEEP.pos();
        }
        game.enemies[0].pos = [6., 4.1];
        let farm_id = game.building_at(Cell(6, 3)).unwrap().id;
        advance(&mut game, 2.);
        assert!(game.building_at(Cell(6, 3)).unwrap().damage > 0.);
        assert!(
            matches!(game.enemies[0].attack.as_ref().map(|a| a.target), Some(AttackTarget::Building(id)) if id == farm_id)
        );
        assert_eq!(game.keep_hp, game.max_hp());
    }

    #[test]
    fn attacked_civilians_flee_into_the_keep_and_return_only_when_safe() {
        let mut game = tower_raid();
        let banked_wood = game.stock.wood;
        game.civilians[0].cargo = Stock::new(7, 0, 0);
        let civilian_id = game.civilians[0].id;
        game.civilians[0].pos = [3., 4.];
        game.civilians[0].to_keep = true;
        game.enemies[0].pos = [3.26, 4.];
        game.enemies[0].speed = 0.2;
        game.tick(0.025);
        assert!(
            matches!(game.enemies[0].attack.as_ref().map(|a| a.target), Some(AttackTarget::Civilian(id)) if id == civilian_id)
        );
        advance(&mut game, 0.4);
        assert!(game.civilians[0].hp < CIVILIAN_HP);
        assert_eq!(game.civilians[0].state, CivilianState::Fleeing);
        assert_eq!(
            game.income().wood,
            0,
            "Sheltering workers cannot also produce resources"
        );
        for _ in 0..600 {
            game.tick(0.025);
            assert!(navigable(game.civilians[0].pos));
            if game.civilians[0].state == CivilianState::Sheltered {
                break;
            }
        }
        assert_eq!(game.civilians[0].state, CivilianState::Sheltered);
        assert_eq!(game.civilians[0].pos, KEEP.pos());
        assert_eq!(game.civilians[0].cargo, Stock::default());
        assert_eq!(game.stock.wood, banked_wood + 7);
        assert!(!game.civilians[0].visible());
        game.tick(0.025);
        assert!(
            !matches!(game.enemies[0].attack.as_ref().map(|a| a.target), Some(AttackTarget::Civilian(id)) if id == civilian_id)
        );
        let snapshot = serde_json::to_string(&game).unwrap();
        let restored: Game = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(restored.civilians[0].state, CivilianState::Sheltered);
        assert_eq!(restored.civilians[0].hp, game.civilians[0].hp);
        game.enemies.clear();
        advance(&mut game, 8.);
        assert_eq!(game.civilians[0].state, CivilianState::Working);
        assert!(game.income().wood > 0);
    }

    #[test]
    fn legacy_saves_create_workers_and_accept_old_tower_attack_targets() {
        let mut json = serde_json::to_value(Game::default()).unwrap();
        json.as_object_mut().unwrap().remove("civilians");
        let mut game: Game = serde_json::from_value(json).unwrap();
        game.ensure_civilians();
        assert_eq!(game.civilians.len(), 2);
        let target: AttackTarget = serde_json::from_value(serde_json::json!({"Tower": 4})).unwrap();
        assert!(matches!(target, AttackTarget::Building(4)));
    }

    fn tower_raid() -> Game {
        let mut game = Game::default();
        game.start_wave();
        game.tick(0.025);
        game.spawn_left = 0;
        let enemy = &mut game.enemies[0];
        enemy.approach = None; // This fixture starts after the off-map approach.
        enemy.pos = [2., 3.];
        enemy.waypoint = 3;
        enemy.speed = 0.8;
        enemy.hp = 10_000.;
        enemy.max_hp = 10_000.;
        game.buildings
            .iter_mut()
            .find(|b| b.kind == BuildingKind::Tower)
            .unwrap()
            .cooldown = 10_000.;
        game
    }

    #[test]
    fn raiders_attack_nearby_towers_on_contact_then_resume_the_advance() {
        let mut game = tower_raid();
        let tower_id = game.building_at(Cell(2, 4)).unwrap().id;
        let initial_keep_hp = game.keep_hp;
        let mut reached = false;
        for _ in 0..200 {
            game.tick(0.025);
            let enemy = &game.enemies[0];
            assert!(walkable(Cell(
                enemy.pos[0].round() as i32,
                enemy.pos[1].round() as i32
            )));
            assert_eq!(game.building_at(Cell(2, 4)).unwrap().damage, 0.);
            if matches!(enemy.attack.as_ref().map(|a| a.target), Some(AttackTarget::Building(id)) if id == tower_id)
            {
                assert!(distance(enemy.pos, [2., 4.]) <= BUILDING_REACH);
                reached = true;
                break;
            }
        }
        assert!(
            reached,
            "The nearer watchtower must be targeted before the keep"
        );
        advance(&mut game, 0.25);
        assert_eq!(game.building_at(Cell(2, 4)).unwrap().damage, 0.);
        advance(&mut game, 0.15);
        assert_eq!(game.building_at(Cell(2, 4)).unwrap().damage, 18.);
        assert_eq!(game.keep_hp, initial_keep_hp);
        assert!(
            !game
                .effects
                .iter()
                .any(|effect| effect.kind == EffectKind::Hit),
            "Damaging a building must not emit a hit cross"
        );
        let tower = game
            .buildings
            .iter_mut()
            .find(|b| b.id == tower_id)
            .unwrap();
        tower.damage = tower.max_hp() - 1.;
        advance(&mut game, 1.5);
        assert!(game.building_at(Cell(2, 4)).is_none());
        let bolts = game.bolts.len();
        advance(&mut game, 18.);
        assert!(
            game.keep_hp < initial_keep_hp,
            "A destroyed tower must not strand its attackers"
        );
        assert_eq!(
            game.bolts.len(),
            bolts,
            "A destroyed tower must stop firing"
        );
    }

    #[test]
    fn tower_attacks_recheck_contact_and_cancel_when_the_target_disappears() {
        let mut game = tower_raid();
        game.enemies[0].pos = [2., 3.4];
        game.tick(0.025);
        assert!(matches!(
            game.enemies[0].attack.as_ref().map(|a| a.target),
            Some(AttackTarget::Building(_))
        ));
        game.enemies[0].pos = [2., 3.];
        advance(&mut game, 0.4);
        assert_eq!(game.building_at(Cell(2, 4)).unwrap().damage, 0.);
        assert!(game.sound_cues.is_empty());
        game.demolish(Cell(2, 4)).unwrap();
        game.tick(0.025);
        assert!(game.enemies[0].attack.is_none());
        advance(&mut game, 10.);
        assert!(
            game.buildings.iter().any(|b| b.damage > 0.) || game.keep_hp < game.max_hp(),
            "After demolition raiders must attack another nearby building, not return to the bridge"
        );
    }

    #[test]
    fn raiders_use_bridge_routes_to_reach_towers_on_the_other_bank() {
        let mut game = tower_raid();
        let enemy = &mut game.enemies[0];
        enemy.pos = [0., 5.];
        enemy.waypoint = 1;
        // The tower is visually close, but its bridge detour is too long to
        // take over the march at this point.
        game.tick(0.025);
        assert!(game.enemies[0].pos[1] < 5.);
        assert!(game.enemies[0].attack.is_none());
        let mut reached_tower = false;
        for _ in 0..1200 {
            game.tick(0.025);
            let enemy = &game.enemies[0];
            assert!(walkable(Cell(
                enemy.pos[0].round() as i32,
                enemy.pos[1].round() as i32
            )));
            if matches!(
                enemy.attack.as_ref().map(|a| a.target),
                Some(AttackTarget::Building(_))
            ) {
                reached_tower = true;
                break;
            }
        }
        assert!(reached_tower);
    }

    #[test]
    fn tower_damage_survives_saving_and_repairs_spend_resources_once() {
        let mut game = tower_raid();
        let tower = game
            .buildings
            .iter_mut()
            .find(|b| b.kind == BuildingKind::Tower)
            .unwrap();
        tower.damage = 240.;
        let json = serde_json::to_value(&game).unwrap();
        let mut restored: Game = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(restored.building_at(Cell(2, 4)).unwrap().hp(), 60.);
        let stock = restored.stock;
        restored.repair_at(Cell(2, 4)).unwrap();
        assert_eq!(restored.building_at(Cell(2, 4)).unwrap().hp(), 260.);
        assert_eq!(
            restored.stock,
            Stock::new(stock.wood - 40, stock.food, stock.stone - 25)
        );
        let mut old = json;
        for building in old["buildings"].as_array_mut().unwrap() {
            building.as_object_mut().unwrap().remove("damage");
        }
        let old: Game = serde_json::from_value(old).unwrap();
        assert!(old.buildings.iter().all(|b| b.damage == 0.));
    }

    fn assert_troops_spaced(game: &Game, minimum: f32) {
        for (i, a) in game.guards.iter().enumerate() {
            assert!(walkable(Cell(
                a.pos[0].round() as i32,
                a.pos[1].round() as i32
            )));
            for b in &game.guards[i + 1..] {
                assert!(
                    distance(a.pos, b.pos) >= minimum,
                    "Troops {} and {} overlap: {:?} / {:?}",
                    a.id,
                    b.id,
                    a.pos,
                    b.pos
                );
            }
        }
    }

    #[test]
    fn squads_have_unique_spawn_and_rally_positions_and_can_cross_bridges() {
        let mut game = Game {
            stock: Stock::new(9999, 9999, 9999),
            countdown: 10_000.,
            ..Game::default()
        };
        for kind in [TroopKind::Knight, TroopKind::Archer]
            .into_iter()
            .cycle()
            .take(6)
        {
            game.recruit_troop(kind).unwrap();
        }
        assert_troops_spaced(&game, UNIT_SPACING - 0.01);
        advance(&mut game, 18.);
        assert_troops_spaced(&game, UNIT_SPACING - 0.01);
        let resting: Vec<_> = game.guards.iter().map(|g| g.pos).collect();
        advance(&mut game, 2.);
        assert!(
            game.guards
                .iter()
                .zip(resting)
                .all(|(g, pos)| distance(g.pos, pos) < 0.01),
            "Resting formations must settle without jitter"
        );
        for goal in [Cell(0, 3), Cell(10, 7)] {
            game.rally = goal.pos();
            for _ in 0..1800 {
                game.tick(0.025);
                assert_troops_spaced(&game, 0.25);
            }
            assert!(
                game.guards
                    .iter()
                    .all(|guard| distance(guard.pos, goal.pos()) < 1.5),
                "Every troop must make it across the bridge to {goal:?}: {:?}",
                game.guards.iter().map(|g| g.pos).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn overlapping_troops_from_old_saves_separate_during_combat() {
        let mut game = duel(TroopKind::Knight, 0.6);
        game.stock = Stock::new(9999, 9999, 9999);
        while game.used() < game.capacity() {
            game.recruit_troop(TroopKind::Knight).unwrap();
        }
        for guard in &mut game.guards {
            guard.pos = [3., 4.];
            guard.hp = 10_000.;
        }
        game.enemies[0].hp = 10_000.;
        game.enemies[0].max_hp = 10_000.;
        advance(&mut game, 8.);
        assert_troops_spaced(&game, 0.33);
        assert!(
            game.enemies[0].hp < 10_000.,
            "Crowd avoidance must still permit melee contact"
        );
    }

    fn duel(kind: TroopKind, gap: f32) -> Game {
        let mut game = Game::default();
        game.buildings
            .retain(|building| building.kind == BuildingKind::Keep);
        // Isolate troop combat from the main castle's supporting arrows.
        game.buildings[0].cooldown = 10_000.;
        game.recruit_troop(kind).unwrap();
        game.guards[0].pos = [3., 4.];
        game.rally = [3., 4.];
        game.phase = Phase::Battle;
        game.wave = 1;
        game.enemies.push(Enemy {
            approach: None,
            id: 90,
            pos: [3. + gap, 4.],
            lane: 0,
            waypoint: 4,
            hp: 1000.,
            max_hp: 1000.,
            speed: 0.,
            cooldown: 0.,
            elite: false,
            runner: false,
            heading: [-1., 0.],
            attack: None,
            hit_flash: 0.,
            moving: false,
        });
        game
    }
    #[test]
    fn melee_requires_contact_and_swing_windup() {
        let mut game = duel(TroopKind::Knight, 0.6);
        advance(&mut game, 0.2);
        assert_eq!(game.enemies[0].hp, 1000.);
        assert_eq!(game.guards[0].hp, 120.);
        game.guards[0].pos = [3., 4.];
        game.enemies[0].pos = [3.2, 4.];
        game.tick(0.025);
        assert!(game.guards[0].attack.is_some() && game.enemies[0].attack.is_some());
        advance(&mut game, 0.25);
        assert_eq!(game.enemies[0].hp, 1000.);
        advance(&mut game, 0.15);
        assert_eq!(game.enemies[0].hp, 976.);
        assert_eq!(game.guards[0].hp, 110.);
        assert!(
            game.effects
                .iter()
                .any(|effect| effect.kind == EffectKind::Hit)
        );
    }
    #[test]
    fn melee_cannot_hit_a_target_that_left_reach_during_windup() {
        let mut game = duel(TroopKind::Knight, 0.2);
        game.tick(0.025);
        game.enemies[0].pos = [4., 4.];
        advance(&mut game, 0.4);
        assert_eq!(game.enemies[0].hp, 1000.);
        assert_eq!(game.guards[0].hp, 120.);
    }
    #[test]
    fn archers_retreat_out_of_minimum_range_before_drawing_and_resume_after_loading() {
        let mut game = duel(TroopKind::Archer, 0.45);
        game.tick(0.025);
        assert!(game.guards[0].retreating && game.guards[0].moving);
        assert!(game.guards[0].attack.is_none() && game.bolts.is_empty());
        assert!(distance(game.guards[0].pos, game.enemies[0].pos) > 0.45);
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let mut fired = false;
        for _ in 0..100 {
            let before = game.guards[0].pos;
            game.tick(0.025);
            restored.tick(0.025);
            assert!(navigable(game.guards[0].pos) && clear_segment(before, game.guards[0].pos));
            assert!(distance(before, game.guards[0].pos) <= 0.025 * 0.9 + 0.0001);
            if let Some(attack) = &game.guards[0].attack {
                assert!(
                    distance(game.guards[0].pos, game.enemies[0].pos) >= ARCHER_RETREAT_DISTANCE
                );
                assert!(!game.guards[0].retreating);
                fired |= attack.released;
            }
        }
        assert!(fired && game.enemies[0].hp < 1000.);
        assert_eq!(
            serde_json::to_string(&game).unwrap(),
            serde_json::to_string(&restored).unwrap()
        );
    }

    #[test]
    fn archers_can_answer_pursuers_after_retreating_beyond_their_patrol_radius() {
        let mut game = duel(TroopKind::Archer, 0.45);
        game.rally = [2., 4.];
        game.guards[0].pos = [6.5, 5.];
        game.enemies[0].pos = [6.95, 5.];
        advance(&mut game, 2.5);
        assert!(distance(game.guards[0].pos, game.rally) > 3.2);
        assert!(
            game.enemies[0].hp < 1000.,
            "A safely separated archer should fire instead of walking back into the pursuer"
        );
        // A new explicit move command takes priority over automatic evasion.
        game.guards[0].retreating = true;
        let id = game.guards[0].id;
        game.move_guards(&[id], Cell(6, 4)).unwrap();
        game.tick(0.025);
        assert!(!game.guards[0].retreating);
        assert!(game.guards[0].order.as_ref().unwrap().travelling);
    }

    #[test]
    fn approaching_enemies_interrupt_an_archers_draw_even_when_aimed_elsewhere() {
        for second_enemy in [false, true] {
            let mut game = duel(TroopKind::Archer, 1.5);
            game.tick(0.025);
            advance(&mut game, 0.35);
            assert!(game.guards[0].attack.is_some());
            if second_enemy {
                let mut close = game.enemies[0].clone();
                close.id += 1;
                close.pos = [3.35, 4.];
                game.enemies.push(close);
            } else {
                game.enemies[0].pos = [3.35, 4.];
            }
            game.tick(0.075); // Cross the release time with an enemy inside the dead zone.
            assert!(game.guards[0].attack.is_none() && game.guards[0].retreating);
            assert!(
                game.bolts.is_empty()
                    && game
                        .sound_cues
                        .iter()
                        .all(|cue| cue.kind != CombatSound::Arrow)
            );
            assert!(game.enemies.iter().all(|enemy| enemy.hp == 1000.));
        }
    }

    #[test]
    fn boxed_in_archers_take_melee_damage_without_firing_at_point_blank_range() {
        let mut game = duel(TroopKind::Archer, 0.2);
        for (i, pos) in [[2.8, 4.], [3., 3.8], [3., 4.2]].into_iter().enumerate() {
            let mut enemy = game.enemies[0].clone();
            enemy.id += i as u64 + 1;
            enemy.pos = pos;
            game.enemies.push(enemy);
        }
        advance(&mut game, 0.5);
        assert!(game.guards[0].hp < TroopKind::Archer.max_hp());
        assert!(game.guards[0].retreating && game.guards[0].attack.is_none());
        assert!(game.bolts.is_empty());
        assert!(game.enemies.iter().all(|enemy| enemy.hp == 1000.));
    }

    #[test]
    fn archer_evasion_keeps_feet_dry_and_avoids_buildings_and_allies() {
        let mut game = duel(TroopKind::Archer, 0.4);
        for (mut pos, threat) in [
            ([1., 3.], [1.2, 3.]),
            ([2., 4.], [2.2, 4.]),
            ([0., 0.], [0.2, 0.]),
        ] {
            game.enemies[0].pos = threat;
            for _ in 0..80 {
                let next = archer_retreat_step(pos, &game.enemies, &[], &[], 1, 0.025 * 0.9);
                assert!(navigable(next) && clear_segment(pos, next));
                assert!(distance(next, threat) >= distance(pos, threat) - 0.0001);
                pos = next;
            }
        }
        game.enemies[0].pos = [3.4, 4.];
        let allies = [(2, [2.6, 4.])];
        let next = archer_retreat_step([3., 4.], &game.enemies, &[], &allies, 1, 0.1);
        assert!(distance(next, allies[0].1) >= UNIT_SPACING);
        let mut blocker = game.buildings[0].clone();
        blocker.cell = Cell(2, 4);
        let next = archer_retreat_step([2.7, 4.], &game.enemies, &[blocker], &[], 1, 0.1);
        assert!(distance(next, [2., 4.]) >= BUILDING_REACH);
    }

    #[test]
    fn main_castle_shoots_nearest_raider_with_height_cooldown_and_projectile_damage() {
        let mut game = duel(TroopKind::Knight, 1.5);
        game.guards.clear();
        game.buildings[0].cooldown = 0.;
        game.enemies[0].pos = [5., 7.];
        let mut farther = game.enemies[0].clone();
        farther.id += 1;
        farther.pos = [7.5, 5.];
        game.enemies.push(farther);
        game.tick(0.025);
        assert_eq!(game.bolts.len(), 1);
        let bolt = &game.bolts[0];
        assert_eq!(bolt.origin, KEEP.pos());
        assert_eq!(bolt.start_height, 60.);
        assert_eq!(bolt.target, game.enemies[0].id);
        assert_eq!(game.enemies[0].hp, 1000.);
        assert!(
            game.sound_cues
                .iter()
                .any(|cue| cue.kind == CombatSound::Arrow && cue.pos == KEEP.pos())
        );
        advance(&mut game, 0.2);
        assert_eq!(
            game.enemies[0].hp, 1000.,
            "Damage waits for the arrow to arrive"
        );
        advance(&mut game, 0.9);
        assert_eq!(game.enemies[0].hp, 982.);
        assert_eq!(game.enemies[1].hp, 1000.);
        assert!(
            game.bolts.is_empty(),
            "The castle must wait out its firing cooldown"
        );
        game.enemies
            .iter_mut()
            .for_each(|enemy| enemy.pos = [10., 0.]);
        advance(&mut game, 1.5);
        assert!(
            game.bolts.is_empty(),
            "The castle must not fire outside its range"
        );
    }

    #[test]
    fn archer_releases_arrow_after_drawing_and_damage_waits_for_arrival() {
        let mut game = duel(TroopKind::Archer, 1.5);
        game.tick(0.025);
        advance(&mut game, 0.35);
        assert!(game.bolts.is_empty());
        advance(&mut game, 0.15);
        assert_eq!(game.bolts.len(), 1);
        assert_eq!(game.enemies[0].hp, 1000.);
        let snapshot = serde_json::to_string(&game).unwrap();
        let mut restored: Game = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(restored.guards[0].kind, TroopKind::Archer);
        advance(&mut game, 0.2);
        assert_eq!(game.enemies[0].hp, 1000.);
        advance(&mut game, 0.4);
        advance(&mut restored, 0.6);
        assert_eq!(game.enemies[0].hp, 982.);
        assert_eq!(game.enemies[0].hp, restored.enemies[0].hp);
        assert_eq!(game.guards[0].hp, 70.);
    }
    #[test]
    fn combat_sounds_follow_release_and_do_not_replay_after_loading() {
        for (troop, gap, sound) in [
            (TroopKind::Archer, 1.5, CombatSound::Arrow),
            (TroopKind::Knight, 0.2, CombatSound::Sword),
        ] {
            let mut game = duel(troop, gap);
            let mut count = 0;
            for frame in 0..32 {
                game.tick(0.025);
                let friendly_cues: Vec<_> = game
                    .sound_cues
                    .iter()
                    .filter(|cue| cue.pos == [3., 4.])
                    .collect();
                if frame < 12 {
                    assert!(friendly_cues.is_empty(), "Windup must be silent");
                }
                for cue in friendly_cues {
                    assert_eq!(cue.kind, sound);
                    count += 1;
                }
            }
            assert_eq!(count, 1, "Each attack releases its sound only once");
            // Pending one-shot events are excluded even when saving mid-frame.
            game.sound_cues.push(SoundCue {
                kind: sound,
                pos: [3., 4.],
            });
            let snapshot = serde_json::to_string(&game).unwrap();
            let mut restored: Game = serde_json::from_str(&snapshot).unwrap();
            assert!(restored.sound_cues.is_empty());
            restored.tick(0.025);
            assert!(restored.sound_cues.is_empty());
        }
        let mut game = duel(TroopKind::Knight, 0.2);
        game.tick(0.025);
        game.enemies[0].pos = [4., 4.];
        for _ in 0..20 {
            game.tick(0.025);
            assert!(
                game.sound_cues.is_empty(),
                "A missed melee hit must not sound like contact"
            );
        }
    }
    #[test]
    fn dead_troops_leave_a_short_falling_pose_even_on_victory() {
        let mut game = duel(TroopKind::Knight, 0.2);
        game.wave = LAST_WAVE;
        game.enemies[0].hp = 1.;
        advance(&mut game, 0.5);
        assert!(game.enemies.is_empty());
        assert_eq!(game.phase, Phase::Won);
        assert_eq!(game.casualties.len(), 1);
        let elapsed = game.elapsed;
        advance(&mut game, 1.);
        assert!(game.casualties.is_empty());
        assert_eq!(game.elapsed, elapsed);
    }
    #[test]
    fn old_saves_default_existing_troops_to_knights() {
        let game = duel(TroopKind::Knight, 1.);
        let mut json = serde_json::to_value(game).unwrap();
        for key in [
            "kind",
            "attack",
            "hit_flash",
            "moving",
            "order",
            "regen_delay",
            "retreating",
        ] {
            json["guards"][0].as_object_mut().unwrap().remove(key);
        }
        json.as_object_mut().unwrap().remove("casualties");
        let restored: Game = serde_json::from_value(json).unwrap();
        assert_eq!(restored.guards[0].kind, TroopKind::Knight);
        assert!(restored.guards[0].order.is_none());
        assert_eq!(restored.guards[0].regen_delay, 0.);
        assert!(!restored.guards[0].retreating);
        assert!(restored.casualties.is_empty());
    }
    fn advance(g: &mut Game, seconds: f32) {
        for _ in 0..(seconds * 20.) as usize {
            g.tick(0.05);
        }
    }
    #[test]
    fn river_crossings_keep_all_three_approaches_and_worker_routes_connected() {
        let mut bends = 0;
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let cell = Cell(x, y);
                if !is_river(cell) {
                    continue;
                }
                let connections = river_connections(cell);
                assert!(
                    matches!(connections.count_ones(), 2 | 3),
                    "Broken river at {cell:?}"
                );
                if matches!(connections, 5 | 6 | 9 | 10) {
                    bends += 1;
                }
            }
        }
        assert!(
            bends >= 10,
            "The channels should meander through the landscape"
        );
        for (lane, bridge) in BRIDGES.into_iter().enumerate() {
            assert_eq!(terrain(bridge), Land::Bridge);
            assert_eq!(river_connections(bridge), 12, "Bridges need straight banks");
            let path = navigation_path(ENEMY_ENTRIES[lane], KEEP);
            assert!(path.contains(&bridge));
            assert_eq!(
                path.iter()
                    .filter(|&&cell| terrain(cell) == Land::Bridge)
                    .count(),
                1
            );
        }
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let start = Cell(x, y);
                if !walkable(start) {
                    assert!(navigation_path(start, KEEP).is_empty());
                    continue;
                }
                let path = navigation_path(start, KEEP);
                assert_eq!(path.first(), Some(&start));
                assert_eq!(path.last(), Some(&KEEP));
                assert!(path.iter().copied().all(walkable));
                assert!(path.windows(2).all(|step| {
                    (step[0].0 - step[1].0).abs() + (step[0].1 - step[1].1).abs() == 1
                }));
            }
        }
        assert!(navigation_path(Cell(0, 1), KEEP).contains(&BRIDGES[0]));
        assert!(navigation_path(Cell(10, 1), KEEP).contains(&BRIDGES[2]));
    }
    #[test]
    fn guards_reach_both_banks_without_entering_water() {
        // Exercise the full route without a timed raid killing the test troop.
        let mut g = Game {
            countdown: 10_000.,
            ..Game::default()
        };
        g.recruit_troop(TroopKind::Knight).unwrap();
        for destination in [Cell(0, 3), Cell(10, 7), Cell(10, 1), KEEP] {
            g.rally = destination.pos();
            for _ in 0..1000 {
                g.tick(0.025);
                let pos = g.guards[0].pos;
                assert!(walkable(Cell(pos[0].round() as i32, pos[1].round() as i32)));
            }
            assert!(distance(g.guards[0].pos, destination.pos()) < 0.25);
        }
    }
    #[test]
    fn invalid_build_never_spends_resources() {
        let mut g = Game::default();
        let before = g.stock;
        for cell in [Cell(-1, 0), KEEP, Cell(1, 3), Cell(1, 4), Cell(0, 0)] {
            assert!(g.build(BuildingKind::Tower, cell).is_err());
        }
        assert_eq!(g.stock, before);
        assert!(g.build(BuildingKind::Quarry, Cell(1, 0)).is_ok());
        assert_eq!(g.stock.wood, before.wood - 60);
    }
    #[test]
    fn former_paths_are_buildable_and_raiders_attack_structures_placed_there() {
        let mut game = Game {
            stock: Stock::new(9999, 9999, 9999),
            ..Game::default()
        };
        for cell in [
            Cell(0, 3),
            Cell(2, 3),
            Cell(3, 3),
            Cell(3, 4),
            Cell(3, 5),
            Cell(4, 5),
            Cell(10, 7),
            Cell(9, 7),
            Cell(7, 7),
            Cell(6, 6),
            Cell(7, 5),
            Cell(6, 5),
        ] {
            assert_eq!(terrain(cell), Land::Meadow);
            for kind in [BuildingKind::House, BuildingKind::Farm, BuildingKind::Tower] {
                assert!(
                    game.can_build(kind, cell).is_ok(),
                    "{kind:?} should be allowed at {cell:?}"
                );
            }
        }
        let site = Cell(2, 3);
        game.build(BuildingKind::Tower, site).unwrap();
        for building in &mut game.buildings {
            building.cooldown = 10_000.;
        }
        game.start_wave();
        game.wave_entries = [0, 1, 2]; // This fixture attacks the western tower.
        game.tick(0.025);
        game.spawn_left = 0;
        game.enemies[0].speed = 0.8;
        advance(&mut game, 8.); // Includes walking in from the outer woods.
        assert!(game.building_at(site).unwrap().damage > 0.);
        assert_eq!(game.keep_hp, game.max_hp());
    }
    #[test]
    fn quarries_use_clear_ground_beside_mountains_without_replacing_them() {
        let mut game = Game::default();
        let before = game.stock;
        for cell in [
            Cell(0, 1),
            Cell(0, 2),
            Cell(3, 4),
            Cell(1, 2),
            Cell(4, 4),
            Cell(0, 0),
        ] {
            assert!(
                game.build(BuildingKind::Quarry, cell).is_err(),
                "Invalid quarry at {cell:?}"
            );
        }
        assert_eq!(game.stock, before);
        // A diagonal foothill and an orthogonal foothill are both supported.
        assert!(game.can_build(BuildingKind::Quarry, Cell(1, 0)).is_ok());
        assert!(game.can_build(BuildingKind::Quarry, Cell(8, 0)).is_ok());
        assert!(game.can_build(BuildingKind::Quarry, Cell(0, 3)).is_ok());
        game.build(BuildingKind::Quarry, Cell(1, 0)).unwrap();
        assert_eq!(terrain(Cell(0, 1)), Land::Stone);
        assert!(game.building_at(Cell(0, 1)).is_none());
        assert!(game.can_build(BuildingKind::Quarry, Cell(1, 0)).is_err());
    }
    #[test]
    fn building_on_any_enemy_entry_keeps_spawning_on_empty_ground_on_that_bank() {
        for (lane, entry) in ENEMY_ENTRIES.into_iter().enumerate() {
            let mut game = Game::default();
            game.build(BuildingKind::House, entry).unwrap();
            game.start_wave();
            let selected = game.wave_entries.iter().position(|&i| i == lane).unwrap();
            game.wave_entries.swap(0, selected);
            game.tick(0.025);
            let enemy = &game.enemies[0];
            let arrival = enemy.approach.unwrap();
            let cell = Cell(arrival[0].round() as i32, arrival[1].round() as i32);
            assert_eq!(enemy.lane, lane);
            assert_ne!(cell, entry);
            assert!(game.building_at(cell).is_none());
            assert!(navigable(arrival));
            assert!(!Cell(enemy.pos[0].round() as i32, enemy.pos[1].round() as i32).inside());
            assert!(
                navigation_path(cell, entry)
                    .iter()
                    .all(|&c| terrain(c) != Land::Bridge)
            );
        }
    }
    #[test]
    fn waves_choose_distinct_random_entries_once_and_keep_the_same_total_force() {
        let mut combinations: [std::collections::HashSet<usize>; LAST_WAVE as usize] =
            std::array::from_fn(|_| std::collections::HashSet::new());
        for seed in 0..64 {
            let mut game = Game {
                wave_rng: seed,
                ..Game::default()
            };
            for wave in 1..=LAST_WAVE {
                game.phase = Phase::Planning;
                game.enemies.clear();
                let previous_rng = game.wave_rng;
                game.start_wave();
                assert_ne!(game.wave_rng, previous_rng);
                let entries = game.wave_entries;
                let rng = game.wave_rng;
                game.start_wave(); // Repeated requests during battle cannot reroll.
                assert_eq!(game.wave_entries, entries);
                assert_eq!(game.wave_rng, rng);
                let mut counts = [0_u32; ENEMY_ENTRIES.len()];
                while game.spawn_left > 0 {
                    game.spawn_clock = 0.;
                    game.tick(0.001);
                    let enemy = game.enemies.last().unwrap();
                    counts[enemy.lane] += 1;
                    assert!(enemy.approach.is_some_and(navigable));
                    assert!(
                        !Cell(enemy.pos[0].round() as i32, enemy.pos[1].round() as i32).inside()
                    );
                    assert_eq!(game.wave_entries, entries);
                }
                let active = if wave < 4 {
                    1
                } else if wave < THIRD_FRONT_WAVE {
                    2
                } else {
                    3
                };
                let forces: Vec<_> = counts.into_iter().filter(|&n| n > 0).collect();
                assert_eq!(forces.len(), active);
                assert_eq!(forces.iter().sum::<u32>(), 5 + wave * 2);
                assert!(forces.iter().max().unwrap() - forces.iter().min().unwrap() <= 1);
                let mask = counts.iter().enumerate().fold(0, |mask, (lane, &count)| {
                    mask | if count > 0 { 1 << lane } else { 0 }
                });
                combinations[wave as usize - 1].insert(mask);
            }
        }
        for (i, choices) in combinations.into_iter().enumerate() {
            let expected = if i < 3 {
                vec![1, 2, 4]
            } else if i < 5 {
                vec![3, 5, 6]
            } else {
                vec![7]
            };
            assert_eq!(
                choices,
                expected.into_iter().collect(),
                "Every valid subset must be possible in wave {}",
                i + 1
            );
        }
    }

    #[test]
    fn every_front_walks_from_outside_without_snapping_or_spawning_on_the_board() {
        for lane in 0..ENEMY_ENTRIES.len() {
            let mut game = Game::default();
            game.buildings.retain(|b| b.kind == BuildingKind::Keep);
            game.civilians.clear();
            game.start_wave();
            let selected = game.wave_entries.iter().position(|&i| i == lane).unwrap();
            game.wave_entries.swap(0, selected);
            game.tick(0.025);
            game.spawn_left = 0;
            assert_eq!(game.enemies[0].lane, lane);
            assert!(game.enemies[0].approach.is_some());
            let initial = game.enemies[0].pos;
            assert!(if lane == 0 {
                initial[0] < -1.5
            } else {
                initial[0] > MAP_SIZE as f32 + 0.5
            });
            for _ in 0..400 {
                let previous = game.enemies[0].pos;
                game.tick(0.025);
                let enemy = &game.enemies[0];
                assert!(distance(previous, enemy.pos) <= enemy.speed * 0.025 + 0.0001);
                if enemy.approach.is_none() {
                    break;
                }
            }
            assert!(game.enemies[0].approach.is_none());
            assert!(navigable(game.enemies[0].pos));
            assert_eq!(game.keep_hp, game.max_hp());
        }
    }

    #[test]
    fn northeastern_raiders_cross_the_bridge_and_reach_the_keep_on_dry_ground() {
        let mut game = Game {
            wave: THIRD_FRONT_WAVE - 1,
            ..Game::default()
        };
        game.buildings
            .retain(|building| building.kind == BuildingKind::Keep);
        game.civilians.clear();
        game.start_wave();
        game.wave_entries = [0, 1, 2]; // Spawn the stronger northeastern raider for this crossing.
        game.tick(0.025);
        assert_eq!(game.enemies[0].lane, 2);
        game.spawn_left = 0;
        let mut crossed = false;
        let hp = game.keep_hp;
        for _ in 0..1600 {
            let previous = game.enemies[0].pos;
            game.tick(0.025);
            let pos = game.enemies[0].pos;
            if navigable(previous) {
                assert!(navigable(pos) && clear_segment(previous, pos));
            } else {
                assert!(game.enemies[0].approach.is_some() || navigable(pos));
                assert!(distance(previous, pos) <= game.enemies[0].speed * 0.025 + 0.0001);
            }
            crossed |= Cell(pos[0].round() as i32, pos[1].round() as i32) == BRIDGES[2];
            if game.keep_hp < hp {
                break;
            }
        }
        assert!(
            crossed,
            "The new approach must actually cross the northeastern bridge"
        );
        assert!(
            game.keep_hp < hp,
            "Raiders must reach their target without getting stuck at the bridge"
        );
        assert!(
            !game
                .effects
                .iter()
                .any(|effect| effect.kind == EffectKind::Hit && effect.pos == KEEP.pos()),
            "Damaging the main castle must not emit a hit cross"
        );
    }
    #[test]
    fn construction_and_population_gate_production() {
        let mut g = Game::default();
        g.build(BuildingKind::Quarry, Cell(1, 0)).unwrap();
        assert_eq!(g.income().stone, 0);
        advance(&mut g, 5.1);
        assert_eq!(
            g.stock.stone, 100,
            "Production must be hauled before it is spendable"
        );
        let quarry = g.building_at(Cell(1, 0)).unwrap().id;
        let worker = g.civilians.iter().find(|c| c.home == quarry).unwrap();
        assert_eq!(worker.cargo.stone + worker.stockpile.stone, 8);
        assert_eq!(g.income().stone, 8);
        advance(&mut g, 30.);
        assert!(
            g.stock.stone >= 108,
            "The quarry worker must deliver across the bridge"
        );
        g.stock = Stock::new(9999, 9999, 9999);
        while g.used() < g.capacity() {
            g.recruit_troop(TroopKind::Knight).unwrap();
        }
        assert!(g.recruit_troop(TroopKind::Knight).is_err());
        assert!(g.demolish(Cell(7, 6)).is_err());
    }
    #[test]
    fn workers_use_completed_nearby_castles_and_credit_each_delivery_once() {
        let mut game = Game::default();
        game.build(BuildingKind::Depot, Cell(3, 6)).unwrap();
        let depot = game.building_at(Cell(3, 6)).unwrap().id;
        let keep = game.building_at(KEEP).unwrap().id;
        let home = game.civilians[0].pos;
        assert_eq!(nearest_dropoff(&game.buildings, home).unwrap().id, keep);
        game.buildings
            .iter_mut()
            .find(|b| b.id == depot)
            .unwrap()
            .construction = 0.;
        game.civilians[0].stockpile = Stock::new(12, 0, 0);
        let before = game.stock;
        game.update_civilians(0.025);
        assert_eq!(game.civilians[0].dropoff, Some(depot));
        assert_eq!(game.civilians[0].cargo.wood, 12);
        assert_eq!(game.stock, before);
        for _ in 0..200 {
            game.update_civilians(0.025);
            assert!(navigable(game.civilians[0].pos));
            if game.civilians[0].cargo == Stock::default() {
                break;
            }
        }
        assert!(distance(game.civilians[0].pos, Cell(3, 6).pos()) < 0.03);
        assert_eq!(
            game.stock,
            Stock::new(before.wood + 12, before.food, before.stone)
        );
        for _ in 0..400 {
            game.update_civilians(0.025);
        }
        assert_eq!(game.stock.wood, before.wood + 12);
        assert!(distance(game.civilians[0].pos, home) < 0.03);
    }

    #[test]
    fn dropoff_choice_uses_walking_distance_across_river_banks() {
        let mut game = Game::default();
        game.build(BuildingKind::Depot, Cell(0, 6)).unwrap();
        let depot = game.buildings.last_mut().unwrap();
        depot.construction = 0.;
        let origin = Cell(2, 6).pos();
        assert!(distance(origin, depot.cell.pos()) < distance(origin, KEEP.pos()));
        assert_eq!(
            nearest_dropoff(&game.buildings, origin).unwrap().kind,
            BuildingKind::Keep
        );
    }

    #[test]
    fn losing_a_dropoff_reroutes_the_intact_load_to_the_main_castle() {
        for demolished in [false, true] {
            let mut game = Game::default();
            game.build(BuildingKind::Depot, Cell(3, 6)).unwrap();
            let depot = game.buildings.last_mut().unwrap();
            depot.construction = 0.;
            let id = depot.id;
            game.civilians[0].cargo = Stock::new(12, 0, 0);
            game.civilians[0].to_keep = true;
            game.civilians[0].dropoff = Some(id);
            if demolished {
                game.demolish(Cell(3, 6)).unwrap();
            } else {
                let depot = game.buildings.last_mut().unwrap();
                depot.damage = depot.max_hp();
                game.tick(0.025);
            }
            let before = game.stock;
            game.update_civilians(0.025);
            assert_eq!(
                game.civilians[0].dropoff,
                Some(game.building_at(KEEP).unwrap().id)
            );
            assert_eq!(game.civilians[0].cargo.wood, 12);
            for _ in 0..600 {
                game.update_civilians(0.025);
                assert!(navigable(game.civilians[0].pos));
                if game.civilians[0].cargo == Stock::default() {
                    break;
                }
            }
            assert_eq!(game.stock.wood, before.wood + 12);
            assert!(distance(game.civilians[0].pos, KEEP.pos()) < 0.03);
        }
    }

    #[test]
    fn upgrades_require_age_and_apply_bonuses() {
        let mut g = Game {
            stock: Stock::new(9999, 9999, 9999),
            ..Game::default()
        };
        assert!(g.upgrade(Cell(2, 4)).is_err());
        g.upgrade(KEEP).unwrap();
        g.upgrade(Cell(2, 4)).unwrap();
        assert_eq!(g.age, 2);
        assert_eq!(g.income().wood, 24);
        assert_eq!(g.building_at(Cell(2, 4)).unwrap().level, 2);
    }
    #[test]
    fn unreinforced_keep_loses_to_the_final_wave_and_freezes() {
        let mut g = Game::default();
        g.buildings.retain(|b| b.kind == BuildingKind::Keep);
        g.wave = LAST_WAVE - 1;
        g.start_wave();
        advance(&mut g, 100.);
        assert_eq!(g.phase, Phase::Lost);
        let elapsed = g.elapsed;
        g.tick(1.);
        assert_eq!(g.elapsed, elapsed);
    }
    #[test]
    fn defenses_complete_campaign() {
        let mut g = Game {
            stock: Stock::new(9999, 9999, 9999),
            ..Game::default()
        };
        g.upgrade(KEEP).unwrap();
        g.upgrade(KEEP).unwrap();
        for c in [
            Cell(0, 4),
            Cell(2, 2),
            Cell(4, 4),
            Cell(4, 6),
            Cell(6, 4),
            Cell(7, 4),
            Cell(9, 6),
            Cell(9, 5),
        ] {
            g.build(BuildingKind::Tower, c).unwrap();
        }
        advance(&mut g, 4.);
        let cells: Vec<_> = g
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Tower)
            .map(|b| b.cell)
            .collect();
        for c in cells {
            g.upgrade(c).unwrap();
            g.upgrade(c).unwrap();
        }
        for _ in 0..LAST_WAVE {
            g.start_wave();
            for _ in 0..3000 {
                g.tick(0.05);
                if g.phase != Phase::Battle {
                    break;
                }
            }
        }
        assert_eq!(g.phase, Phase::Won);
        assert!(g.kills > 80);
        assert!(g.keep_hp > 0.);
    }
    #[test]
    fn affordable_economy_and_defense_strategy_can_win() {
        let mut g = Game::default();
        g.build(BuildingKind::Quarry, Cell(1, 0)).unwrap();
        g.build(BuildingKind::Lumber, Cell(3, 7)).unwrap();
        let tower_sites = [Cell(0, 4), Cell(4, 4), Cell(6, 4), Cell(7, 4), Cell(9, 6)];
        // A basic player strategy, with the actual starting budget and timed income.
        for step in 0..24000 {
            if step % 20 == 0 {
                if g.age < 3 && g.stock.covers(g.upgrade_cost(KEEP)) {
                    let _ = g.upgrade(KEEP);
                }
                for cell in tower_sites {
                    if g.building_at(cell).is_none() {
                        let _ = g.build(BuildingKind::Tower, cell);
                        break;
                    }
                }
                let upgrade = g
                    .buildings
                    .iter()
                    .find(|b| {
                        b.kind == BuildingKind::Tower && b.level < g.age && b.construction <= 0.
                    })
                    .map(|b| b.cell);
                if let Some(cell) = upgrade {
                    let _ = g.upgrade(cell);
                }
                if g.keep_hp < g.max_hp() - 200. {
                    let _ = g.repair_at(KEEP);
                }
            }
            g.tick(0.05);
            if g.finished() {
                break;
            }
        }
        assert_eq!(g.phase, Phase::Won, "wave {} / hp {}", g.wave, g.keep_hp);
        assert!(g.stock.wood >= 0 && g.stock.food >= 0 && g.stock.stone >= 0);
    }
    #[test]
    fn snapshot_round_trip_resumes_same_simulation() {
        let mut a = Game::default();
        a.start_wave();
        advance(&mut a, 7.);
        let json = serde_json::to_string(&a).unwrap();
        let mut b: Game = serde_json::from_str(&json).unwrap();
        advance(&mut a, 5.);
        advance(&mut b, 5.);
        assert_eq!(a.kills, b.kills);
        assert_eq!(a.keep_hp, b.keep_hp);
        assert_eq!(a.stock, b.stock);
        assert_eq!(a.enemies.len(), b.enemies.len());
    }
}
