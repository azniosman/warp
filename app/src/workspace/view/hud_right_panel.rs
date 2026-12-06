//! Right eDEX-style HUD column (Phase 4): network status, traffic,
//! connections and the GeoIP map. Rendered as a fixed workspace-level
//! column by `Workspace::render_panels()` when the
//! `appearance.hud.right_pane` setting is enabled.
//!
//! H2: network status + traffic are live (data from the `HudInfo`
//! singleton). The connections list arrives in H3 and the GeoIP map in H4.

use std::collections::VecDeque;

use warpui::elements::{
    ConstrainedBox, Container, CrossAxisAlignment, Element, Empty, Flex, ParentElement, Rect,
    Shrinkable,
};
use warpui::fonts::Weight;
use warpui::{AppContext, Entity, SingletonEntity, View, ViewContext};
use warpui_core::color::ColorU;

use super::hud_left_panel::{hud_text, label_value_row, pane_container, section_header};
use crate::appearance::Appearance;
use crate::system::{HudInfo, InterfaceInfo};

/// Height of the traffic history bar graphs.
const RATE_GRAPH_HEIGHT: f32 = 28.;
/// Number of history samples drawn in a graph (bar + spacing = 3px each) —
/// kept in step with the left pane's CPU history.
const HISTORY_BAR_COUNT: usize = 78;

/// Humanised byte count: `512 B`, `12.3 KB`, `1.25 GB`.
fn format_bytes(bytes: f64) -> String {
    const KB: f64 = 1_024.;
    const MB: f64 = KB * 1_024.;
    const GB: f64 = MB * 1_024.;
    const TB: f64 = GB * 1_024.;
    if bytes >= TB {
        format!("{:.2} TB", bytes / TB)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes / KB)
    } else {
        format!("{bytes:.0} B")
    }
}

/// Humanised transfer rate: `0 B/s`, `340.0 KB/s`.
fn format_rate(bytes_per_sec: f64) -> String {
    if bytes_per_sec < 1_024. {
        format!("{bytes_per_sec:.0} B/s")
    } else {
        format!("{}/s", format_bytes(bytes_per_sec))
    }
}

/// Short class label for an interface, inferred conservatively from its
/// name: tunnels are tunnels and `en0` is Wi-Fi on this class of Mac;
/// anything else is labelled by name only rather than guessed at.
fn interface_class(iface: &InterfaceInfo) -> Option<&'static str> {
    if iface.is_vpn {
        Some("VPN tunnel")
    } else if iface.name == "en0" {
        Some("Wi-Fi")
    } else {
        None
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let truncated: String = text.chars().take(max_chars - 1).collect();
        format!("{truncated}…")
    }
}

pub struct RightHudPanelView {}

pub enum RightHudPanelEvent {}

impl RightHudPanelView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        ctx.subscribe_to_model(&HudInfo::handle(ctx), |_me, _handle, _event, ctx| {
            ctx.notify();
        });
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
        let background = theme.background();
        let info = HudInfo::as_ref(app);
        let font_size = appearance.ui_font_size();
        let terminal_colors = theme.terminal_colors();

        let mut column = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::Start);

        column.add_child(section_header(appearance, "NETWORK"));
        match info.primary_interface() {
            None => {
                column.add_child(hud_text(
                    appearance,
                    "No network",
                    font_size,
                    theme.disabled_text_color(background),
                    Weight::Normal,
                ));
            }
            Some(primary) => {
                let name_with_class = match interface_class(primary) {
                    Some(class) => format!("{} · {class}", primary.name),
                    None => primary.name.clone(),
                };
                column.add_child(label_value_row(appearance, "Iface", name_with_class));
                // The primary is by construction an addressed interface,
                // so the link is up.
                column.add_child(label_value_row(appearance, "Status", "Up".to_string()));
                column.add_child(label_value_row(
                    appearance,
                    "IPv4",
                    primary
                        .ipv4
                        .map(|addr| addr.to_string())
                        .unwrap_or_else(|| "—".to_string()),
                ));
                column.add_child(label_value_row(
                    appearance,
                    "IPv6",
                    primary
                        .ipv6
                        .map(|addr| truncate(&addr.to_string(), 26))
                        .unwrap_or_else(|| "—".to_string()),
                ));
                column.add_child(label_value_row(
                    appearance,
                    "MAC",
                    primary
                        .mac_address
                        .clone()
                        .unwrap_or_else(|| "—".to_string()),
                ));
                // When a tunnel carries the traffic, the address a LAN
                // peer would use is the physical interface's — show it so
                // the pane doesn't pretend the tunnel IP is the LAN IP.
                if primary.is_vpn {
                    if let Some(physical) = info.physical_interface() {
                        if physical.name != primary.name {
                            if let Some(ipv4) = physical.ipv4 {
                                column.add_child(label_value_row(
                                    appearance,
                                    "LAN",
                                    format!("{} · {ipv4}", physical.name),
                                ));
                            }
                        }
                    }
                }
            }
        }

        column.add_child(section_header(appearance, "TRAFFIC"));
        column.add_child(label_value_row(
            appearance,
            "Down",
            format_rate(info.down_rate()),
        ));
        column.add_child(render_rate_graph(
            info.down_history(),
            ColorU::from(terminal_colors.normal.cyan),
        ));
        column.add_child(label_value_row(
            appearance,
            "Up",
            format_rate(info.up_rate()),
        ));
        column.add_child(render_rate_graph(
            info.up_history(),
            ColorU::from(terminal_colors.normal.green),
        ));
        if let Some(primary) = info.primary_interface() {
            column.add_child(hud_text(
                appearance,
                format!(
                    "In {} · Out {}",
                    format_bytes(primary.total_received as f64),
                    format_bytes(primary.total_transmitted as f64)
                ),
                font_size,
                theme.sub_text_color(background),
                Weight::Normal,
            ));
        }

        column.add_child(section_header(appearance, "INTERFACES"));
        if info.interfaces().is_empty() {
            column.add_child(hud_text(
                appearance,
                "—",
                font_size,
                theme.disabled_text_color(background),
                Weight::Normal,
            ));
        } else {
            let primary_name = info.primary_interface().map(|iface| iface.name.as_str());
            for iface in info.interfaces() {
                let is_primary = primary_name == Some(iface.name.as_str());
                let (name_color, name_weight) = if is_primary {
                    (theme.main_text_color(background), Weight::Bold)
                } else {
                    (theme.sub_text_color(background), Weight::Normal)
                };
                let name = if iface.is_vpn {
                    format!("{} (VPN)", iface.name)
                } else {
                    iface.name.clone()
                };
                column.add_child(
                    Flex::row()
                        .with_child(
                            Shrinkable::new(
                                1.,
                                hud_text(appearance, name, font_size, name_color, name_weight),
                            )
                            .finish(),
                        )
                        .with_child(hud_text(
                            appearance,
                            iface
                                .ipv4
                                .map(|addr| addr.to_string())
                                .unwrap_or_else(|| "—".to_string()),
                            font_size,
                            theme.sub_text_color(background),
                            Weight::Normal,
                        ))
                        .finish(),
                );
            }
        }

        pane_container(appearance, column.finish())
    }
}

/// Bar graph of a rate history: each sample is one thin bar, heights scaled
/// to the largest sample in the shown window (rates have no natural 100%
/// ceiling, unlike the CPU graph in the left pane).
fn render_rate_graph(history: &VecDeque<f32>, color: ColorU) -> Box<dyn Element> {
    let max = history.iter().copied().fold(1.0f32, f32::max);
    let skip = history.len().saturating_sub(HISTORY_BAR_COUNT);
    let mut row = Flex::row()
        .with_cross_axis_alignment(CrossAxisAlignment::End)
        .with_spacing(1.);
    for value in history.iter().skip(skip) {
        let height = 2. + (value.max(0.) / max) * (RATE_GRAPH_HEIGHT - 2.);
        row.add_child(
            ConstrainedBox::new(Rect::new().with_background_color(color).finish())
                .with_width(2.)
                .with_height(height)
                .finish(),
        );
    }
    if history.is_empty() {
        row.add_child(Empty::new().finish());
    }
    Container::new(row.finish())
        .with_margin_top(4.)
        .with_margin_bottom(6.)
        .finish()
}
