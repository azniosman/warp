mod gpu_info;
pub mod texture_cache;
pub use gpu_info::{GPUBackend, GPUDeviceInfo, GPUDeviceType, OnGPUDeviceSelected};
use serde::{Deserialize, Serialize};

use crate::platform::GraphicsBackend;

/// Circumstances under which glyphs should be rasterized with thin strokes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema_gen", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema_gen",
    schemars(
        description = "When to render text with thinner strokes for a lighter appearance.",
        rename_all = "snake_case"
    )
)]
#[cfg_attr(feature = "settings_value", derive(settings_value::SettingsValue))]
pub enum ThinStrokes {
    /// Never render glyphs using thin strokes.
    Never,
    /// Render glyphs using thin strokes when rendering on a low-DPI display.
    OnLowDpiDisplays,
    /// Render glyphs using thin strokes when rendering on a high-DPI display.
    #[default]
    OnHighDpiDisplays,
    /// Always render glyphs using thin strokes.
    Always,
}

impl ThinStrokes {
    /// The minimum scale factor for which we'll consider a display to be high-DPI.
    const HIGH_DPI_SCALE_FACTOR: f32 = 1.5;

    pub fn enabled_for_scale_factor(&self, scale_factor: f32) -> bool {
        match self {
            Self::Never => false,
            Self::OnLowDpiDisplays => scale_factor < Self::HIGH_DPI_SCALE_FACTOR,
            Self::OnHighDpiDisplays => scale_factor >= Self::HIGH_DPI_SCALE_FACTOR,
            Self::Always => true,
        }
    }
}

/// Options for configuring rendering of glyphs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphConfig {
    /// Whether to render glyphs using thin strokes.
    pub use_thin_strokes: ThinStrokes,
}

/// Options for configuring the CRT post-processing pass (Gapoterm port).
///
/// The effect parameters hold raw profile values (0.0–1.0 sliders, as in
/// gapoterm's `ApplicationSettings`); the renderer derives the effective
/// shader uniforms from them and the window size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrtEffectsConfig {
    /// Whether the scene is rendered through the CRT post-processing pass.
    pub enabled: bool,
    /// Screen curvature amount (gapoterm `screenCurvature`).
    pub screen_curvature: f32,
    /// Frame size used by the curvature padding (gapoterm `_frameSize`).
    pub frame_size: f32,
    /// Bloom strength (gapoterm `bloom`).
    pub bloom: f32,
    /// Horizontal RGB shift amount (gapoterm `rgbShift`).
    pub rgb_shift: f32,
    /// Brightness amount (gapoterm `brightness`).
    pub brightness: f32,
    /// Rasterization mode (gapoterm `rasterization`): 0 = none,
    /// 1 = scanline, 2 = pixel, 3 = subpixel, 4 = modern (gapoterm
    /// treats 4 like 0 in the shader).
    ///
    /// Defaults to 1 (scanline), which diverges from gapoterm's
    /// "Default Amber" profile — it ships rasterization 0 (off) —
    /// because Muhammad explicitly asked to see scanlines.
    pub rasterization_mode: u32,
    /// Terminal cell (line) height in points, used to derive the
    /// shader's virtual resolution (the raster mask cycles once per
    /// cell, as in gapoterm, where virtualResolution is the terminal
    /// grid size).
    ///
    /// Approximation of Warp's default line height, standing in for
    /// true terminal-grid plumbing, which is deferred to M6.
    pub cell_height_px: f32,
    /// Brightness flicker amount (gapoterm `flickering`). Animated:
    /// needs the redraw driver (see `CRT_ANIMATED_FRAME_INTERVAL`).
    pub flickering: f32,
    /// Static (animated) noise amount (gapoterm `staticNoise`).
    pub static_noise: f32,
    /// Glowing line amount (gapoterm `glowingLine`): a bright band
    /// that periodically sweeps down the screen.
    pub glowing_line: f32,
}

impl CrtEffectsConfig {
    /// Whether any animated (time-based) effect is active. While this
    /// is true, the presenter keeps requesting redraws at
    /// `CRT_ANIMATED_FRAME_INTERVAL` so the effects can move; Warp
    /// otherwise renders only on invalidation.
    pub fn has_animated_effects(&self) -> bool {
        self.enabled && (self.flickering > 0. || self.static_noise > 0. || self.glowing_line > 0.)
    }
}

/// Cadence of the redraw driver for animated CRT effects: 20 Hz.
///
/// Mirrors gapoterm's stepped clock — its `TimeManager` advances the
/// shader `time` only every `effectsFrameSkip` (default 3) vsync
/// frames, i.e. at 60 Hz / 3 = 20 Hz — and the renderer quantizes the
/// `time` uniform to the same 1/20 s steps, so redrawing faster than
/// this would only reproduce identical frames.
pub const CRT_ANIMATED_FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_millis(50);

impl Default for CrtEffectsConfig {
    fn default() -> Self {
        // M1: parameters are hardcoded to gapoterm's "Default Amber" profile.
        // Loading the active theme's profile is M6; a settings UI is Phase 3.
        Self {
            enabled: false,
            screen_curvature: 0.0,
            frame_size: 0.1,
            bloom: 0.6,
            rgb_shift: 0.0,
            brightness: 0.5,
            rasterization_mode: 1,
            cell_height_px: 17.0,
            // Default Amber's animated effects (M3 part 2).
            flickering: 0.1,
            static_noise: 0.1,
            glowing_line: 0.2,
        }
    }
}

/// Power preference for GPU for rendering.
///
/// Relevant for machines with multiple GPUs (typically a discrete high-performance GPU and an
/// integrated low-power-usage GPU).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GPUPowerPreference {
    LowPower,
    #[default]
    HighPerformance,
}

/// Options for configuring rendering at the application level. These options
/// will apply for the entirety of a frame, but may change between frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Config {
    /// Configuration options relating to glyph rendering.
    pub glyphs: GlyphConfig,

    /// Power preference for GPU used for rendering; this is applicable on dual GPU machines where
    /// there's a choice between a discrete high-performance GPU and a more power-efficient
    /// integrated GPU.
    pub gpu_power_preference: GPUPowerPreference,

    pub backend_preference: Option<GraphicsBackend>,

    /// Configuration options relating to the CRT post-processing pass.
    pub crt_effects: CrtEffectsConfig,
}

#[derive(Clone, Debug, Default)]
pub struct CornerRadius {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_left: f32,
    pub bottom_right: f32,
}

impl CornerRadius {
    pub fn from_ui_corner_radius(
        corner_radius: crate::scene::CornerRadius,
        scale_factor: f32,
        min_dimension: f32,
    ) -> Self {
        let top_left = match corner_radius.get_top_left() {
            crate::scene::Radius::Pixels(px) => px * scale_factor,
            crate::scene::Radius::Percentage(percent) => percent / 100. * min_dimension,
        };
        let top_right = match corner_radius.get_top_right() {
            crate::scene::Radius::Pixels(px) => px * scale_factor,
            crate::scene::Radius::Percentage(percent) => percent / 100. * min_dimension,
        };
        let bottom_left = match corner_radius.get_bottom_left() {
            crate::scene::Radius::Pixels(px) => px * scale_factor,
            crate::scene::Radius::Percentage(percent) => percent / 100. * min_dimension,
        };
        let bottom_right = match corner_radius.get_bottom_right() {
            crate::scene::Radius::Pixels(px) => px * scale_factor,
            crate::scene::Radius::Percentage(percent) => percent / 100. * min_dimension,
        };
        Self {
            top_left,
            top_right,
            bottom_left,
            bottom_right,
        }
    }
}
