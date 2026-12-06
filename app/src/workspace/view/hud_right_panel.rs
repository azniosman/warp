//! Right eDEX-style HUD column (Phase 4): network status, traffic, connections
//! and the GeoIP map. Rendered as a fixed workspace-level column by
//! `Workspace::render_panels()` when the `appearance.hud.right_pane` setting
//! is enabled.
//!
//! H0: shell only — the network modules arrive in H2+.

use warpui::elements::{CrossAxisAlignment, Element, Flex, ParentElement};
use warpui::fonts::Weight;
use warpui::{AppContext, Entity, SingletonEntity, View, ViewContext};

use super::hud_left_panel::{hud_text, pane_container, section_header};
use crate::appearance::Appearance;

pub struct RightHudPanelView {}

pub enum RightHudPanelEvent {}

impl RightHudPanelView {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        Self {}
    }
}

impl Entity for RightHudPanelView {
    type Event = RightHudPanelEvent;
}

impl View for RightHudPanelView {
    fn ui_name() -> &'static str {
        "RightHudPanelView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();

        let mut column = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::Start);
        column.add_child(section_header(appearance, "NETWORK"));
        column.add_child(hud_text(
            appearance,
            "Coming in H2",
            appearance.ui_font_size(),
            theme.disabled_text_color(theme.background()),
            Weight::Normal,
        ));

        pane_container(appearance, column.finish())
    }
}
