use settings::macros::define_settings_group;
use settings::{SupportedPlatforms, SyncToCloud};

define_settings_group!(HudSettings, settings: [
   hud_left_pane_enabled: HudLeftPaneEnabled {
       type: bool,
       default: false,
       supported_platforms: SupportedPlatforms::DESKTOP,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.hud.left_pane",
       description: "Whether the eDEX-style HUD system panel is shown on the left side of the workspace.",
   },
   hud_right_pane_enabled: HudRightPaneEnabled {
       type: bool,
       default: false,
       supported_platforms: SupportedPlatforms::DESKTOP,
       sync_to_cloud: SyncToCloud::Never,
       surface: settings::SettingSurfaces::GUI,
       private: false,
       toml_path: "appearance.hud.right_pane",
       description: "Whether the eDEX-style HUD network panel is shown on the right side of the workspace.",
   },
]);

impl HudSettings {
    /// Whether at least one HUD pane is enabled. The HUD stats model only
    /// polls while this is true.
    pub fn any_pane_enabled(&self) -> bool {
        *self.hud_left_pane_enabled || *self.hud_right_pane_enabled
    }
}
