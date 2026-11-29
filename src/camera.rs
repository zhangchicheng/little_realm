//! Independent map and HUD views. Input uses the same projection dimensions as
//! rendering, so picking remains correct during a pan, zoom, or window resize.
use crate::{
    game::Game,
    view::{Action, Hitbox, UiGroup, ViewState},
};
use bevy::{
    camera::ScalingMode,
    input::mouse::{MouseScrollUnit, MouseWheel},
    prelude::*,
    window::PrimaryWindow,
};

const HUD_SIZE: Vec2 = Vec2::new(1400., 875.);
pub const WINDOW_SIZE: UVec2 = UVec2::new(1280, 720);
const MAX_ZOOM: f32 = 2.;
// The 11x11 diamond is 1144x572 world units, centered at (0, -30).
// Keep only a narrow border plus headroom for silhouettes and the HUD.
const MAP_MIN: Vec2 = Vec2::new(-596., -354.);
const MAP_MAX: Vec2 = Vec2::new(596., 294.);
// Logical screen pixels: small hand movements should still count as clicks.
const DRAG_THRESHOLD: f32 = 6.;

#[derive(Component)]
pub struct MapCamera;
#[derive(Component)]
pub struct HudCamera;

#[derive(Default)]
struct MapPress {
    origin: Vec2,
    previous: Vec2,
    dragging: bool,
}

#[derive(Resource, Default)]
pub struct MapPointer {
    press: Option<MapPress>,
    right_press: Option<MapPress>,
    pub click: Option<Vec2>,
    pub right_click: Option<Vec2>,
    pub selection_box: Option<Rect>,
    pub selection: Option<Rect>,
}
impl MapPointer {
    pub fn dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|press| press.dragging)
            || self
                .right_press
                .as_ref()
                .is_some_and(|press| press.dragging)
    }
}

#[derive(Resource)]
pub struct MapView {
    pub center: Vec2,
    pub scale: f32,
}
impl Default for MapView {
    fn default() -> Self {
        Self::overview(WINDOW_SIZE.as_vec2())
    }
}
pub fn projection(scale: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        scaling_mode: ScalingMode::AutoMin {
            min_width: HUD_SIZE.x,
            min_height: HUD_SIZE.y,
        },
        scale,
        ..OrthographicProjection::default_2d()
    })
}
pub fn hud_size(window: Vec2) -> Vec2 {
    window * (HUD_SIZE / window.max(Vec2::ONE)).max_element()
}
pub fn screen_to_hud(screen: Vec2, window: Vec2) -> Vec2 {
    (screen / window.max(Vec2::ONE) - Vec2::splat(0.5)) * hud_size(window) * Vec2::new(1., -1.)
}
pub fn hud_to_screen(hud: Vec2, window: Vec2) -> Vec2 {
    (hud / hud_size(window).max(Vec2::ONE) * Vec2::new(1., -1.) + Vec2::splat(0.5)) * window
}
impl MapView {
    fn overview_scale(window: Vec2) -> f32 {
        ((MAP_MAX - MAP_MIN) / hud_size(window)).max_element()
    }
    pub fn overview(window: Vec2) -> Self {
        Self {
            center: (MAP_MIN + MAP_MAX) * 0.5,
            scale: Self::overview_scale(window),
        }
    }
    fn resize(&mut self, previous: Vec2, window: Vec2) {
        let zoom = (Self::overview_scale(previous) / self.scale).clamp(1., MAX_ZOOM);
        self.scale = Self::overview_scale(window) / zoom;
        self.constrain(window);
    }
    pub fn screen_to_world(&self, screen: Vec2, window: Vec2) -> Vec2 {
        self.center + screen_to_hud(screen, window) * self.scale
    }
    pub fn world_to_screen(&self, world: Vec2, window: Vec2) -> Vec2 {
        hud_to_screen((world - self.center) / self.scale, window)
    }
    fn constrain(&mut self, window: Vec2) {
        let half = hud_size(window) * self.scale * 0.5;
        let midpoint = (MAP_MIN + MAP_MAX) * 0.5;
        self.center = self.center.clamp(
            (MAP_MIN + half).min(midpoint),
            (MAP_MAX - half).max(midpoint),
        );
    }
    fn zoom_at(&mut self, screen: Vec2, window: Vec2, scroll: f32) {
        let anchor = self.screen_to_world(screen, window);
        let overview = Self::overview_scale(window);
        self.scale = (self.scale * (-scroll * 0.12).exp()).clamp(overview / MAX_ZOOM, overview);
        self.center = anchor - screen_to_hud(screen, window) * self.scale;
        self.constrain(window);
    }
    fn pan(&mut self, delta: Vec2, window: Vec2) {
        self.center += delta;
        self.constrain(window);
    }
}

#[expect(clippy::too_many_arguments, reason = "Bevy system parameters")]
pub fn control(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    window: Single<(Entity, &Window), With<PrimaryWindow>>,
    buttons: Query<(&Action, &Hitbox, &UiGroup)>,
    game: Res<Game>,
    view: Res<ViewState>,
    mut map: ResMut<MapView>,
    mut pointer: ResMut<MapPointer>,
    mut previous_size: Local<Option<Vec2>>,
) {
    pointer.click = None;
    pointer.right_click = None;
    pointer.selection = None;
    let (window_id, window) = *window;
    let scroll: f32 = wheel
        .read()
        .filter(|event| event.window == window_id)
        .map(|event| match event.unit {
            MouseScrollUnit::Line => event.y,
            MouseScrollUnit::Pixel => event.y / 100.,
        })
        .sum();
    let size = window.size();
    if size.min_element() <= 0. || !window.focused || !view.in_game || view.transitioning {
        *pointer = MapPointer::default();
        return;
    }
    if let Some(previous) = *previous_size
        && previous != size
    {
        map.resize(previous, size);
        *pointer = MapPointer::default();
    }
    *previous_size = Some(size);
    map.constrain(size);
    if keys.just_pressed(KeyCode::Home) {
        *map = MapView::overview(size);
        *pointer = MapPointer::default();
        return;
    }
    let Some(cursor) = window
        .cursor_position()
        .filter(|p| p.cmpge(Vec2::ZERO).all() && p.cmple(size).all())
    else {
        *pointer = MapPointer::default();
        return;
    };
    let hud = screen_to_hud(cursor, size);
    let over_hud = buttons.iter().any(|(action, hit, group)| {
        group.blocks_map(&game, &view)
            && hit
                .resolved(*action, view.selected, &game, &map, size)
                .contains(hud)
    });
    if scroll != 0. && !over_hud && pointer.right_press.is_none() {
        map.zoom_at(cursor, size, scroll);
    }
    if keys.just_pressed(KeyCode::Escape) {
        *pointer = MapPointer::default();
        return;
    }
    if mouse.just_pressed(MouseButton::Right) {
        pointer.press = None;
        pointer.right_press = (!over_hud).then_some(MapPress {
            origin: cursor,
            previous: cursor,
            dragging: false,
        });
    }
    let right_released = mouse.just_released(MouseButton::Right);
    if !mouse.pressed(MouseButton::Right) && !right_released {
        pointer.right_press = None;
        pointer.selection_box = None;
    }
    if let Some(mut press) = pointer.right_press.take() {
        press.dragging |= cursor.distance_squared(press.origin) >= DRAG_THRESHOLD.powi(2);
        let area = Rect::from_corners(
            map.screen_to_world(press.origin, size),
            map.screen_to_world(cursor, size),
        );
        if right_released {
            pointer.selection = press.dragging.then_some(area);
            pointer.right_click = (!press.dragging && !over_hud).then_some(cursor);
            pointer.selection_box = None;
        } else {
            pointer.selection_box = press.dragging.then_some(area);
            pointer.right_press = Some(press);
        }
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        pointer.press = (!over_hud).then_some(MapPress {
            origin: cursor,
            previous: cursor,
            dragging: false,
        });
    }
    let released = mouse.just_released(MouseButton::Left);
    if !mouse.pressed(MouseButton::Left) && !released {
        pointer.press = None;
    }
    if let Some(press) = &mut pointer.press {
        press.dragging |= cursor.distance_squared(press.origin) >= DRAG_THRESHOLD.powi(2);
        if press.dragging {
            // Grab the map: the world point under the pointer follows it at
            // every zoom level. Keep the gesture captured when crossing HUD.
            let delta = screen_to_hud(press.previous, size) - screen_to_hud(cursor, size);
            let scale = map.scale;
            map.pan(delta * scale, size);
            press.previous = cursor;
        }
        if released {
            pointer.click = (!press.dragging && !over_hud).then_some(cursor);
            pointer.press = None;
        }
    }
}

pub fn sync(
    map: Res<MapView>,
    mut camera: Single<(&mut Transform, &mut Projection), With<MapCamera>>,
) {
    camera.0.translation.x = map.center.x;
    camera.0.translation.y = map.center.y;
    if let Projection::Orthographic(projection) = &mut *camera.1 {
        projection.scale = map.scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_anchor_and_picking_survive_zoom_pan_and_aspect_changes() {
        for size in [
            Vec2::new(1600., 1000.),
            Vec2::new(1920., 1080.),
            Vec2::new(800., 1000.),
        ] {
            // Check cursor anchoring away from map edges; a wide overview may
            // need to clamp its center, especially in a portrait window.
            let mut map = MapView {
                scale: 0.65,
                ..default()
            };
            map.constrain(size);
            let screen = size * Vec2::new(0.58, 0.55);
            let anchor = map.screen_to_world(screen, size);
            map.zoom_at(screen, size, 3.);
            let after = map.screen_to_world(screen, size);
            for axis in 0..2 {
                if hud_size(size)[axis] * map.scale < (MAP_MAX - MAP_MIN)[axis] {
                    assert!((after[axis] - anchor[axis]).abs() < 0.001);
                } else {
                    // The capped zoom cannot crop a very tall window to the
                    // map's height; keep that axis centered instead.
                    assert_eq!(map.center[axis], (MAP_MIN + MAP_MAX)[axis] * 0.5);
                }
            }
            map.pan(Vec2::new(80., -40.), size);
            for cell in [
                crate::game::KEEP,
                crate::game::Cell(0, 1),
                crate::game::Cell(10, 7),
            ] {
                let point = crate::view::iso(cell.pos());
                let picked = map.screen_to_world(map.world_to_screen(point, size), size);
                assert!(picked.distance(point) < 0.001);
                assert_eq!(crate::view::uniso(picked), Some(cell));
            }
        }
    }
    #[test]
    fn extreme_input_keeps_map_reachable_and_zoom_bounded() {
        for size in [
            WINDOW_SIZE.as_vec2(),
            Vec2::new(1920., 1080.),
            Vec2::new(800., 1000.),
        ] {
            let mut map = MapView::overview(size);
            let overview = map.scale;
            map.zoom_at(size * 0.5, size, 10000.);
            assert_eq!(overview / map.scale, 2.);
            for delta in [Vec2::splat(100000.), Vec2::splat(-100000.)] {
                map.pan(delta, size);
                let half = hud_size(size) * map.scale * 0.5;
                for axis in 0..2 {
                    if half[axis] * 2. < (MAP_MAX - MAP_MIN)[axis] {
                        assert!(map.center[axis] - half[axis] >= MAP_MIN[axis] - 0.001);
                        assert!(map.center[axis] + half[axis] <= MAP_MAX[axis] + 0.001);
                    } else {
                        assert_eq!(map.center[axis], (MAP_MIN + MAP_MAX)[axis] * 0.5);
                    }
                }
            }
            map.zoom_at(size * 0.5, size, -10000.);
            assert_eq!(map.scale, overview);
            assert_eq!(map.center, MapView::overview(size).center);
        }
    }

    #[test]
    fn overview_fits_the_board_tightly_and_resize_preserves_zoom() {
        let size = WINDOW_SIZE.as_vec2();
        let mut map = MapView::overview(size);
        let map_size = Vec2::new(1144., 572.);
        let visible = hud_size(size) * map.scale;
        assert!((visible / map_size).cmple(Vec2::splat(1.18)).all());
        for corner in [[-0.5, -0.5], [-0.5, 10.5], [10.5, -0.5], [10.5, 10.5]] {
            let screen = map.world_to_screen(crate::view::iso(corner), size);
            assert!(screen.cmpge(Vec2::ZERO).all() && screen.cmple(size).all());
        }
        map.zoom_at(size * 0.5, size, 4.);
        let zoom = MapView::overview_scale(size) / map.scale;
        let resized = Vec2::new(1920., 1200.);
        map.resize(size, resized);
        assert!((MapView::overview_scale(resized) / map.scale - zoom).abs() < 0.0001);
    }
}
