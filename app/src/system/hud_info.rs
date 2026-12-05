//! Singleton polling model behind the eDEX-style HUD panes (Phase 4).
//!
//! Modelled on [`super::SystemInfo`] (same timer pattern, same priming
//! lesson), but scoped to whole-machine stats for display: CPU, memory/swap
//! and the top processes. It only polls while at least one HUD pane is
//! enabled in [`HudSettings`]; with both panes off there is no timer and no
//! sysinfo work. Nothing here is sent to telemetry — the data is display-only
//! and stays on the machine.

use std::collections::VecDeque;
use std::time::Duration;

use sysinfo::ProcessesToUpdate;
use warpui::{Entity, ModelContext, SingletonEntity};

use crate::settings::HudSettings;

/// How often stats are refreshed while a HUD pane is visible.
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
/// Samples kept per history series (at 1 Hz, 90 seconds of history).
pub const HISTORY_SAMPLES: usize = 90;
/// The process table is the expensive refresh, so it runs every Nth tick
/// (eDEX refreshes its top list at 2 s as well).
const PROCESS_REFRESH_EVERY_N_TICKS: u64 = 2;
/// Number of processes kept in the top-processes list.
pub const TOP_PROCESS_COUNT: usize = 5;

pub enum HudInfoEvent {
    /// New stats are available for consumers to query.
    Refreshed,
}

/// One row of the top-processes list.
#[derive(Clone, Debug)]
pub struct TopProcess {
    pub name: String,
    /// CPU usage as reported by sysinfo: percent of one core (may exceed
    /// 100 for multi-threaded processes).
    pub cpu_usage: f32,
}

pub struct HudInfo {
    system: sysinfo::System,
    /// Whether the 1 Hz refresh loop is running. Driven by
    /// [`HudInfo::sync_polling`] from the HUD settings.
    polling_active: bool,
    /// Whether a tick timer is currently scheduled (prevents duplicate loops
    /// when the panes are toggled off and on within one interval).
    tick_scheduled: bool,
    tick_count: u64,
    hostname: String,
    os_version: Option<String>,
    kernel_version: Option<String>,
    global_cpu_usage: f32,
    cpu_history: VecDeque<f32>,
    per_core_usage: Vec<f32>,
    per_core_history: Vec<VecDeque<f32>>,
    mem_used_bytes: u64,
    mem_total_bytes: u64,
    swap_used_bytes: u64,
    swap_total_bytes: u64,
    uptime_secs: u64,
    top_processes: Vec<TopProcess>,
}

impl HudInfo {
    pub fn new(_ctx: &mut ModelContext<Self>) -> Self {
        let mut system = sysinfo::System::new();
        // Prime the delta-based stats: CPU and per-process CPU usage are
        // computed between refreshes, so the first real sample needs a
        // baseline refresh to diff against (same lesson as SystemInfo).
        system.refresh_cpu_all();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true, /* remove_dead_processes */
            Self::process_refresh_kind(),
        );

        Self {
            system,
            polling_active: false,
            tick_scheduled: false,
            tick_count: 0,
            hostname: sysinfo::System::host_name().unwrap_or_else(|| "unknown".to_string()),
            os_version: sysinfo::System::long_os_version(),
            kernel_version: sysinfo::System::kernel_version(),
            global_cpu_usage: 0.,
            cpu_history: VecDeque::with_capacity(HISTORY_SAMPLES),
            per_core_usage: Vec::new(),
            per_core_history: Vec::new(),
            mem_used_bytes: 0,
            mem_total_bytes: 0,
            swap_used_bytes: 0,
            swap_total_bytes: 0,
            uptime_secs: sysinfo::System::uptime(),
            top_processes: Vec::new(),
        }
    }

    /// Starts or stops the refresh loop to match the HUD settings. Called
    /// when the settings change and once when the first workspace is created
    /// (to pick up panes that were already enabled at launch).
    pub fn sync_polling(&mut self, ctx: &mut ModelContext<Self>) {
        let any_enabled = HudSettings::as_ref(ctx).any_pane_enabled();
        if any_enabled && !self.polling_active {
            self.polling_active = true;
            // Refresh immediately so a freshly shown pane never displays
            // stale zeros, then start the loop.
            self.refresh(ctx);
            self.schedule_tick(ctx);
        } else if !any_enabled {
            // The already-scheduled tick (if any) will fire once, observe the
            // flag, and not reschedule — so the loop stops on its own.
            self.polling_active = false;
        }
    }

    fn schedule_tick(&mut self, ctx: &mut ModelContext<Self>) {
        if self.tick_scheduled {
            return;
        }
        self.tick_scheduled = true;
        ctx.spawn(
            async {
                warpui::r#async::Timer::after(REFRESH_INTERVAL).await;
            },
            |me, _, ctx| {
                me.tick_scheduled = false;
                if me.polling_active {
                    me.refresh(ctx);
                    me.schedule_tick(ctx);
                }
            },
        );
    }

    fn refresh(&mut self, ctx: &mut ModelContext<Self>) {
        self.tick_count += 1;

        self.system.refresh_cpu_all();
        self.global_cpu_usage = self.system.global_cpu_usage();
        push_history(&mut self.cpu_history, self.global_cpu_usage);

        let core_usages: Vec<f32> = self
            .system
            .cpus()
            .iter()
            .map(|cpu| cpu.cpu_usage())
            .collect();
        if self.per_core_history.len() != core_usages.len() {
            self.per_core_history =
                vec![VecDeque::with_capacity(HISTORY_SAMPLES); core_usages.len()];
        }
        for (history, usage) in self.per_core_history.iter_mut().zip(&core_usages) {
            push_history(history, *usage);
        }
        self.per_core_usage = core_usages;

        self.system.refresh_memory();
        self.mem_used_bytes = self.system.used_memory();
        self.mem_total_bytes = self.system.total_memory();
        self.swap_used_bytes = self.system.used_swap();
        self.swap_total_bytes = self.system.total_swap();

        self.uptime_secs = sysinfo::System::uptime();

        if self.tick_count % PROCESS_REFRESH_EVERY_N_TICKS == 1 {
            self.refresh_top_processes();
        }

        ctx.emit(HudInfoEvent::Refreshed);
    }

    fn refresh_top_processes(&mut self) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true, /* remove_dead_processes */
            Self::process_refresh_kind(),
        );
        let mut processes: Vec<TopProcess> = self
            .system
            .processes()
            .values()
            .map(|process| TopProcess {
                name: process.name().to_string_lossy().into_owned(),
                cpu_usage: process.cpu_usage(),
            })
            .collect();
        processes.sort_by(|a, b| {
            b.cpu_usage
                .partial_cmp(&a.cpu_usage)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        processes.truncate(TOP_PROCESS_COUNT);
        self.top_processes = processes;
    }

    fn process_refresh_kind() -> sysinfo::ProcessRefreshKind {
        sysinfo::ProcessRefreshKind::nothing().with_cpu()
    }

    pub fn hostname(&self) -> &str {
        &self.hostname
    }

    pub fn os_version(&self) -> Option<&str> {
        self.os_version.as_deref()
    }

    pub fn kernel_version(&self) -> Option<&str> {
        self.kernel_version.as_deref()
    }

    pub fn uptime_secs(&self) -> u64 {
        self.uptime_secs
    }

    pub fn global_cpu_usage(&self) -> f32 {
        self.global_cpu_usage
    }

    pub fn cpu_history(&self) -> &VecDeque<f32> {
        &self.cpu_history
    }

    pub fn per_core_usage(&self) -> &[f32] {
        &self.per_core_usage
    }

    pub fn mem_used_bytes(&self) -> u64 {
        self.mem_used_bytes
    }

    pub fn mem_total_bytes(&self) -> u64 {
        self.mem_total_bytes
    }

    pub fn swap_used_bytes(&self) -> u64 {
        self.swap_used_bytes
    }

    pub fn swap_total_bytes(&self) -> u64 {
        self.swap_total_bytes
    }

    pub fn top_processes(&self) -> &[TopProcess] {
        &self.top_processes
    }
}

fn push_history(history: &mut VecDeque<f32>, value: f32) {
    if history.len() == HISTORY_SAMPLES {
        history.pop_front();
    }
    history.push_back(value);
}

impl Entity for HudInfo {
    type Event = HudInfoEvent;
}

impl SingletonEntity for HudInfo {}
