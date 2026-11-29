//! A living illustrated cover and the supplied cloud wipe, separate from game time.
use crate::{
    animation::Clip,
    camera::{self, MapPointer, MapView},
    game::{BuildingKind, Cell, Game},
    palette::{self, ACCENT, INK, PAPER},
    view::{Art, ViewState},
};
use bevy::{camera::visibility::RenderLayers, prelude::*, sprite::Anchor, window::PrimaryWindow};

pub const TRANSITION: &str = "UI/UI_screens_transition.png";
const SAVE_PATH: &str = "saves/greybrook.json";
const CLOSE_SECONDS: f32 = 0.95;
const COVERED_SECONDS: f32 = 0.20;
const OPEN_SECONDS: f32 = 1.05;
const SOURCE_SCALE: f32 = 1.;
pub const COVER_CHARACTER_SOURCES: [&str; 2] = [
    "Characters/Builder/chr_builder_idle.png",
    "Characters/Builder/chr_builder_run_downward.png",
];
const BASELINE: f32 = -35.;
const CLOUD_SIZE: UVec2 = UVec2::new(1920, 800);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Title,
    Closing,
    Opening,
    Playing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Start,
    Continue,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Destination {
    Game,
    Title,
}

#[derive(Resource)]
pub struct FrontEnd {
    stage: Stage,
    phase_time: f32,
    title_time: f32,
    has_save: bool,
    pending: Option<Game>,
    destination: Destination,
    error: String,
}
impl Default for FrontEnd {
    fn default() -> Self {
        Self {
            stage: Stage::Title,
            phase_time: 0.,
            title_time: 0.,
            has_save: crate::save::exists(std::path::Path::new(SAVE_PATH)),
            pending: None,
            destination: Destination::Game,
            error: String::new(),
        }
    }
}
impl FrontEnd {
    fn begin(&mut self, game: Game) {
        if self.stage != Stage::Title {
            return;
        }
        self.pending = Some(game);
        self.destination = Destination::Game;
        self.phase_time = 0.;
        self.stage = Stage::Closing;
        self.error.clear();
    }
    fn begin_return(&mut self) {
        if self.stage != Stage::Playing {
            return;
        }
        self.destination = Destination::Title;
        self.pending = None;
        self.phase_time = 0.;
        self.title_time = 0.;
        self.stage = Stage::Closing;
        self.has_save = crate::save::exists(std::path::Path::new(SAVE_PATH));
        self.error.clear();
    }
    fn continue_game(&mut self, path: &std::path::Path) {
        match crate::save::read(path) {
            Ok(game) => self.begin(game),
            Err(error) => self.error = format!("Could not continue: {error}"),
        }
    }
    fn advance(&mut self, dt: f32) -> Option<Game> {
        self.title_time += dt;
        self.phase_time += dt;
        match self.stage {
            Stage::Closing if self.phase_time >= CLOSE_SECONDS + COVERED_SECONDS => {
                self.stage = Stage::Opening;
                self.phase_time = 0.;
                return self.pending.take();
            }
            Stage::Opening if self.phase_time >= OPEN_SECONDS => {
                self.stage = match self.destination {
                    Destination::Game => Stage::Playing,
                    Destination::Title => Stage::Title,
                };
                self.phase_time = 0.;
            }
            _ => {}
        }
        None
    }
    fn coverage(&self) -> f32 {
        let smooth = |t: f32| {
            let t = t.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        match self.stage {
            Stage::Closing => smooth(self.phase_time / CLOSE_SECONDS),
            Stage::Opening => 1. - smooth(self.phase_time / OPEN_SECONDS),
            _ => 0.,
        }
    }
    fn cover_visible(&self) -> bool {
        match self.stage {
            Stage::Title => true,
            Stage::Closing => self.destination == Destination::Game,
            Stage::Opening => self.destination == Destination::Title,
            Stage::Playing => false,
        }
    }
}

#[derive(Clone, Copy)]
enum Visual {
    Backdrop,
    Scene(Option<Clip>),
    Walker(usize),
    Title,
    Choice(Choice, bool), // true identifies the subtle underline
    Notice,
    Cloud,
    Curtain,
}
#[derive(Component)]
pub struct CoverPart {
    visual: Visual,
    base: Transform,
    hover: f32,
}
impl CoverPart {
    fn new(visual: Visual, base: Transform) -> Self {
        Self {
            visual,
            base,
            hover: 0.,
        }
    }
}

fn depth(ground: Vec2) -> f32 {
    134. - ground.y * 0.015
}
fn sprite(
    c: &mut Commands,
    image: Handle<Image>,
    position: Vec2,
    size: Vec2,
    z: f32,
    clip: Option<Clip>,
) {
    let transform = Transform::from_translation(position.extend(z));
    c.spawn((
        Sprite {
            image,
            custom_size: Some(size),
            rect: clip.map(|c| c.rect(0.)),
            ..default()
        },
        transform,
        RenderLayers::layer(1),
        CoverPart::new(Visual::Scene(clip), transform),
    ));
}
fn label(c: &mut Commands, art: &Art, value: &str, position: Vec2, size: f32, visual: Visual) {
    let transform = Transform::from_translation(position.extend(160.));
    c.spawn((
        Text2d::new(value),
        TextFont {
            font: art.font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(INK),
        Anchor::CENTER,
        transform,
        RenderLayers::layer(1),
        CoverPart::new(visual, transform),
    ));
}
fn choice_position(choice: Choice, has_save: bool) -> Vec2 {
    Vec2::new(
        0.,
        match choice {
            Choice::Start => -205.,
            Choice::Continue => -270.,
            Choice::Quit => {
                if has_save {
                    -328.
                } else {
                    -274.
                }
            }
        },
    )
}
fn choice_width(choice: Choice) -> f32 {
    match choice {
        Choice::Start => 330.,
        Choice::Continue => 240.,
        Choice::Quit => 160.,
    }
}
fn choice_at(cursor: Vec2, has_save: bool) -> Option<Choice> {
    [Choice::Start, Choice::Continue, Choice::Quit]
        .into_iter()
        .find(|&choice| {
            (choice != Choice::Continue || has_save)
                && (cursor - choice_position(choice, has_save))
                    .abs()
                    .cmple(Vec2::new(choice_width(choice) * 0.5, 26.))
                    .all()
        })
}

// Horizontal illustration: all scenery shares a ground line and the original
// source-pixel scale. No isometric board, tile grid or river under the menu.
const WALKS: [(f32, f32, f32, f32); 4] = [
    (-480., -160., 27., 0.),
    (-170., 160., 24., 7.),
    (175., 480., 29., 4.),
    (-360., 350., 23., 18.),
];
fn walker_pose(index: usize, seconds: f32) -> (f32, bool, bool) {
    let (left, right, speed, phase) = WALKS[index];
    let travel = (right - left) / speed;
    let pause = 1.2;
    let t = (seconds + phase) % (2. * (travel + pause));
    if t < pause {
        (left, false, true)
    } else if t < pause + travel {
        (left + (t - pause) * speed, true, true)
    } else if t < 2. * pause + travel {
        (right, false, false)
    } else {
        (right - (t - 2. * pause - travel) * speed, true, false)
    }
}

pub fn spawn(c: &mut Commands, art: &Art) {
    let base = Transform::from_xyz(0., 0., 120.);
    c.spawn((
        Sprite::from_color(PAPER, Vec2::new(2400., 2400.)),
        base,
        RenderLayers::layer(1),
        CoverPart::new(Visual::Backdrop, base),
    ));
    for (kind, x) in [
        (BuildingKind::Keep, 0.),
        (BuildingKind::Lumber, -300.),
        (BuildingKind::Farm, 295.),
    ] {
        let clip = crate::view::building_clip(kind, 1).unwrap();
        let ground = Vec2::new(x, BASELINE);
        sprite(
            c,
            art.image(clip.path),
            ground + Vec2::Y * (64. * SOURCE_SCALE),
            clip.frame_size.as_vec2() * SOURCE_SCALE,
            depth(ground),
            Some(clip),
        );
    }
    for edge in [-555., 450.] {
        for i in 0..5 {
            let ground = Vec2::new(edge + i as f32 * 28., BASELINE + (i % 3) as f32 * 5.);
            let clip = Clip::tree(i % 3 != 1);
            let size = clip.frame_size.as_vec2() * SOURCE_SCALE;
            sprite(
                c,
                art.image(clip.path),
                ground + Vec2::Y * (size.y * 0.5 - 6. * SOURCE_SCALE),
                size,
                depth(ground),
                Some(clip),
            );
        }
    }
    // Small mixed groups fill the gaps behind the buildings and wheat, keeping
    // the horizontal silhouette and the walking foreground open.
    for (x, y, pine) in [
        (-411., 13., true),
        (-382., 6., false),
        (-356., 18., true),
        (-230., 9., true),
        (-203., 17., false),
        (-175., 12., true),
        (-139., 23., true),
        (126., 15., true),
        (158., 23., false),
        (189., 10., true),
        (219., 19., true),
    ] {
        let clip = Clip::tree(pine);
        let size = clip.frame_size.as_vec2() * SOURCE_SCALE;
        let ground = Vec2::new(x, BASELINE + y);
        sprite(
            c,
            art.image(clip.path),
            ground + Vec2::Y * (size.y * 0.5 - 6. * SOURCE_SCALE),
            size,
            depth(ground),
            Some(clip),
        );
    }
    for x in [-155., 415.] {
        let clip = Clip::wheat();
        for (pos, phase, flip_x) in crate::view::wheat_stalks(Cell(0, 0)) {
            if pos[1].abs() < 0.3 {
                continue;
            }
            let ground = Vec2::new(x + pos[0] * 112. + pos[1] * 8., BASELINE + pos[1] * 22.);
            let transform = Transform::from_translation(
                (ground + Vec2::Y * 18. * SOURCE_SCALE).extend(depth(ground)),
            );
            c.spawn((
                Sprite {
                    image: art.image(clip.path),
                    rect: Some(clip.rect(phase)),
                    custom_size: Some(clip.frame_size.as_vec2() * SOURCE_SCALE),
                    flip_x,
                    ..default()
                },
                transform,
                RenderLayers::layer(1),
                CoverPart::new(Visual::Scene(Some(clip)), transform),
            ));
        }
    }
    for index in 0..WALKS.len() {
        let ground = Vec2::new(0., -76. - index as f32 * 7.);
        let transform = Transform::from_translation(
            (ground + Vec2::Y * (16. * SOURCE_SCALE)).extend(depth(ground)),
        );
        c.spawn((
            Sprite {
                image: art.image(&format!("{}#cover", COVER_CHARACTER_SOURCES[1])),
                custom_size: Some(Vec2::splat(80. * SOURCE_SCALE)),
                ..default()
            },
            transform,
            RenderLayers::layer(1),
            CoverPart::new(Visual::Walker(index), transform),
        ));
    }
    // Slightly thicken the supplied lettering, without switching typefaces.
    for offset in [
        Vec2::new(-1., 0.),
        Vec2::new(1., 0.),
        Vec2::new(0., -1.),
        Vec2::new(0., 1.),
    ] {
        label(
            c,
            art,
            "LITTLE REALM",
            Vec2::new(0., 277.) + offset,
            105.,
            Visual::Title,
        );
    }
    for (choice, text) in [
        (Choice::Start, "Start Game"),
        (Choice::Continue, "Continue"),
        (Choice::Quit, "Quit"),
    ] {
        let p = choice_position(choice, true);
        label(c, art, text, p, 53., Visual::Choice(choice, false));
        let transform = Transform::from_translation((p - Vec2::Y * 26.).extend(161.));
        c.spawn((
            Sprite::from_color(
                ACCENT.with_alpha(0.),
                Vec2::new(choice_width(choice) * 0.6, 1.5),
            ),
            transform,
            RenderLayers::layer(1),
            CoverPart::new(Visual::Choice(choice, true), transform),
        ));
    }
    label(c, art, "", Vec2::new(0., -392.), 18., Visual::Notice);
    for (visual, z) in [(Visual::Curtain, 180.), (Visual::Cloud, 181.)] {
        let transform = Transform::from_xyz(0., 0., z);
        let image = if matches!(visual, Visual::Cloud) {
            Sprite::from_image(art.image(TRANSITION))
        } else {
            Sprite::from_color(PAPER, Vec2::ZERO)
        };
        c.spawn((
            image,
            transform,
            Visibility::Hidden,
            RenderLayers::layer(1),
            CoverPart::new(visual, transform),
        ));
    }
}

pub fn prepare_transition(image: &mut Image) {
    // Use the complete cloud edge at the right of the second row. The first
    // row's variants cut off mid-stroke and cannot meet a seamless paper fill.
    // Preserve source pixels; upload only the useful area, not the 5760x4320
    // sheet. The original PNG stays unchanged and 2K adapters remain supported.
    assert_eq!(image.size(), UVec2::new(5760, 4320));
    let source = image.data.take().expect("Transition requires CPU pixels");
    let mut packed = Vec::with_capacity((CLOUD_SIZE.x * CLOUD_SIZE.y * 4) as usize);
    for row in 1240..1240 + CLOUD_SIZE.y as usize {
        let start = (row * 5760 + 3840) * 4;
        packed.extend_from_slice(&source[start..start + CLOUD_SIZE.x as usize * 4]);
    }
    image.data = Some(packed);
    image.texture_descriptor.size.width = CLOUD_SIZE.x;
    image.texture_descriptor.size.height = CLOUD_SIZE.y;
    image.asset_usage = bevy::asset::RenderAssetUsages::default();
}
fn wipe_geometry(size: Vec2, coverage: f32) -> (Vec2, Vec2, f32, Vec2) {
    let cap = Vec2::new(
        size.x + 4.,
        (size.x + 4.) * CLOUD_SIZE.y as f32 / CLOUD_SIZE.x as f32,
    );
    let top = -size.y * 0.5 + (size.y + cap.y + 80.) * coverage;
    let bottom = -size.y * 0.5 - 4.;
    let fill_top = top - cap.y + 4.;
    (
        cap,
        Vec2::new(0., top - cap.y * 0.5),
        (fill_top - bottom).max(0.),
        Vec2::new(0., (fill_top + bottom) * 0.5),
    )
}

// Drive the real menu before the existing gameplay smoke sequence, including
// rendering the illustrated cover and both partially and fully covered frames.
#[expect(
    clippy::too_many_arguments,
    reason = "Native menu smoke-test resources"
)]
pub fn smoke_input(
    mut commands: Commands,
    mut opts: ResMut<crate::RunOptions>,
    front: Res<FrontEnd>,
    palette: Res<palette::PaletteState>,
    game: Res<Game>,
    view: Res<ViewState>,
    target: Res<crate::CaptureTarget>,
    assets: Res<AssetServer>,
    art: Res<Art>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    window: Single<&mut Window, With<PrimaryWindow>>,
    mut frames: Local<u32>,
    mut captured: Local<u8>,
) {
    if !opts.smoke {
        return;
    }
    if opts.frames >= 270 {
        mouse.reset_all();
        let mut path = None;
        if front.destination == Destination::Title {
            assert_eq!(game.phase, crate::game::Phase::Won);
            match front.stage {
                Stage::Closing => {
                    assert!(view.in_game && view.transitioning);
                    assert!(!front.cover_visible());
                    if front.coverage() > 0.3 && *captured & 8 == 0 {
                        path = Some("screenshots/return-transition.png");
                        *captured |= 8;
                    } else if front.coverage() == 1. && *captured & 16 == 0 {
                        path = Some("screenshots/return-covered.png");
                        *captured |= 16;
                    }
                }
                Stage::Opening => {
                    assert!(!view.in_game && view.transitioning);
                    assert!(front.cover_visible());
                    if front.coverage() < 0.6 && *captured & 32 == 0 {
                        path = Some("screenshots/return-opening.png");
                        *captured |= 32;
                    }
                }
                _ => {}
            }
        }
        if opts.frames >= 272 {
            assert_eq!(front.stage, Stage::Title);
            assert!(front.cover_visible());
            assert_eq!(
                *captured & 56,
                56,
                "Both halves of Victory Back must render"
            );
        }
        if let Some(path) = path {
            capture_frame(&mut commands, &mut opts, &target, path);
        }
        return;
    }
    if front.stage == Stage::Playing {
        assert_eq!(
            *captured, 7,
            "Cover and cloud wipe must render before gameplay"
        );
        return;
    }
    assert_eq!(
        game.elapsed, 0.,
        "Menu and transition must not advance the game"
    );
    assert!(view.transitioning || !view.in_game);
    mouse.reset_all();
    let ready = palette.ready && assets.is_loaded_with_dependencies(art.font.id());
    let mut window = window.into_inner();
    window.focused = true;
    let mut path = None;
    if front.stage == Stage::Title && ready {
        *frames += 1;
        if *frames == 8 {
            path = Some("screenshots/title.png");
            *captured |= 1;
        }
        if *frames == 12 {
            let cursor = camera::hud_to_screen(
                choice_position(Choice::Start, front.has_save),
                window.size(),
            );
            window.set_cursor_position(Some(cursor));
            mouse.press(MouseButton::Left);
        }
    } else if front.stage == Stage::Closing {
        if front.coverage() > 0.3 && *captured & 2 == 0 {
            path = Some("screenshots/title-transition.png");
            *captured |= 2;
        } else if front.coverage() == 1. && *captured & 4 == 0 {
            path = Some("screenshots/title-covered.png");
            *captured |= 4;
        }
    }
    if let Some(path) = path {
        capture_frame(&mut commands, &mut opts, &target, path);
    }
}

fn capture_frame(
    commands: &mut Commands,
    opts: &mut crate::RunOptions,
    target: &crate::CaptureTarget,
    path: &'static str,
) {
    opts.pending_captures += 1;
    use bevy::render::view::screenshot::{Screenshot, save_to_disk};
    let _ = std::fs::create_dir_all("screenshots");
    commands
        .spawn(if let Some(image) = &target.0 {
            Screenshot::image(image.clone())
        } else {
            Screenshot::primary_window()
        })
        .observe(save_to_disk(path))
        .observe(
            |_: On<bevy::render::view::screenshot::ScreenshotCaptured>,
             mut opts: ResMut<crate::RunOptions>| {
                opts.pending_captures -= 1;
            },
        );
}

#[expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Front-end ECS resources and disjoint visuals"
)]
pub fn update(
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    assets: Res<AssetServer>,
    art: Res<Art>,
    palette: Res<palette::PaletteState>,
    mut front: ResMut<FrontEnd>,
    mut game: ResMut<Game>,
    mut view: ResMut<ViewState>,
    mut map: ResMut<MapView>,
    mut pointer: ResMut<MapPointer>,
    mut exit: MessageWriter<AppExit>,
    mut visuals: Query<(
        &mut CoverPart,
        &mut Transform,
        &mut Visibility,
        Option<&mut Sprite>,
        Option<&mut TextColor>,
        Option<&mut Text2d>,
    )>,
) {
    let returning_to_title = view.return_to_title;
    if returning_to_title {
        front.begin_return();
        view.return_to_title = false;
        *pointer = MapPointer::default();
    }
    if front.stage == Stage::Playing {
        return;
    }
    let dt = time.delta_secs().min(0.1);
    let ready = palette.ready && assets.is_loaded_with_dependencies(art.font.id());
    let cursor = window
        .cursor_position()
        .filter(|_| window.focused)
        .map(|p| camera::screen_to_hud(p, window.size()));
    let hovered = cursor.and_then(|p| choice_at(p, front.has_save));
    if front.stage == Stage::Title && ready && window.focused && !returning_to_title {
        let action = if keys.just_pressed(KeyCode::Enter) {
            Some(Choice::Start)
        } else if mouse.just_pressed(MouseButton::Left) {
            hovered
        } else {
            None
        };
        match action {
            Some(Choice::Start) => front.begin(Game::new()),
            Some(Choice::Continue) => front.continue_game(std::path::Path::new(SAVE_PATH)),
            Some(Choice::Quit) => {
                exit.write(AppExit::Success);
            }
            None => {}
        }
    }
    let previous_stage = front.stage;
    let next_game = front.advance(dt);
    let show_title = previous_stage == Stage::Closing
        && front.stage == Stage::Opening
        && front.destination == Destination::Title;
    if let Some(next) = next_game {
        *game = next;
        let revision = view.revision + 1;
        *view = ViewState {
            in_game: true,
            transitioning: true,
            revision,
            ..default()
        };
        *map = MapView::overview(window.size());
        *pointer = MapPointer::default();
    }
    if show_title {
        *view = ViewState {
            in_game: false,
            transitioning: true,
            revision: view.revision + 1,
            ..default()
        };
        *map = MapView::overview(window.size());
        *pointer = MapPointer::default();
    }
    view.transitioning = matches!(front.stage, Stage::Closing | Stage::Opening);
    let size = camera::hud_size(window.size());
    let (cap_size, cap_pos, fill_height, fill_pos) = wipe_geometry(size, front.coverage());
    for (mut part, mut transform, mut visibility, sprite, color, text) in &mut visuals {
        *transform = part.base;
        let mut shown = front.cover_visible();
        match part.visual {
            Visual::Backdrop => {
                if let Some(mut s) = sprite {
                    s.custom_size = Some(size + Vec2::splat(8.));
                }
            }
            Visual::Scene(Some(clip)) => {
                if let Some(mut s) = sprite {
                    s.rect =
                        Some(clip.rect(front.title_time + part.base.translation.x.abs() * 0.017));
                }
            }
            Visual::Walker(index) => {
                if let Some(mut s) = sprite {
                    let (x, moving, right) = walker_pose(index, front.title_time);
                    transform.translation.x = x;
                    s.image = art.image(&format!(
                        "{}#cover",
                        COVER_CHARACTER_SOURCES[usize::from(moving)]
                    ));
                    s.flip_x = !right;
                    let frame = (front.title_time * if moving { 9. } else { 4. }) as usize
                        % if moving { 8 } else { 4 };
                    s.rect = Some(Rect::new(
                        frame as f32 * 80.,
                        0.,
                        (frame + 1) as f32 * 80.,
                        80.,
                    ));
                }
            }
            Visual::Choice(choice, underline) => {
                shown &= choice != Choice::Continue || front.has_save;
                let target =
                    f32::from(ready && front.stage == Stage::Title && hovered == Some(choice));
                part.hover += (target - part.hover) * (dt * 12.).min(1.);
                let p = choice_position(choice, front.has_save)
                    - Vec2::Y * if underline { 26. } else { 0. };
                transform.translation.x = p.x;
                transform.translation.y = p.y;
                if let Some(mut color) = color {
                    let a = INK.to_srgba();
                    let b = ACCENT.to_srgba();
                    let t = part.hover;
                    color.0 = Color::srgb(
                        a.red + (b.red - a.red) * t,
                        a.green + (b.green - a.green) * t,
                        a.blue + (b.blue - a.blue) * t,
                    );
                }
                if let Some(mut s) = sprite {
                    s.color = ACCENT.with_alpha(part.hover * 0.7);
                }
            }
            Visual::Notice => {
                if let Some(mut text) = text {
                    text.0 = if ready {
                        front.error.clone()
                    } else {
                        "Loading...".into()
                    };
                }
            }
            Visual::Cloud => {
                shown = view.transitioning;
                transform.translation.x = cap_pos.x;
                transform.translation.y = cap_pos.y;
                if let Some(mut s) = sprite {
                    s.custom_size = Some(cap_size);
                }
            }
            Visual::Curtain => {
                shown = view.transitioning && fill_height > 0.;
                transform.translation.x = fill_pos.x;
                transform.translation.y = fill_pos.y;
                if let Some(mut s) = sprite {
                    s.custom_size = Some(Vec2::new(size.x + 8., fill_height));
                }
            }
            _ => {}
        }
        *visibility = if shown {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continue_preserves_saved_progress_and_corrupt_saves_remain_on_the_cover() {
        let path =
            std::env::temp_dir().join(format!("little-realm-menu-{}.json", std::process::id()));
        let mut saved = Game::default();
        saved.stock.wood = 777;
        saved.elapsed = 81.;
        crate::save::write(&path, &saved).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut front = FrontEnd::default();
        front.continue_game(&path);
        let loaded = front.advance(CLOSE_SECONDS + COVERED_SECONDS).unwrap();
        assert_eq!(loaded.stock.wood, 777);
        assert_eq!(loaded.elapsed, 81.);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::write(&path, b"broken save").unwrap();
        let mut front = FrontEnd::default();
        front.continue_game(&path);
        assert_eq!(front.stage, Stage::Title);
        assert!(front.pending.is_none());
        assert!(!front.error.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), b"broken save");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scene_changes_only_while_covered_and_repeated_start_does_not_restart_the_wipe() {
        let mut front = FrontEnd::default();
        let mut saved = Game::default();
        saved.stock.wood = 777;
        front.begin(saved);
        front.advance(0.3);
        front.begin(Game::default());
        assert_eq!(front.phase_time, 0.3);
        assert!(front.advance(CLOSE_SECONDS - 0.3).is_none());
        assert_eq!(front.coverage(), 1.);
        assert_eq!(front.stage, Stage::Closing);
        let game = front.advance(COVERED_SECONDS + 0.001).unwrap();
        assert_eq!(game.stock.wood, 777);
        assert_eq!(front.stage, Stage::Opening);
        assert_eq!(front.coverage(), 1.);
        assert!(front.advance(OPEN_SECONDS).is_none());
        assert_eq!(front.stage, Stage::Playing);
        assert_eq!(front.coverage(), 0.);
    }
    #[test]
    fn victory_return_keeps_game_visible_until_covered_then_reveals_the_title() {
        let mut front = FrontEnd::default();
        front.begin(Game::default());
        front.advance(CLOSE_SECONDS + COVERED_SECONDS);
        front.advance(OPEN_SECONDS);
        front.begin_return();
        front.advance(0.3);
        front.begin_return();
        front.begin(Game::default());
        assert_eq!(front.phase_time, 0.3);
        assert!(!front.cover_visible());
        assert!(front.advance(CLOSE_SECONDS - 0.3).is_none());
        assert_eq!(front.stage, Stage::Closing);
        assert_eq!(front.coverage(), 1.);
        assert!(!front.cover_visible());
        assert!(front.advance(COVERED_SECONDS + 0.001).is_none());
        assert_eq!(front.stage, Stage::Opening);
        assert!(front.cover_visible());
        assert_eq!(front.coverage(), 1.);
        front.advance(OPEN_SECONDS);
        assert_eq!(front.stage, Stage::Title);
        assert!(front.cover_visible());
        assert_eq!(front.coverage(), 0.);
        front.begin(Game::default());
        assert!(front.advance(CLOSE_SECONDS + COVERED_SECONDS).is_some());
        assert!(!front.cover_visible());
    }

    #[test]
    fn wipe_covers_landscape_portrait_and_ultrawide_windows_before_switching() {
        for size in [
            Vec2::new(1400., 875.),
            Vec2::new(1400., 2100.),
            Vec2::new(2800., 875.),
        ] {
            let (_, _, height, center) = wipe_geometry(size, 1.);
            assert!(center.y - height * 0.5 <= -size.y * 0.5);
            assert!(center.y + height * 0.5 >= size.y * 0.5);
            let (cap, position, height, _) = wipe_geometry(size, 0.);
            assert!(position.y + cap.y * 0.5 <= -size.y * 0.5 + 0.001);
            assert_eq!(height, 0.);
        }
    }
}
