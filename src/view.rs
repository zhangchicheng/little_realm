use crate::camera::{self, HudCamera, MapCamera, MapView};
use crate::{
    animation::{Clip, Flipbook},
    game::*,
};
use bevy::{
    camera::visibility::RenderLayers,
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    math::Affine2,
    prelude::*,
    sprite::{Anchor, BorderRect, SpriteImageMode, TextureSlicer},
    text::{FontSource, TextLayoutInfo},
};
use std::collections::{HashMap, HashSet};

pub use crate::palette::{ACCENT, ENEMY_COLOR, INK, KNIGHT_COLOR, MUTED, PAPER};
// One source pixel has the same world size for every scene asset. UI sprites
// retain their separate, deliberately large HUD layout.
pub const ART_SCALE: f32 = 104. / 256.;
const BUILDING_SIZE: f32 = 256. * ART_SCALE;
const BUILDING_FOOT_OFFSET: f32 = 64. * ART_SCALE;
const ACTOR_SIZE: f32 = 80. * ART_SCALE;
const ACTOR_FOOT_OFFSET: f32 = 16. * ART_SCALE;
const HUD_ICON_SIZE: f32 = 90.;
const HUD_LEFT_COLUMN_X: f32 = -650.;
pub const PALETTE_TOGGLE_POSITION: Vec2 =
    Vec2::new(HUD_LEFT_COLUMN_X + 2. * PALETTE_SPACING, -350.);
// All build controls retain a roughly 64-unit visible frame.
const PALETTE_FRAME_SIZE: f32 = 64.;
const PALETTE_PANEL_SIZE: f32 = 76.;
const ROLE_GLYPH_SIZE: f32 = 64.;
const PALETTE_SPACING: f32 = 80.;
const PALETTE_ITEM_SECONDS: f32 = 0.22;
const PALETTE_STAGGER_SECONDS: f32 = 0.055;
const PALETTE_DURATION: f32 =
    PALETTE_ITEM_SECONDS + (BuildingKind::BUILDABLE.len() - 1) as f32 * PALETTE_STAGGER_SECONDS;
pub const TOP_ROW_Y: f32 = 374.;
const CONTROL_ROW_Y: f32 = TOP_ROW_Y;
pub const PAUSE_POSITION: Vec2 = Vec2::new(435., CONTROL_ROW_Y);
pub const SPEED_POSITION: Vec2 = Vec2::new(515., CONTROL_ROW_Y);
pub const WAVE_POSITION: Vec2 = Vec2::new(625., CONTROL_ROW_Y);
pub const BUILDING_ACTIONS: [(Action, &str, Vec2); 3] = [
    (Action::Upgrade, "", Vec2::new(-80., 0.)),
    (Action::Repair, "+", Vec2::ZERO),
    (Action::Demolish, "x", Vec2::new(80., 0.)),
];
const BUILDING_ACTION_SIZE: Vec2 = Vec2::new(72., 64.);

pub fn building_action_position(
    game: &Game,
    cell: Cell,
    action: Action,
    map: &MapView,
    window: Vec2,
) -> Option<Vec2> {
    game.building_at(cell)?;
    let show_upgrade = game.upgrade_requirements(cell).is_ok();
    let actions = BUILDING_ACTIONS
        .iter()
        .filter(|(candidate, _, _)| *candidate != Action::Upgrade || show_upgrade);
    let count = actions.clone().count();
    let index = actions
        .clone()
        .position(|(candidate, _, _)| *candidate == action)?;
    let offset = Vec2::X * (index as f32 - (count - 1) as f32 * 0.5) * 80.;
    Some(building_action_anchor(cell, map, window)? + offset)
}

fn building_action_anchor(cell: Cell, map: &MapView, window: Vec2) -> Option<Vec2> {
    let ground = map.world_to_screen(iso(cell.pos()), window);
    if !Rect::from_corners(Vec2::ZERO, window).contains(ground) {
        return None;
    }
    let anchor = camera::screen_to_hud(ground, window);
    let half = camera::hud_size(window) * 0.5;
    Some(Vec2::new(
        anchor.x.clamp(-half.x + 126., half.x - 126.),
        (anchor.y - 48.).clamp(-half.y + 166., half.y - 126.),
    ))
}
const GRID_GREY: &str = "UI/Grid/UI_icon_grid_grey.png";
const GRID_YELLOW: &str = "UI/Grid/UI_icon_grid_yellow.png";
const BUILD_TOGGLE: &str = "UI/role_glyphs/civil.png";
const RECRUIT_KNIGHT: &str = "UI/role_glyphs/melee.png";
const RECRUIT_ARCHER: &str = "UI/role_glyphs/ranged.png";
const BUILD_PANEL_NORMAL: &str = "UI/Doodle-UI-Pack/assets/buttons/capsule/paper/normal.png";
const BUILD_PANEL_HOVER: &str = "UI/Doodle-UI-Pack/assets/buttons/capsule/paper/hover.png";
const BUILD_PANEL_PRESSED: &str = "UI/Doodle-UI-Pack/assets/buttons/capsule/paper/pressed.png";
const UPGRADE_ICON: &str = "UI/Doodle-UI-Pack/assets/glyphs/up.png";
const COST_PAPER: &str = "UI/Doodle-UI-Pack/assets/inputs/normal.png";
const COST_PAPER_PADDING: Vec2 = Vec2::new(24., 14.);
/// Every solid sprite is sorted by its ground contact, never by its image
/// center or object category. Higher ground Y is farther from the viewer.
fn world_depth(ground_y: f32) -> f32 {
    20. - ground_y * 0.02
}
pub fn iso(p: Pos) -> Vec2 {
    Vec2::new((p[0] - p[1]) * 52., -30. + (10. - p[0] - p[1]) * 26.)
}
pub fn uniso(p: Vec2) -> Option<Cell> {
    let x = p.x / 52.;
    let y = (-30. - p.y) / 26. + 10.;
    let c = Cell(((x + y) / 2.).round() as i32, ((y - x) / 2.).round() as i32);
    c.inside().then_some(c)
}

const RIVER_BASIC: &str = "Environment/Terrain/River/env_river_basics.png";
const RIVER_ADVANCED: &str = "Environment/Terrain/River/env_river_adv.png";
const RIVER_BRIDGES: &str = "Environment/Terrain/River/env_river_extra.png";
const MOUNTAIN_A: &str = "Environment/Terrain/Mountains/env_mountains_a.png";
const MOUNTAIN_B: &str = "Environment/Terrain/Mountains/env_mountains_b.png";

// Small ridges break up the outer woodland, clear of streams, the playable
// boundary and the two-cell approach strip used by arriving enemies.
const WOODLAND_MOUNTAINS: &[Cell] = &[
    Cell(-3, 4),
    Cell(-4, 5),
    Cell(4, -2),
    Cell(5, -2),
    Cell(4, 12),
    Cell(5, 13),
    Cell(14, 5),
    Cell(14, 6),
];

// Broad, irregular meanders beyond each map outlet. Endpoints extend past the
// rendered woodland, while the first segment preserves the existing bank and
// bridge connections. The eastern turn stays beyond all enemy approach lanes.
const WOODLAND_RIVERS: [&[Cell]; 3] = [
    &[
        Cell(2, 0),
        Cell(2, -2),
        Cell(0, -2),
        Cell(0, -5),
        Cell(2, -5),
        Cell(2, -8),
        Cell(-1, -8),
        Cell(-1, -12),
        Cell(1, -12),
        Cell(1, -16),
    ],
    &[
        Cell(7, 0),
        Cell(7, -3),
        Cell(9, -3),
        Cell(9, -6),
        Cell(6, -6),
        Cell(6, -10),
        Cell(8, -10),
        Cell(8, -13),
        Cell(6, -13),
        Cell(6, -16),
    ],
    &[
        Cell(10, 9),
        Cell(14, 9),
        Cell(14, 12),
        Cell(17, 12),
        Cell(17, 8),
        Cell(20, 8),
        Cell(20, 10),
        Cell(23, 10),
        Cell(23, 7),
        Cell(27, 7),
    ],
];

fn woodland_river(cell: Cell) -> bool {
    !cell.inside()
        && WOODLAND_RIVERS.iter().any(|path| {
            path.windows(2).any(|segment| {
                let [a, b] = [segment[0], segment[1]];
                (a.0.min(b.0)..=a.0.max(b.0)).contains(&cell.0)
                    && (a.1.min(b.1)..=a.1.max(b.1)).contains(&cell.1)
            })
        })
}

fn scenery_river_connections(cell: Cell) -> u8 {
    [Cell(1, 0), Cell(-1, 0), Cell(0, 1), Cell(0, -1)]
        .into_iter()
        .enumerate()
        .fold(0, |mask, (i, delta)| {
            let next = Cell(cell.0 + delta.0, cell.1 + delta.1);
            mask | (u8::from(is_river(next) || woodland_river(next)) << i)
        })
}

fn river_segment(connections: u8) -> Option<Clip> {
    let (path, row) = match connections {
        12 => (RIVER_BASIC, 0),
        3 => (RIVER_BASIC, 2),
        6 => (RIVER_BASIC, 4),
        9 | 10 | 5 => (RIVER_BASIC, 6),
        7 => (RIVER_ADVANCED, 0),
        13 => (RIVER_ADVANCED, 2),
        14 => (RIVER_ADVANCED, 4),
        11 => (RIVER_ADVANCED, 6),
        _ => return None,
    };
    Some(Clip::river(path, row))
}

fn river_clip(cell: Cell) -> Option<Clip> {
    if !is_river(cell) {
        return None;
    }
    let (path, row) = if cell == BRIDGES[0] {
        (RIVER_BRIDGES, 0)
    } else if BRIDGES.contains(&cell) {
        (RIVER_BRIDGES, 4)
    } else {
        return river_segment(river_connections(cell));
    };
    Some(Clip::river(path, row))
}

fn river_transform(connections: u8, ground: Vec2) -> Transform {
    let mut transform = Transform::from_translation(ground.extend(-10.));
    let turn = match connections {
        10 => 1.,
        5 => -1.,
        _ => return transform,
    };
    // Rotate on the map plane, compensating for its 2:1 isometric projection.
    // This makes the supplied right-hand bend join the two remaining corners.
    transform.scale = Vec3::new(0.5, 2., 1.);
    transform.rotation = Quat::from_rotation_z(turn * std::f32::consts::FRAC_PI_2);
    transform
}
pub(crate) fn building_clip(kind: BuildingKind, _level: u32) -> Option<Clip> {
    let (path, frames) = match kind {
        BuildingKind::Keep => (
            "Environment/Buildings/Castle Big/env_buildings_castle_big_animated.png",
            3,
        ),
        BuildingKind::Depot => (
            "Environment/Buildings/Castle Small/env_buildings_castle_small_animated.png",
            3,
        ),
        BuildingKind::Lumber => (
            "Environment/Buildings/House Small/env_buildings_house_small_animated.png",
            6,
        ),
        BuildingKind::Farm => (
            "Environment/Buildings/Mill/env_buildings_farm_animated.png",
            4,
        ),
        BuildingKind::Quarry => (
            "Environment/Buildings/Village/env_buildings_village_animated.png",
            6,
        ),
        BuildingKind::House => (
            "Environment/Buildings/House Big/env_buildings_house_big_animated.png",
            6,
        ),
        BuildingKind::Tower => return None,
    };
    Some(Clip::strip(path, 256, frames, 5.))
}
fn forest_trees(cell: Cell) -> Vec<(Vec2, Clip, f32, bool)> {
    fn noise(mut seed: u32) -> f32 {
        seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb352d);
        seed = (seed ^ (seed >> 15)).wrapping_mul(0x846ca68b);
        ((seed ^ (seed >> 16)) & 0xffff) as f32 / 65535.
    }
    let seed = (cell.0 * 137 + cell.1 * 7919) as u32;
    let trees: Vec<_> = [
        (-0.35, -0.30),
        (0.02, -0.34),
        (0.34, -0.24),
        (-0.30, 0.03),
        (0.28, 0.05),
        (-0.30, 0.33),
        (0.02, 0.25),
        (0.34, 0.35),
    ]
    .into_iter()
    .enumerate()
    .filter_map(|(i, (x, y))| {
        // Six trunks on a resource tile. Outside the map, vary each grove's
        // density and leave occasional clearings instead of filling every tile.
        if !cell.inside()
            && ([3, 6].contains(&i)
                || noise(seed.wrapping_add(4093)) < 0.25
                || noise(seed.wrapping_add(i as u32 * 43 + 8191)) > 0.38)
        {
            return None;
        }
        let pos = [
            cell.0 as f32 + x + (noise(seed.wrapping_add(i as u32 * 17)) - 0.5) * 0.16,
            cell.1 as f32 + y + (noise(seed.wrapping_add(i as u32 * 31 + 1)) - 0.5) * 0.16,
        ];
        if cell.inside() && !navigable(pos) {
            return None;
        }
        if !cell.inside()
            && ENEMY_ENTRIES.iter().any(|entry| {
                (pos[1] - entry.1 as f32).abs() < 0.25
                    && if entry.0 == 0 {
                        (-2.4..-0.5).contains(&pos[0])
                    } else {
                        (MAP_SIZE as f32 - 0.5..MAP_SIZE as f32 + 1.4).contains(&pos[0])
                    }
            })
        {
            return None;
        }
        let flip = noise(seed.wrapping_add(i as u32 * 13)) > 0.5;
        Some((iso(pos), noise(seed.wrapping_add(i as u32 * 97)) * 4., flip))
    })
    .take(6)
    .collect();
    // Pick species after thinning/river clearance so a small surviving grove
    // still mixes broadleaf and pine trees. Vary the offset between cells.
    let oak_offset = (seed as usize % 3).min(trees.len().saturating_sub(1));
    trees
        .into_iter()
        .enumerate()
        .map(|(index, (ground, phase, flip))| {
            (
                ground,
                Clip::tree(!(index + 3 - oak_offset).is_multiple_of(3)),
                phase,
                flip,
            )
        })
        .collect()
}

// Five rows keep about half the former 49-stalk density. Deterministic offsets
// retain the hand-drawn irregularity without changing after a reload.
pub(crate) fn wheat_stalks(cell: Cell) -> Vec<(Pos, f32, bool)> {
    (0..5)
        .flat_map(|row| {
            (0..5).map(move |column| {
                let seed = cell.0 * 137 + cell.1 * 71 + row * 19 + column * 31;
                let jitter_x = ((seed * 7 % 11) as f32 - 5.) * 0.003;
                let jitter_y = ((seed * 13 % 11) as f32 - 5.) * 0.003;
                (
                    [
                        cell.0 as f32 - 0.39 + column as f32 * 0.195 + jitter_x,
                        cell.1 as f32 - 0.39 + row as f32 * 0.195 + jitter_y,
                    ],
                    (seed % 17) as f32 * 0.07,
                    seed % 2 == 0,
                )
            })
        })
        .collect()
}

const SHEEP_POSITIONS: &[Pos] = &[
    [3.05, 4.85],
    [3.65, 4.7],
    [3.85, 5.4],
    [4.8, 6.35],
    [5.15, 6.9],
    [4.55, 7.1],
    [6.7, 4.8],
    [7.25, 5.25],
    [6.85, 5.7],
    [2., 10.],
    [7., 9.],
    [0., 6.],
];

fn foliage_clip(cell: Cell) -> Option<Clip> {
    match terrain(cell) {
        Land::Wheat => Some(Clip::wheat()),
        Land::Meadow
            if ![Cell(4, 4), Cell(7, 4), Cell(3, 9)].contains(&cell)
                && (cell.0 * 7 + cell.1 * 3) % 4 == 0 =>
        {
            Some(Clip::strip(
                "Environment/Terrain/Grass/env_grass_a.png",
                128,
                4,
                4.,
            ))
        }
        _ => None,
    }
}
fn set_clip(c: &mut Commands, art: &Art, entity: Entity, clip: Clip, size: Vec2, offset: f32) {
    c.entity(entity).insert((
        Sprite {
            image: art.image(clip.path),
            rect: Some(clip.rect(offset)),
            custom_size: Some(size),
            ..default()
        },
        Flipbook { clip, offset },
    ));
}
pub fn animate_environment(game: Res<Game>, mut sprites: Query<(&Flipbook, &mut Sprite)>) {
    for (animation, mut sprite) in &mut sprites {
        let next = Some(animation.clip.rect(game.elapsed + animation.offset));
        if sprite.rect != next {
            sprite.rect = next;
        }
    }
}

/// Tall isometric buildings extend above their ground tile. Pick their visible
/// body in painter's order, so clicking a roof does not select the tile behind it.
pub fn building_under_cursor(game: &Game, cursor: Vec2) -> Option<Cell> {
    game.buildings
        .iter()
        .filter(|building| {
            let ground = iso(building.cell.pos());
            let (half_width, height) = (80. * ART_SCALE, 174. * ART_SCALE);
            (cursor.x - ground.x).abs() < half_width
                && (0. ..height).contains(&(cursor.y - ground.y))
        })
        .min_by(|a, b| iso(a.cell.pos()).y.total_cmp(&iso(b.cell.pos()).y))
        .map(|b| b.cell)
}

pub fn guard_selection_point(pos: Pos) -> Vec2 {
    iso(pos) + Vec2::Y * ACTOR_SIZE * 0.3
}
pub fn guard_under_cursor(game: &Game, cursor: Vec2) -> Option<u64> {
    let building = building_under_cursor(game, cursor);
    game.guards
        .iter()
        .filter(|guard| {
            let ground = iso(guard.pos);
            guard.hp > 0.
                && (cursor.x - ground.x).abs() < ACTOR_SIZE * 0.3
                && (-4. ..ACTOR_SIZE * 0.8).contains(&(cursor.y - ground.y))
                && building.is_none_or(|cell| iso(cell.pos()).y > ground.y)
        })
        .min_by(|a, b| iso(a.pos).y.total_cmp(&iso(b.pos).y))
        .map(|guard| guard.id)
}

#[derive(Resource)]
pub struct ViewState {
    pub in_game: bool,
    pub transitioning: bool,
    pub return_to_title: bool,
    pub cursor: Option<Vec2>,
    pub hud_cursor: Option<Vec2>,
    pub hover: Option<Cell>,
    pub selected: Option<Cell>,
    pub selected_guards: Vec<u64>,
    pub build: Option<BuildingKind>,
    pub paused: bool,
    pub speed: f32,
    pub palette: bool,
    pub palette_reveal: f32,
    pub resource_flash: ResourceFlash,
    pub building_feedback: Option<BuildingFeedback>,
    pub grid: bool,
    pub revision: u64,
}
impl Default for ViewState {
    fn default() -> Self {
        Self {
            in_game: true,
            transitioning: false,
            return_to_title: false,
            cursor: None,
            hud_cursor: None,
            hover: None,
            selected: None,
            selected_guards: Vec::new(),
            build: None,
            paused: false,
            speed: 1.,
            palette: false,
            palette_reveal: 0.,
            resource_flash: ResourceFlash::default(),
            building_feedback: None,
            grid: false,
            revision: 0,
        }
    }
}
/// Independent timers let repeated failures restart only the missing counters.
#[derive(Default)]
pub struct ResourceFlash {
    remaining: [f32; 4],
}
impl ResourceFlash {
    const DURATION: f32 = 1.2;

    pub fn shortages(&mut self, stock: Stock, cost: Stock) {
        for (index, missing) in [
            stock.wood < cost.wood,
            stock.food < cost.food,
            stock.stone < cost.stone,
        ]
        .into_iter()
        .enumerate()
        {
            if missing {
                self.remaining[index] = Self::DURATION;
            }
        }
    }

    pub fn population(&mut self) {
        self.remaining[3] = Self::DURATION;
    }

    pub fn tick(&mut self, dt: f32) {
        for timer in &mut self.remaining {
            *timer = (*timer - dt).max(0.);
        }
    }

    pub fn color(&self, label: Label) -> Color {
        let remaining = match label {
            Label::Wood => self.remaining[0],
            Label::Food => self.remaining[1],
            Label::Stone => self.remaining[2],
            Label::Population => self.remaining[3],
            _ => 0.,
        };
        if remaining <= 0. {
            return INK;
        }
        // Three monochrome pulses: visible even while paused, without coloring the UI.
        let elapsed = Self::DURATION - remaining;
        let pulse = (elapsed * std::f32::consts::TAU * 3. / Self::DURATION).cos();
        Color::BLACK.with_alpha(0.3 + 0.7 * (pulse + 1.) * 0.5)
    }
}

pub struct BuildingFeedback {
    pub action: Action,
    pub cell: Cell,
    pub text: String,
    pub remaining: f32,
}
impl BuildingFeedback {
    pub fn new(action: Action, cell: Cell, message: &str) -> Self {
        // Keep long failure reasons readable on the same compact paper tooltip.
        let mut lines = Vec::new();
        for paragraph in message.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                if !line.is_empty() && line.len() + word.len() + 1 > 28 {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            lines.push(line);
        }
        Self {
            action,
            cell,
            text: lines.join("\n"),
            remaining: 3.5,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Component)]
pub enum Action {
    Build(BuildingKind),
    Recruit(TroopKind),
    Wave,
    Upgrade,
    Repair,
    Demolish,
    Pause,
    Speed,
    Palette,
    Save,
    Load,
    Restart,
}
#[derive(Component)]
pub struct Hitbox {
    pub center: Vec2,
    pub size: Vec2,
}
impl Hitbox {
    /// Resolve moving building controls from the current camera, including an
    /// input frame that pans, zooms or resizes before the visuals are updated.
    pub fn resolved(
        &self,
        action: Action,
        selected: Option<Cell>,
        game: &Game,
        map: &MapView,
        window: Vec2,
    ) -> Self {
        if BUILDING_ACTIONS
            .iter()
            .any(|(candidate, _, _)| *candidate == action)
        {
            let position =
                selected.and_then(|cell| building_action_position(game, cell, action, map, window));
            Self {
                center: position.unwrap_or_default(),
                size: if position.is_some() {
                    BUILDING_ACTION_SIZE
                } else {
                    Vec2::ZERO
                },
            }
        } else {
            Self {
                center: self.center,
                size: self.size,
            }
        }
    }
    pub fn contains(&self, p: Vec2) -> bool {
        self.size.min_element() > 0.
            && (p.x - self.center.x).abs() <= self.size.x / 2.
            && (p.y - self.center.y).abs() <= self.size.y / 2.
    }
}
#[derive(Component)]
pub struct ButtonFace;
#[derive(Component, Clone, Copy)]
pub enum UiGroup {
    Always,
    PaletteToggle,
    MapControls,
    Palette,
    Selection,
    Result,
}
impl UiGroup {
    pub fn blocks_map(self, game: &Game, view: &ViewState) -> bool {
        self.visible(game, view) || matches!(self, Self::Palette) && view.palette_reveal > 0.01
    }
    pub fn visible(self, game: &Game, view: &ViewState) -> bool {
        if !view.in_game {
            return false;
        }
        match self {
            Self::Always => true,
            Self::PaletteToggle => !game.finished(),
            Self::MapControls => !game.finished(),
            Self::Palette => view.palette && !game.finished(),
            Self::Selection => {
                !view.palette
                    && view.palette_reveal <= 0.01
                    && view.build.is_none()
                    && !game.finished()
                    && view
                        .selected
                        .is_some_and(|cell| game.building_at(cell).is_some())
            }
            Self::Result => game.finished(),
        }
    }
}

#[derive(Component)]
pub struct BuildingVisual {
    id: u64,
    level: u32,
}
#[derive(Component)]
pub struct Decoration {
    cell: Cell,
    ground: Vec2,
    index: u8,
}
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorKey(u8, u64);
#[derive(Component)]
pub struct HealthBar {
    key: ActorKey,
    foreground: bool,
}
#[derive(Component, Default)]
pub struct SelectedBuildingHealth {
    id: Option<u64>,
    ratio: f32,
    top: f32,
}
#[derive(Component)]
pub struct BuildingHealthText;
#[derive(Component)]
pub struct BuildingHealthFill;
#[derive(Component)]
pub struct Ghost;
#[derive(Component)]
pub struct GameCursor;
#[derive(Component)]
pub struct GridVisual(Cell);
#[derive(Component)]
pub struct PalettePart {
    origin: Vec2,
    alpha: f32,
    index: usize,
}
#[derive(Component)]
pub struct PaperPanel(Action);
#[derive(Component)]
pub struct BuildingActionPart(Action);
#[derive(Component)]
pub struct CostTooltip {
    anchor: Vec2,
    below: bool,
}
#[derive(Component)]
pub struct CostText;
#[derive(Component, Clone, Copy)]
pub enum Label {
    Wood,
    Food,
    Stone,
    Population,
    Knights,
    Archers,
    Countdown,
    Pause,
    Speed,
    Cost,
    Result,
    ResultAction,
}

#[derive(Resource)]
pub struct Art {
    pub font: Handle<Font>,
    pub fallback_font: Handle<Font>,
    pub images: HashMap<String, Handle<Image>>,
}
impl Art {
    pub fn image(&self, path: &str) -> Handle<Image> {
        self.images.get(path).expect("preloaded game image").clone()
    }
}

fn rect(commands: &mut Commands, center: Vec2, size: Vec2, color: Color, z: f32) -> Entity {
    commands
        .spawn((
            Sprite::from_color(color, size),
            Transform::from_translation(center.extend(z)),
        ))
        .id()
}
#[derive(Component)]
pub struct TextHalo(Entity);

/// Text on opaque paper needs no halo to separate it from the map.
fn paper_text(c: &mut Commands, a: &Art, value: &str, p: Vec2, size: f32) -> Entity {
    c.spawn((
        Text2d::new(value),
        TextFont {
            font: FontSource::list([a.font.clone(), a.fallback_font.clone()]),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(INK),
        Anchor::CENTER,
        RenderLayers::layer(1),
        Transform::from_translation(p.extend(115.)),
    ))
    .id()
}

fn text(
    commands: &mut Commands,
    art: &Art,
    s: impl Into<String>,
    p: Vec2,
    size: f32,
    color: Color,
    z: f32,
) -> Entity {
    let value = s.into();
    let font = TextFont {
        font: FontSource::list([art.font.clone(), art.fallback_font.clone()]),
        font_size: FontSize::Px(size),
        ..default()
    };
    let entity = commands
        .spawn((
            Text2d::new(value.clone()),
            font.clone(),
            TextColor(color),
            RenderLayers::layer(1),
            Anchor::CENTER_LEFT,
            Transform::from_translation(p.extend(z)),
        ))
        .id();
    // Only outline the letters; retain a clear, unmasked view of the map.
    for (x, y) in [
        (-1., -1.),
        (-1., 0.),
        (-1., 1.),
        (0., -1.),
        (0., 1.),
        (1., -1.),
        (1., 0.),
        (1., 1.),
    ] {
        commands.spawn((
            Text2d::new(value.clone()),
            font.clone(),
            TextColor(PAPER),
            RenderLayers::layer(1),
            Anchor::CENTER_LEFT,
            Transform::from_xyz(x * 1.6, y * 1.6, -0.01),
            TextHalo(entity),
            ChildOf(entity),
        ));
    }
    entity
}

pub fn sync_text_halos(
    labels: Query<(&Text2d, &Anchor), Without<TextHalo>>,
    mut halos: Query<(&TextHalo, &mut Text2d, &mut Anchor)>,
) {
    for (halo, mut text, mut anchor) in &mut halos {
        if let Ok((label, label_anchor)) = labels.get(halo.0) {
            if text.0 != label.0 {
                text.0.clone_from(&label.0);
            }
            if *anchor != *label_anchor {
                *anchor = *label_anchor;
            }
        }
    }
}
fn label(
    commands: &mut Commands,
    art: &Art,
    kind: Label,
    p: Vec2,
    size: f32,
    color: Color,
) -> Entity {
    let e = text(commands, art, "", p, size, color, 115.);
    commands.entity(e).insert(kind);
    e
}
fn sprite(commands: &mut Commands, art: &Art, path: &str, p: Vec2, size: Vec2, z: f32) -> Entity {
    commands
        .spawn((
            Sprite {
                image: art.image(path),
                custom_size: Some(size),
                ..default()
            },
            Transform::from_translation(p.extend(z)),
        ))
        .id()
}
fn hit_target(c: &mut Commands, action: Action, p: Vec2, size: Vec2, group: UiGroup) -> Entity {
    let entity = rect(c, p, size, Color::NONE, 103.);
    c.entity(entity).insert((
        ButtonFace,
        action,
        Hitbox { center: p, size },
        group,
        RenderLayers::layer(1),
    ));
    entity
}
fn role_button(c: &mut Commands, a: &Art, action: Action, path: &str, p: Vec2, group: UiGroup) {
    c.spawn((
        Sprite {
            image: a.image(BUILD_PANEL_NORMAL),
            custom_size: Some(Vec2::splat(PALETTE_PANEL_SIZE)),
            ..default()
        },
        Transform::from_translation(p.extend(102.)),
        PaperPanel(action),
        RenderLayers::layer(1),
        group,
    ));
    hit_target(c, action, p, Vec2::splat(72.), group);
    c.spawn((
        Sprite {
            image: a.image(path),
            custom_size: Some(Vec2::splat(ROLE_GLYPH_SIZE)),
            ..default()
        },
        Transform::from_translation(p.extend(110.)),
        RenderLayers::layer(1),
        group,
    ));
}
fn icon(c: &mut Commands, a: &Art, path: &str, p: Vec2, size: f32, frame: usize, group: UiGroup) {
    c.spawn((
        Sprite {
            image: a.image(path),
            rect: Some(Rect::new(
                frame as f32 * 128.,
                0.,
                (frame + 1) as f32 * 128.,
                128.,
            )),
            custom_size: Some(Vec2::splat(size)),
            ..default()
        },
        Transform::from_translation(p.extend(110.)),
        RenderLayers::layer(1),
        group,
    ));
}
fn glyph_button(
    c: &mut Commands,
    a: &Art,
    action: Action,
    glyph: &str,
    p: Vec2,
    group: UiGroup,
) -> Entity {
    let building_action = matches!(action, Action::Upgrade | Action::Repair | Action::Demolish);
    let size = match action {
        Action::Upgrade | Action::Repair | Action::Demolish => BUILDING_ACTION_SIZE,
        Action::Pause | Action::Speed => Vec2::new(76., 64.),
        Action::Wave => Vec2::new(124., 64.),
        Action::Restart => Vec2::new(156., 64.),
        _ => Vec2::new(132., 114.),
    };
    let hit = hit_target(c, action, p, size, group);
    if building_action {
        c.entity(hit).insert(BuildingActionPart(action));
    }
    let e = if matches!(
        action,
        Action::Pause
            | Action::Speed
            | Action::Wave
            | Action::Restart
            | Action::Upgrade
            | Action::Repair
            | Action::Demolish
    ) {
        let panel = c
            .spawn((
                Sprite {
                    image: a.image(BUILD_PANEL_NORMAL),
                    custom_size: Some(Vec2::new(size.x, PALETTE_PANEL_SIZE)),
                    image_mode: SpriteImageMode::Sliced(TextureSlicer {
                        border: BorderRect::all(40.),
                        max_corner_scale: PALETTE_PANEL_SIZE / 128.,
                        ..default()
                    }),
                    ..default()
                },
                Transform::from_translation(p.extend(102.)),
                PaperPanel(action),
                RenderLayers::layer(1),
                group,
            ))
            .id();
        if building_action {
            c.entity(panel).insert(BuildingActionPart(action));
        }
        if action == Action::Upgrade {
            c.spawn((
                Sprite {
                    image: a.image(UPGRADE_ICON),
                    custom_size: Some(Vec2::splat(48.)),
                    ..default()
                },
                Transform::from_translation(p.extend(115.)),
                RenderLayers::layer(1),
            ))
            .id()
        } else {
            let font_size = match action {
                Action::Repair | Action::Demolish => 46.,
                Action::Wave => 48.,
                Action::Restart => 36.,
                _ => 54.,
            };
            paper_text(c, a, glyph, p, font_size)
        }
    } else {
        text(c, a, glyph, p, 54., INK, 115.)
    };
    c.entity(e).insert((Anchor::CENTER, group));
    if building_action {
        c.entity(e).insert(BuildingActionPart(action));
    }
    e
}

pub fn sync_building_actions(
    game: Res<Game>,
    view: Res<ViewState>,
    map: Res<MapView>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    mut parts: Query<(
        &BuildingActionPart,
        &mut Transform,
        &mut Visibility,
        Option<&mut Hitbox>,
    )>,
) {
    let selected = view
        .selected
        .filter(|_| UiGroup::Selection.visible(&game, &view) && !view.transitioning);
    for (part, mut transform, mut visibility, hit) in &mut parts {
        let position = selected
            .and_then(|cell| building_action_position(&game, cell, part.0, &map, window.size()));
        *visibility = if position.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(position) = position {
            transform.translation.x = position.x;
            transform.translation.y = position.y;
        }
        if let Some(mut hit) = hit {
            hit.center = position.unwrap_or_default();
            hit.size = if position.is_some() {
                BUILDING_ACTION_SIZE
            } else {
                Vec2::ZERO
            };
        }
    }
}

pub fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut images: ResMut<Assets<Image>>,
    opts: Res<crate::RunOptions>,
) {
    let mut target = bevy::camera::RenderTarget::default();
    let mut capture = crate::CaptureTarget::default();
    if opts.headless {
        let mut image = Image::new_target_texture(
            camera::WINDOW_SIZE.x,
            camera::WINDOW_SIZE.y,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::COPY_SRC;
        let handle = images.add(image);
        target = bevy::camera::RenderTarget::Image(handle.clone().into());
        capture.0 = Some(handle);
    }
    commands.insert_resource(capture);
    commands.spawn((
        Camera2d,
        MapCamera,
        Msaa::Off,
        target.clone(),
        camera::projection(MapView::default().scale),
        Transform::from_translation(MapView::default().center.extend(0.)),
    ));
    commands.spawn((
        Camera2d,
        HudCamera,
        Msaa::Off,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        target,
        RenderLayers::layer(1),
        camera::projection(1.),
    ));
    let mut paths = vec![
        crate::menu::TRANSITION,
        crate::palette::SOURCE,
        "UI/Cursor/UI_cursor_default.png",
        GRID_GREY,
        GRID_YELLOW,
        BUILD_TOGGLE,
        RECRUIT_KNIGHT,
        RECRUIT_ARCHER,
        BUILD_PANEL_NORMAL,
        BUILD_PANEL_HOVER,
        BUILD_PANEL_PRESSED,
        UPGRADE_ICON,
        COST_PAPER,
        RIVER_BASIC,
        RIVER_ADVANCED,
        RIVER_BRIDGES,
        "Environment/Terrain/Main/env_terrain_main.png",
        "Environment/Terrain/Main/env_terrain_water.png",
        "Environment/Terrain/Trees/env_trees_pines.png",
        "Environment/Terrain/Trees/env_trees_oaks.png",
        "Environment/Terrain/Trees/env_trees_pines_animated.png",
        "Environment/Terrain/Trees/env_trees_oaks_animated.png",
        MOUNTAIN_A,
        MOUNTAIN_B,
        "Environment/Terrain/Grass/env_grass_a.png",
        "Environment/Terrain/Grass/env_grass_b.png",
        "Environment/Terrain/Hills/env_hills_a.png",
        "Environment/Terrain/Wheat/env_wheat_a.png",
        "Environment/Terrain/Wheat/env_wheat_a_animated.png",
        "Environment/Terrain/Sheep/env_sheep_idle.png",
        "Characters/Builder/chr_builder.png",
        "Characters/Builder/chr_builder_idle.png",
        "Characters/Builder/chr_builder_idle_back.png",
        "Characters/Builder/chr_builder_run_downward.png",
        "Characters/Builder/chr_builder_run_upward.png",
        "Characters/Enemy/chr_enemy_run_downward.png",
        "Characters/Enemy/chr_enemy_run_upward.png",
        "Characters/Enemy/chr_enemy_attack.png",
        "Characters/Enemy/chr_enemy_attack_back.png",
        "Characters/Enemy/chr_enemy_idle.png",
        "Characters/Enemy/chr_enemy_idle_back.png",
        "Characters/Knight/chr_knight_run_upward.png",
        "Characters/Knight/chr_knight_run_backward.png",
        "Characters/Knight/chr_knight_attack.png",
        "Characters/Knight/chr_knight_attack_back.png",
        "Characters/Knight/chr_knight_idle_back.png",
        "Characters/Knight/chr_knight_idle.png",
        "Characters/Archer/chr_archer_idle.png",
        "Characters/Archer/chr_archer_idle_back.png",
        "Characters/Archer/chr_archer_attack.png",
        "Characters/Archer/chr_archer_attack_back.png",
        "UI/Icons/UI_icon_resources_wood.png",
        "UI/Icons/UI_icon_resources_wheat.png",
        "UI/Icons/UI_icon_resources_stone.png",
        "UI/Icons/UI_icon_hammer.png",
        "UI/Icons/UI_icon_sword.png",
        "UI/Icons/UI_icon_bow.png",
    ];
    for kind in [
        BuildingKind::Keep,
        BuildingKind::Lumber,
        BuildingKind::Farm,
        BuildingKind::Quarry,
        BuildingKind::House,
        BuildingKind::Tower,
        BuildingKind::Depot,
    ] {
        for level in [1, 2] {
            paths.push(kind.image(level));
            if let Some(clip) = building_clip(kind, level) {
                paths.push(clip.path);
            }
        }
    }
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            if let Some(clip) = foliage_clip(Cell(x, y)) {
                paths.push(clip.path);
            }
        }
    }
    let mut art = Art {
        font: assets.load("fonts/Marginally Hopeful & Webdings/Marginally_Hopeful.ttf"),
        // HUD labels use glyphs present in the main face. Retain a fallback
        // for unexpected characters in external error messages.
        fallback_font: assets.load("fonts/DejaVuSans.ttf"),
        images: paths
            .into_iter()
            .map(|s| {
                let repeat = s == "Environment/Terrain/Main/env_terrain_main.png";
                (
                    s.to_owned(),
                    assets
                        .load_builder()
                        .with_settings(move |settings: &mut ImageLoaderSettings| {
                            if s == crate::menu::TRANSITION {
                                // Pack the useful frames before allowing the large
                                // source sheet onto the GPU (including 2K adapters).
                                settings.asset_usage = bevy::asset::RenderAssetUsages::MAIN_WORLD;
                            }
                            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                                mag_filter: ImageFilterMode::Nearest,
                                address_mode_u: if repeat {
                                    ImageAddressMode::Repeat
                                } else {
                                    ImageAddressMode::ClampToEdge
                                },
                                address_mode_v: if repeat {
                                    ImageAddressMode::Repeat
                                } else {
                                    ImageAddressMode::ClampToEdge
                                },
                                ..ImageSamplerDescriptor::linear()
                            });
                        })
                        .load(s),
                )
            })
            .collect(),
    };
    for path in crate::menu::COVER_CHARACTER_SOURCES {
        art.images
            .insert(format!("{path}#cover"), images.reserve_handle());
    }
    commands.spawn((
        Sprite::from_image(art.image("UI/Cursor/UI_cursor_default.png")),
        Transform::from_xyz(0., 0., 200.),
        Anchor::TOP_LEFT,
        RenderLayers::layer(1),
        Visibility::Hidden,
        GameCursor,
    ));
    // The paper image has transparent diamond corners. Offset a second repeat
    // by half a tile in both axes to fill the gaps without stretching the art.
    let background = meshes.add(Rectangle::new(2400., 1600.));
    for (layer, offset) in [Vec2::ZERO, Vec2::splat(0.5)].into_iter().enumerate() {
        commands.spawn((
            Mesh2d(background.clone()),
            MeshMaterial2d(materials.add(ColorMaterial {
                texture: Some(art.image("Environment/Terrain/Main/env_terrain_main.png")),
                uv_transform: Affine2::from_translation(offset)
                    * Affine2::from_scale(Vec2::new(2400. / 104., 1600. / 52.)),
                ..default()
            })),
            Transform::from_xyz(0., 0., -90. - layer as f32 * 0.1),
        ));
    }
    rect(
        &mut commands,
        Vec2::ZERO,
        Vec2::new(2400., 1600.),
        PAPER.with_alpha(0.52),
        -89.,
    );
    let diamond = meshes.add(Rhombus::new(104., 52.));
    commands.spawn((
        Mesh2d(meshes.add(Rhombus::new(1150., 580.))),
        MeshMaterial2d(materials.add(INK.with_alpha(0.12))),
        Transform::from_xyz(4., -42., -40.),
    ));
    // Open woodland and small ridges surround the playable board. These cells
    // are scenery only; the existing map boundary still controls construction.
    let forest_ground = materials.add(ColorMaterial {
        texture: Some(art.image("Environment/Terrain/Main/env_terrain_main.png")),
        ..default()
    });
    for x in -14..=MAP_SIZE + 14 {
        for y in -14..=MAP_SIZE + 14 {
            let cell = Cell(x, y);
            if cell.inside() {
                continue;
            }
            let ground = iso(cell.pos());
            commands.spawn((
                Mesh2d(diamond.clone()),
                MeshMaterial2d(forest_ground.clone()),
                Transform::from_translation(ground.extend(-21.)),
            ));
            if woodland_river(cell) {
                let connections = scenery_river_connections(cell);
                let clip = river_segment(connections).expect("connected woodland river");
                let e = sprite(
                    &mut commands,
                    &art,
                    clip.path,
                    ground,
                    Vec2::new(104., 52.),
                    -10.,
                );
                set_clip(&mut commands, &art, e, clip, Vec2::new(104., 52.), 0.);
                commands
                    .entity(e)
                    .insert(river_transform(connections, ground));
                continue;
            }
            if let Some(index) = WOODLAND_MOUNTAINS.iter().position(|&ridge| ridge == cell) {
                let e = sprite(
                    &mut commands,
                    &art,
                    if index % 2 == 0 {
                        MOUNTAIN_A
                    } else {
                        MOUNTAIN_B
                    },
                    ground + Vec2::Y * 31.,
                    Vec2::splat(256. * ART_SCALE),
                    world_depth(ground.y),
                );
                commands.entity(e).insert(Decoration {
                    cell,
                    ground,
                    index: 0,
                });
                continue;
            }
            for (index, (ground, clip, phase, flip_x)) in forest_trees(cell).into_iter().enumerate()
            {
                let size = clip.frame_size.as_vec2() * ART_SCALE;
                commands.spawn((
                    Sprite {
                        image: art.image(clip.path),
                        rect: Some(clip.rect(phase)),
                        custom_size: Some(size),
                        flip_x,
                        ..default()
                    },
                    Transform::from_translation(
                        (ground + Vec2::Y * (size.y * 0.5 - 6. * ART_SCALE))
                            .extend(world_depth(ground.y)),
                    ),
                    Decoration {
                        cell,
                        ground,
                        index: index as u8,
                    },
                    Flipbook {
                        clip,
                        offset: phase,
                    },
                ));
            }
        }
    }
    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            let cell = Cell(x, y);
            let p = iso(cell.pos());
            let land = terrain(cell);
            let grid = sprite(
                &mut commands,
                &art,
                GRID_GREY,
                p,
                Vec2::new(276., 148.) * ART_SCALE,
                -7.,
            );
            commands
                .entity(grid)
                .insert((GridVisual(cell), Visibility::Hidden));
            commands.spawn((
                Mesh2d(diamond.clone()),
                MeshMaterial2d(materials.add(ColorMaterial {
                    texture: Some(art.image("Environment/Terrain/Main/env_terrain_main.png")),
                    ..default()
                })),
                Transform::from_translation(p.extend(-20.)),
            ));
            if let Some(clip) = river_clip(cell) {
                let e = sprite(
                    &mut commands,
                    &art,
                    clip.path,
                    p,
                    Vec2::new(104., 52.),
                    -10.,
                );
                set_clip(&mut commands, &art, e, clip, Vec2::new(104., 52.), 0.);
                commands
                    .entity(e)
                    .insert(river_transform(river_connections(cell), p));
            }
            if land == Land::Forest {
                for (index, (ground, clip, phase, flip_x)) in
                    forest_trees(cell).into_iter().enumerate()
                {
                    let size = clip.frame_size.as_vec2() * ART_SCALE;
                    let pos = ground + Vec2::Y * (size.y * 0.5 - 6. * ART_SCALE);
                    commands.spawn((
                        Sprite {
                            image: art.image(clip.path),
                            rect: Some(clip.rect(phase)),
                            custom_size: Some(size),
                            flip_x,
                            ..default()
                        },
                        Transform::from_translation(pos.extend(world_depth(ground.y))),
                        Decoration {
                            cell,
                            ground,
                            index: index as u8,
                        },
                        Flipbook {
                            clip,
                            offset: phase,
                        },
                    ));
                }
            }
            if land == Land::Wheat {
                let clip = Clip::wheat();
                for (index, (pos, phase, flip_x)) in wheat_stalks(cell).into_iter().enumerate() {
                    let ground = iso(pos);
                    commands.spawn((
                        Sprite {
                            image: art.image(clip.path),
                            rect: Some(clip.rect(phase)),
                            custom_size: Some(clip.frame_size.as_vec2() * ART_SCALE),
                            flip_x,
                            ..default()
                        },
                        Transform::from_translation(
                            (ground + Vec2::Y * 18. * ART_SCALE).extend(world_depth(ground.y)),
                        ),
                        Decoration {
                            cell,
                            ground,
                            index: index as u8,
                        },
                        Flipbook {
                            clip,
                            offset: phase,
                        },
                    ));
                }
                continue;
            }
            let foliage = foliage_clip(cell);
            let path = foliage.map(|clip| clip.path).or(match land {
                Land::Stone => Some(if x % 2 == 0 { MOUNTAIN_A } else { MOUNTAIN_B }),
                Land::Meadow if [Cell(4, 4), Cell(7, 4), Cell(3, 9)].contains(&cell) => {
                    Some("Environment/Terrain/Hills/env_hills_a.png")
                }
                Land::Meadow if (x * 7 + y * 3) % 4 == 0 => {
                    Some("Environment/Terrain/Grass/env_grass_a.png")
                }
                _ => None,
            });
            if let Some(path) = path {
                let e = sprite(
                    &mut commands,
                    &art,
                    path,
                    p + Vec2::Y
                        * if land == Land::Stone {
                            31.
                        } else if land == Land::Forest {
                            25.
                        } else {
                            0.
                        },
                    Vec2::new(
                        104.,
                        if land == Land::Stone {
                            104.
                        } else if land == Land::Forest {
                            60.9375
                        } else {
                            52.
                        },
                    ),
                    world_depth(p.y),
                );
                commands.entity(e).insert(Decoration {
                    cell,
                    ground: p,
                    index: 0,
                });
                if let Some(clip) = foliage {
                    let size = clip.frame_size.as_vec2() * ART_SCALE;
                    set_clip(
                        &mut commands,
                        &art,
                        e,
                        clip,
                        size,
                        (x * 7 + y * 11) as f32 * 0.11,
                    );
                }
            }
        }
    }
    let ghost = sprite(
        &mut commands,
        &art,
        BuildingKind::Tower.image(1),
        Vec2::ZERO,
        Vec2::splat(BUILDING_SIZE),
        80.,
    );
    commands.entity(ghost).insert((Ghost, Visibility::Hidden));
    setup_hud(&mut commands, &art);
    crate::menu::spawn(&mut commands, &art);
    commands.insert_resource(art);
}

/// Only buildings belong to the bottom palette.
pub fn palette_position(index: usize) -> Vec2 {
    PALETTE_TOGGLE_POSITION + Vec2::X * (index + 1) as f32 * PALETTE_SPACING
}
pub fn troop_button_position(kind: TroopKind) -> Vec2 {
    PALETTE_TOGGLE_POSITION
        - Vec2::X
            * PALETTE_SPACING
            * match kind {
                TroopKind::Knight => 2.,
                TroopKind::Archer => 1.,
            }
}
pub fn troop_counter_position(kind: TroopKind) -> Vec2 {
    Vec2::new(
        if kind == TroopKind::Knight { 75. } else { 210. },
        TOP_ROW_Y,
    )
}

/// The paper capsule is a complete 128px square; scale it uniformly so its
/// hand-drawn outline and rounded corners retain their original proportions.
fn palette_panel(c: &mut Commands, a: &Art, center: Vec2, index: usize, kind: BuildingKind) {
    c.spawn((
        Sprite {
            image: a.image(BUILD_PANEL_NORMAL),
            custom_size: Some(Vec2::splat(PALETTE_PANEL_SIZE)),
            ..default()
        },
        Transform::from_translation(center.extend(102.)),
        PalettePart {
            origin: center,
            alpha: 1.,
            index,
        },
        PaperPanel(Action::Build(kind)),
        UiGroup::Palette,
        RenderLayers::layer(1),
    ));
}

/// A local paper wash with feathered edges. It stays on the HUD camera and
/// has no hitbox, so empty space around controls remains available for dragging.
fn hud_backdrop(
    c: &mut Commands,
    center: Vec2,
    size: Vec2,
    group: UiGroup,
    palette: Option<usize>,
) {
    for layer in 0..9 {
        let padding = (8 - layer) as f32 * 1.8;
        let alpha = 0.02 + layer as f32 * 0.0125;
        let e = rect(
            c,
            center,
            size + Vec2::splat(padding * 2.),
            PAPER.with_alpha(alpha),
            99. + layer as f32 * 0.01,
        );
        c.entity(e).insert((RenderLayers::layer(1), group));
        if let Some(index) = palette {
            c.entity(e).insert(PalettePart {
                origin: center,
                alpha,
                index,
            });
        }
    }
}

fn setup_hud(c: &mut Commands, a: &Art) {
    spawn_building_health(c, a);
    hud_backdrop(
        c,
        Vec2::new(-220., TOP_ROW_Y),
        Vec2::new(974., 88.),
        UiGroup::Always,
        None,
    );
    // Use matching 128px icon frames at one HUD size; scene art keeps ART_SCALE.
    for (i, (path, kind)) in [
        ("UI/Icons/UI_icon_resources_wood.png", Label::Wood),
        ("UI/Icons/UI_icon_resources_wheat.png", Label::Food),
        ("UI/Icons/UI_icon_resources_stone.png", Label::Stone),
    ]
    .into_iter()
    .enumerate()
    {
        let x = HUD_LEFT_COLUMN_X + i as f32 * 170.;
        icon(
            c,
            a,
            path,
            Vec2::new(x, TOP_ROW_Y),
            HUD_ICON_SIZE,
            2,
            UiGroup::Always,
        );
        label(c, a, kind, Vec2::new(x + 42., TOP_ROW_Y), 48., INK);
    }
    icon(
        c,
        a,
        "UI/Icons/UI_icon_hammer.png",
        Vec2::new(-145., TOP_ROW_Y),
        HUD_ICON_SIZE,
        2,
        UiGroup::Always,
    );
    label(
        c,
        a,
        Label::Population,
        Vec2::new(-103., TOP_ROW_Y),
        48.,
        INK,
    );
    let e = glyph_button(
        c,
        a,
        Action::Pause,
        "",
        PAUSE_POSITION,
        UiGroup::MapControls,
    );
    c.entity(e).insert(Label::Pause);
    let e = glyph_button(
        c,
        a,
        Action::Speed,
        "",
        SPEED_POSITION,
        UiGroup::MapControls,
    );
    c.entity(e).insert(Label::Speed);
    let countdown = glyph_button(c, a, Action::Wave, "", WAVE_POSITION, UiGroup::MapControls);
    c.entity(countdown).insert(Label::Countdown);

    role_button(
        c,
        a,
        Action::Palette,
        BUILD_TOGGLE,
        PALETTE_TOGGLE_POSITION,
        UiGroup::PaletteToggle,
    );
    for (kind, path) in [
        (TroopKind::Knight, RECRUIT_KNIGHT),
        (TroopKind::Archer, RECRUIT_ARCHER),
    ] {
        role_button(
            c,
            a,
            Action::Recruit(kind),
            path,
            troop_button_position(kind),
            UiGroup::MapControls,
        );
    }
    // Building options extend directly right of the last permanent role button.
    for (i, kind) in BuildingKind::BUILDABLE.into_iter().enumerate() {
        let p = palette_position(i);
        hud_backdrop(
            c,
            p,
            Vec2::splat(PALETTE_FRAME_SIZE),
            UiGroup::Palette,
            Some(i),
        );
        palette_panel(c, a, p, i, kind);
        let button = hit_target(c, Action::Build(kind), p, Vec2::ZERO, UiGroup::Palette);
        c.entity(button).insert(PalettePart {
            origin: p,
            alpha: 1.,
            index: i,
        });
        let preview_position = p + Vec2::Y * 5.;
        let e = sprite(
            c,
            a,
            kind.image(1),
            preview_position,
            Vec2::splat(76.),
            109.,
        );
        c.entity(e).insert((
            UiGroup::Palette,
            RenderLayers::layer(1),
            PalettePart {
                origin: preview_position,
                alpha: 1.,
                index: i,
            },
        ));
    }
    for (kind, path, counter) in [
        (
            TroopKind::Knight,
            "UI/Icons/UI_icon_sword.png",
            Label::Knights,
        ),
        (
            TroopKind::Archer,
            "UI/Icons/UI_icon_bow.png",
            Label::Archers,
        ),
    ] {
        // Read-only troop counts: all recruitment lives in the lower-left row.
        let p = troop_counter_position(kind);
        icon(
            c,
            a,
            path,
            p - Vec2::X * 40.,
            HUD_ICON_SIZE,
            2,
            UiGroup::Always,
        );
        let count = label(c, a, counter, p + Vec2::X * 2., 48., INK);
        c.entity(count).insert(UiGroup::Always);
    }
    for (action, glyph, position) in BUILDING_ACTIONS {
        glyph_button(c, a, action, glyph, position, UiGroup::Selection);
    }
    let tooltip = c
        .spawn((
            Sprite {
                image: a.image(COST_PAPER),
                custom_size: Some(Vec2::new(96., 64.)),
                image_mode: SpriteImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(18.),
                    ..default()
                }),
                ..default()
            },
            Transform::from_xyz(0., 0., 116.),
            RenderLayers::layer(1),
            Visibility::Hidden,
            CostTooltip {
                anchor: Vec2::ZERO,
                below: false,
            },
        ))
        .id();
    // Opaque white paper provides contrast without the map labels' halos.
    c.spawn((
        Text2d::default(),
        TextFont {
            font: FontSource::list([a.font.clone(), a.fallback_font.clone()]),
            font_size: FontSize::Px(36.),
            ..default()
        },
        TextColor(INK),
        Anchor::CENTER_LEFT,
        Transform::from_xyz(0., 0., 1.),
        RenderLayers::layer(1),
        Label::Cost,
        CostText,
        ChildOf(tooltip),
    ));
    c.spawn((
        Sprite {
            image: a.image(COST_PAPER),
            custom_size: Some(Vec2::new(620., 124.)),
            image_mode: SpriteImageMode::Sliced(TextureSlicer {
                border: BorderRect::all(18.),
                ..default()
            }),
            ..default()
        },
        Transform::from_xyz(0., 220., 112.),
        UiGroup::Result,
        RenderLayers::layer(1),
    ));
    let e = paper_text(c, a, "", Vec2::new(0., 220.), 69.);
    c.entity(e).insert((Label::Result, UiGroup::Result));
    let result_action = glyph_button(
        c,
        a,
        Action::Restart,
        "Retry",
        Vec2::new(0., 115.),
        UiGroup::Result,
    );
    c.entity(result_action).insert(Label::ResultAction);
}

pub fn sync_buildings(
    mut c: Commands,
    g: Res<Game>,
    a: Res<Art>,
    mut q: Query<(Entity, &mut BuildingVisual, &mut Sprite, &mut Transform)>,
    mut decorations: Query<(&Decoration, &mut Visibility)>,
    v: Res<ViewState>,
    mut last: Local<u64>,
) {
    let reset = *last != v.revision;
    *last = v.revision;
    let mut present = HashSet::new();
    for (e, mut visual, mut s, mut t) in &mut q {
        if !reset && let Some(b) = g.buildings.iter().find(|b| b.id == visual.id) {
            present.insert(b.id);
            if visual.level != b.level {
                if let Some(clip) = building_clip(b.kind, b.level) {
                    s.image = a.image(clip.path);
                    s.rect = Some(clip.rect(g.elapsed + b.id as f32 * 0.13));
                    c.entity(e).insert(Flipbook {
                        clip,
                        offset: b.id as f32 * 0.13,
                    });
                } else {
                    s.image = a.image(b.kind.image(b.level));
                }
                visual.level = b.level;
            }
            s.color = if b.construction > 0. {
                Color::WHITE.with_alpha(0.55)
            } else {
                Color::WHITE
            };
            let p = iso(b.cell.pos());
            t.translation = Vec3::new(p.x, p.y + BUILDING_FOOT_OFFSET, world_depth(p.y));
        } else {
            c.entity(e).despawn();
        }
    }
    for b in &g.buildings {
        if !present.contains(&b.id) {
            let p = iso(b.cell.pos());
            let e = sprite(
                &mut c,
                &a,
                b.kind.image(b.level),
                p + Vec2::Y * BUILDING_FOOT_OFFSET,
                Vec2::splat(BUILDING_SIZE),
                world_depth(p.y),
            );
            c.entity(e).insert(BuildingVisual {
                id: b.id,
                level: b.level,
            });
            if let Some(clip) = building_clip(b.kind, b.level) {
                set_clip(
                    &mut c,
                    &a,
                    e,
                    clip,
                    Vec2::splat(BUILDING_SIZE),
                    b.id as f32 * 0.13,
                );
            }
        }
    }
    for (d, mut vis) in &mut decorations {
        *vis = if g.building_at(d.cell).is_some() {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
}

struct ActorFacing {
    back: bool,
    flip_x: bool,
}
impl ActorFacing {
    fn from_heading(heading: Pos) -> Self {
        let back = heading[0] + heading[1] < 0.;
        let screen_x = heading[0] - heading[1];
        // Front sheets face down-right; back sheets face up-left. Their
        // horizontal mirror rules must be opposite in screen coordinates.
        let flip_x = if back { screen_x > 0. } else { screen_x < 0. };
        Self { back, flip_x }
    }
}

pub fn sync_actors(
    mut c: Commands,
    g: Res<Game>,
    a: Res<Art>,
    mut q: Query<(Entity, &ActorKey, &mut Sprite, &mut Transform)>,
) {
    struct Pose {
        key: ActorKey,
        pos: Vec2,
        path: &'static str,
        frame: usize,
        rotation: f32,
        flip: bool,
        color: Color,
    }
    let mut poses = Vec::new();
    let frame = (g.elapsed * 9.) as usize;
    for e in &g.enemies {
        let ActorFacing { back, flip_x } = ActorFacing::from_heading(e.heading);
        let (path, frames) = if e.attack.is_some() {
            (
                if back {
                    "Characters/Enemy/chr_enemy_attack_back.png"
                } else {
                    "Characters/Enemy/chr_enemy_attack.png"
                },
                10,
            )
        } else if e.moving {
            (
                if back {
                    "Characters/Enemy/chr_enemy_run_upward.png"
                } else {
                    "Characters/Enemy/chr_enemy_run_downward.png"
                },
                8,
            )
        } else {
            (
                if back {
                    "Characters/Enemy/chr_enemy_idle_back.png"
                } else {
                    "Characters/Enemy/chr_enemy_idle.png"
                },
                4,
            )
        };
        poses.push(Pose {
            key: ActorKey(0, e.id),
            pos: iso(e.pos) + Vec2::Y * ACTOR_FOOT_OFFSET,
            path,
            frame: e
                .attack
                .as_ref()
                .map_or((frame + e.id as usize) % frames, |attack| {
                    ((attack.elapsed / ATTACK_DURATION * frames as f32) as usize).min(frames - 1)
                }),
            rotation: 0.,
            flip: flip_x,
            color: if e.hit_flash > 0. {
                crate::palette::HIT
            } else if e.elite {
                crate::palette::ELITE
            } else {
                Color::WHITE
            },
        });
    }
    for guard in &g.guards {
        let ActorFacing { back, flip_x } = ActorFacing::from_heading(guard.heading);
        let (path, frames) = match guard.kind {
            TroopKind::Archer => {
                if guard.attack.is_some() {
                    (
                        if back {
                            "Characters/Archer/chr_archer_attack_back.png"
                        } else {
                            "Characters/Archer/chr_archer_attack.png"
                        },
                        9,
                    )
                } else {
                    // No archer walk sheet is provided: use the directional idle
                    // cycle while moving rather than substituting another troop.
                    (
                        if back {
                            "Characters/Archer/chr_archer_idle_back.png"
                        } else {
                            "Characters/Archer/chr_archer_idle.png"
                        },
                        4,
                    )
                }
            }
            TroopKind::Knight => {
                if guard.attack.is_some() {
                    (
                        if back {
                            "Characters/Knight/chr_knight_attack_back.png"
                        } else {
                            "Characters/Knight/chr_knight_attack.png"
                        },
                        10,
                    )
                } else if guard.moving {
                    (
                        if back {
                            "Characters/Knight/chr_knight_run_upward.png"
                        } else {
                            "Characters/Knight/chr_knight_run_backward.png"
                        },
                        8,
                    )
                } else {
                    (
                        if back {
                            "Characters/Knight/chr_knight_idle_back.png"
                        } else {
                            "Characters/Knight/chr_knight_idle.png"
                        },
                        4,
                    )
                }
            }
        };
        poses.push(Pose {
            key: ActorKey(1, guard.id),
            pos: iso(guard.pos) + Vec2::Y * ACTOR_FOOT_OFFSET,
            path,
            frame: guard
                .attack
                .as_ref()
                .map_or((frame + guard.id as usize) % frames, |attack| {
                    ((attack.elapsed / ATTACK_DURATION * frames as f32) as usize).min(frames - 1)
                }),
            rotation: 0.,
            flip: flip_x,
            color: if guard.hit_flash > 0. {
                crate::palette::HIT
            } else {
                Color::WHITE
            },
        });
    }
    for casualty in &g.casualties {
        let ActorFacing { back, flip_x } = ActorFacing::from_heading(casualty.heading);
        poses.push(Pose {
            key: ActorKey(4, casualty.id),
            pos: iso(casualty.pos) + Vec2::Y * ACTOR_FOOT_OFFSET,
            path: match (casualty.kind, back) {
                (Some(TroopKind::Knight), false) => "Characters/Knight/chr_knight_idle.png",
                (Some(TroopKind::Knight), true) => "Characters/Knight/chr_knight_idle_back.png",
                (Some(TroopKind::Archer), false) => "Characters/Archer/chr_archer_idle.png",
                (Some(TroopKind::Archer), true) => "Characters/Archer/chr_archer_idle_back.png",
                (None, false) => "Characters/Enemy/chr_enemy_idle.png",
                (None, true) => "Characters/Enemy/chr_enemy_idle_back.png",
            },
            frame: 0,
            rotation: -(casualty.age / 0.35).min(1.) * std::f32::consts::FRAC_PI_2,
            flip: flip_x,
            color: Color::WHITE.with_alpha((1. - casualty.age / 0.95).max(0.)),
        });
    }
    for civilian in g.civilians.iter().filter(|c| c.visible()) {
        let ActorFacing { back, flip_x } = ActorFacing::from_heading(civilian.heading);
        let idle = !civilian.moving;
        poses.push(Pose {
            key: ActorKey(2, civilian.id),
            pos: iso(civilian.pos) + Vec2::Y * ACTOR_FOOT_OFFSET,
            path: match (idle, back) {
                (true, false) => "Characters/Builder/chr_builder_idle.png",
                (true, true) => "Characters/Builder/chr_builder_idle_back.png",
                (false, false) => "Characters/Builder/chr_builder_run_downward.png",
                (false, true) => "Characters/Builder/chr_builder_run_upward.png",
            },
            frame: (frame + civilian.id as usize) % if idle { 4 } else { 8 },
            rotation: 0.,
            flip: flip_x,
            color: if civilian.hit_flash > 0. {
                crate::palette::HIT
            } else {
                Color::WHITE
            },
        });
    }
    for (id, &pos) in SHEEP_POSITIONS.iter().enumerate() {
        let cell = Cell(pos[0].round() as i32, pos[1].round() as i32);
        if g.building_at(cell).is_some() {
            continue;
        }
        poses.push(Pose {
            key: ActorKey(3, id as u64),
            pos: iso(pos) + Vec2::Y * ACTOR_FOOT_OFFSET,
            path: "Environment/Terrain/Sheep/env_sheep_idle.png",
            frame: (frame / 3 + id) % 4,
            rotation: 0.,
            flip: id % 2 == 1,
            color: Color::WHITE,
        });
    }
    let mut seen = HashSet::new();
    for (e, key, mut sprite, mut transform) in &mut q {
        if let Some(p) = poses.iter().find(|p| p.key == *key) {
            seen.insert(*key);
            sprite.image = a.image(p.path);
            sprite.rect = Some(Rect::new(
                p.frame as f32 * 80.,
                0.,
                (p.frame + 1) as f32 * 80.,
                80.,
            ));
            sprite.custom_size = Some(Vec2::splat(ACTOR_SIZE));
            sprite.flip_x = p.flip;
            sprite.color = p.color;
            transform.translation = p.pos.extend(world_depth(p.pos.y - ACTOR_FOOT_OFFSET));
            transform.rotation = Quat::from_rotation_z(p.rotation);
        } else {
            c.entity(e).despawn();
        }
    }
    for p in poses {
        if !seen.contains(&p.key) {
            c.spawn((
                Sprite {
                    image: a.image(p.path),
                    rect: Some(Rect::new(
                        p.frame as f32 * 80.,
                        0.,
                        (p.frame + 1) as f32 * 80.,
                        80.,
                    )),
                    custom_size: Some(Vec2::splat(ACTOR_SIZE)),
                    color: p.color,
                    flip_x: p.flip,
                    ..default()
                },
                Transform::from_translation(p.pos.extend(world_depth(p.pos.y - ACTOR_FOOT_OFFSET)))
                    .with_rotation(Quat::from_rotation_z(p.rotation)),
                p.key,
            ));
        }
    }
}

fn spawn_building_health(c: &mut Commands, art: &Art) {
    let root = c
        .spawn((
            Sprite {
                image: art.image(COST_PAPER),
                custom_size: Some(Vec2::new(240., 64.)),
                image_mode: SpriteImageMode::Sliced(TextureSlicer {
                    border: BorderRect::all(18.),
                    ..default()
                }),
                ..default()
            },
            Transform::from_xyz(0., 0., 111.),
            Visibility::Hidden,
            RenderLayers::layer(1),
            SelectedBuildingHealth::default(),
        ))
        .id();
    let label = paper_text(c, art, "", Vec2::ZERO, 26.);
    c.entity(label).insert((
        BuildingHealthText,
        Transform::from_xyz(0., 9., 1.),
        ChildOf(root),
    ));
    c.spawn((
        Sprite::from_color(MUTED.with_alpha(0.35), Vec2::new(204., 6.)),
        Transform::from_xyz(0., -15., 1.),
        RenderLayers::layer(1),
        ChildOf(root),
    ));
    c.spawn((
        Sprite::from_color(INK, Vec2::new(204., 4.)),
        Transform::from_xyz(0., -15., 2.),
        RenderLayers::layer(1),
        ChildOf(root),
        BuildingHealthFill,
    ));
}

#[expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy selected-building HUD resources and disjoint queries"
)]
pub fn sync_building_health(
    time: Res<Time<Real>>,
    game: Res<Game>,
    view: Res<ViewState>,
    art: Res<Art>,
    images: Res<Assets<Image>>,
    map: Res<MapView>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    root: Single<(&mut SelectedBuildingHealth, &mut Transform, &mut Visibility)>,
    text: Single<&mut Text2d, With<BuildingHealthText>>,
    fill: Single<
        (&mut Sprite, &mut Transform),
        (With<BuildingHealthFill>, Without<SelectedBuildingHealth>),
    >,
) {
    let (mut state, mut transform, mut visibility) = root.into_inner();
    let building = view
        .selected
        .filter(|_| UiGroup::Selection.visible(&game, &view) && !view.transitioning)
        .and_then(|cell| game.building_at(cell));
    let Some(building) = building else {
        *visibility = Visibility::Hidden;
        state.id = None;
        return;
    };
    let (hp, maximum) = game.building_health(building.cell).unwrap();
    let ratio = (hp / maximum).clamp(0., 1.);
    if state.id != Some(building.id) {
        // Ignore transparent padding so the bar sits just above the actual roof.
        let padding = art
            .images
            .get(building.kind.image(building.level))
            .and_then(|handle| images.get(handle))
            .and_then(|image| {
                let row_bytes = image.width() as usize * 4;
                image
                    .data
                    .as_ref()?
                    .chunks_exact(row_bytes)
                    .position(|row| row.chunks_exact(4).any(|pixel| pixel[3] > 128))
                    .map(|row| BUILDING_SIZE * row as f32 / image.height() as f32)
            })
            .unwrap_or(0.);
        state.top = BUILDING_FOOT_OFFSET + BUILDING_SIZE * 0.5 - padding;
    }
    state.ratio = if state.id == Some(building.id) {
        state.ratio + (ratio - state.ratio) * (1. - (-12. * time.delta_secs()).exp())
    } else {
        ratio
    };
    state.id = Some(building.id);
    let ground = map.world_to_screen(iso(building.cell.pos()), window.size());
    if !Rect::from_corners(Vec2::ZERO, window.size()).contains(ground) {
        *visibility = Visibility::Hidden;
        return;
    }
    let top = iso(building.cell.pos()) + Vec2::Y * state.top;
    let anchor = camera::screen_to_hud(map.world_to_screen(top, window.size()), window.size());
    let half = camera::hud_size(window.size()) * 0.5;
    transform.translation.x = anchor.x.clamp(-half.x + 126., half.x - 126.);
    transform.translation.y = (anchor.y + 38.).clamp(-half.y + 44., half.y - 126.);
    *visibility = Visibility::Visible;
    let value = format!("Lv {} · {:.0} / {:.0}", building.level, hp, maximum);
    let mut text = text.into_inner();
    if text.0 != value {
        text.0 = value;
    }
    let (mut sprite, mut bar_transform) = fill.into_inner();
    let width = 204. * state.ratio;
    sprite.custom_size = Some(Vec2::new(width, 4.));
    bar_transform.translation.x = (width - 204.) * 0.5;
}

/// Living characters show their health bars even at full health. Bars share
/// their owner's depth, so nearer walls hide them. Selected buildings use a separate HUD bar.
pub fn sync_health_bars(
    mut commands: Commands,
    game: Res<Game>,
    mut query: Query<(Entity, &HealthBar, &mut Sprite, &mut Transform)>,
) {
    let mut states = Vec::new();
    for enemy in game.enemies.iter().filter(|e| e.hp > 0.) {
        states.push((
            ActorKey(0, enemy.id),
            iso(enemy.pos),
            enemy.hp / enemy.max_hp,
            ENEMY_COLOR,
        ));
    }
    for guard in game.guards.iter().filter(|g| g.hp > 0.) {
        states.push((
            ActorKey(1, guard.id),
            iso(guard.pos),
            guard.hp / guard.kind.max_hp(),
            if guard.kind == TroopKind::Archer {
                crate::palette::ARCHER_COLOR
            } else {
                KNIGHT_COLOR
            },
        ));
    }
    for civilian in game.civilians.iter().filter(|c| c.visible()) {
        states.push((
            ActorKey(2, civilian.id),
            iso(civilian.pos),
            civilian.hp / CIVILIAN_HP,
            crate::palette::CIVILIAN_COLOR,
        ));
    }
    let appearance = |ground: Vec2, ratio: f32, color: Color, foreground: bool| {
        let width = 40. * ART_SCALE;
        let drawn = if foreground {
            width * ratio.clamp(0., 1.)
        } else {
            width
        };
        (
            Vec2::new(drawn, if foreground { 1.3 } else { 2.5 }),
            if foreground {
                color
            } else {
                INK.with_alpha(0.3)
            },
            Transform::from_xyz(
                ground.x + (drawn - width) * 0.5,
                ground.y + ACTOR_SIZE,
                world_depth(ground.y) + if foreground { 0.0002 } else { 0.0001 },
            ),
        )
    };
    let mut present = HashSet::new();
    for (entity, bar, mut sprite, mut transform) in &mut query {
        if let Some((_, ground, ratio, color)) =
            states.iter().find(|(key, _, _, _)| *key == bar.key)
        {
            present.insert((bar.key, bar.foreground));
            let (size, color, placement) = appearance(*ground, *ratio, *color, bar.foreground);
            sprite.custom_size = Some(size);
            sprite.color = color;
            *transform = placement;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (key, ground, ratio, color) in states {
        for foreground in [false, true] {
            if !present.contains(&(key, foreground)) {
                let (size, color, transform) = appearance(ground, ratio, color, foreground);
                commands.spawn((
                    Sprite::from_color(color, size),
                    transform,
                    HealthBar { key, foreground },
                ));
            }
        }
    }
}

/// Equal foot positions are common when workers stop at the keep. Give every
/// solid a distinct, stable painter slot, independent of its animated texture.
/// Health bars stay inside their owner's slot rather than sharing another solid's Z.
#[expect(clippy::type_complexity, reason = "Disjoint Bevy rendering queries")]
pub fn sort_world(
    mut solids: Query<
        (
            Entity,
            &mut Transform,
            Option<&BuildingVisual>,
            Option<&Decoration>,
            Option<&ActorKey>,
        ),
        Or<(With<BuildingVisual>, With<Decoration>, With<ActorKey>)>,
    >,
    mut bars: Query<
        (&HealthBar, &mut Transform),
        (
            Without<BuildingVisual>,
            Without<Decoration>,
            Without<ActorKey>,
        ),
    >,
) {
    let mut order = Vec::new();
    for (entity, transform, building, decoration, actor) in &solids {
        let (ground, category, id) = if let Some(building) = building {
            (
                transform.translation.truncate() - Vec2::Y * BUILDING_FOOT_OFFSET,
                8,
                building.id,
            )
        } else if let Some(decoration) = decoration {
            (
                decoration.ground,
                7,
                ((decoration.cell.0 + 32) * 128 + decoration.cell.1 + 32) as u64 * 256
                    + decoration.index as u64,
            )
        } else {
            let actor = actor.unwrap();
            (
                transform.translation.truncate() - Vec2::Y * ACTOR_FOOT_OFFSET,
                actor.0,
                actor.1,
            )
        };
        // Sub-pixel tolerance absorbs float round-off in the foot offset only.
        let row = (ground.y * 256.).round() as i32;
        let owner = actor.copied();
        order.push((entity, row, category, id, owner));
    }
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)));
    let mut owner_depths = HashMap::new();
    let depth_step = (50. / order.len().max(1) as f32).min(0.04);
    for (index, (entity, _, _, _, owner)) in order.into_iter().enumerate() {
        let depth = 8. + index as f32 * depth_step;
        solids.get_mut(entity).unwrap().1.translation.z = depth;
        if let Some(owner) = owner {
            owner_depths.insert(owner, depth);
        }
    }
    for (bar, mut transform) in &mut bars {
        if let Some(depth) = owner_depths.get(&bar.key) {
            transform.translation.z = depth + depth_step * if bar.foreground { 0.5 } else { 0.25 };
        }
    }
}

pub fn sync_grid(
    game: Res<Game>,
    view: Res<ViewState>,
    art: Res<Art>,
    mut tiles: Query<(&GridVisual, &mut Sprite, &mut Visibility)>,
) {
    for (tile, mut sprite, mut visibility) in &mut tiles {
        let hovered = view.hover == Some(tile.0)
            && (view.build.is_some() || game.building_at(tile.0).is_some())
            && !game.finished();
        let selected = view.selected == Some(tile.0);
        let invalid = hovered
            && view
                .build
                .is_some_and(|kind| game.can_build(kind, tile.0).is_err());
        *visibility = if hovered || selected || view.grid || view.build.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        sprite.image = art.image(if (hovered || selected) && !invalid {
            GRID_YELLOW
        } else {
            GRID_GREY
        });
        sprite.color = if invalid {
            INK
        } else if hovered || selected {
            Color::WHITE
        } else {
            Color::WHITE.with_alpha(0.35)
        };
    }
}
// Building ranges and unit selections share the same gizmo stroke and opacity.
fn range_ring(g: &mut Gizmos, p: Pos, r: f32) {
    let pts = (0..=64).map(|i| {
        let t = i as f32 * std::f32::consts::TAU / 64.;
        iso([p[0] + t.cos() * r, p[1] + t.sin() * r]).extend(5.)
    });
    g.linestrip(pts, MUTED.with_alpha(0.5));
}
pub fn draw_map(
    mut gizmos: Gizmos,
    g: Res<Game>,
    v: Res<ViewState>,
    a: Res<Art>,
    pointer: Res<camera::MapPointer>,
    mut ghost: Query<(&mut Sprite, &mut Transform, &mut Visibility), With<Ghost>>,
) {
    if !v.in_game {
        return;
    }
    if let Some(cell) = v.selected
        && let Some(b) = g.building_at(cell)
        && matches!(b.kind, BuildingKind::Tower | BuildingKind::Keep)
    {
        range_ring(&mut gizmos, cell.pos(), b.range());
    }
    for (mut sprite, mut transform, mut vis) in &mut ghost {
        if let (Some(kind), Some(cell)) = (v.build, v.hover)
            && !g.finished()
        {
            *vis = Visibility::Visible;
            sprite.image = a.image(kind.image(1));
            sprite.color = if g.can_build(kind, cell).is_ok() {
                crate::palette::BUILD_VALID.with_alpha(0.6)
            } else {
                crate::palette::BUILD_INVALID.with_alpha(0.55)
            };
            transform.translation = (iso(cell.pos()) + Vec2::Y * BUILDING_FOOT_OFFSET).extend(80.);
            if kind == BuildingKind::Tower {
                range_ring(&mut gizmos, cell.pos(), 2.55);
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
    for b in &g.buildings {
        let p = iso(b.cell.pos());
        if b.construction > 0. {
            gizmos.line(
                (p - Vec2::X * 24.).extend(70.),
                (p + Vec2::X * 24.).extend(70.),
                MUTED,
            );
            gizmos.line(
                (p - Vec2::X * 24.).extend(71.),
                (p + Vec2::X * (24. - b.construction / 3.5 * 48.)).extend(71.),
                INK,
            );
        }
        if b.level > 1 {
            for i in 0..b.level {
                let d = p + Vec2::new(-6. + i as f32 * 6., -9.);
                gizmos.line(d.extend(70.), (d + Vec2::Y * 4.).extend(70.), ACCENT);
            }
        }
    }
    for bolt in &g.bolts {
        let length = distance(bolt.origin, bolt.aim).max(0.001);
        let t = (distance(bolt.origin, bolt.pos) / length).clamp(0., 1.);
        let height =
            |t: f32| bolt.start_height * (1. - t) + 8. * t + (t * std::f32::consts::PI).sin() * 10.;
        let p = iso(bolt.pos) + Vec2::Y * height(t);
        let prior_t = (t - 0.09).max(0.);
        let prior = iso([
            bolt.origin[0] + (bolt.aim[0] - bolt.origin[0]) * prior_t,
            bolt.origin[1] + (bolt.aim[1] - bolt.origin[1]) * prior_t,
        ]) + Vec2::Y * height(prior_t);
        let dir = (p - prior).normalize_or_zero();
        let wing = Vec2::new(-dir.y, dir.x) * 2.5;
        gizmos.line(prior.extend(74.), p.extend(74.), INK.with_alpha(0.35));
        gizmos.line((p - dir * 9.).extend(75.), p.extend(75.), INK);
        gizmos.line((p - dir * 4. + wing).extend(75.), p.extend(75.), INK);
        gizmos.line((p - dir * 4. - wing).extend(75.), p.extend(75.), INK);
    }
    for guard in &g.guards {
        if v.selected_guards.contains(&guard.id)
            || pointer
                .selection_box
                .is_some_and(|area| area.contains(guard_selection_point(guard.pos)))
        {
            range_ring(&mut gizmos, guard.pos, 0.2);
        }
    }
    if let Some(area) = pointer.selection_box {
        gizmos.linestrip(
            [
                area.min,
                Vec2::new(area.max.x, area.min.y),
                area.max,
                Vec2::new(area.min.x, area.max.y),
                area.min,
            ]
            .map(|p| p.extend(90.)),
            MUTED.with_alpha(0.5),
        );
    }
    for effect in &g.effects {
        if effect.kind == EffectKind::Hit {
            let p = iso(effect.pos) + Vec2::Y * 10.;
            let alpha = (1. - effect.age / 0.22).max(0.);
            for dir in [
                Vec2::new(1., 1.),
                Vec2::new(-1., 1.),
                Vec2::new(1., -1.),
                Vec2::new(-1., -1.),
            ] {
                gizmos.line(
                    (p + dir * (2. + effect.age * 10.)).extend(76.),
                    (p + dir * (5. + effect.age * 14.)).extend(76.),
                    INK.with_alpha(alpha),
                );
            }
            continue;
        }
        let p = iso(effect.pos);
        let r = effect.age * 16.;
        let pts = (0..=12).map(|i| {
            let t = i as f32 * std::f32::consts::TAU / 12.;
            (p + Vec2::new(t.cos() * r, t.sin() * r * 0.5)).extend(70.)
        });
        gizmos.linestrip(
            pts,
            if effect.good {
                MUTED.with_alpha(1. - effect.age / 1.15)
            } else {
                INK.with_alpha(1. - effect.age / 1.15)
            },
        );
    }
}

/// Draw the supplied 35px cursor in screen space, independent of map/HUD zoom.
/// Restore the OS pointer on focus loss or while its asset is still loading.
pub fn sync_cursor(
    window: Single<(&Window, &mut bevy::window::CursorOptions), With<bevy::window::PrimaryWindow>>,
    assets: Res<AssetServer>,
    mut cursor: Single<(&mut Sprite, &mut Transform, &mut Visibility), With<GameCursor>>,
) {
    let (window, mut options) = window.into_inner();
    let position = window
        .cursor_position()
        .filter(|p| window.focused && p.cmpge(Vec2::ZERO).all() && p.cmplt(window.size()).all());
    if let Some(position) = position
        && assets.is_loaded_with_dependencies(cursor.0.image.id())
    {
        let units = camera::hud_size(window.size()) / window.size();
        cursor.0.custom_size = Some(Vec2::splat(35.) * units);
        cursor.1.translation = (camera::screen_to_hud(position, window.size())
            - Vec2::new(3., -3.) * units)
            .extend(200.);
        *cursor.2 = Visibility::Visible;
        options.visible = false;
    } else {
        *cursor.2 = Visibility::Hidden;
        options.visible = true;
    }
}

/// UI time is independent of simulation pause/speed. Reversing a toggle keeps
/// the current reveal value, and both pictures and hit targets move together.
#[expect(clippy::type_complexity, reason = "Bevy animation query")]
pub fn animate_palette(
    time: Res<Time<Real>>,
    game: Res<Game>,
    mut view: ResMut<ViewState>,
    mut parts: Query<(
        &PalettePart,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
        Option<&mut Hitbox>,
        Has<ButtonFace>,
    )>,
) {
    let target = if view.in_game && view.palette && !game.finished() {
        1.
    } else {
        0.
    };
    let step = time.delta_secs().min(0.05) / PALETTE_DURATION;
    view.palette_reveal += (target - view.palette_reveal).clamp(-step, step);
    for (part, mut transform, mut sprite, mut visibility, hit, button) in &mut parts {
        // A shared reversible timeline staggers each option. Closing naturally
        // retracts the last option first, even when interrupted halfway through.
        let t = ((view.palette_reveal * PALETTE_DURATION
            - part.index as f32 * PALETTE_STAGGER_SECONDS)
            / PALETTE_ITEM_SECONDS)
            .clamp(0., 1.);
        let eased = t * t * (3. - 2. * t);
        let position = part.origin - Vec2::X * (PALETTE_SPACING * (1. - eased));
        transform.translation.x = position.x;
        transform.translation.y = position.y;
        let alpha = if button {
            sprite.color.alpha()
        } else {
            part.alpha
        };
        sprite.color.set_alpha(alpha * eased);
        *visibility = if t > 0. {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(mut hit) = hit {
            hit.center = position;
            // Enable near the final position so a sliding option cannot steal
            // clicks from the house button or its still-unfolding neighbor.
            hit.size = if eased > 0.9 && !game.finished() {
                Vec2::splat(PALETTE_FRAME_SIZE)
            } else {
                Vec2::ZERO
            };
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "Bevy HUD system parameters")]
pub fn update_hud(
    g: Res<Game>,
    v: Res<ViewState>,
    art: Res<Art>,
    map: Res<MapView>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut labels: Query<(&Label, &mut Text2d, &mut TextColor)>,
    mut buttons: Query<(&Action, &Hitbox, &UiGroup, &mut Sprite), With<ButtonFace>>,
    mut panels: Query<(&PaperPanel, &mut Sprite), Without<ButtonFace>>,
    mut parts: Query<(&UiGroup, &mut Visibility), Without<CostTooltip>>,
    mut tooltips: Query<(&mut CostTooltip, &mut Visibility)>,
) {
    let hovered_button = buttons.iter().find_map(|(action, hit, group, _)| {
        let hit = hit.resolved(*action, v.selected, &g, &map, window.size());
        (group.visible(&g, &v) && v.hud_cursor.is_some_and(|p| hit.contains(p)))
            .then_some((*action, hit.center))
    });
    let hovered = hovered_button.map(|(action, _)| action);
    let feedback = v.building_feedback.as_ref().filter(|feedback| {
        v.in_game
            && !v.transitioning
            && !g.finished()
            && v.selected.is_none_or(|cell| cell == feedback.cell)
            && hovered.is_none_or(|action| action == feedback.action)
            && building_action_anchor(feedback.cell, &map, window.size()).is_some()
    });
    let mut show_tooltip = false;
    for (kind, mut text, mut color) in &mut labels {
        let s = match kind {
            Label::Wood => g.stock.wood.to_string(),
            Label::Food => g.stock.food.to_string(),
            Label::Stone => g.stock.stone.to_string(),
            Label::Population => format!("{}/{}", g.used(), g.capacity()),
            Label::Knights => g
                .guards
                .iter()
                .filter(|guard| guard.kind == TroopKind::Knight)
                .count()
                .to_string(),
            Label::Archers => g
                .guards
                .iter()
                .filter(|guard| guard.kind == TroopKind::Archer)
                .count()
                .to_string(),
            Label::Countdown => match g.phase {
                Phase::Planning => format!("{:.0}s", g.countdown.max(0.).ceil()),
                _ => "0s".into(),
            },
            Label::Pause => if v.paused { ">" } else { "||" }.into(),
            Label::Speed => format!("{}x", v.speed as u32),
            Label::Cost if feedback.is_some() => feedback.unwrap().text.clone(),
            Label::Cost => match hovered {
                Some(Action::Build(BuildingKind::Depot)) => format!(
                    "Small Castle\nDrop-off\n{}",
                    BuildingKind::Depot.cost().label()
                ),
                Some(Action::Build(kind)) => format!("{}\n{}", kind.name(), kind.cost().label()),

                Some(Action::Upgrade) => v
                    .selected
                    .and_then(|c| g.building_at(c))
                    .map(|b| {
                        if b.construction > 0. {
                            "Under construction".into()
                        } else if b.kind == BuildingKind::House {
                            "Build more houses\nto add population".into()
                        } else if b.level >= 3 {
                            "Max level".into()
                        } else if b.cell != KEEP && b.level >= g.age {
                            format!("Upgrade\nRequires town center\nLevel {}", b.level + 1)
                        } else {
                            format!(
                                "Upgrade\nLevel {} to {}\n{}",
                                b.level,
                                b.level + 1,
                                g.upgrade_cost(b.cell).label()
                            )
                        }
                    })
                    .unwrap_or_default(),
                Some(Action::Repair) => v
                    .selected
                    .and_then(|cell| g.building_health(cell))
                    .map(|(hp, maximum)| {
                        if hp >= maximum {
                            "Fully repaired".into()
                        } else {
                            format!(
                                "Repair\n+{:.0} HP\nWood 40\nStone 25",
                                (maximum - hp).min(200.)
                            )
                        }
                    })
                    .unwrap_or_default(),
                Some(Action::Demolish) => v
                    .selected
                    .and_then(|cell| g.building_at(cell))
                    .map(|building| {
                        if building.kind == BuildingKind::Keep {
                            "Town center\nCannot demolish".into()
                        } else {
                            let cost = building.kind.cost();
                            format!(
                                "Demolish\nRefund\n{}",
                                Stock::new(
                                    cost.wood * 3 / 5,
                                    cost.food * 3 / 5,
                                    cost.stone * 3 / 5
                                )
                                .label()
                            )
                        }
                    })
                    .unwrap_or_default(),
                Some(Action::Recruit(kind)) => {
                    format!("{}\n{}", kind.name(), kind.cost().label())
                }
                _ => String::new(),
            },
            Label::Result => if g.phase == Phase::Won {
                "Victory"
            } else {
                "Settlement lost"
            }
            .into(),
            Label::ResultAction => if g.phase == Phase::Won {
                "Back"
            } else {
                "Retry"
            }
            .into(),
        };
        if matches!(kind, Label::Cost) {
            show_tooltip = !s.is_empty() && !v.transitioning;
        }
        if text.0 != s {
            text.0 = s;
        }
        if matches!(
            kind,
            Label::Wood | Label::Food | Label::Stone | Label::Population
        ) {
            color.0 = v.resource_flash.color(*kind);
        }
    }
    for (mut tooltip, mut visibility) in &mut tooltips {
        *visibility = if show_tooltip {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if let Some(feedback) = feedback {
            tooltip.anchor =
                building_action_position(&g, feedback.cell, feedback.action, &map, window.size())
                    // Upgrading to the cap or demolishing removes the clicked button;
                    // keep its result visible beneath the former building position.
                    .or_else(|| building_action_anchor(feedback.cell, &map, window.size()))
                    .unwrap();
            tooltip.below = true;
        } else if let Some((action, center)) = hovered_button {
            tooltip.anchor = center;
            tooltip.below = matches!(action, Action::Upgrade | Action::Repair | Action::Demolish);
        }
    }
    for (action, _, _, mut sprite) in &mut buttons {
        let selected = *action == Action::Palette && v.palette
            || matches!(action, Action::Build(kind) if v.build == Some(*kind));
        sprite.color = if hovered == Some(*action) || selected {
            INK.with_alpha(0.065)
        } else {
            Color::NONE
        };
    }
    for (panel, mut sprite) in &mut panels {
        let hovering = hovered == Some(panel.0);
        let selected = match panel.0 {
            Action::Build(kind) => v.build == Some(kind),
            Action::Palette => v.palette,
            Action::Pause => v.paused,
            Action::Speed => v.speed > 1.,
            _ => false,
        };
        let path = if selected || hovering && mouse.pressed(MouseButton::Left) {
            BUILD_PANEL_PRESSED
        } else if hovering {
            BUILD_PANEL_HOVER
        } else {
            BUILD_PANEL_NORMAL
        };
        let image = art.image(path);
        if sprite.image != image {
            sprite.image = image;
        }
    }
    for (group, mut visibility) in &mut parts {
        if matches!(group, UiGroup::Palette) {
            continue; // Animated visibility also covers the closing transition.
        }
        *visibility = if group.visible(&g, &v) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

/// Fit the paper from completed text layout before Bevy prepares sprite
/// materials. Wait one frame for changed text so paper and lettering appear
/// together at the correct size, including after font loading or DPI changes.
pub fn fit_cost_tooltip(
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    mut labels: Query<(&TextLayoutInfo, &ChildOf, Ref<Text2d>, &mut Transform), With<CostText>>,
    mut papers: Query<
        (&CostTooltip, &mut Sprite, &mut Transform, &mut Visibility),
        Without<CostText>,
    >,
) {
    for (layout, parent, text, mut text_transform) in &mut labels {
        let Ok((tooltip, mut sprite, mut transform, mut visibility)) =
            papers.get_mut(parent.parent())
        else {
            continue;
        };
        if text.is_changed() || layout.size.x <= 0. {
            *visibility = Visibility::Hidden;
            continue;
        }
        let text_size = layout.size / layout.scale_factor.max(0.001);
        let size = (text_size + COST_PAPER_PADDING * 2.).max(Vec2::new(96., 64.));
        if sprite.custom_size != Some(size) {
            sprite.custom_size = Some(size);
        }
        let half_width = size.x * 0.5;
        let half_screen = camera::hud_size(window.size()) * 0.5;
        text_transform.translation.x = -half_width + COST_PAPER_PADDING.x;
        transform.translation.x = (tooltip.anchor.x + half_width - PALETTE_FRAME_SIZE * 0.5).clamp(
            -half_screen.x + 15. + half_width,
            half_screen.x - 15. - half_width,
        );
        let offset = size.y * 0.5 + 46.;
        let direction = if tooltip.below { -1. } else { 1. };
        let preferred = tooltip.anchor.y + direction * offset;
        let alternate = tooltip.anchor.y - direction * offset;
        let low = -half_screen.y + 10. + size.y * 0.5;
        let high = half_screen.y - 108. - size.y * 0.5;
        transform.translation.y = if (low..=high).contains(&preferred) {
            preferred
        } else if (low..=high).contains(&alternate) {
            alternate
        } else {
            preferred.clamp(low, high)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_upgrades_hide_art_and_hit_targets_and_center_remaining_buttons() {
        let mut app = App::new();
        app.init_resource::<Game>()
            .init_resource::<ViewState>()
            .init_resource::<MapView>()
            .add_systems(Update, sync_building_actions);
        let window = Window::default();
        let size = window.size();
        app.world_mut().spawn((window, bevy::window::PrimaryWindow));
        for (action, _, _) in BUILDING_ACTIONS {
            app.world_mut().spawn((
                BuildingActionPart(action),
                Transform::default(),
                Visibility::Visible,
                Hitbox {
                    center: Vec2::ZERO,
                    size: BUILDING_ACTION_SIZE,
                },
            ));
        }
        for (kind, level, age, construction, available) in [
            (BuildingKind::House, 1, 3, 0., false),
            (BuildingKind::Keep, 1, 1, 0., true),
            (BuildingKind::Keep, 3, 3, 0., false),
            (BuildingKind::Tower, 1, 1, 0., false),
            (BuildingKind::Tower, 1, 2, 0., true),
            (BuildingKind::Tower, 2, 2, 0., false),
            (BuildingKind::Tower, 2, 3, 0., true),
            (BuildingKind::Tower, 3, 3, 0., false),
            (BuildingKind::Farm, 1, 2, 1., false),
            (BuildingKind::Farm, 1, 2, 0., true),
        ] {
            let cell = if kind == BuildingKind::Keep {
                KEEP
            } else {
                Cell(2, 4)
            };
            {
                let mut game = app.world_mut().resource_mut::<Game>();
                game.age = age;
                // A shortage keeps eligible upgrades clickable to explain the failure.
                game.stock = Stock::default();
                let building = game.buildings.iter_mut().find(|b| b.cell == cell).unwrap();
                building.kind = kind;
                building.level = level;
                building.construction = construction;
            }
            app.world_mut().resource_mut::<ViewState>().selected = Some(cell);
            app.update();
            let mut query = app
                .world_mut()
                .query::<(&BuildingActionPart, &Visibility, &Hitbox)>();
            let world = app.world();
            let game = world.resource::<Game>();
            let map = world.resource::<MapView>();
            let mut center = Vec2::ZERO;
            let mut count = 0;
            for (part, visibility, hit) in query.iter(world) {
                let shown = part.0 != Action::Upgrade || available;
                assert_eq!(
                    *visibility == Visibility::Visible,
                    shown,
                    "{kind:?} Lv{level}"
                );
                let resolved = hit.resolved(part.0, Some(cell), game, map, size);
                assert_eq!(hit.size.min_element() > 0., shown);
                assert_eq!(resolved.size.min_element() > 0., shown);
                if shown {
                    assert_eq!(hit.center, resolved.center);
                    center += hit.center;
                    count += 1;
                } else {
                    assert!(!resolved.contains(hit.center));
                }
            }
            assert!(
                (center / count as f32 - building_action_anchor(cell, map, size).unwrap()).length()
                    < 0.01
            );
        }
    }

    #[test]
    fn selected_building_health_uses_castle_damage_levels_and_animated_repairs() {
        let mut game = Game {
            keep_hp: 490.,
            ..default()
        };
        let tower = Cell(2, 4);
        game.buildings
            .iter_mut()
            .find(|b| b.cell == tower)
            .unwrap()
            .damage = 120.;
        let mut app = App::new();
        app.insert_resource(game)
            .init_resource::<ViewState>()
            .init_resource::<MapView>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Time<Real>>()
            .insert_resource(Art {
                font: default(),
                fallback_font: default(),
                images: [(COST_PAPER.to_owned(), Handle::default())].into(),
            })
            .add_systems(Startup, |mut commands: Commands, art: Res<Art>| {
                spawn_building_health(&mut commands, &art)
            })
            .add_systems(Update, sync_building_health);
        app.world_mut()
            .spawn((Window::default(), bevy::window::PrimaryWindow));
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<SelectedBuildingHealth>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Hidden
        );
        let label = app
            .world_mut()
            .query_filtered::<Entity, With<BuildingHealthText>>()
            .single(app.world())
            .unwrap();
        app.world_mut().resource_mut::<ViewState>().selected = Some(KEEP);
        app.update();
        assert_eq!(
            app.world().get::<Text2d>(label).unwrap().0,
            "Lv 1 · 490 / 700"
        );
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Visible
        );
        app.world_mut().resource_mut::<ViewState>().selected = Some(tower);
        app.update();
        assert_eq!(
            app.world().get::<Text2d>(label).unwrap().0,
            "Lv 1 · 180 / 300"
        );
        assert!(
            (app.world()
                .get::<SelectedBuildingHealth>(root)
                .unwrap()
                .ratio
                - 0.6)
                .abs()
                < 0.001
        );
        app.world_mut()
            .resource_mut::<Game>()
            .repair_at(tower)
            .unwrap();
        app.world_mut().resource_mut::<ViewState>().paused = true;
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(std::time::Duration::from_millis(100));
        app.update();
        let ratio = app
            .world()
            .get::<SelectedBuildingHealth>(root)
            .unwrap()
            .ratio;
        assert!(
            ratio > 0.6 && ratio < 1.,
            "A repair animates even while paused"
        );
        assert_eq!(
            app.world().get::<Text2d>(label).unwrap().0,
            "Lv 1 · 300 / 300"
        );
        app.world_mut()
            .resource_mut::<Game>()
            .upgrade(KEEP)
            .unwrap();
        app.world_mut().resource_mut::<ViewState>().selected = Some(KEEP);
        app.update();
        assert_eq!(
            app.world().get::<Text2d>(label).unwrap().0,
            "Lv 2 · 840 / 950"
        );
        app.world_mut().resource_mut::<ViewState>().selected = None;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Hidden
        );
        app.world_mut().resource_mut::<ViewState>().selected = Some(KEEP);
        app.world_mut().resource_mut::<Game>().phase = Phase::Won;
        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn living_characters_show_health_bars_from_full_health_in_their_owner_colors() {
        let mut game = Game::default();
        game.recruit_troop(TroopKind::Knight).unwrap();
        game.recruit_troop(TroopKind::Archer).unwrap();
        game.start_wave();
        game.tick(0.025);
        let mut expected = Vec::new();
        for guard in &game.guards {
            expected.push((
                ActorKey(1, guard.id),
                if guard.kind == TroopKind::Archer {
                    crate::palette::ARCHER_COLOR
                } else {
                    KNIGHT_COLOR
                },
            ));
        }
        expected.push((ActorKey(0, game.enemies[0].id), ENEMY_COLOR));
        for civilian in game.civilians.iter().filter(|civilian| civilian.visible()) {
            expected.push((ActorKey(2, civilian.id), crate::palette::CIVILIAN_COLOR));
        }
        let knight = ActorKey(1, game.guards[0].id);
        let civilian = game.civilians[0].id;
        game.keep_hp -= 100.;
        game.buildings
            .iter_mut()
            .find(|b| b.kind == BuildingKind::Tower)
            .unwrap()
            .damage = 50.;
        let mut app = App::new();
        app.insert_resource(game)
            .add_systems(Update, sync_health_bars);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&HealthBar>()
                .iter(app.world())
                .count(),
            expected.len() * 2,
            "Buildings must not add health bars, even when damaged"
        );
        for (key, color) in expected {
            let (_, sprite) = app
                .world_mut()
                .query::<(&HealthBar, &Sprite)>()
                .iter(app.world())
                .find(|(bar, _)| bar.key == key && bar.foreground)
                .unwrap();
            assert_eq!(sprite.color, color);
            assert_eq!(sprite.custom_size.unwrap().x, 40. * ART_SCALE);
        }
        // Damage shortens the existing bar; healing fully must not hide it.
        for ratio in [0.5, 1.] {
            {
                let mut game = app.world_mut().resource_mut::<Game>();
                game.guards[0].hp = game.guards[0].kind.max_hp() * ratio;
            }
            app.update();
            let (_, sprite) = app
                .world_mut()
                .query::<(&HealthBar, &Sprite)>()
                .iter(app.world())
                .find(|(bar, _)| bar.key == knight && bar.foreground)
                .unwrap();
            assert_eq!(sprite.custom_size.unwrap().x, 40. * ART_SCALE * ratio);
        }
        app.world_mut().resource_mut::<Game>().civilians[0].state = CivilianState::Sheltered;
        app.update();
        assert!(
            !app.world_mut()
                .query::<&HealthBar>()
                .iter(app.world())
                .any(|bar| bar.key == ActorKey(2, civilian))
        );
    }

    #[test]
    fn outer_woodland_is_sparse_and_ridges_avoid_water_and_enemy_entries() {
        let mut cells = 0;
        let mut trunks = 0;
        let mut clearings = 0;
        for x in -5..=MAP_SIZE + 5 {
            for y in -5..=MAP_SIZE + 5 {
                let cell = Cell(x, y);
                if cell.inside() || woodland_river(cell) || WOODLAND_MOUNTAINS.contains(&cell) {
                    continue;
                }
                let count = forest_trees(cell).len();
                cells += 1;
                trunks += count;
                clearings += usize::from(count == 0);
            }
        }
        let density = trunks as f32 / cells as f32;
        assert!(
            (1.3..2.).contains(&density),
            "Expected one to two trunks per outer cell: {density}"
        );
        assert!(
            clearings > cells / 4,
            "Keep irregular open glades between groves"
        );
        for &cell in WOODLAND_MOUNTAINS {
            assert!(!cell.inside() && !woodland_river(cell));
            // Leave both normal and fallback entry strips free of mountains.
            assert!(cell.1 < 0 || cell.1 >= MAP_SIZE || cell.0 < -2 || cell.0 > MAP_SIZE + 1);
        }
    }

    #[test]
    fn woodland_rivers_join_map_with_continuous_bends_and_dry_approaches() {
        let mut bends = 0;
        for x in -14..=MAP_SIZE + 14 {
            for y in -14..=MAP_SIZE + 14 {
                let cell = Cell(x, y);
                if is_river(cell) {
                    assert_eq!(scenery_river_connections(cell), river_connections(cell));
                }
                if woodland_river(cell) {
                    let mask = scenery_river_connections(cell);
                    assert_eq!(
                        mask.count_ones(),
                        2,
                        "Disconnected or touching bends at {cell:?}"
                    );
                    assert!(river_segment(mask).is_some());
                    bends += usize::from(![3, 12].contains(&mask));
                }
            }
        }
        assert!(bends >= 20, "All three outer streams should meander");
        for path in WOODLAND_RIVERS {
            for segment in path.windows(2) {
                assert!(segment[0].0 == segment[1].0 || segment[0].1 == segment[1].1);
            }
        }
        // Include fallback entrances when buildings occupy the normal entry,
        // not just the three initial lanes. No approach may cross scenery water.
        for y in 0..MAP_SIZE {
            for (border, outer) in [(0, [-2, -1]), (MAP_SIZE - 1, [MAP_SIZE, MAP_SIZE + 1])] {
                if walkable(Cell(border, y)) {
                    for x in outer {
                        assert!(!woodland_river(Cell(x, y)), "Flooded entry at {x}, {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn forest_tiles_mix_species_with_stable_individual_trunk_positions() {
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let cell = Cell(x, y);
                if terrain(cell) != Land::Forest {
                    continue;
                }
                let trees = forest_trees(cell);
                assert!(
                    trees
                        .iter()
                        .any(|(_, clip, _, _)| clip.path.contains("pines"))
                );
                assert!(
                    trees
                        .iter()
                        .any(|(_, clip, _, _)| clip.path.contains("oaks"))
                );
                assert!(
                    trees
                        .iter()
                        .all(|(ground, _, _, _)| uniso(*ground) == Some(cell))
                );
                let again = forest_trees(cell);
                assert!(trees.iter().zip(again).all(
                    |((pos, clip, phase, flip), (p, c, f, mirror))| *pos == p
                        && clip.path == c.path
                        && *phase == f
                        && *flip == mirror
                ));
                for (i, (pos, _, _, _)) in trees.iter().enumerate() {
                    assert!(
                        trees[i + 1..]
                            .iter()
                            .all(|(p, _, _, _)| p.distance(*pos) > 3.)
                    );
                }
            }
        }
    }

    fn actor_test_app(game: Game) -> App {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut images = Assets::<Image>::default();
        let mut art = Art {
            font: Handle::default(),
            fallback_font: Handle::default(),
            images: HashMap::new(),
        };
        for directory in [
            "Characters/Builder",
            "Characters/Knight",
            "Characters/Archer",
            "Characters/Enemy",
            "Environment/Terrain/Sheep",
        ] {
            for entry in std::fs::read_dir(root.join(directory)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|extension| extension == "png") {
                    art.images.insert(
                        path.strip_prefix(&root)
                            .unwrap()
                            .to_str()
                            .unwrap()
                            .to_owned(),
                        images.add(Image::default()),
                    );
                }
            }
        }
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(images)
            .insert_resource(art)
            .add_systems(Update, sync_actors);
        app
    }

    fn assert_actor_facing(app: &mut App, key: ActorKey, path: &str, flip_x: bool) {
        let expected_image = app.world().resource::<Art>().image(path);
        let (_, sprite) = app
            .world_mut()
            .query::<(&ActorKey, &Sprite)>()
            .iter(app.world())
            .find(|(actor, _)| **actor == key)
            .unwrap();
        assert_eq!(
            sprite.image, expected_image,
            "actor {}:{}: {path}",
            key.0, key.1
        );
        assert_eq!(sprite.flip_x, flip_x, "actor {}:{}: {path}", key.0, key.1);
    }

    #[test]
    fn troops_face_their_screen_direction_when_moving_idle_attacking_and_falling() {
        let mut game = Game::default();
        game.recruit_troop(TroopKind::Knight).unwrap();
        game.recruit_troop(TroopKind::Archer).unwrap();
        game.start_wave();
        game.tick(0.01);
        let actors = [
            (ActorKey(1, game.guards[0].id), "Knight", "run_backward"),
            (ActorKey(1, game.guards[1].id), "Archer", "idle"),
            (ActorKey(0, game.enemies[0].id), "Enemy", "run_downward"),
        ];
        let mut app = actor_test_app(game);
        // Screen up-left, up-right, down-left, down-right. The supplied back
        // sheets point left without mirroring; the front sheets point right.
        for (heading, back, flip_x) in [
            ([-1., 0.], true, false),
            ([0., -1.], true, true),
            ([0., 1.], false, true),
            ([1., 0.], false, false),
        ] {
            for state in ["moving", "idle", "attack"] {
                {
                    let mut game = app.world_mut().resource_mut::<Game>();
                    let attack = (state == "attack").then_some(Attack {
                        target: AttackTarget::Keep,
                        elapsed: 0.2,
                        released: false,
                    });
                    for guard in &mut game.guards {
                        guard.heading = heading;
                        guard.moving = state == "moving";
                        guard.attack = attack.clone();
                    }
                    for enemy in &mut game.enemies {
                        enemy.heading = heading;
                        enemy.moving = state == "moving";
                        enemy.attack = attack.clone();
                    }
                    game.casualties = [Some(TroopKind::Knight), Some(TroopKind::Archer), None]
                        .into_iter()
                        .enumerate()
                        .map(|(id, kind)| Casualty {
                            id: id as u64,
                            pos: KEEP.pos(),
                            age: 0.1,
                            heading,
                            kind,
                        })
                        .collect();
                }
                app.update();
                for (index, &(key, family, front_walk)) in actors.iter().enumerate() {
                    let clip = match (state, family, back) {
                        ("attack", _, true) => "attack_back",
                        ("attack", _, false) => "attack",
                        ("moving", "Knight" | "Enemy", true) => "run_upward",
                        ("moving", "Knight" | "Enemy", false) => front_walk,
                        (_, _, true) => "idle_back",
                        (_, _, false) => "idle",
                    };
                    let prefix = format!("Characters/{family}/chr_{}", family.to_lowercase());
                    assert_actor_facing(&mut app, key, &format!("{prefix}_{clip}.png"), flip_x);
                    let idle = if back { "idle_back" } else { "idle" };
                    assert_actor_facing(
                        &mut app,
                        ActorKey(4, index as u64),
                        &format!("{prefix}_{idle}.png"),
                        flip_x,
                    );
                }
            }
        }
    }

    #[test]
    fn civilians_keep_their_facing_when_walking_or_idle_and_hide_in_shelter() {
        let mut app = actor_test_app(Game::default());
        let id = app.world().resource::<Game>().civilians[0].id;
        for (heading, back, flip_x) in [
            ([-1., 0.], true, false),
            ([0., -1.], true, true),
            ([0., 1.], false, true),
            ([1., 0.], false, false),
        ] {
            for moving in [true, false] {
                {
                    let mut game = app.world_mut().resource_mut::<Game>();
                    game.civilians[0].heading = heading;
                    game.civilians[0].moving = moving;
                }
                app.update();
                let clip = match (moving, back) {
                    (true, false) => "run_downward",
                    (true, true) => "run_upward",
                    (false, false) => "idle",
                    (false, true) => "idle_back",
                };
                assert_actor_facing(
                    &mut app,
                    ActorKey(2, id),
                    &format!("Characters/Builder/chr_builder_{clip}.png"),
                    flip_x,
                );
            }
        }
        app.world_mut().resource_mut::<Game>().civilians[0].state = CivilianState::Sheltered;
        app.update();
        assert!(
            !app.world_mut()
                .query::<&ActorKey>()
                .iter(app.world())
                .any(|key| *key == ActorKey(2, id))
        );
    }

    #[test]
    fn building_occludes_a_troop_and_its_health_bar_just_behind_its_feet() {
        let mut game = Game::default();
        game.recruit_troop(TroopKind::Knight).unwrap();
        game.recruit_troop(TroopKind::Knight).unwrap();
        game.guards[0].pos = [4.99, 4.99];
        game.guards[1].pos = [5.01, 5.01];
        game.guards[0].hp = 60.;
        let ids = [game.guards[0].id, game.guards[1].id];
        let mut paths = vec![
            "Characters/Knight/chr_knight_idle.png",
            "Characters/Knight/chr_knight_idle_back.png",
            "Characters/Builder/chr_builder_idle.png",
            "Characters/Builder/chr_builder_idle_back.png",
            "Characters/Builder/chr_builder_run_downward.png",
            "Characters/Builder/chr_builder_run_upward.png",
            "Environment/Terrain/Sheep/env_sheep_idle.png",
        ];
        for building in &game.buildings {
            paths.push(building.kind.image(building.level));
            if let Some(clip) = building_clip(building.kind, building.level) {
                paths.push(clip.path);
            }
        }
        let art = Art {
            font: Handle::default(),
            fallback_font: Handle::default(),
            images: paths
                .into_iter()
                .map(|path| (path.to_string(), Handle::default()))
                .collect(),
        };
        let mut app = App::new();
        app.insert_resource(game)
            .insert_resource(art)
            .insert_resource(ViewState::default())
            .add_systems(
                Update,
                (sync_buildings, sync_actors, sync_health_bars, sort_world).chain(),
            );
        app.update();
        let keep_z = app
            .world_mut()
            .query::<(&BuildingVisual, &Transform)>()
            .iter(app.world())
            .find(|(building, _)| building.id == 1)
            .unwrap()
            .1
            .translation
            .z;
        for (key, transform) in app
            .world_mut()
            .query::<(&ActorKey, &Transform)>()
            .iter(app.world())
        {
            if *key == ActorKey(1, ids[0]) {
                assert!(transform.translation.z < keep_z);
            }
            if *key == ActorKey(1, ids[1]) {
                assert!(transform.translation.z > keep_z);
            }
        }
        for (bar, transform) in app
            .world_mut()
            .query::<(&HealthBar, &Transform)>()
            .iter(app.world())
        {
            if bar.key == ActorKey(1, ids[0]) {
                assert!(transform.translation.z < keep_z);
            }
            if bar.key == ActorKey(1, ids[1]) {
                assert!(transform.translation.z > keep_z);
            }
        }
        // Reproduce a worker resting at the keep during several idle frames.
        // At the exact same ground Y, the former depth formula produced equal Z.
        let worker_id = {
            let mut game = app.world_mut().resource_mut::<Game>();
            let worker = &mut game.civilians[0];
            worker.pos = KEEP.pos();
            worker.moving = false;
            worker.heading = [-1., 0.];
            worker.id
        };
        app.world_mut().resource_mut::<Game>().guards[0].pos = KEEP.pos();
        for frame in 0..40 {
            app.world_mut().resource_mut::<Game>().elapsed = frame as f32 / 60.;
            app.update();
            let keep_z = app
                .world_mut()
                .query::<(&BuildingVisual, &Transform)>()
                .iter(app.world())
                .find(|(b, _)| b.id == 1)
                .unwrap()
                .1
                .translation
                .z;
            let actors: Vec<_> = app
                .world_mut()
                .query::<(&ActorKey, &Transform)>()
                .iter(app.world())
                .map(|(key, transform)| (*key, *transform))
                .collect();
            let worker = actors
                .iter()
                .find(|(key, _)| *key == ActorKey(2, worker_id))
                .unwrap()
                .1;
            assert!(
                worker
                    .translation
                    .truncate()
                    .distance(iso(KEEP.pos()) + Vec2::Y * ACTOR_FOOT_OFFSET)
                    < 0.001
            );
            assert!(
                worker.translation.z < keep_z,
                "Idle frame {frame} must stay behind the wall"
            );
            for (bar, transform) in app
                .world_mut()
                .query::<(&HealthBar, &Transform)>()
                .iter(app.world())
            {
                if bar.key == ActorKey(1, ids[0]) || bar.key == ActorKey(2, worker_id) {
                    assert!(
                        transform.translation.z < keep_z,
                        "Equal-ground health bars must also remain occluded"
                    );
                }
            }
            let mut depths: Vec<_> = actors.iter().map(|(_, t)| t.translation.z).collect();
            depths.push(keep_z);
            depths.sort_by(f32::total_cmp);
            assert!(
                depths.windows(2).all(|z| z[1] - z[0] > 0.001),
                "Solids must never share a depth slot"
            );
        }
    }
    #[test]
    fn animation_frames_fit_the_actual_asset_sheets() {
        let mut clips = Vec::new();
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                clips.extend(river_clip(Cell(x, y)));
                clips.extend(foliage_clip(Cell(x, y)));
                if terrain(Cell(x, y)) == Land::Forest {
                    clips.extend(
                        forest_trees(Cell(x, y))
                            .into_iter()
                            .map(|(_, clip, _, _)| clip),
                    );
                }
            }
        }
        for kind in BuildingKind::BUILDABLE
            .into_iter()
            .chain([BuildingKind::Keep])
        {
            for level in 1..=3 {
                clips.extend(building_clip(kind, level));
            }
        }
        for clip in clips {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(clip.path);
            let png = std::fs::read(path).unwrap();
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
            let width = u32::from_be_bytes(png[16..20].try_into().unwrap()) as f32;
            let height = u32::from_be_bytes(png[20..24].try_into().unwrap()) as f32;
            for frame in 0..clip.frames {
                let rect = clip.rect((frame as f32 + 0.1) / clip.fps);
                assert!(
                    rect.min.x >= 0.
                        && rect.min.y >= 0.
                        && rect.max.x <= width
                        && rect.max.y <= height,
                    "Frame {frame} is outside {} ({width} x {height}): {rect:?}",
                    clip.path
                );
            }
        }
    }
    #[test]
    fn clicking_roof_selects_foreground_building() {
        let mut game = Game::default();
        game.build(BuildingKind::Tower, Cell(4, 4)).unwrap();
        let roof = iso(KEEP.pos()) + Vec2::Y * 60.;
        assert_ne!(uniso(roof), Some(KEEP));
        assert_eq!(building_under_cursor(&game, roof), Some(KEEP));
        assert_eq!(building_under_cursor(&game, Vec2::new(900., 900.)), None);
    }
    #[test]
    fn every_tile_roundtrips() {
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let c = Cell(x, y);
                assert_eq!(uniso(iso(c.pos())), Some(c));
            }
        }
        assert_eq!(uniso(Vec2::new(2000., 2000.)), None);
    }
}
