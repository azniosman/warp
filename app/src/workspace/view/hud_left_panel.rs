//! Left eDEX-style HUD column (Phase 4): clock, system info, CPU, memory and
//! top processes. Rendered as a fixed workspace-level column by
//! `Workspace::render_panels()` when the `appearance.hud.left_pane` setting
//! is enabled. Data comes from the `HudInfo` singleton model; this view only
//! renders its snapshot and re-renders on its `Refreshed` events.

use std::borrow::Cow;

use warp_core::ui::theme::color::internal_colors;
use warp_core::ui::theme::Fill;
use warpui::elements::{
    ConstrainedBox, Container, CrossAxisAlignment, Element, Empty, Flex, FormattedTextElement,
    MainAxisSize, ParentElement, Rect, Shrinkable,
};
use warpui::fonts::Weight;
use warpui::{AppContext, Entity, SingletonEntity, View, ViewContext};

use crate::appearance::Appearance;
use crate::system::HudInfo;

/// Fixed width of each HUD column, in logical pixels.
pub(crate) const HUD_PANE_WIDTH: f32 = 260.;
/// Horizontal padding inside a HUD column.
pub(crate) const HUD_PANE_PADDING: f32 = 12.;
/// Width available for content inside a HUD column.
pub(crate) const HUD_CONTENT_WIDTH: f32 = HUD_PANE_WIDTH - 2. * HUD_PANE_PADDING;
/// Minimum terminal width (logical px) that must remain for the HUD columns
/// to be shown; below this, `render_panels()` hides them even when enabled.
pub(crate) const HUD_MIN_TERMINAL_WIDTH: f32 = 640.;

/// Height of the CPU history bar graph.
const HISTORY_GRAPH_HEIGHT: f32 = 36.;
/// Number of history samples drawn in the graph (bar + spacing = 3px each).
const HISTORY_BAR_COUNT: usize = 78;
/// Maximum per-core rows drawn (Muhammad's M4 has 10 cores).
const MAX_CORES_DISPLAYED: usize = 16;
/// Width of the per-core meter.
const CORE_METER_WIDTH: f32 = 118.;

pub(crate) fn hud_text(
    appearance: &Appearance,
    text: impl Into<Cow<'static, str>>,
    font_size: f32,
    color: Fill,
    weight: Weight,
) -> Box<dyn Element> {
    FormattedTextElement::from_str(text, appearance.ui_font_family(), font_size)
        .with_color(color.into_solid())
        .with_weight(weight)
        .finish()
}

/// Small-caps style module header: an accent-coloured label over a divider,
/// matching Warp's panel chrome.
pub(crate) fn section_header(appearance: &Appearance, title: &str) -> Box<dyn Element> {
    let theme = appearance.theme();
    let label = hud_text(
        appearance,
        title.to_string(),
        appearance.ui_font_size() - 2.,
        theme.accent(),
        Weight::Bold,
    );
    let divider = ConstrainedBox::new(
        Rect::new()
            .with_background_color(internal_colors::neutral_6(theme))
            .finish(),
    )
    .with_height(1.)
    .finish();
    Container::new(
        Flex::column()
            .with_child(label)
            .with_child(Container::new(divider).with_margin_top(4.).finish())
            .finish(),
    )
    .with_margin_top(14.)
    .with_margin_bottom(6.)
    .finish()
}

/// Wraps a HUD column's content: fixed width, theme surface background and
/// standard padding.
pub(crate) fn pane_container(
    appearance: &Appearance,
    content: Box<dyn Element>,
) -> Box<dyn Element> {
    let column = Flex::column()
        .with_main_axis_size(MainAxisSize::Max)
        .with_cross_axis_alignment(CrossAxisAlignment::Start)
        .with_child(content)
        .finish();
    ConstrainedBox::new(
        Container::new(column)
            .with_background(appearance.theme().surface_1())
            .with_padding_left(HUD_PANE_PADDING)
            .with_padding_right(HUD_PANE_PADDING)
            .with_padding_top(HUD_PANE_PADDING)
            .with_padding_bottom(HUD_PANE_PADDING)
            .finish(),
    )
    .with_width(HUD_PANE_WIDTH)
    .finish()
}

/// A horizontal meter: an accent-filled portion and a neutral track, of the
/// given total width and height.
pub(crate) fn meter(
    appearance: &Appearance,
    fraction: f32,
    width: f32,
    height: f32,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let filled = (fraction.clamp(0., 1.) * width).round();
    Flex::row()
        .with_child(
            ConstrainedBox::new(
                Rect::new()
                    .with_background_color(theme.accent().into_solid())
                    .finish(),
            )
            .with_width(filled)
            .with_height(height)
            .finish(),
        )
        .with_child(
            ConstrainedBox::new(
                Rect::new()
                    .with_background_color(internal_colors::neutral_6(theme))
                    .finish(),
            )
            .with_width(width - filled)
            .with_height(height)
            .finish(),
        )
        .finish()
}

pub(crate) fn label_value_row(
    appearance: &Appearance,
    label: &str,
    value: String,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let background = theme.background();
    Flex::row()
        .with_child(
            ConstrainedBox::new(hud_text(
                appearance,
                label.to_string(),
                appearance.ui_font_size(),
                theme.sub_text_color(background),
                Weight::Normal,
            ))
            .with_width(64.)
            .finish(),
        )
        .with_child(hud_text(
            appearance,
            value,
            appearance.ui_font_size(),
            theme.main_text_color(background),
            Weight::Normal,
        ))
        .finish()
}

fn format_uptime(total_secs: u64) -> String {
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let minutes = (total_secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

fn format_gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1_073_741_824.)
}

fn truncate_name(name: &str, max_chars: usize) -> String {
    if name.chars().count() <= max_chars {
        name.to_string()
    } else {
        let truncated: String = name.chars().take(max_chars - 1).collect();
        format!("{truncated}…")
    }
}

pub struct LeftHudPanelView {}

pub enum LeftHudPanelEvent {}

impl LeftHudPanelView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        ctx.subscribe_to_model(&HudInfo::handle(ctx), |_me, _handle, _event, ctx| {
            ctx.notify();
        });
        Self {}
    }
}

impl Entity for LeftHudPanelView {
    type Event = LeftHudPanelEvent;
}

impl View for LeftHudPanelView {
    fn ui_name() -> &'static str {
        "LeftHudPanelView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let background = theme.background();
        let info = HudInfo::as_ref(app);
        let font_size = appearance.ui_font_size();

        let mut column = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::Start);

        let now = chrono::Local::now();
        column.add_child(hud_text(
            appearance,
            now.format("%H:%M:%S").to_string(),
            font_size + 14.,
            theme.main_text_color(background),
            Weight::Bold,
        ));
        column.add_child(hud_text(
            appearance,
            now.format("%a %d %b %Y").to_string(),
            font_size,
            theme.sub_text_color(background),
            Weight::Normal,
        ));

        column.add_child(section_header(appearance, "SYSTEM"));
        column.add_child(label_value_row(
            appearance,
            "Host",
            info.hostname().to_string(),
        ));
        column.add_child(label_value_row(
            appearance,
            "OS",
            info.os_version().unwrap_or("—").to_string(),
        ));
        column.add_child(label_value_row(
            appearance,
            "Kernel",
            info.kernel_version().unwrap_or("—").to_string(),
        ));
        column.add_child(label_value_row(
            appearance,
            "Uptime",
            format_uptime(info.uptime_secs()),
        ));

        column.add_child(section_header(appearance, "CPU"));
        column.add_child(label_value_row(
            appearance,
            "Total",
            format!("{:.1}%", info.global_cpu_usage()),
        ));
        column.add_child(self.render_cpu_history(appearance, info));
        for (index, usage) in info
            .per_core_usage()
            .iter()
            .take(MAX_CORES_DISPLAYED)
            .enumerate()
        {
            column.add_child(self.render_core_row(appearance, index, *usage));
        }

        column.add_child(section_header(appearance, "MEMORY"));
        let mem_fraction = if info.mem_total_bytes() > 0 {
            info.mem_used_bytes() as f32 / info.mem_total_bytes() as f32
        } else {
            0.
        };
        column.add_child(hud_text(
            appearance,
            "RAM",
            font_size,
            theme.sub_text_color(background),
            Weight::Normal,
        ));
        column.add_child(
            Container::new(meter(appearance, mem_fraction, HUD_CONTENT_WIDTH, 8.))
                .with_margin_top(3.)
                .with_margin_bottom(3.)
                .finish(),
        );
        column.add_child(hud_text(
            appearance,
            format!(
                "{} / {} GB ({:.0}%)",
                format_gb(info.mem_used_bytes()),
                format_gb(info.mem_total_bytes()),
                mem_fraction * 100.
            ),
            font_size,
            theme.main_text_color(background),
            Weight::Normal,
        ));
        let swap_text = if info.swap_total_bytes() > 0 {
            format!(
                "Swap {} / {} GB",
                format_gb(info.swap_used_bytes()),
                format_gb(info.swap_total_bytes())
            )
        } else {
            "Swap —".to_string()
        };
        column.add_child(
            Container::new(hud_text(
                appearance,
                swap_text,
                font_size,
                theme.sub_text_color(background),
                Weight::Normal,
            ))
            .with_margin_top(4.)
            .finish(),
        );

        column.add_child(section_header(appearance, "TOP PROCESSES"));
        if info.top_processes().is_empty() {
            column.add_child(hud_text(
                appearance,
                "—",
                font_size,
                theme.disabled_text_color(background),
                Weight::Normal,
            ));
        } else {
            for process in info.top_processes() {
                column.add_child(
                    Flex::row()
                        .with_child(
                            Shrinkable::new(
                                1.,
                                hud_text(
                                    appearance,
                                    truncate_name(&process.name, 24),
                                    font_size,
                                    theme.main_text_color(background),
                                    Weight::Normal,
                                ),
                            )
                            .finish(),
                        )
                        .with_child(hud_text(
                            appearance,
                            format!("{:.1}%", process.cpu_usage),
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

impl LeftHudPanelView {
    fn render_cpu_history(&self, appearance: &Appearance, info: &HudInfo) -> Box<dyn Element> {
        let theme = appearance.theme();
        let history = info.cpu_history();
        let skip = history.len().saturating_sub(HISTORY_BAR_COUNT);
        let mut row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::End)
            .with_spacing(1.);
        for value in history.iter().skip(skip) {
            let height = 2. + (value.clamp(0., 100.) / 100.) * (HISTORY_GRAPH_HEIGHT - 2.);
            row.add_child(
                ConstrainedBox::new(
                    Rect::new()
                        .with_background_color(theme.accent().into_solid())
                        .finish(),
                )
                .with_width(2.)
                .with_height(height)
                .finish(),
            );
        }
        if history.is_empty() {
            row.add_child(Empty::new().finish());
        }
        Container::new(row.finish())
            .with_margin_top(6.)
            .with_margin_bottom(6.)
            .finish()
    }

    fn render_core_row(
        &self,
        appearance: &Appearance,
        index: usize,
        usage: f32,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let background = theme.background();
        let font_size = appearance.ui_font_size();
        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                ConstrainedBox::new(hud_text(
                    appearance,
                    format!("C{index}"),
                    font_size - 1.,
                    theme.sub_text_color(background),
                    Weight::Normal,
                ))
                .with_width(28.)
                .finish(),
            )
            .with_child(
                Container::new(meter(appearance, usage / 100., CORE_METER_WIDTH, 6.))
                    .with_margin_right(8.)
                    .finish(),
            )
            .with_child(hud_text(
                appearance,
                format!("{usage:.0}%"),
                font_size - 1.,
                theme.main_text_color(background),
                Weight::Normal,
            ))
            .finish()
    }
}
