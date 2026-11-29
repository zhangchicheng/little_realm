mod animation;
mod audio;
mod camera;
mod game;
mod menu;
mod palette;
mod save;
mod view;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PrimaryWindow,
};
use game::*;
use std::path::Path;
use view::*;

#[derive(Resource, Default)]
struct RunOptions {
    smoke: bool,
    headless: bool,
    frames: u32,
    captured: bool,
    pending_captures: usize,
}

fn main() {
    let headless = std::env::args().any(|s| s == "--headless-smoke");
    let smoke = headless || std::env::args().any(|s| s == "--smoke-test");
    let mut app = App::new();
    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "Little Realm".into(),
                resolution: (camera::WINDOW_SIZE.x, camera::WINDOW_SIZE.y).into(),
                resizable: true,
                ..default()
            }),
            exit_condition: if headless {
                bevy::window::ExitCondition::DontExit
            } else {
                bevy::window::ExitCondition::OnAllClosed
            },
            ..default()
        })
        .set(AssetPlugin {
            file_path: format!("{}/assets", env!("CARGO_MANIFEST_DIR")),
            ..default()
        });
    app.insert_resource(ClearColor(PAPER))
        .insert_resource(Game::new())
        .insert_resource(ViewState {
            in_game: false,
            ..default()
        })
        .init_resource::<menu::FrontEnd>()
        .init_resource::<camera::MapView>()
        .init_resource::<camera::MapPointer>()
        .init_resource::<audio::PendingSounds>()
        .init_resource::<palette::PaletteState>()
        .insert_resource(RunOptions {
            smoke,
            headless,
            ..default()
        });
    if headless {
        app.add_plugins(plugins.build().disable::<bevy::winit::WinitPlugin>())
            .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(
                std::time::Duration::from_secs_f64(1.0 / 15.0),
            ));
    } else {
        app.add_plugins(plugins);
    }
    app.add_systems(Startup, (view::setup, audio::setup))
        .add_systems(
            Update,
            (
                (palette::apply, menu::smoke_input, menu::update).chain(),
                smoke_input,
                camera::control,
                handle_input,
                audio::control,
                camera::sync,
                simulate,
                audio::play_combat,
                view::sync_buildings,
                view::sync_actors,
                view::sync_health_bars,
                view::sync_building_health,
                view::sort_world,
                view::animate_environment,
                view::sync_grid,
                view::draw_map,
                (
                    view::update_hud,
                    view::sync_building_actions,
                    view::fit_cost_tooltip,
                    view::sync_text_halos,
                )
                    .chain(),
                view::animate_palette,
                view::sync_cursor,
                smoke_check,
            )
                .chain(),
        )
        .run();
}

#[derive(Resource, Default)]
struct CaptureTarget(Option<Handle<Image>>);

// Exercise the same pointer gestures, hit testing, and world-space placement as a player.
// Runs only with an explicit smoke-test flag; never writes to the player's save slot.
#[expect(
    clippy::too_many_arguments,
    reason = "Bevy smoke-test system parameters"
)]
fn smoke_input(
    opts: Res<RunOptions>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    map: Res<camera::MapView>,
    mut wheel: MessageWriter<bevy::input::mouse::MouseWheel>,
    map_camera: Single<(&Camera, &GlobalTransform), With<camera::MapCamera>>,
    hud_camera: Single<(&Camera, &GlobalTransform), With<camera::HudCamera>>,
    mut before_pan: Local<Vec2>,
    mut selection_center: Local<Vec2>,
    mut g: ResMut<Game>,
    v: Res<ViewState>,
    audio: Res<audio::GameAudio>,
    buttons: Query<(&Action, &Hitbox, &Visibility), With<ButtonFace>>,
) {
    if !opts.smoke || !v.in_game || v.transitioning {
        return;
    }
    let (window_id, mut window) = window.into_inner();
    keys.reset_all();
    mouse.clear();
    let holding_map = (8..=16).contains(&opts.frames)
        || [76, 80, 84, 88]
            .into_iter()
            .any(|start| (start..=start + 1).contains(&opts.frames));
    if !holding_map {
        mouse.release(MouseButton::Left);
    }
    if !(153..=155).contains(&opts.frames) {
        mouse.release(MouseButton::Right);
    }
    mouse.release(MouseButton::Middle);
    // Compare our immediate input coordinates to the renderer's actual camera
    // matrices after the previous frame's transform/projection updates.
    if opts.frames > 2 {
        let point = iso(KEEP.pos());
        let rendered = map_camera
            .0
            .world_to_viewport(map_camera.1, point.extend(0.))
            .unwrap();
        assert!(rendered.distance(map.world_to_screen(point, window.size())) < 0.1);
        let hud = Vec2::new(-650., TOP_ROW_Y);
        let rendered = hud_camera
            .0
            .world_to_viewport(hud_camera.1, hud.extend(115.))
            .unwrap();
        assert!(rendered.distance(camera::hud_to_screen(hud, window.size())) < 0.1);
    }
    if [6, 75, 160].contains(&opts.frames) {
        let center = if opts.frames != 160 {
            window.size() * 0.5
        } else {
            map.world_to_screen(iso(Cell(3, 2).pos()), window.size())
        };
        window.set_cursor_position(Some(center));
        wheel.write(bevy::input::mouse::MouseWheel {
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.,
            y: if opts.frames == 160 { 8. } else { 2. },
            window: window_id,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
    }
    if opts.frames == 7 {
        assert!(
            map.scale < camera::MapView::default().scale,
            "Wheel must zoom the map"
        );
    }
    // Grab and drag the map down to reveal the northern bank.
    if (8..=16).contains(&opts.frames) {
        let offset = Vec2::new(100., 260.) * (opts.frames - 8) as f32 / 8.;
        let cursor = window.size() * 0.5 + offset;
        window.set_cursor_position(Some(cursor));
        mouse.press(MouseButton::Left);
    }
    if opts.frames == 72 {
        *before_pan = map.center;
        window.set_cursor_position(Some(Vec2::ONE));
        mouse.press(MouseButton::Middle);
    }
    if opts.frames == 73 {
        assert_eq!(
            map.center, *before_pan,
            "Mouse edges and middle button must not pan"
        );
        window.set_cursor_position(None);
    }
    for (frame, direction) in [
        (76, Vec2::NEG_X),
        (80, Vec2::X),
        (84, Vec2::Y),
        (88, Vec2::NEG_Y),
    ] {
        if opts.frames == frame {
            *before_pan = map.center;
            let center = window.size() * 0.5;
            window.set_cursor_position(Some(center));
            mouse.press(MouseButton::Left);
        } else if opts.frames == frame + 1 {
            let end = window.size() * 0.5 + direction * Vec2::new(-80., 80.);
            window.set_cursor_position(Some(end));
            mouse.press(MouseButton::Left);
        } else if opts.frames == frame + 2 {
            assert!(
                (map.center - *before_pan).dot(direction) > 0.,
                "Left-button dragging must pan in all four directions"
            );
        }
    }
    let key = match opts.frames {
        206 => Some(KeyCode::Escape),
        208 if !v.paused => Some(KeyCode::Space),
        37 => Some(KeyCode::Escape),
        44 | 46 => Some(KeyCode::KeyM),
        // Reset before checking each pan direction: the wider view can reach
        // the northern map boundary during the earlier construction steps.
        74 | 100 | 176 => Some(KeyCode::Home),
        _ => None,
    };
    if let Some(key) = key {
        keys.press(key);
    }
    let click = match opts.frames {
        20 | 36 | 110 | 120 | 123 | 135 | 180 => Some(camera::hud_to_screen(
            PALETTE_TOGGLE_POSITION,
            window.size(),
        )),
        24 | 26 | 42 | 48 => Some(camera::hud_to_screen(PAUSE_POSITION, window.size())),
        50 | 52 => Some(camera::hud_to_screen(SPEED_POSITION, window.size())),
        54 => Some(camera::hud_to_screen(WAVE_POSITION, window.size())),
        30 | 70 => Some(camera::hud_to_screen(palette_position(2), window.size())),
        38 => Some(camera::hud_to_screen(
            troop_button_position(TroopKind::Knight),
            window.size(),
        )),
        40 => Some(camera::hud_to_screen(
            troop_button_position(TroopKind::Archer),
            window.size(),
        )),
        56 => Some(camera::hud_to_screen(
            troop_counter_position(TroopKind::Knight),
            window.size(),
        )),
        58 => Some(camera::hud_to_screen(
            troop_counter_position(TroopKind::Archer),
            window.size(),
        )),
        32 => Some(map.world_to_screen(iso(Cell(1, 0).pos()), window.size())),
        142 => Some(map.world_to_screen(iso(Cell(2, 4).pos()) + Vec2::Y * 30., window.size())),
        193 => Some(camera::hud_to_screen(palette_position(5), window.size())),
        196 => Some(map.world_to_screen(iso(Cell(3, 5).pos()), window.size())),
        208 => Some(map.world_to_screen(iso(Cell(3, 5).pos()) + Vec2::Y * 20., window.size())),
        212 | 220 | 228 | 236 => {
            let action = match opts.frames {
                228 => Action::Repair,
                236 => Action::Demolish,
                _ => Action::Upgrade,
            };
            Some(camera::hud_to_screen(
                building_action_position(&g, v.selected.unwrap(), action, &map, window.size())
                    .unwrap(),
                window.size(),
            ))
        }
        270 => Some(camera::hud_to_screen(Vec2::new(0., 115.), window.size())),
        _ => None,
    };
    if let Some(screen) = click {
        window.set_cursor_position(Some(screen));
        mouse.press(MouseButton::Left);
    }
    if opts.frames == 34 {
        mouse.press(MouseButton::Right);
    }
    if opts.frames == 100 {
        window.set_cursor_position(None);
    }
    if opts.frames == 27 {
        let cursor = camera::hud_to_screen(palette_position(2), window.size());
        window.set_cursor_position(Some(cursor));
    }
    if opts.frames == 189 {
        let cursor = camera::hud_to_screen(palette_position(5), window.size());
        window.set_cursor_position(Some(cursor));
    }
    if opts.frames == 149 {
        let p = window.size() * Vec2::new(0.62, 0.65);
        window.set_cursor_position(Some(p));
    }
    if (153..=156).contains(&opts.frames) {
        if opts.frames == 153 {
            *selection_center = guard_selection_point(g.guards[0].pos);
        }
        let offset = Vec2::new(10., 9.) * if opts.frames == 153 { -1. } else { 1. };
        let cursor = map.world_to_screen(*selection_center + offset, window.size());
        window.set_cursor_position(Some(cursor));
        if opts.frames <= 155 {
            mouse.press(MouseButton::Right);
        }
    }
    if opts.frames == 158 {
        let cursor = map.world_to_screen(iso(Cell(6, 6).pos()), window.size());
        window.set_cursor_position(Some(cursor));
        mouse.press(MouseButton::Right);
    }
    // Exercise maintenance and its feedback while paused, without touching a save slot.
    if opts.frames == 208 {
        g.stock = Stock::new(9999, 9999, 9999);
        g.upgrade(KEEP).unwrap();
        g.stock = Stock::new(45, 0, 0);
        let building = g
            .buildings
            .iter_mut()
            .find(|b| b.cell == Cell(3, 5))
            .unwrap();
        building.damage = 120.;
        building.construction = 0.;
    }
    if opts.frames == 218 {
        g.stock = Stock::new(9999, 9999, 9999);
    }
    // Preview the end-state UI only after the gameplay checks and captures.
    if opts.frames == 250 {
        g.keep_hp = 0.;
        g.phase = Phase::Lost;
    }
    if opts.frames == 258 {
        g.keep_hp = Game::default().keep_hp;
        g.phase = Phase::Won;
    }
    match opts.frames {
        210 => {
            assert_eq!(v.selected, Some(Cell(3, 5)));
            assert!(v.paused);
        }
        214 => {
            assert_eq!(g.building_at(Cell(3, 5)).unwrap().level, 1);
            assert!(
                v.building_feedback
                    .as_ref()
                    .unwrap()
                    .text
                    .contains("resources")
            );
            assert_ne!(v.resource_flash.color(Label::Stone), INK);
            assert_eq!(v.resource_flash.color(Label::Wood), INK);
        }
        222 => {
            assert_eq!(g.building_at(Cell(3, 5)).unwrap().level, 2);
            assert_eq!(
                v.building_feedback.as_ref().unwrap().text,
                "Upgraded\nLevel 2"
            );
        }
        230 => {
            assert_eq!(g.building_at(Cell(3, 5)).unwrap().damage, 0.);
            assert_eq!(
                v.building_feedback.as_ref().unwrap().text,
                "Repaired\n+120 HP"
            );
        }
        238 => {
            assert!(g.building_at(Cell(3, 5)).is_none());
            assert!(v.selected.is_none());
            assert_eq!(
                v.building_feedback.as_ref().unwrap().text,
                "Demolished\nRefund\nWood 39\nStone 21"
            );
        }
        194 => assert_eq!(
            v.build,
            Some(BuildingKind::Depot),
            "The sixth panel must select the small castle"
        ),
        198 => assert_eq!(g.building_at(Cell(3, 5)).unwrap().kind, BuildingKind::Depot),
        1 => {
            assert!(
                !v.palette && !v.grid && v.selected.is_none(),
                "Start directly on a clean map"
            );
            for kind in [TroopKind::Knight, TroopKind::Archer] {
                assert!(
                    buttons
                        .iter()
                        .all(|(_, hit, _)| !hit.contains(troop_counter_position(kind))),
                    "Top troop counts must have no interactive hit targets"
                );
            }
        }
        21 => {
            assert!(v.palette, "The house button must open the build menu");
            assert!(
                v.palette_reveal > 0. && v.palette_reveal < 1.,
                "Palette should slide in instead of appearing instantly"
            );
            let (_, last_hit, last_visibility) = buttons
                .iter()
                .find(|(action, _, _)| **action == Action::Build(BuildingKind::Tower))
                .unwrap();
            assert_eq!(*last_visibility, Visibility::Hidden);
            assert!(
                !last_hit.contains(last_hit.center),
                "Delayed icons must not intercept input before appearing"
            );
            let (_, _, first_visibility) = buttons
                .iter()
                .find(|(action, _, _)| **action == Action::Build(BuildingKind::Lumber))
                .unwrap();
            assert_eq!(*first_visibility, Visibility::Visible);
        }
        25 => assert!(
            v.paused && v.palette,
            "Top-right pause must work with the build menu open"
        ),
        27 => assert!(
            !v.paused && v.palette,
            "Playback must resume without closing the build menu"
        ),
        31 => {
            assert_eq!(
                v.build,
                Some(BuildingKind::Quarry),
                "Panel must be clickable"
            );
            assert!(
                v.palette_reveal > 0. && v.palette_reveal < 1.,
                "Palette should also animate closed"
            );
        }
        34 => assert!(
            g.building_at(Cell(1, 0)).is_some(),
            "Releasing a world click must place the quarry"
        ),
        35 => assert!(v.build.is_none(), "Right click must cancel placement"),
        37 | 124 => {
            assert!(
                v.palette,
                "The house button must reopen a retracting palette"
            );
            assert!(v.palette_reveal > 0. && v.palette_reveal < 1.);
        }
        41 => {
            assert_eq!(g.guards.len(), 2);
            assert_eq!(g.guards[0].kind, TroopKind::Knight);
            assert_eq!(
                g.guards[1].kind,
                TroopKind::Archer,
                "Lower-left role buttons must recruit the correct troop types"
            );
        }
        43 => assert!(v.paused),
        45 => assert!(
            audio.music_muted && v.paused,
            "Music mute works while the game is paused"
        ),
        47 => assert!(
            !audio.music_muted && v.paused,
            "Music unmute does not resume the simulation"
        ),
        49 => assert!(!v.paused),
        51 => assert_eq!(v.speed, 2.),
        53 => assert_eq!(v.speed, 1.),
        55 => assert_eq!(g.phase, Phase::Battle),
        57 | 59 => assert_eq!(
            g.guards.len(),
            2,
            "Clicking a top counter must not recruit troops"
        ),
        71 => assert!(
            v.build.is_none(),
            "Hidden build buttons must not intercept clicks"
        ),
        101 => {
            let overview = camera::MapView::overview(window.size());
            assert_eq!(map.center, overview.center);
            assert_eq!(map.scale, overview.scale);
        }
        111 => assert!(
            v.palette,
            "The house button remains clickable after closing"
        ),
        121 | 136 => assert!(
            !v.palette,
            "Clicking the visible house button closes the palette"
        ),
        144 => assert_eq!(
            v.selected,
            Some(Cell(2, 4)),
            "Clicking a tower must select that building"
        ),
        157 => assert_eq!(
            v.selected_guards,
            [g.guards[0].id],
            "Right drag must select only the framed troop"
        ),
        160 => {
            assert!(
                g.guards[0].order.is_some(),
                "Right click must command the selected troop"
            );
            assert!(
                g.guards[1].order.is_none(),
                "Unselected troops must keep their own orders"
            );
        }
        _ => {}
    }
}

fn perform(action: Action, g: &mut Game, v: &mut ViewState) {
    let building_action = matches!(action, Action::Upgrade | Action::Repair | Action::Demolish);
    let cell = v.selected.unwrap_or(KEEP);
    let before_hp = g.building_health(cell).map_or(0., |(hp, _)| hp);
    let before_stock = g.stock;
    let result = match action {
        Action::Build(kind) => {
            v.build = if v.build == Some(kind) {
                None
            } else {
                Some(kind)
            };
            v.palette = false;
            v.selected = None;
            v.selected_guards.clear();
            Ok(())
        }
        Action::Recruit(kind) => {
            v.palette = false;
            g.recruit_troop(kind)
        }
        Action::Wave => {
            g.start_wave();
            Ok(())
        }
        Action::Upgrade => g.upgrade(v.selected.unwrap_or(KEEP)),
        Action::Repair => g.repair_at(v.selected.unwrap_or(KEEP)),
        Action::Demolish => {
            let result = v
                .selected
                .ok_or("Select a building first.")
                .and_then(|c| g.demolish(c));
            if result.is_ok() {
                v.selected = None;
            }
            result
        }
        Action::Pause => {
            v.paused = !v.paused;
            Ok(())
        }
        Action::Speed => {
            v.speed = if v.speed == 1. { 2. } else { 1. };
            Ok(())
        }
        Action::Palette => {
            v.palette = !v.palette;
            v.build = None;
            v.selected = None;
            v.selected_guards.clear();
            Ok(())
        }
        Action::Restart => {
            if g.phase == Phase::Won {
                v.return_to_title = true;
                v.transitioning = true;
            } else {
                *g = Game::new();
                *v = ViewState {
                    revision: v.revision + 1,
                    ..default()
                };
            }
            Ok(())
        }
        Action::Save => {
            match save::write(Path::new("saves/greybrook.json"), g) {
                Ok(()) => g.notify("Progress saved."),
                Err(e) => g.notify(format!("Save failed: {e}")),
            };
            Ok(())
        }
        Action::Load => {
            match save::read(Path::new("saves/greybrook.json")) {
                Ok(loaded) => {
                    *g = loaded;
                    v.revision += 1;
                    v.selected = None;
                    v.selected_guards.clear();
                    v.build = None;
                    v.palette = false;
                    v.building_feedback = None;
                    v.resource_flash = ResourceFlash::default();
                    v.paused = true;
                    g.notify("Save loaded. Press Space to resume.");
                }
                Err(e) => g.notify(e),
            };
            Ok(())
        }
    };
    if building_action {
        let message = match result {
            Err(reason) => reason.to_owned(),
            Ok(()) => match action {
                Action::Upgrade => {
                    format!("Upgraded\nLevel {}", g.building_at(cell).unwrap().level)
                }
                Action::Repair => format!(
                    "Repaired\n+{:.0} HP",
                    g.building_health(cell).unwrap().0 - before_hp
                ),
                Action::Demolish => format!(
                    "Demolished\nRefund\n{}",
                    Stock::new(
                        g.stock.wood - before_stock.wood,
                        g.stock.food - before_stock.food,
                        g.stock.stone - before_stock.stone,
                    )
                    .label()
                ),
                _ => unreachable!(),
            },
        };
        v.building_feedback = Some(BuildingFeedback::new(action, cell, &message));
    }
    if let Err(e) = result {
        match action {
            Action::Upgrade if g.upgrade_requirements(cell).is_ok() => {
                v.resource_flash.shortages(g.stock, g.upgrade_cost(cell));
            }
            Action::Repair if g.repair_requirements(cell).is_ok() => {
                v.resource_flash.shortages(g.stock, Stock::new(40, 0, 25));
            }
            Action::Recruit(kind) if !g.finished() => {
                if g.used() >= g.capacity() {
                    v.resource_flash.population();
                } else {
                    v.resource_flash.shortages(g.stock, kind.cost());
                }
            }
            _ => {}
        }
        g.notify(e);
    }
}

fn place_building(kind: BuildingKind, cell: Cell, game: &mut Game, view: &mut ViewState) {
    match game.build(kind, cell) {
        Ok(()) => view.selected = Some(cell),
        Err(reason) => {
            // Invalid terrain or an occupied tile must not flash resource counters.
            if game.build_requirements(kind, cell).is_ok() {
                if kind.workers() > 0 && game.used() + kind.workers() > game.capacity() {
                    view.resource_flash.population();
                } else {
                    view.resource_flash.shortages(game.stock, kind.cost());
                }
            }
            game.notify(reason);
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects separate ECS system parameters"
)]
fn handle_input(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    map: Res<camera::MapView>,
    pointer: Res<camera::MapPointer>,
    buttons: Query<(&Action, &Hitbox, &UiGroup)>,
    mut g: ResMut<Game>,
    mut v: ResMut<ViewState>,
) {
    if !v.in_game || v.transitioning {
        v.cursor = None;
        v.hud_cursor = None;
        v.hover = None;
        return;
    }
    v.selected_guards.retain(|id| {
        g.guards
            .iter()
            .any(|guard| guard.id == *id && guard.hp > 0.)
    });
    v.cursor = window
        .cursor_position()
        .map(|p| map.screen_to_world(p, window.size()));
    v.hud_cursor = window
        .cursor_position()
        .map(|p| camera::screen_to_hud(p, window.size()));
    let over_hud = v.hud_cursor.is_some_and(|p| {
        buttons.iter().any(|(action, hit, group)| {
            group.blocks_map(&g, &v)
                && hit
                    .resolved(*action, v.selected, &g, &map, window.size())
                    .contains(p)
        })
    });
    v.hover = v
        .cursor
        .filter(|_| !over_hud && !pointer.dragging())
        .and_then(|p| {
            if v.build.is_none() {
                building_under_cursor(&g, p).or_else(|| uniso(p))
            } else {
                uniso(p)
            }
        });
    if keys.just_pressed(KeyCode::F12) {
        let _ = std::fs::create_dir_all("screenshots");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("screenshots/little-realm.png"));
    }
    if g.finished() {
        let restart_click = mouse.just_pressed(MouseButton::Left)
            && v.hud_cursor.is_some_and(|cursor| {
                buttons.iter().any(|(action, hit, group)| {
                    *action == Action::Restart && group.visible(&g, &v) && hit.contains(cursor)
                })
            });
        if keys.just_pressed(KeyCode::KeyR) || keys.just_pressed(KeyCode::Enter) || restart_click {
            perform(Action::Restart, &mut g, &mut v);
        } else if keys.just_pressed(KeyCode::F9) {
            perform(Action::Load, &mut g, &mut v);
        }
        return;
    }
    for (key, action) in [
        (KeyCode::Digit1, Action::Build(BuildingKind::Lumber)),
        (KeyCode::Digit2, Action::Build(BuildingKind::Farm)),
        (KeyCode::Digit3, Action::Build(BuildingKind::Quarry)),
        (KeyCode::Digit4, Action::Build(BuildingKind::House)),
        (KeyCode::Digit5, Action::Build(BuildingKind::Tower)),
        (KeyCode::Digit6, Action::Recruit(TroopKind::Knight)),
        (KeyCode::Digit7, Action::Recruit(TroopKind::Archer)),
        (KeyCode::Digit8, Action::Build(BuildingKind::Depot)),
        (KeyCode::Space, Action::Pause),
        (KeyCode::Tab, Action::Speed),
        (KeyCode::KeyB, Action::Palette),
        (KeyCode::KeyR, Action::Repair),
        (KeyCode::Delete, Action::Demolish),
        (KeyCode::KeyN, Action::Wave),
        (KeyCode::KeyU, Action::Upgrade),
        (KeyCode::F5, Action::Save),
        (KeyCode::F9, Action::Load),
    ] {
        if keys.just_pressed(key) {
            perform(action, &mut g, &mut v);
        }
    }
    if keys.just_pressed(KeyCode::KeyG) {
        v.grid = !v.grid;
    }
    if keys.just_pressed(KeyCode::Escape) {
        v.build = None;
        v.palette = false;
        v.selected = None;
        v.selected_guards.clear();
    }
    if mouse.just_pressed(MouseButton::Right) && (v.build.is_some() || v.palette) {
        v.build = None;
        v.palette = false;
        v.selected = None;
    }
    if let Some(area) = pointer.selection {
        v.selected_guards = g
            .guards
            .iter()
            .filter(|guard| guard.hp > 0. && area.contains(guard_selection_point(guard.pos)))
            .map(|guard| guard.id)
            .collect();
        v.selected = None;
        v.build = None;
        v.palette = false;
    } else if let Some(cursor) = pointer.right_click
        && !v.selected_guards.is_empty()
        && let Some(cell) = uniso(map.screen_to_world(cursor, window.size()))
        && let Err(error) = g.move_guards(&v.selected_guards, cell)
    {
        g.notify(error);
    }
    if mouse.just_pressed(MouseButton::Left)
        && let Some(cursor) = v.hud_cursor
        && let Some((action, _, _)) = buttons.iter().find(|(action, hit, group)| {
            group.visible(&g, &v)
                && hit
                    .resolved(**action, v.selected, &g, &map, window.size())
                    .contains(cursor)
        })
    {
        perform(*action, &mut g, &mut v);
    }
    // A map click commits only on release. A drag never selects or builds,
    // even when it starts on a building or ends over a HUD button.
    if pointer.click.is_some() {
        if v.build.is_none()
            && let Some(id) = v.cursor.and_then(|cursor| guard_under_cursor(&g, cursor))
        {
            v.selected_guards = vec![id];
            v.selected = None;
            v.palette = false;
            return;
        }
        v.selected_guards.clear();
        if let Some(c) = v.hover {
            if let Some(kind) = v.build {
                place_building(kind, c, &mut g, &mut v);
            } else {
                v.palette = false;
                v.selected = g.building_at(c).map(|b| b.cell);
            }
        } else {
            v.palette = false;
            v.selected = None;
        }
    }
}
fn simulate(
    time: Res<Time>,
    mut g: ResMut<Game>,
    mut v: ResMut<ViewState>,
    opts: Res<RunOptions>,
    mut pending: ResMut<audio::PendingSounds>,
) {
    pending.0.clear();
    v.resource_flash.tick(time.delta_secs());
    if let Some(feedback) = &mut v.building_feedback {
        feedback.remaining -= time.delta_secs();
        if feedback.remaining <= 0. {
            v.building_feedback = None;
        }
    }
    if v.paused || !v.in_game || v.transitioning {
        return;
    }
    // Cap stalled frames and subdivide time for reproducible collision/combat at either speed.
    let mut dt = if opts.smoke {
        0.04
    } else {
        time.delta_secs().min(0.1)
    } * v.speed;
    while dt > 0. {
        let step = dt.min(0.025);
        g.tick(step);
        pending.0.append(&mut g.sound_cues);
        dt -= step;
    }
    if v.selected.is_some_and(|cell| g.building_at(cell).is_none()) {
        v.selected = None;
    }
}
#[expect(
    clippy::too_many_arguments,
    reason = "Bevy smoke-test system parameters"
)]
fn smoke_check(
    mut commands: Commands,
    mut opts: ResMut<RunOptions>,
    g: Res<Game>,
    v: Res<ViewState>,
    assets: Res<AssetServer>,
    art: Res<Art>,
    audio: Res<audio::GameAudio>,
    palette: Res<palette::PaletteState>,
    mut exit: MessageWriter<AppExit>,
    target: Res<CaptureTarget>,
    images: Res<Assets<Image>>,
    scene: Query<(&Sprite, Option<&bevy::camera::visibility::RenderLayers>)>,
) {
    if !opts.smoke || (!v.in_game && opts.frames < 270) || v.transitioning {
        return;
    }
    opts.frames += 1;
    if opts.frames.is_multiple_of(120) {
        info!("Smoke render frame {}", opts.frames);
    }
    let capture_path = match opts.frames {
        23 => Some("screenshots/palette-opening.png"),
        29 => Some("screenshots/palette.png"),
        33 => Some("screenshots/grid.png"),
        150 => Some("screenshots/smoke.png"),
        155 => Some("screenshots/squad-selection.png"),
        175 => Some("screenshots/forest-detail.png"),
        193 => Some("screenshots/build-tooltip.png"),
        205 => Some("screenshots/small-castle.png"),
        215 => Some("screenshots/building-blocked.png"),
        223 => Some("screenshots/building-upgraded.png"),
        231 => Some("screenshots/building-repaired.png"),
        239 => Some("screenshots/building-demolished.png"),
        255 => Some("screenshots/result.png"),
        265 => Some("screenshots/victory.png"),
        276 => Some("screenshots/title-return.png"),
        _ => None,
    };
    if let Some(path) = capture_path {
        opts.pending_captures += 1;
        let _ = std::fs::create_dir_all("screenshots");
        commands
            .spawn(if let Some(image) = &target.0 {
                Screenshot::image(image.clone())
            } else {
                Screenshot::primary_window()
            })
            .observe(save_to_disk(path))
            .observe(
                move |_: On<bevy::render::view::screenshot::ScreenshotCaptured>,
                      mut opts: ResMut<RunOptions>| {
                    opts.pending_captures -= 1;
                    if path == "screenshots/smoke.png" {
                        opts.captured = true;
                    }
                },
            );
    }
    if opts.frames >= 278
        && opts.pending_captures == 0
        && opts.captured
        && Path::new("screenshots/smoke.png").exists()
    {
        assert!(
            palette.ready,
            "Monochrome scenery and character palettes must finish loading"
        );
        assert!(
            audio.music_loaded,
            "The Bard's Tale loop must load and decode"
        );
        assert!(audio.effects_loaded, "Arrow and sword WAVs must decode");
        for (path, handle) in &art.images {
            assert!(
                images.contains(handle.id())
                    && (path.ends_with("#cover")
                        || assets.is_loaded_with_dependencies(handle.id())),
                "image did not load: {path}"
            );
        }
        assert!(
            assets.is_loaded_with_dependencies(art.font.id()),
            "Marginally Hopeful font failed to load"
        );
        assert!(assets.is_loaded_with_dependencies(art.fallback_font.id()));
        // Check actual rendered frame sizes, including animated sheets, against
        // their source pixels. Enlarged HUD art has its own rendering layer.
        for (sprite, layers) in &scene {
            if layers.is_some_and(|layers| {
                layers.intersects(&bevy::camera::visibility::RenderLayers::layer(1))
            }) || !art.images.values().any(|image| *image == sprite.image)
            {
                continue;
            }
            let source = sprite.rect.map_or_else(
                || images.get(&sprite.image).unwrap().size().as_vec2(),
                |rect| rect.size(),
            );
            assert!(
                sprite.custom_size.unwrap().distance(source * ART_SCALE) < 0.001,
                "Scene sprites must share the original asset scale"
            );
        }
        assert!(g.building_at(Cell(1, 0)).is_some());
        assert!(g.wave >= 1 && (g.kills > 0 || !g.enemies.is_empty()));
        assert!(
            !v.in_game && !v.transitioning,
            "Victory Back must return to the title"
        );
        assert_eq!(
            g.phase,
            Phase::Won,
            "Back must not silently start a new game"
        );
        info!(
            "SMOKE TEST PASSED: assets, HUD, camera dragging, right-button squad selection/orders, construction, recruitment, combat, Victory Back and rendered screenshots"
        );
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::{Clip, Flipbook};

    fn assert_flashing(view: &ViewState, expected: [bool; 4]) {
        for (label, flashing) in [Label::Wood, Label::Food, Label::Stone, Label::Population]
            .into_iter()
            .zip(expected)
        {
            assert_eq!(view.resource_flash.color(label) != INK, flashing);
        }
    }

    #[test]
    fn failed_costs_flash_only_missing_resources_without_spending() {
        for (action, stock, expected) in [
            (
                Action::Upgrade,
                Stock::new(139, 120, 69),
                [true, false, true, false],
            ),
            (
                Action::Repair,
                Stock::new(40, 0, 24),
                [false, false, true, false],
            ),
            (
                Action::Recruit(TroopKind::Knight),
                Stock::new(15, 44, 0),
                [false, true, false, false],
            ),
            (
                Action::Recruit(TroopKind::Archer),
                Stock::new(34, 35, 0),
                [true, false, false, false],
            ),
        ] {
            let mut game = Game {
                stock,
                keep_hp: 500.,
                ..default()
            };
            let mut view = ViewState {
                selected: Some(KEEP),
                ..default()
            };
            perform(action, &mut game, &mut view);
            assert_flashing(&view, expected);
            assert_eq!(game.stock, stock);
            assert_eq!(game.keep_hp, 500.);
            assert_eq!(game.age, 1);
            assert!(game.guards.is_empty());
        }
        let mut game = Game {
            stock: Stock::new(54, 0, 15),
            ..default()
        };
        let mut view = ViewState::default();
        place_building(BuildingKind::House, Cell(3, 5), &mut game, &mut view);
        assert_flashing(&view, [true, false, false, false]);
        assert!(game.building_at(Cell(3, 5)).is_none());
        assert_eq!(game.stock, Stock::new(54, 0, 15));
    }

    #[test]
    fn non_resource_failures_do_not_flash_stock_and_population_has_its_own_feedback() {
        let mut game = Game {
            stock: Stock::default(),
            ..default()
        };
        let mut view = ViewState {
            selected: Some(Cell(2, 4)),
            ..default()
        };
        perform(Action::Upgrade, &mut game, &mut view); // Town center prerequisite.
        perform(Action::Repair, &mut game, &mut view); // Undamaged building.
        place_building(BuildingKind::House, KEEP, &mut game, &mut view); // Occupied tile.
        assert_flashing(&view, [false; 4]);
        game.stock = Stock::new(9999, 9999, 9999);
        while game.used() < game.capacity() {
            game.recruit_troop(TroopKind::Knight).unwrap();
        }
        game.stock = Stock::default();
        perform(Action::Recruit(TroopKind::Archer), &mut game, &mut view);
        assert_flashing(&view, [false, false, false, true]);
        view.resource_flash = ResourceFlash::default();
        place_building(BuildingKind::Quarry, Cell(1, 0), &mut game, &mut view);
        assert_flashing(&view, [false, false, false, true]);
    }

    #[test]
    fn building_actions_report_actual_results_and_rejections_without_spending_twice() {
        let mut game = Game {
            stock: Stock::new(9999, 9999, 9999),
            ..default()
        };
        let tower = Cell(2, 4);
        let mut view = ViewState {
            selected: Some(tower),
            ..default()
        };
        let stock = game.stock;
        perform(Action::Upgrade, &mut game, &mut view);
        assert_eq!(game.stock, stock);
        assert_eq!(game.building_at(tower).unwrap().level, 1);
        assert!(
            view.building_feedback
                .as_ref()
                .unwrap()
                .text
                .contains("unlock")
        );
        view.selected = Some(KEEP);
        perform(Action::Upgrade, &mut game, &mut view);
        assert_eq!(
            view.building_feedback.as_ref().unwrap().text,
            "Upgraded\nLevel 2"
        );
        view.selected = Some(tower);
        perform(Action::Upgrade, &mut game, &mut view);
        assert_eq!(game.building_at(tower).unwrap().level, 2);
        game.buildings
            .iter_mut()
            .find(|b| b.cell == tower)
            .unwrap()
            .damage = 65.;
        perform(Action::Repair, &mut game, &mut view);
        assert_eq!(
            view.building_feedback.as_ref().unwrap().text,
            "Repaired\n+65 HP"
        );
        assert_eq!(game.building_health(tower), Some((425., 425.)));
        let stock = game.stock;
        perform(Action::Repair, &mut game, &mut view);
        assert_eq!(game.stock, stock);
        assert!(
            view.building_feedback
                .as_ref()
                .unwrap()
                .text
                .contains("undamaged")
        );
        perform(Action::Demolish, &mut game, &mut view);
        assert!(game.building_at(tower).is_none() && view.selected.is_none());
        assert_eq!(
            view.building_feedback.as_ref().unwrap().text,
            "Demolished\nRefund\nWood 39\nStone 27"
        );
        assert_eq!(
            game.stock,
            Stock::new(stock.wood + 39, stock.food, stock.stone + 27)
        );
        view.selected = Some(KEEP);
        perform(Action::Demolish, &mut game, &mut view);
        assert!(game.building_at(KEEP).is_some());
        assert!(
            view.building_feedback
                .as_ref()
                .unwrap()
                .text
                .contains("cannot")
        );
    }

    #[test]
    fn building_feedback_expires_while_gameplay_is_paused() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs(4));
        let mut resource_flash = ResourceFlash::default();
        resource_flash.shortages(Stock::default(), Stock::new(40, 0, 25));
        let bright = resource_flash.color(Label::Wood);
        resource_flash.tick(0.2);
        assert_ne!(
            resource_flash.color(Label::Wood),
            bright,
            "The resource cue must blink"
        );
        app.insert_resource(time)
            .insert_resource(Game::default())
            .insert_resource(ViewState {
                paused: true,
                building_feedback: Some(BuildingFeedback::new(Action::Repair, KEEP, "Repaired")),
                resource_flash,
                ..default()
            })
            .init_resource::<RunOptions>()
            .init_resource::<audio::PendingSounds>()
            .add_systems(Update, simulate);
        app.update();
        assert!(
            app.world()
                .resource::<ViewState>()
                .building_feedback
                .is_none()
        );
        assert_eq!(app.world().resource::<Game>().elapsed, 0.);
        assert_flashing(app.world().resource::<ViewState>(), [false; 4]);
    }

    fn pointer_app(size: Vec2, scale: f32) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<camera::MapPointer>()
            .insert_resource(Game::default())
            .insert_resource(ViewState::default())
            .insert_resource(camera::MapView { scale, ..default() })
            .add_message::<bevy::input::mouse::MouseWheel>()
            .add_systems(Update, (camera::control, handle_input).chain());
        let window = app
            .world_mut()
            .spawn((
                Window {
                    resolution: (size.x as u32, size.y as u32).into(),
                    focused: true,
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        (app, window)
    }

    fn pointer_frame(app: &mut App, window: Entity, cursor: Option<Vec2>, held: bool) {
        button_frame(app, window, cursor, MouseButton::Left, held);
    }

    #[test]
    fn building_buttons_follow_current_camera_and_never_start_a_map_drag() {
        for size in [
            Vec2::new(1280., 720.),
            Vec2::new(1920., 1080.),
            Vec2::new(900., 1200.),
        ] {
            let (mut app, window) = pointer_app(size, 0.7);
            app.world_mut().resource_mut::<ViewState>().selected = Some(KEEP);
            app.world_mut().resource_mut::<Game>().keep_hp = 500.;
            for (action, _, _) in BUILDING_ACTIONS {
                // Deliberately stale geometry: input must resolve the current map position.
                app.world_mut().spawn((
                    action,
                    Hitbox {
                        center: Vec2::new(0., -350.),
                        size: Vec2::splat(72.),
                    },
                    UiGroup::Selection,
                ));
            }
            app.update();
            {
                let mut map = app.world_mut().resource_mut::<camera::MapView>();
                map.scale *= 0.7;
                map.center += Vec2::new(30., -20.);
            }
            app.update(); // Constrain the camera to the map before placing the pointer.
            let map = app.world().resource::<camera::MapView>();
            let center = map.center;
            let p = building_action_position(
                app.world().resource::<Game>(),
                KEEP,
                Action::Repair,
                map,
                size,
            )
            .unwrap();
            let cursor = camera::hud_to_screen(p, size);
            pointer_frame(&mut app, window, Some(cursor), true);
            pointer_frame(&mut app, window, Some(cursor + Vec2::new(100., 60.)), true);
            pointer_frame(&mut app, window, Some(cursor + Vec2::new(100., 60.)), false);
            assert_eq!(app.world().resource::<camera::MapView>().center, center);
            assert_eq!(app.world().resource::<ViewState>().selected, Some(KEEP));
            assert!(!app.world().resource::<camera::MapPointer>().dragging());
            let game = app.world().resource::<Game>();
            assert_eq!(game.keep_hp, 700.);
            assert_eq!(
                game.stock,
                Stock::new(140, 120, 75),
                "A held button repairs only once"
            );
        }
    }

    fn button_frame(
        app: &mut App,
        window: Entity,
        cursor: Option<Vec2>,
        button: MouseButton,
        held: bool,
    ) {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        if held {
            mouse.press(button);
        } else {
            mouse.release(button);
        }
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(cursor);
        app.update();
    }

    #[test]
    fn result_button_returns_to_title_on_victory_and_retries_on_defeat() {
        for phase in [Phase::Won, Phase::Lost] {
            let size = Vec2::new(1280., 720.);
            let (mut app, window) = pointer_app(size, 0.7);
            app.world_mut().resource_mut::<Game>().phase = phase;
            {
                let mut view = app.world_mut().resource_mut::<ViewState>();
                view.revision = 7;
                view.paused = true;
                view.palette = true;
                view.selected = Some(KEEP);
            }
            app.world_mut().spawn((
                Action::Restart,
                Hitbox {
                    center: Vec2::new(0., 115.),
                    size: Vec2::new(156., 64.),
                },
                UiGroup::Result,
            ));
            pointer_frame(
                &mut app,
                window,
                Some(camera::hud_to_screen(Vec2::new(0., 115.), size)),
                true,
            );
            let view = app.world().resource::<ViewState>();
            let game = app.world().resource::<Game>();
            assert!(view.in_game);
            if phase == Phase::Won {
                assert_eq!(game.phase, Phase::Won);
                assert!(view.transitioning && view.return_to_title);
                assert_eq!(
                    view.revision, 7,
                    "Keep the scene intact until the wipe covers it"
                );
            } else {
                assert!(!view.paused && !view.palette && !view.transitioning);
                assert!(view.selected.is_none());
                assert_eq!(view.revision, 8);
                assert!(!game.finished());
                assert_eq!(game.elapsed, 0.);
            }
        }
    }

    #[test]
    fn cover_and_both_transition_halves_block_game_clock_camera_and_commands() {
        for (in_game, transitioning) in [(false, false), (false, true), (true, true)] {
            let size = Vec2::new(1600., 1000.);
            let (mut app, window) = pointer_app(size, 0.7);
            app.insert_resource(ViewState {
                in_game,
                transitioning,
                ..default()
            })
            .insert_resource(Time::<()>::default())
            .insert_resource(RunOptions {
                smoke: true,
                ..default()
            })
            .init_resource::<audio::PendingSounds>()
            .add_systems(Update, simulate.after(handle_input));
            let before = serde_json::to_string(app.world().resource::<Game>()).unwrap();
            let center = app.world().resource::<camera::MapView>().center;
            for key in [
                KeyCode::Space,
                KeyCode::KeyB,
                KeyCode::KeyN,
                KeyCode::Digit6,
                KeyCode::Home,
            ] {
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(key);
            }
            app.world_mut()
                .write_message(bevy::input::mouse::MouseWheel {
                    unit: bevy::input::mouse::MouseScrollUnit::Line,
                    x: 0.,
                    y: 5.,
                    window,
                    phase: bevy::input::touch::TouchPhase::Moved,
                });
            pointer_frame(&mut app, window, Some(size * 0.5), true);
            pointer_frame(&mut app, window, Some(size * 0.5 + Vec2::splat(100.)), true);
            pointer_frame(&mut app, window, Some(size * 0.5), false);
            assert_eq!(
                serde_json::to_string(app.world().resource::<Game>()).unwrap(),
                before
            );
            let view = app.world().resource::<ViewState>();
            assert!(!view.paused && !view.palette && view.selected.is_none());
            let map = app.world().resource::<camera::MapView>();
            assert_eq!(map.center, center);
            assert_eq!(map.scale, 0.7);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            app.insert_resource(ViewState::default());
            app.update();
            assert!(app.world().resource::<Game>().elapsed > 0.);
        }
    }

    #[test]
    fn right_drag_selects_a_subset_without_panning_then_right_click_moves_only_that_subset() {
        for size in [Vec2::new(1600., 1000.), Vec2::new(800., 1000.)] {
            for scale in [0.25, 0.7] {
                let (mut app, window) = pointer_app(size, scale);
                {
                    let mut game = app.world_mut().resource_mut::<Game>();
                    game.stock = Stock::new(9999, 9999, 9999);
                    for (kind, pos) in [
                        (TroopKind::Knight, [3., 4.]),
                        (TroopKind::Archer, [3.5, 4.]),
                        (TroopKind::Knight, [6., 4.]),
                    ] {
                        game.recruit_troop(kind).unwrap();
                        game.guards.last_mut().unwrap().pos = pos;
                    }
                }
                app.update(); // Apply viewport bounds before measuring pointer positions.
                let a = guard_selection_point([3., 4.]);
                let b = guard_selection_point([3.5, 4.]);
                let map = app.world().resource::<camera::MapView>();
                let before = map.center;
                let from = map.world_to_screen(a.min(b) - Vec2::splat(7.), size);
                let to = map.world_to_screen(a.max(b) + Vec2::splat(7.), size);
                let (from, to) = if scale > 0.5 { (to, from) } else { (from, to) };
                button_frame(&mut app, window, Some(from), MouseButton::Right, true);
                assert!(
                    app.world()
                        .resource::<Game>()
                        .guards
                        .iter()
                        .all(|g| g.order.is_none())
                );
                button_frame(&mut app, window, Some(to), MouseButton::Right, true);
                assert!(
                    app.world()
                        .resource::<camera::MapPointer>()
                        .selection_box
                        .is_some()
                );
                assert_eq!(app.world().resource::<camera::MapView>().center, before);
                button_frame(&mut app, window, Some(to), MouseButton::Right, false);
                let game = app.world().resource::<Game>();
                let selected = [game.guards[0].id, game.guards[1].id];
                assert_eq!(
                    app.world().resource::<ViewState>().selected_guards,
                    selected
                );
                assert!(game.guards.iter().all(|g| g.order.is_none()));
                let goal = app
                    .world()
                    .resource::<camera::MapView>()
                    .world_to_screen(iso(Cell(6, 6).pos()), size);
                button_frame(&mut app, window, Some(goal), MouseButton::Right, true);
                assert!(
                    app.world()
                        .resource::<Game>()
                        .guards
                        .iter()
                        .all(|g| g.order.is_none())
                );
                button_frame(
                    &mut app,
                    window,
                    Some(goal + Vec2::ONE),
                    MouseButton::Right,
                    false,
                );
                let game = app.world().resource::<Game>();
                assert!(game.guards[..2].iter().all(|g| g.order.is_some()));
                assert!(game.guards[2].order.is_none());
                assert!(
                    distance(
                        game.guards[0].order.as_ref().unwrap().destination,
                        game.guards[1].order.as_ref().unwrap().destination
                    ) >= 0.36
                );
                assert_eq!(app.world().resource::<camera::MapView>().center, before);
            }
        }
    }

    #[test]
    fn right_gestures_ignore_hud_and_cancel_on_focus_loss() {
        let size = Vec2::new(1600., 1000.);
        let (mut app, window) = pointer_app(size, 0.38);
        app.world_mut()
            .resource_mut::<Game>()
            .recruit_troop(TroopKind::Knight)
            .unwrap();
        let id = app.world().resource::<Game>().guards[0].id;
        app.world_mut().resource_mut::<ViewState>().selected_guards = vec![id];
        app.world_mut().spawn((
            Action::Pause,
            Hitbox {
                center: Vec2::ZERO,
                size: Vec2::splat(64.),
            },
            UiGroup::Always,
        ));
        let hud = size * 0.5;
        let ground = hud + Vec2::splat(150.);
        button_frame(&mut app, window, Some(hud), MouseButton::Right, true);
        button_frame(&mut app, window, Some(ground), MouseButton::Right, false);
        assert!(app.world().resource::<Game>().guards[0].order.is_none());
        button_frame(&mut app, window, Some(ground), MouseButton::Right, true);
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        button_frame(
            &mut app,
            window,
            Some(ground + Vec2::splat(50.)),
            MouseButton::Right,
            true,
        );
        app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
        button_frame(&mut app, window, Some(hud), MouseButton::Right, false);
        assert_eq!(app.world().resource::<ViewState>().selected_guards, [id]);
        assert!(app.world().resource::<Game>().guards[0].order.is_none());
        assert!(
            app.world()
                .resource::<camera::MapPointer>()
                .selection_box
                .is_none()
        );
    }

    #[test]
    fn left_drag_keeps_the_grabbed_point_under_the_cursor_without_selecting() {
        for size in [
            Vec2::new(1600., 1000.),
            Vec2::new(1920., 1080.),
            Vec2::new(800., 1000.),
        ] {
            for zoom in [1.6, 2.] {
                let scale = camera::MapView::overview(size).scale / zoom;
                let (mut app, window) = pointer_app(size, scale);
                let point = iso(KEEP.pos()) + Vec2::Y * 20.;
                let start = app
                    .world()
                    .resource::<camera::MapView>()
                    .world_to_screen(point, size);
                pointer_frame(&mut app, window, Some(start), true);
                assert!(app.world().resource::<ViewState>().selected.is_none());
                // A portrait window still shows the map's full height at 2x,
                // so the constrained vertical axis stays centered.
                let end = start + Vec2::new(75., if size.y > size.x { 0. } else { 45. });
                pointer_frame(&mut app, window, Some(end), true);
                assert!(app.world().resource::<camera::MapPointer>().dragging());
                let mapped = app
                    .world()
                    .resource::<camera::MapView>()
                    .world_to_screen(point, size);
                assert!(
                    mapped.distance(end) < 0.001,
                    "The map must follow the pointer: size={size:?}, scale={scale}, actual={mapped:?}, expected={end:?}"
                );
                pointer_frame(&mut app, window, Some(end), false);
                assert!(app.world().resource::<ViewState>().selected.is_none());
                assert!(!app.world().resource::<camera::MapPointer>().dragging());
            }
        }
    }

    #[test]
    fn small_pointer_jitter_selects_on_release_and_arrows_do_not_pan() {
        let size = Vec2::new(1600., 1000.);
        let (mut app, window) = pointer_app(size, 0.38);
        let map = app.world().resource::<camera::MapView>();
        let before = map.center;
        let start = map.world_to_screen(iso(KEEP.pos()) + Vec2::Y * 20., size);
        for key in [
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
        ] {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            pointer_frame(&mut app, window, Some(start), false);
            assert_eq!(app.world().resource::<camera::MapView>().center, before);
        }
        pointer_frame(&mut app, window, Some(start), true);
        assert!(app.world().resource::<ViewState>().selected.is_none());
        pointer_frame(&mut app, window, Some(start + Vec2::new(2., 1.)), true);
        assert_eq!(app.world().resource::<camera::MapView>().center, before);
        pointer_frame(&mut app, window, Some(start), false);
        assert_eq!(app.world().resource::<ViewState>().selected, Some(KEEP));
    }

    #[test]
    fn dragging_in_build_mode_spends_nothing_but_a_click_still_places() {
        let size = Vec2::new(1600., 1000.);
        let (mut app, window) = pointer_app(size, 0.38);
        let cell = (2..8)
            .flat_map(|x| (2..8).map(move |y| Cell(x, y)))
            .find(|&cell| {
                app.world()
                    .resource::<Game>()
                    .clone()
                    .build(BuildingKind::House, cell)
                    .is_ok()
            })
            .unwrap();
        app.world_mut().resource_mut::<ViewState>().build = Some(BuildingKind::House);
        let stock = app.world().resource::<Game>().stock;
        let count = app.world().resource::<Game>().buildings.len();
        let start = app
            .world()
            .resource::<camera::MapView>()
            .world_to_screen(iso(cell.pos()), size);
        pointer_frame(&mut app, window, Some(start), true);
        assert_eq!(app.world().resource::<Game>().buildings.len(), count);
        let end = start + Vec2::new(60., 30.);
        // Even a fast drag with movement first observed on release is a drag.
        pointer_frame(&mut app, window, Some(end), false);
        let game = app.world().resource::<Game>();
        assert_eq!(game.buildings.len(), count);
        assert_eq!(game.stock, stock);
        assert!(app.world().resource::<ViewState>().selected.is_none());
        let click = app
            .world()
            .resource::<camera::MapView>()
            .world_to_screen(iso(cell.pos()), size);
        pointer_frame(&mut app, window, Some(click), true);
        assert_eq!(app.world().resource::<Game>().buildings.len(), count);
        pointer_frame(&mut app, window, Some(click), false);
        assert_eq!(
            app.world()
                .resource::<Game>()
                .building_at(cell)
                .unwrap()
                .kind,
            BuildingKind::House
        );
    }

    #[test]
    fn hud_presses_and_map_drags_keep_their_original_target() {
        let size = Vec2::new(1600., 1000.);
        let (mut app, window) = pointer_app(size, 0.38);
        let hud_position = Vec2::new(300., 0.);
        app.world_mut().spawn((
            Action::Pause,
            Hitbox {
                center: hud_position,
                size: Vec2::splat(64.),
            },
            UiGroup::Always,
        ));
        let hud = camera::hud_to_screen(hud_position, size);
        let start = size * 0.5;
        let before = app.world().resource::<camera::MapView>().center;
        pointer_frame(&mut app, window, Some(hud), true);
        assert!(app.world().resource::<ViewState>().paused);
        pointer_frame(&mut app, window, Some(start), true);
        pointer_frame(&mut app, window, Some(start), false);
        assert_eq!(app.world().resource::<camera::MapView>().center, before);
        assert!(app.world().resource::<ViewState>().selected.is_none());
        pointer_frame(&mut app, window, Some(start), true);
        pointer_frame(&mut app, window, Some(hud), true);
        assert_ne!(app.world().resource::<camera::MapView>().center, before);
        pointer_frame(&mut app, window, Some(hud), false);
        assert!(
            app.world().resource::<ViewState>().paused,
            "Releasing a map drag over pause must not click it"
        );
        assert!(app.world().resource::<ViewState>().selected.is_none());
    }

    #[test]
    fn leaving_the_window_or_losing_focus_cancels_the_gesture() {
        let size = Vec2::new(1600., 1000.);
        let (mut app, window) = pointer_app(size, 0.38);
        let start = size * 0.5;
        let before = app.world().resource::<camera::MapView>().center;
        for loses_focus in [false, true] {
            pointer_frame(&mut app, window, Some(start), true);
            if loses_focus {
                app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
                pointer_frame(&mut app, window, Some(start), true);
                app.world_mut().get_mut::<Window>(window).unwrap().focused = true;
            } else {
                pointer_frame(&mut app, window, None, true);
            }
            let end = start + Vec2::new(100., 100.);
            pointer_frame(&mut app, window, Some(end), true);
            pointer_frame(&mut app, window, Some(end), false);
            assert_eq!(app.world().resource::<camera::MapView>().center, before);
            assert!(app.world().resource::<ViewState>().selected.is_none());
            assert!(!app.world().resource::<camera::MapPointer>().dragging());
        }
    }

    #[test]
    fn animation_and_regeneration_follow_pause_speed_and_saved_simulation_time() {
        let mut app = App::new();
        let mut game = Game::default();
        game.recruit_troop(TroopKind::Knight).unwrap();
        game.guards[0].hp = 100.;
        app.init_resource::<audio::PendingSounds>()
            .insert_resource(Time::<()>::default())
            .insert_resource(game)
            .insert_resource(ViewState::default())
            .insert_resource(RunOptions {
                smoke: true,
                ..default()
            })
            .add_systems(Update, (simulate, view::animate_environment).chain());
        let clip = Clip::river("Environment/Terrain/River/env_river_basics.png", 0);
        let entity = app
            .world_mut()
            .spawn((Sprite::default(), Flipbook { clip, offset: 0. }))
            .id();
        app.update();
        let initial = app.world().get::<Sprite>(entity).unwrap().rect;
        let initial_hp = app.world().resource::<Game>().guards[0].hp;
        app.world_mut().resource_mut::<ViewState>().paused = true;
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(app.world().get::<Sprite>(entity).unwrap().rect, initial);
        assert_eq!(app.world().resource::<Game>().guards[0].hp, initial_hp);
        app.world_mut().resource_mut::<ViewState>().paused = false;
        for _ in 0..6 {
            app.update();
        }
        let saved_frame = app.world().get::<Sprite>(entity).unwrap().rect;
        let saved_hp = app.world().resource::<Game>().guards[0].hp;
        assert!((saved_hp - initial_hp - 0.24 * GUARD_REGEN_RATE).abs() < 0.001);
        assert_ne!(saved_frame, initial);
        let path = std::env::temp_dir().join(format!(
            "little-realm-animation-{}.json",
            std::process::id()
        ));
        save::write(&path, app.world().resource::<Game>()).unwrap();
        let elapsed = app.world().resource::<Game>().elapsed;
        app.world_mut().resource_mut::<ViewState>().speed = 2.;
        app.update();
        assert!((app.world().resource::<Game>().elapsed - elapsed - 0.08).abs() < 0.0001);
        assert!(
            (app.world().resource::<Game>().guards[0].hp - saved_hp - 0.08 * GUARD_REGEN_RATE)
                .abs()
                < 0.001
        );
        for _ in 0..5 {
            app.update();
        }
        assert_ne!(app.world().get::<Sprite>(entity).unwrap().rect, saved_frame);
        app.insert_resource(save::read(&path).unwrap());
        app.world_mut().resource_mut::<ViewState>().paused = true;
        app.update();
        assert_eq!(app.world().get::<Sprite>(entity).unwrap().rect, saved_frame);
        assert_eq!(app.world().resource::<Game>().guards[0].hp, saved_hp);
        std::fs::remove_file(path).unwrap();
    }
}
