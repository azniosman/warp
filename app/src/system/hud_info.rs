//! Singleton polling model behind the eDEX-style HUD panes (Phase 4).
//!
//! Modelled on [`super::SystemInfo`] (same timer pattern, same priming
//! lesson), but scoped to whole-machine stats for display: CPU, memory/swap,
//! the top processes and (since H2) network interfaces and traffic. It only
//! polls while at least one HUD pane is enabled in [`HudSettings`]; with
//! both panes off there is no timer and no sysinfo work. Nothing here is
//! sent to telemetry — the data is display-only and stays on the machine.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::{Duration, Instant};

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

/// Snapshot of one non-loopback network interface, rebuilt every tick.
#[derive(Clone, Debug)]
pub struct InterfaceInfo {
    pub name: String,
    /// First IPv4 address, if the interface has one.
    pub ipv4: Option<IpAddr>,
    /// First IPv6 address, if the interface has one.
    pub ipv6: Option<IpAddr>,
    /// MAC address as `aa:bb:cc:dd:ee:ff`; `None` when sysinfo reports the
    /// unspecified (all-zero) address, as it does for most tunnels.
    pub mac_address: Option<String>,
    /// Cumulative bytes received since boot/interface-up.
    pub total_received: u64,
    /// Cumulative bytes transmitted since boot/interface-up.
    pub total_transmitted: u64,
    /// Whether this is a VPN tunnel interface (`utun*`).
    pub is_vpn: bool,
}

impl InterfaceInfo {
    pub fn total_bytes(&self) -> u64 {
        self.total_received + self.total_transmitted
    }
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
    networks: sysinfo::Networks,
    /// Non-loopback interfaces from the last network refresh, sorted by name.
    interfaces: Vec<InterfaceInfo>,
    /// Name of the interface currently treated as primary (the traffic
    /// carrier — see `select_primary_interface`).
    primary_interface_name: Option<String>,
    /// Per-interface cumulative counters at the previous network sample,
    /// used to derive per-second rates. Keyed by interface name so a change
    /// of primary interface never diffs against another interface's totals.
    prev_interface_totals: HashMap<String, (u64, u64)>,
    /// When the previous network sample was taken. `None` means the next
    /// network refresh only establishes a baseline (rates stay 0) — set at
    /// construction and whenever polling (re)starts, so a pane enabled after
    /// hours off doesn't show an averaged-over-the-gap "rate".
    last_network_sample: Option<Instant>,
    /// Primary interface rates in bytes/second.
    down_rate: f64,
    up_rate: f64,
    down_history: VecDeque<f32>,
    up_history: VecDeque<f32>,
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

        // Prime the network list too: one refresh now so the interface
        // snapshot is populated before the first tick and the first rate
        // sample has counters to diff against.
        let networks = sysinfo::Networks::new_with_refreshed_list();
        let (interfaces, primary_interface_name, prev_interface_totals) =
            Self::network_snapshot(&networks);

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
            networks,
            interfaces,
            primary_interface_name,
            prev_interface_totals,
            last_network_sample: None,
            down_rate: 0.,
            up_rate: 0.,
            down_history: VecDeque::with_capacity(HISTORY_SAMPLES),
            up_history: VecDeque::with_capacity(HISTORY_SAMPLES),
        }
    }

    /// Starts or stops the refresh loop to match the HUD settings. Called
    /// when the settings change and once when the first workspace is created
    /// (to pick up panes that were already enabled at launch).
    pub fn sync_polling(&mut self, ctx: &mut ModelContext<Self>) {
        let any_enabled = HudSettings::as_ref(ctx).any_pane_enabled();
        if any_enabled && !self.polling_active {
            self.polling_active = true;
            // The next network refresh only re-establishes the rate
            // baseline: counters accumulated while polling was off must not
            // be averaged into a bogus first rate sample.
            self.last_network_sample = None;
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

        self.refresh_networks();

        if self.tick_count % PROCESS_REFRESH_EVERY_N_TICKS == 1 {
            self.refresh_top_processes();
        }

        ctx.emit(HudInfoEvent::Refreshed);
    }

    /// Refreshes the interface list and derives the primary interface's
    /// per-second rates from the delta between this tick's cumulative
    /// counters and the previous tick's, divided by the real elapsed time.
    fn refresh_networks(&mut self) {
        // `true`: drop interfaces that no longer exist (VPN disconnect,
        // Wi-Fi off) instead of showing them forever.
        self.networks.refresh(true);
        let now = Instant::now();
        let (interfaces, primary_name, current_totals) = Self::network_snapshot(&self.networks);

        let mut down_rate = 0.;
        let mut up_rate = 0.;
        if let (Some(primary), Some(last_sample)) = (&primary_name, self.last_network_sample) {
            let elapsed = now.duration_since(last_sample).as_secs_f64();
            if elapsed > 0. {
                if let (Some(&(prev_rx, prev_tx)), Some(&(cur_rx, cur_tx))) = (
                    self.prev_interface_totals.get(primary),
                    current_totals.get(primary),
                ) {
                    // checked_sub guards counter resets / interface
                    // re-creation: a wrapped counter yields one 0 sample
                    // rather than a huge spike.
                    down_rate = cur_rx.checked_sub(prev_rx).unwrap_or(0) as f64 / elapsed;
                    up_rate = cur_tx.checked_sub(prev_tx).unwrap_or(0) as f64 / elapsed;
                }
            }
        }
        self.down_rate = down_rate;
        self.up_rate = up_rate;
        push_history(&mut self.down_history, down_rate as f32);
        push_history(&mut self.up_history, up_rate as f32);

        self.interfaces = interfaces;
        self.primary_interface_name = primary_name;
        self.prev_interface_totals = current_totals;
        self.last_network_sample = Some(now);
    }

    /// Builds the display snapshot from a `Networks` list: non-loopback
    /// interfaces sorted by name, the primary interface's name, and every
    /// interface's cumulative counters (including loopback's, though only
    /// the primary's are ever diffed).
    fn network_snapshot(
        networks: &sysinfo::Networks,
    ) -> (
        Vec<InterfaceInfo>,
        Option<String>,
        HashMap<String, (u64, u64)>,
    ) {
        let mut interfaces = Vec::new();
        let mut totals = HashMap::new();
        for (name, data) in networks.list() {
            totals.insert(
                name.clone(),
                (data.total_received(), data.total_transmitted()),
            );
            if is_loopback_interface(name, data) {
                continue;
            }
            let mut ipv4 = None;
            let mut ipv6 = None;
            for network in data.ip_networks() {
                match network.addr {
                    IpAddr::V4(addr) => {
                        if ipv4.is_none() {
                            ipv4 = Some(IpAddr::V4(addr));
                        }
                    }
                    IpAddr::V6(addr) => {
                        if ipv6.is_none() {
                            ipv6 = Some(IpAddr::V6(addr));
                        }
                    }
                }
            }
            let mac_address = data.mac_address();
            interfaces.push(InterfaceInfo {
                name: name.clone(),
                ipv4,
                ipv6,
                mac_address: if mac_address.is_unspecified() {
                    None
                } else {
                    Some(mac_address.to_string())
                },
                total_received: data.total_received(),
                total_transmitted: data.total_transmitted(),
                is_vpn: name.starts_with("utun"),
            });
        }
        interfaces.sort_by(|a, b| a.name.cmp(&b.name));
        let primary = select_primary_interface(&interfaces).map(|iface| iface.name.clone());
        (interfaces, primary, totals)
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

    /// All non-loopback interfaces from the last network refresh, sorted by
    /// name.
    pub fn interfaces(&self) -> &[InterfaceInfo] {
        &self.interfaces
    }

    /// The interface currently treated as primary: the traffic carrier (see
    /// `select_primary_interface`). With his NordVPN egress up this is
    /// typically a `utun*` tunnel, not the physical interface.
    pub fn primary_interface(&self) -> Option<&InterfaceInfo> {
        self.primary_interface_name
            .as_ref()
            .and_then(|name| self.interfaces.iter().find(|iface| &iface.name == name))
    }

    /// The busiest physical (non-VPN) interface with an IPv4 address — the
    /// LAN interface whose address stays meaningful when a tunnel is the
    /// primary traffic carrier.
    pub fn physical_interface(&self) -> Option<&InterfaceInfo> {
        self.interfaces
            .iter()
            .filter(|iface| !iface.is_vpn && iface.ipv4.is_some())
            .max_by_key(|iface| iface.total_bytes())
    }

    /// Primary interface download rate, bytes/second.
    pub fn down_rate(&self) -> f64 {
        self.down_rate
    }

    /// Primary interface upload rate, bytes/second.
    pub fn up_rate(&self) -> f64 {
        self.up_rate
    }

    pub fn down_history(&self) -> &VecDeque<f32> {
        &self.down_history
    }

    pub fn up_history(&self) -> &VecDeque<f32> {
        &self.up_history
    }
}

/// Whether an interface is the loopback device: named `lo`/`lo0`, or every
/// address it carries is a loopback address.
fn is_loopback_interface(name: &str, data: &sysinfo::NetworkData) -> bool {
    if name == "lo" || name == "lo0" {
        return true;
    }
    let networks = data.ip_networks();
    !networks.is_empty() && networks.iter().all(|network| network.addr.is_loopback())
}

/// Picks the primary interface: the traffic carrier, not merely the
/// address holder. Candidates must be addressable — an IPv4 address first
/// (a VPN tunnel's `utun*` interface carries one, so Nord's tunnel is
/// eligible and wins whenever it actually carries the bytes); if no
/// interface has IPv4, any addressed interface. Among candidates the
/// highest cumulative traffic wins.
fn select_primary_interface(interfaces: &[InterfaceInfo]) -> Option<&InterfaceInfo> {
    interfaces
        .iter()
        .filter(|iface| iface.ipv4.is_some())
        .max_by_key(|iface| iface.total_bytes())
        .or_else(|| {
            interfaces
                .iter()
                .filter(|iface| iface.ipv6.is_some())
                .max_by_key(|iface| iface.total_bytes())
        })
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
