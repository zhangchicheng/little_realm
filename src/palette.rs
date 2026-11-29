//! Monochrome scenery and UI, with four custom character colors.
//! Runtime grading preserves alpha coverage, atlas coordinates and animation frames.
use crate::view::Art;
use bevy::{prelude::*, render::render_resource::TextureFormat};
use std::collections::HashSet;

pub const SOURCE: &str = "japanese-woodblock-32x.png";
type Rgb = [u8; 3];
const SWATCH_SIZE: u32 = 32;
// Twelve 32px swatches from the supplied palette, in their original order.
const SWATCHES: [Rgb; 12] = [
    [43, 40, 33],
    [98, 76, 60],
    [217, 172, 139],
    [227, 207, 180],
    [36, 61, 92],
    [93, 114, 117],
    [92, 139, 147],
    [177, 165, 141],
    [176, 58, 72],
    [212, 128, 77],
    [224, 200, 114],
    [62, 105, 88],
];
const ROLE_GRAY: u8 = 160;
// User-selected body colors; Woodblock still supplies the ink and highlight tones.
const ENEMY_RGB: Rgb = [0x9e, 0x32, 0x27];
const CIVILIAN_RGB: Rgb = [0xd8, 0x79, 0x45];
const KNIGHT_RGB: Rgb = [0x38, 0x69, 0x56];
const ARCHER_RGB: Rgb = [0x47, 0x8f, 0xca];
const fn color(rgb: Rgb) -> Color {
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
}
pub const INK: Color = color([73; 3]);
pub const MUTED: Color = color([160; 3]);
pub const PAPER: Color = color([227; 3]);
pub const ACCENT: Color = color([110; 3]);
pub const KNIGHT_COLOR: Color = color(KNIGHT_RGB);
pub const ENEMY_COLOR: Color = color(ENEMY_RGB);
pub const ARCHER_COLOR: Color = color(ARCHER_RGB);
pub const CIVILIAN_COLOR: Color = color(CIVILIAN_RGB);
pub const HIT: Color = color(SWATCHES[2]);
// Darken elite enemies without shifting their red palette towards orange.
pub const ELITE: Color = Color::srgb(0.85, 0.85, 0.85);
pub const BUILD_VALID: Color = Color::WHITE;
pub const BUILD_INVALID: Color = INK;

fn blend(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * amount).round() as u8)
}

#[derive(Clone, Copy)]
enum Style {
    Monochrome,
    Role,
    Knight,
    Archer,
    Enemy,
    Worker,
}
impl Style {
    fn for_path(path: &str) -> Self {
        if path.starts_with("UI/roles/") {
            Self::Role
        } else if path.starts_with("Characters/Enemy/") {
            Self::Enemy
        } else if path.starts_with("Characters/Knight/") {
            Self::Knight
        } else if path.starts_with("Characters/Archer/") {
            Self::Archer
        } else if path.starts_with("Characters/Builder/") {
            Self::Worker
        } else {
            Self::Monochrome
        }
    }

    // Preserve the original ink / shadow / fill levels, with continuous ramps
    // between them so existing antialiasing does not turn into hard bands.
    fn ramp(self) -> [Rgb; 6] {
        let p = SWATCHES;
        let (ink, mid, shadow, fill, highlight) = match self {
            Self::Monochrome | Self::Role => {
                return [0, 73, 134, 185, 227, 255].map(|gray| [gray; 3]);
            }
            Self::Knight => (
                blend(p[0], KNIGHT_RGB, 0.25),
                blend(p[0], KNIGHT_RGB, 0.55),
                blend(p[0], KNIGHT_RGB, 0.8),
                KNIGHT_RGB,
                blend(KNIGHT_RGB, p[3], 0.3),
            ),
            Self::Archer => (
                blend(p[0], ARCHER_RGB, 0.25),
                blend(p[0], ARCHER_RGB, 0.55),
                blend(p[0], ARCHER_RGB, 0.8),
                ARCHER_RGB,
                blend(ARCHER_RGB, p[3], 0.3),
            ),
            // Enemy clothing now uses the same 227-gray base as the other
            // characters. Keep dark ink neutral and map its fill to the red.
            Self::Enemy => (
                [73; 3],
                blend([73; 3], ENEMY_RGB, 0.4),
                blend([73; 3], ENEMY_RGB, 0.73),
                ENEMY_RGB,
                [255; 3],
            ),
            Self::Worker => (
                p[0],
                blend(p[1], CIVILIAN_RGB, 0.4),
                blend(p[1], CIVILIAN_RGB, 0.65),
                CIVILIAN_RGB,
                p[3],
            ),
        };
        [ink, ink, mid, shadow, fill, highlight]
    }
}

fn sample(ramp: &[Rgb; 6], value: u8) -> Rgb {
    const LEVELS: [u8; 6] = [0, 73, 134, 185, 227, 255];
    let segment = LEVELS[1..]
        .iter()
        .position(|&level| value <= level)
        .unwrap();
    let t = (value - LEVELS[segment]) as f32 / (LEVELS[segment + 1] - LEVELS[segment]) as f32;
    blend(ramp[segment], ramp[segment + 1], t)
}

fn luminance(pixel: &[u8]) -> u8 {
    ((u32::from(pixel[0]) * 2126 + u32::from(pixel[1]) * 7152 + u32::from(pixel[2]) * 722 + 5000)
        / 10000) as u8
}

fn role_fill_gray(data: &[u8]) -> u8 {
    let mut counts = [0_u32; 256];
    for pixel in data.chunks_exact(4).filter(|pixel| pixel[3] > 128) {
        let gray = luminance(pixel);
        // Exclude the black frame and white pictogram when locating the fill.
        if (32..240).contains(&gray) {
            counts[gray as usize] += 1;
        }
    }
    (32..240).max_by_key(|&gray| counts[gray]).unwrap() as u8
}

fn paint(data: &mut [u8], style: Style) {
    let ramp = style.ramp();
    let lut: [Rgb; 256] = std::array::from_fn(|i| sample(&ramp, i as u8));
    let role_base = matches!(style, Style::Role).then(|| role_fill_gray(data));
    for pixel in data.chunks_exact_mut(4) {
        if pixel[3] == 0 {
            continue;
        }
        let value = ((pixel[0] as u16 + pixel[1] as u16 + pixel[2] as u16) / 3) as usize;
        let rgb = if let Some(base) = role_base {
            // Match all three role fields while preserving black, white and
            // smooth antialiased edges, irrespective of their source colors.
            let gray = luminance(pixel);
            let mapped = if gray <= base {
                gray as f32 * ROLE_GRAY as f32 / base as f32
            } else {
                ROLE_GRAY as f32
                    + (gray - base) as f32 * (255 - ROLE_GRAY) as f32 / (255 - base) as f32
            };
            [mapped.round() as u8; 3]
        } else if matches!(style, Style::Monochrome) {
            // Preserve existing grayscale exactly, including paper grain. Only
            // desaturate precolored UI states.
            let gray = luminance(pixel);
            [gray; 3]
        } else {
            lut[value]
        };
        pixel[..3].copy_from_slice(&rgb);
    }
}

#[derive(Resource, Default)]
pub struct PaletteState {
    applied: HashSet<AssetId<Image>>,
    pub ready: bool,
}

pub fn apply(art: Res<Art>, mut images: ResMut<Assets<Image>>, mut state: ResMut<PaletteState>) {
    if state.ready {
        return;
    }
    let Some(source) = images.get(&art.image(SOURCE)) else {
        return;
    };
    // Verify the palette stays distinct from the art being graded.
    assert_eq!(
        source.size(),
        UVec2::new(SWATCHES.len() as u32 * SWATCH_SIZE, SWATCH_SIZE)
    );
    for (i, swatch) in SWATCHES.iter().enumerate() {
        let pixel = source
            .get_color_at(i as u32 * SWATCH_SIZE + SWATCH_SIZE / 2, SWATCH_SIZE / 2)
            .unwrap()
            .to_srgba()
            .to_u8_array();
        assert_eq!(
            &pixel[..3],
            swatch,
            "The Japanese Woodblock palette changed"
        );
    }
    for (path, handle) in &art.images {
        if path == SOURCE || path.ends_with("#cover") || state.applied.contains(&handle.id()) {
            continue;
        }
        // The cover uses untouched civilian art. Copy before grading the
        // shared gameplay sheet so neither animation can inherit its tint.
        if let Some(cover) = art.images.get(&format!("{path}#cover")) {
            let Some(original) = images
                .get(handle)
                .filter(|image| image.data.is_some())
                .cloned()
            else {
                continue;
            };
            images.insert(cover.id(), original).unwrap();
            state.applied.insert(cover.id());
        }
        let Some(mut image) = images.get_mut(handle) else {
            continue;
        };
        assert_eq!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb,
            "{path}"
        );
        if path == crate::menu::TRANSITION {
            crate::menu::prepare_transition(&mut image);
        }
        if let Some(data) = &mut image.data {
            paint(data, Style::for_path(path));
            state.applied.insert(handle.id());
        }
    }
    state.ready = state.applied.len() + 1 == art.images.len();
    if state.ready {
        info!(
            "Monochrome scenery and colored characters prepared across {} textures",
            state.applied.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_enemy_sheets_are_grayscale_and_recolor_from_the_shared_fill_level() {
        use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
        let directory =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Characters/Enemy");
        let mut checked = 0;
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                continue;
            }
            let original = Image::from_buffer(
                &std::fs::read(&path).unwrap(),
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::nearest(),
                default(),
            )
            .unwrap()
            .data
            .unwrap();
            let mut colored = original.clone();
            paint(&mut colored, Style::Enemy);
            let mut body_pixels = 0;
            for (before, after) in original.chunks_exact(4).zip(colored.chunks_exact(4)) {
                assert_eq!(before[3], after[3], "Alpha changed in {path:?}");
                assert_eq!(before[0], before[1], "Source must be gray: {path:?}");
                assert_eq!(before[1], before[2], "Source must be gray: {path:?}");
                if before[3] == 0 || before[0] == 73 {
                    assert_eq!(
                        before, after,
                        "Transparent pixel or ink changed in {path:?}"
                    );
                }
                if before[..3] == [227; 3] && before[3] > 0 {
                    assert_eq!(
                        &after[..3],
                        &[158, 50, 39],
                        "Wrong clothing color in {path:?}"
                    );
                    body_pixels += 1;
                }
            }
            assert!(
                body_pixels > 0,
                "Expected neutral clothing fill in {path:?}"
            );
            checked += 1;
        }
        assert!(
            checked >= 6,
            "Check idle, movement and attack sheets in both directions"
        );
    }

    #[test]
    fn grading_preserves_every_alpha_level_and_transparent_pixel() {
        let original: Vec<u8> = (0..=255).flat_map(|alpha| [227, 227, 227, alpha]).collect();
        for (style, expected) in [
            (Style::Knight, [56, 105, 86]),
            (Style::Archer, [71, 143, 202]),
            (Style::Worker, [216, 121, 69]),
            (Style::Enemy, [158, 50, 39]),
            (Style::Monochrome, [227; 3]),
            (Style::Role, [160; 3]),
        ] {
            let mut colored = original.clone();
            paint(&mut colored, style);
            assert_eq!(colored.len(), original.len());
            assert_eq!(&colored[..4], &original[..4]);
            for (before, after) in original.chunks_exact(4).zip(colored.chunks_exact(4)) {
                assert_eq!(before[3], after[3]);
                if after[3] > 0 {
                    assert_eq!(&after[..3], &expected);
                }
            }
        }
    }

    #[test]
    fn preparation_waits_for_sources_and_preserves_monochrome_art_without_regrading() {
        use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
        fn load(path: &str) -> Image {
            Image::from_buffer(
                &std::fs::read(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("assets")
                        .join(path),
                )
                .unwrap(),
                ImageType::Extension("png"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::nearest(),
                default(),
            )
            .unwrap()
        }
        let mut images = Assets::<Image>::default();
        let path = crate::animation::Clip::tree(true).path;
        let source = images.reserve_handle();
        let role_paths = [
            "UI/roles/unit role MELEE.png",
            "UI/roles/unit role RANGED.png",
            "UI/roles/unit role CIVIL.png",
        ];
        let actor_path = crate::menu::COVER_CHARACTER_SOURCES[0];
        let actor = images.add(load(actor_path));
        let cover_actor = images.reserve_handle();
        let mut art = Art {
            font: default(),
            fallback_font: default(),
            images: [
                (SOURCE.to_owned(), images.add(load(SOURCE))),
                (path.to_owned(), source.clone()),
                (actor_path.to_owned(), actor.clone()),
                (format!("{actor_path}#cover"), cover_actor.clone()),
            ]
            .into(),
        };
        for role_path in role_paths {
            art.images
                .insert(role_path.to_owned(), images.add(load(role_path)));
        }
        let mut app = App::new();
        app.insert_resource(images)
            .insert_resource(art)
            .init_resource::<PaletteState>()
            .add_systems(Update, apply);
        app.update();
        assert!(!app.world().resource::<PaletteState>().ready);
        let original = load(path);
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(source.id(), original.clone())
            .unwrap();
        app.update();
        assert!(app.world().resource::<PaletteState>().ready);
        for _ in 0..2 {
            let art = app.world().resource::<Art>();
            let images = app.world().resource::<Assets<Image>>();
            // Source tree pixels must survive byte-for-byte; there are no
            // colored tree variants or accumulated runtime tinting.
            assert_eq!(images.get(&source).unwrap().data, original.data);
            let cover = images.get(&cover_actor).unwrap();
            let original_actor = load(actor_path);
            assert_eq!(cover.data, original_actor.data);
            assert_eq!(cover.size(), original_actor.size());
            assert_eq!(cover.sampler, original_actor.sampler);
            assert_ne!(cover.data, images.get(&actor).unwrap().data);
            for key in [path, actor_path].into_iter().chain(role_paths) {
                let image = images.get(&art.image(key)).unwrap();
                let source_image = load(key);
                assert_eq!(image.size(), source_image.size());
                assert_eq!(image.sampler, source_image.sampler);
                let mut expected = source_image.data.clone().unwrap();
                paint(&mut expected, Style::for_path(key));
                assert_eq!(image.data.as_ref().unwrap(), &expected);
                if role_paths.contains(&key) {
                    assert!(
                        expected
                            .chunks_exact(4)
                            .filter(|pixel| **pixel == [160, 160, 160, 255])
                            .count()
                            > 10_000,
                        "The dominant field of every role icon must share the same gray: {key}"
                    );
                }
                for (before, after) in source_image
                    .data
                    .unwrap()
                    .chunks_exact(4)
                    .zip(expected.chunks_exact(4))
                {
                    assert_eq!(before[3], after[3]);
                    if role_paths.contains(&key)
                        && (before[..3] == [0; 3] || before[..3] == [255; 3])
                    {
                        assert_eq!(before, after, "Keep the original ink and white pictogram");
                    }
                    if key != actor_path && after[3] > 0 {
                        assert_eq!(after[0], after[1]);
                        assert_eq!(after[1], after[2]);
                    }
                }
            }
            app.update();
        }
    }
    #[test]
    fn animation_sheets_and_static_previews_share_the_same_colors() {
        for (still, sheet) in [
            (
                "Environment/Buildings/House Small/env_buildings_house_small.png",
                "Environment/Buildings/House Small/env_buildings_house_small_animated.png",
            ),
            (
                "Characters/Knight/chr_knight_idle.png",
                "Characters/Knight/chr_knight_attack.png",
            ),
            (
                "Environment/Terrain/Trees/env_trees_pines.png",
                "Environment/Terrain/Trees/env_trees_pines_animated.png",
            ),
        ] {
            assert_eq!(Style::for_path(still).ramp(), Style::for_path(sheet).ramp());
        }
        assert_ne!(Style::Knight.ramp(), Style::Enemy.ramp());
    }
}
