use serde::{Deserialize, Serialize};
use settings::macros::define_settings_group;
use settings::{SupportedPlatforms, SyncToCloud};

/// Rasterization mode for the CRT post-processing pass (gapoterm
/// `rasterization`). The numeric values match the shader's mode uniform;
/// modes 0 and 4 are both passthroughs in the shader.
#[derive(
    Copy,
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
    settings_value::SettingsValue,
)]
#[schemars(
    description = "Rasterization mode for the CRT effect.",
    rename_all = "snake_case"
)]
pub enum CrtRasterizationMode {
    None,
    #[default]
    Scanline,
    Pixel,
    Subpixel,
    Modern,
}

impl CrtRasterizationMode {
    /// All modes, in dropdown order.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Scanline,
        Self::Pixel,
        Self::Subpixel,
        Self::Modern,
    ];

    /// The mode value passed to the CRT shader's rasterization uniform.
    pub fn as_u32(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Scanline => 1,
            Self::Pixel => 2,
            Self::Subpixel => 3,
            Self::Modern => 4,
        }
    }

    pub fn as_dropdown_label(&self) -> &str {
        match self {
            Self::None => "None",
            Self::Scanline => "Scanline",
            Self::Pixel => "Pixel",
            Self::Subpixel => "Subpixel",
            Self::Modern => "Modern",
        }
    }
}

define_settings_group!(CRTSettings, settings: [
   crt_effects_enabled: CrtEffectsEnabled {
       type: bool,
       default: false,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.enabled",
       description: "Whether the CRT post-processing effect is applied to the window.",
   },
   crt_bloom: CrtBloom {
       type: f32,
       default: 0.6,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.bloom",
       description: "Bloom strength of the CRT effect (0.0 to 1.0).",
   },
   crt_brightness: CrtBrightness {
       type: f32,
       default: 0.5,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.brightness",
       description: "Brightness of the CRT effect (0.0 to 1.0).",
   },
   crt_rgb_shift: CrtRgbShift {
       type: f32,
       default: 0.0,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.rgb_shift",
       description: "Horizontal RGB channel shift of the CRT effect (0.0 to 1.0).",
   },
   crt_screen_curvature: CrtScreenCurvature {
       type: f32,
       default: 0.0,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.screen_curvature",
       description: "Screen curvature of the CRT effect (0.0 to 1.0).",
   },
   crt_rasterization_mode: CrtRasterization {
       type: CrtRasterizationMode,
       default: CrtRasterizationMode::Scanline,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.rasterization_mode",
       description: "Rasterization mode of the CRT effect.",
   },
   crt_flickering: CrtFlickering {
       type: f32,
       default: 0.1,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.flickering",
       description: "Brightness flicker strength of the CRT effect (0.0 to 1.0). Animated; drives continuous redraws while above 0.",
   },
   crt_static_noise: CrtStaticNoise {
       type: f32,
       default: 0.1,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.static_noise",
       description: "Static noise strength of the CRT effect (0.0 to 1.0). Animated; drives continuous redraws while above 0.",
   },
   crt_glowing_line: CrtGlowingLine {
       type: f32,
       default: 0.2,
       supported_platforms: SupportedPlatforms::MAC,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.crt.glowing_line",
       description: "Glowing line strength of the CRT effect (0.0 to 1.0). Animated; drives continuous redraws while above 0.",
   },
]);
