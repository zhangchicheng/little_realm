//! Source-sheet metadata. River sheets reserve their first column for labels;
//! each variant has five frames per row and continues on the following row.
use bevy::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub path: &'static str,
    pub frame_size: UVec2,
    pub origin: UVec2,
    pub stride: UVec2,
    pub inset: UVec2,
    pub columns: usize,
    pub frames: usize,
    pub fps: f32,
}
impl Clip {
    pub const fn strip(path: &'static str, height: u32, frames: usize, fps: f32) -> Self {
        Self {
            path,
            frame_size: UVec2::new(256, height),
            origin: UVec2::ZERO,
            stride: UVec2::new(256, height),
            inset: UVec2::ZERO,
            columns: frames,
            frames,
            fps,
        }
    }
    pub const fn river(path: &'static str, row: u32) -> Self {
        Self {
            path,
            frame_size: UVec2::new(256, 128),
            origin: UVec2::new(1, row),
            stride: UVec2::new(256, 128),
            inset: UVec2::ZERO,
            columns: 5,
            frames: 10,
            fps: 5.,
        }
    }
    pub fn tree(pine: bool) -> Self {
        // Isolated trees within each 256x150 frame; source pixels keep their
        // original scale while individual trunks get independent placement.
        let (inset, size) = match pine {
            true => (UVec2::new(14, 34), UVec2::new(35, 61)),
            false => (UVec2::new(29, 55), UVec2::new(50, 55)),
        };
        Self {
            path: if pine {
                "Environment/Terrain/Trees/env_trees_pines_animated.png"
            } else {
                "Environment/Terrain/Trees/env_trees_oaks_animated.png"
            },
            frame_size: size,
            origin: UVec2::ZERO,
            stride: UVec2::new(256, 150),
            inset,
            columns: 4,
            frames: 4,
            fps: 4.,
        }
    }
    pub const fn wheat() -> Self {
        // An isolated stalk, including its sway and shadow in all four frames.
        // Dense fields reuse these source pixels at the same scale as all art.
        Self {
            path: "Environment/Terrain/Wheat/env_wheat_b_animated.png",
            frame_size: UVec2::new(36, 56),
            origin: UVec2::ZERO,
            stride: UVec2::new(256, 128),
            inset: UVec2::new(54, 8),
            columns: 4,
            frames: 4,
            fps: 4.,
        }
    }
    pub fn rect(self, seconds: f32) -> Rect {
        let frame = (seconds.max(0.) * self.fps).floor() as usize % self.frames;
        let cell =
            self.origin + UVec2::new((frame % self.columns) as u32, (frame / self.columns) as u32);
        let min = (cell * self.stride + self.inset).as_vec2();
        Rect::from_corners(min, min + self.frame_size.as_vec2())
    }
}

#[derive(Component, Clone, Copy)]
pub struct Flipbook {
    pub clip: Clip,
    pub offset: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn river_frames_skip_labels_and_wrap_to_second_row() {
        let clip = Clip::river("sheet", 4);
        assert_eq!(clip.rect(0.).min, Vec2::new(256., 512.));
        assert_eq!(clip.rect(0.81).min, Vec2::new(1280., 512.));
        assert_eq!(clip.rect(1.01).min, Vec2::new(256., 640.));
        assert_eq!(clip.rect(1.81).max, Vec2::new(1536., 768.));
        assert_eq!(clip.rect(2.01), clip.rect(0.));
    }
}
