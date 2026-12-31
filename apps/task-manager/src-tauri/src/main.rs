#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod win_api;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;
use win_api::{
    CachedProcMeta, DiskInfo, GpuAdapterInfo, KernelPerfInfo, PowerStatusInfo, ProcessProperties,
    RamSnapshot, RawSystemTimes, ServiceInfo, SessionInfo, StartupItem,
};

#[derive(Default, Clone, Copy)]
struct CpuSampler {
    prev: Option<RawSystemTimes>,
}

impl CpuSampler {
    fn sample(&mut self, curr: RawSystemTimes) -> f64 {
        let usage = if let Some(prev) = self.prev {
            let delta_idle = curr.idle.saturating_sub(prev.idle);
            let delta_kernel = curr.kernel.saturating_sub(prev.kernel);
            let delta_user = curr.user.saturating_sub(prev.user);
            let delta_total = delta_kernel.saturating_add(delta_user);
            let delta_busy = delta_total.saturating_sub(delta_idle);

            if delta_total > 0 {
                ((delta_busy as f64 / delta_total as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            }
        } else {
            0.0
        };

        self.prev = Some(curr);
        usage
    }
}

#[derive(Clone, Copy)]
struct ProcCpuCacheEntry {
    creation_ticks: u64,
    proc_total_ticks: u64,
    wall_ticks: u64,
}

struct AppState {
    cpu_sampler: CpuSampler,
    per_core_samplers: Vec<CpuSampler>,
    prev_proc_ticks: HashMap<u32, ProcCpuCacheEntry>,
    proc_meta_cache: HashMap<u32, (u64, CachedProcMeta)>,
    prev_net_bytes: HashMap<u64, (u64, u64, u64)>,
    suspended_pids: HashSet<u32>,
    efficiency_pids: HashSet<u32>,
    icon_cache: HashMap<String, Option<String>>,
    gpus: Vec<GpuAdapterInfo>,
    logical_cores: u32,
    cpu_brand: String,
    is_elevated: bool,
}

impl AppState {
    fn new() -> Self {
        let logical_cores = win_api::get_logical_cores();
        let cpu_brand = win_api::get_cpu_brand();
        let is_elevated = win_api::is_current_process_elevated();
        let gpus = win_api::get_gpu_adapters();

        let mut cpu_sampler = CpuSampler::default();
        if let Ok(initial_sys) = win_api::get_system_times() {
            let _ = cpu_sampler.sample(initial_sys);
        }

        let core_times = win_api::get_per_core_times(logical_cores);
        let mut per_core_samplers = vec![CpuSampler::default(); logical_cores as usize];
        for (idx, ct) in core_times.into_iter().enumerate() {
            if let Some(s) = per_core_samplers.get_mut(idx) {
                let _ = s.sample(ct);
            }
        }

        let wall_ticks = win_api::get_system_wall_ticks();
        let mut prev_proc_ticks = HashMap::new();
        if let Ok(raw_procs) = win_api::enumerate_processes() {
            prev_proc_ticks.reserve(raw_procs.len());
            for proc_sample in raw_procs {
                if let Some((creation_ticks, proc_total_ticks)) = proc_sample.proc_ticks {
                    prev_proc_ticks.insert(
                        proc_sample.pid,
                        ProcCpuCacheEntry {
                            creation_ticks,
                            proc_total_ticks,
                            wall_ticks,
                        },
                    );
                }
            }
        }

        let mut prev_net_bytes = HashMap::new();
        for iface in win_api::get_network_interfaces() {
            prev_net_bytes.insert(iface.luid, (iface.rx_bytes, iface.tx_bytes, wall_ticks));
        }

        Self {
            cpu_sampler,
            per_core_samplers,
            prev_proc_ticks,
            proc_meta_cache: HashMap::new(),
            prev_net_bytes,
            suspended_pids: HashSet::new(),
            efficiency_pids: HashSet::new(),
            icon_cache: HashMap::new(),
            gpus,
            logical_cores,
            cpu_brand,
            is_elevated,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct NetworkAdapterSnapshot {
    luid: String,
    alias: String,
    description: String,
    mac: String,
    link_speed_mbps: u64,
    rx_bytes: u64,
    tx_bytes: u64,
    rx_kbps: f64,
    tx_kbps: f64,
    is_up: bool,
}

#[derive(Debug, Clone, Serialize)]
struct ProcessInfo {
    pid: u32,
    ppid: u32,
    name: String,
    category: String,
    status: String,
    suspended: bool,
    efficiency: bool,
    user: String,
    arch: String,
    elevated: Option<bool>,
    priority_key: String,
    priority_label: String,
    exe_path: String,
    threads: u32,
    handles: u32,
    mem_mb: f64,
    private_mb: f64,
    cpu_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
struct SystemSnapshot {
    cpu_percent: f64,
    cpu_brand: String,
    per_core_cpu: Vec<f64>,
    logical_cores: u32,
    uptime_secs: u64,
    is_elevated: bool,
    ram: RamSnapshot,
    kernel_perf: KernelPerfInfo,
    disks: Vec<DiskInfo>,
    gpus: Vec<GpuAdapterInfo>,
    power: PowerStatusInfo,
    network: Vec<NetworkAdapterSnapshot>,
    net_total_rx_kbps: f64,
    net_total_tx_kbps: f64,
    sessions: Vec<SessionInfo>,
    processes: Vec<ProcessInfo>,
    total_processes: usize,
    total_threads: u32,
    total_handles: u32,
}

fn classify_process(pid: u32, user: &str, exe_path: &str, visible_pids: &HashSet<u32>) -> &'static str {
    if pid != 0 && visible_pids.contains(&pid) {
        return "app";
    }
    if pid <= 4 {
        return "system";
    }
    let user_upper = user.to_ascii_uppercase();
    if user_upper.starts_with("NT AUTHORITY\\") || user_upper.is_empty() {
        return "system";
    }
    let lower_path = exe_path.to_ascii_lowercase();
    if lower_path.contains("\\windows\\system32\\") && !visible_pids.contains(&pid) {
        return "system";
    }
    "background"
}

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, Mutex<AppState>>) -> Result<SystemSnapshot, String> {
    let mut app_state = state
        .lock()
        .map_err(|_| "Не удалось получить доступ к состоянию приложения".to_string())?;

    let curr_sys = win_api::get_system_times()?;
    let wall_ticks = win_api::get_system_wall_ticks();
    let ram = win_api::get_memory_status()?;
    let kernel_perf = win_api::get_performance_info()?;
    let raw_procs = win_api::enumerate_processes()?;
    let visible_pids = win_api::get_visible_window_pids();
    let disks = win_api::get_disks();
    let power = win_api::get_power_status();
    let raw_net = win_api::get_network_interfaces();
    let sessions = win_api::get_active_sessions();

    let cpu_percent = app_state.cpu_sampler.sample(curr_sys);
    let logical_cores = app_state.logical_cores;
    let core_times = win_api::get_per_core_times(logical_cores);
    let mut per_core_cpu = Vec::with_capacity(logical_cores as usize);
    for (idx, ct) in core_times.into_iter().enumerate() {
        if let Some(s) = app_state.per_core_samplers.get_mut(idx) {
            per_core_cpu.push(s.sample(ct));
        }
    }

    let mut next_net_bytes = HashMap::with_capacity(raw_net.len());
    let mut network = Vec::with_capacity(raw_net.len());
    let mut net_total_rx_kbps = 0.0;
    let mut net_total_tx_kbps = 0.0;

    for iface in raw_net {
        let (rx_kbps, tx_kbps) = app_state
            .prev_net_bytes
            .get(&iface.luid)
            .map(|&(prev_rx, prev_tx, prev_wall)| {
                if wall_ticks > prev_wall {
                    let dt_secs = (wall_ticks - prev_wall) as f64 / 10_000_000.0;
                    if dt_secs > 0.05 {
                        let drx = iface.rx_bytes.saturating_sub(prev_rx) as f64;
                        let dtx = iface.tx_bytes.saturating_sub(prev_tx) as f64;
                        return ((drx * 8.0) / 1000.0 / dt_secs, (dtx * 8.0) / 1000.0 / dt_secs);
                    }
                }
                (0.0, 0.0)
            })
            .unwrap_or((0.0, 0.0));

        net_total_rx_kbps += rx_kbps;
        net_total_tx_kbps += tx_kbps;
        next_net_bytes.insert(iface.luid, (iface.rx_bytes, iface.tx_bytes, wall_ticks));

        network.push(NetworkAdapterSnapshot {
            luid: iface.luid.to_string(),
            alias: iface.alias,
            description: iface.description,
            mac: iface.mac,
            link_speed_mbps: iface.link_speed_mbps,
            rx_bytes: iface.rx_bytes,
            tx_bytes: iface.tx_bytes,
            rx_kbps,
            tx_kbps,
            is_up: iface.is_up,
        });
    }
    app_state.prev_net_bytes = next_net_bytes;

    let mut next_proc_ticks = HashMap::with_capacity(raw_procs.len());
    let mut next_meta_cache = HashMap::with_capacity(raw_procs.len());
    let mut alive_pids = HashSet::with_capacity(raw_procs.len());
    let mut processes = Vec::with_capacity(raw_procs.len());
    let mut total_threads = 0u32;
    let mut total_handles = 0u32;

    for raw in raw_procs {
        alive_pids.insert(raw.pid);
        total_threads = total_threads.saturating_add(raw.threads);
        total_handles = total_handles.saturating_add(raw.handles);

        let creation_key = raw.proc_ticks.map(|(c, _)| c).unwrap_or(0);
        let meta = if let Some((cached_creation, cached_meta)) = app_state.proc_meta_cache.get(&raw.pid)
        {
            if *cached_creation == creation_key {
                cached_meta.clone()
            } else {
                win_api::query_process_static_meta(raw.pid)
            }
        } else {
            win_api::query_process_static_meta(raw.pid)
        };
        next_meta_cache.insert(raw.pid, (creation_key, meta.clone()));

        let proc_cpu = if let Some((creation_ticks, proc_total_ticks)) = raw.proc_ticks {
            let usage = app_state
                .prev_proc_ticks
                .get(&raw.pid)
                .and_then(|prev| {
                    if prev.creation_ticks != creation_ticks || wall_ticks <= prev.wall_ticks {
                        return None;
                    }
                    let delta_proc = proc_total_ticks.saturating_sub(prev.proc_total_ticks);
                    let delta_wall = wall_ticks - prev.wall_ticks;
                    let delta_sys = delta_wall as f64 * logical_cores as f64;
                    if delta_sys > 0.0 {
                        Some(((delta_proc as f64 / delta_sys) * 100.0).clamp(0.0, 100.0))
                    } else {
                        None
                    }
                })
                .unwrap_or(0.0);

            next_proc_ticks.insert(
                raw.pid,
                ProcCpuCacheEntry {
                    creation_ticks,
                    proc_total_ticks,
                    wall_ticks,
                },
            );
            usage
        } else {
            0.0
        };

        let (priority_key, priority_label) = win_api::priority_raw_to_key_and_label(raw.priority_raw);
        let suspended = app_state.suspended_pids.contains(&raw.pid);
        let efficiency = app_state.efficiency_pids.contains(&raw.pid);
        let status = if suspended {
            "Приостановлен"
        } else if efficiency {
            "Режим эффективности"
        } else {
            "Работает"
        };

        let category = classify_process(raw.pid, &meta.user, &meta.exe_path, &visible_pids);

        processes.push(ProcessInfo {
            pid: raw.pid,
            ppid: raw.ppid,
            name: raw.name,
            category: category.to_string(),
            status: status.to_string(),
            suspended,
            efficiency,
            user: meta.user,
            arch: meta.arch,
            elevated: meta.elevated,
            priority_key: priority_key.to_string(),
            priority_label: priority_label.to_string(),
            exe_path: meta.exe_path,
            threads: raw.threads,
            handles: raw.handles,
            mem_mb: raw.mem_mb,
            private_mb: raw.private_mb,
            cpu_percent: proc_cpu,
        });
    }

    app_state.prev_proc_ticks = next_proc_ticks;
    app_state.proc_meta_cache = next_meta_cache;
    app_state.suspended_pids.retain(|pid| alive_pids.contains(pid));
    app_state.efficiency_pids.retain(|pid| alive_pids.contains(pid));

    let total_processes = processes.len();

    Ok(SystemSnapshot {
        cpu_percent,
        cpu_brand: app_state.cpu_brand.clone(),
        per_core_cpu,
        logical_cores,
        uptime_secs: win_api::get_uptime_secs(),
        is_elevated: app_state.is_elevated,
        ram,
        kernel_perf,
        disks,
        gpus: app_state.gpus.clone(),
        power,
        network,
        net_total_rx_kbps,
        net_total_tx_kbps,
        sessions,
        processes,
        total_processes,
        total_threads,
        total_handles,
    })
}

#[tauri::command]
fn kill_process(pid: u32) -> bool {
    win_api::kill_process_by_pid(pid)
}

#[tauri::command]
fn kill_process_tree(pid: u32) -> Result<u32, String> {
    win_api::kill_process_tree(pid)
}

#[tauri::command]
fn restart_process(pid: u32) -> Result<String, String> {
    let meta = win_api::query_process_static_meta(pid);
    if meta.exe_path.is_empty() {
        return Err("Не удалось определить путь к исполняемому файлу для перезапуска".to_string());
    }
    if !win_api::kill_process_by_pid(pid) {
        return Err("Не удалось завершить процесс перед перезапуском (недостаточно прав)".to_string());
    }
    std::thread::sleep(std::time::Duration::from_millis(350));
    win_api::shell_execute("open", &meta.exe_path, None)?;
    Ok(meta.exe_path)
}

#[tauri::command]
fn suspend_process(
    state: tauri::State<'_, Mutex<AppState>>,
    pid: u32,
    suspend: bool,
) -> Result<u32, String> {
    let count = win_api::suspend_or_resume_process(pid, suspend)?;
    if let Ok(mut app_state) = state.lock() {
        if suspend {
            app_state.suspended_pids.insert(pid);
        } else {
            app_state.suspended_pids.remove(&pid);
        }
    }
    Ok(count)
}

#[tauri::command]
fn set_process_priority(pid: u32, priority: String) -> Result<(), String> {
    win_api::set_process_priority(pid, &priority)
}

#[derive(Debug, Serialize)]
struct AffinityResponse {
    process_mask: u64,
    system_mask: u64,
    logical_cores: u32,
}

#[tauri::command]
fn get_process_affinity(pid: u32) -> Result<AffinityResponse, String> {
    let (process_mask, system_mask) = win_api::get_process_affinity(pid)?;
    Ok(AffinityResponse {
        process_mask,
        system_mask,
        logical_cores: win_api::get_logical_cores(),
    })
}

#[tauri::command]
fn set_process_affinity(pid: u32, mask: u64) -> Result<(), String> {
    win_api::set_process_affinity(pid, mask)
}

#[tauri::command]
fn set_efficiency_mode(
    state: tauri::State<'_, Mutex<AppState>>,
    pid: u32,
    enabled: bool,
) -> Result<(), String> {
    win_api::set_efficiency_mode(pid, enabled)?;
    if let Ok(mut app_state) = state.lock() {
        if enabled {
            app_state.efficiency_pids.insert(pid);
        } else {
            app_state.efficiency_pids.remove(&pid);
        }
    }
    Ok(())
}

#[tauri::command]
fn get_process_properties(pid: u32) -> Result<ProcessProperties, String> {
    win_api::get_process_properties_raw(pid)
}

#[tauri::command]
fn open_file_location(path: String) -> Result<(), String> {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Путь к файлу недоступен".to_string());
    }
    if Path::new(trimmed).exists() {
        win_api::shell_execute("open", "explorer.exe", Some(&format!("/select,\"{trimmed}\"")))
    } else if let Some(parent) = Path::new(trimmed).parent() {
        win_api::shell_execute("open", &parent.to_string_lossy(), None)
    } else {
        Err(format!("Файл не найден: {trimmed}"))
    }
}

#[tauri::command]
fn open_windows_properties(path: String) -> Result<(), String> {
    win_api::open_native_file_properties(&path)
}

#[tauri::command]
fn create_dump_file(pid: u32, name: String) -> Result<String, String> {
    win_api::create_process_dump(pid, &name)
}

#[tauri::command]
fn run_new_task(command: String, as_admin: bool) -> Result<(), String> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return Err("Введите имя программы, команду или путь".to_string());
    }
    let verb = if as_admin { "runas" } else { "open" };
    // Split executable and arguments cleanly if quoted or contains spaces
    let (file, params) = if let Some(rest) = cmd.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            let f = &rest[..end];
            let p = rest[end + 1..].trim();
            (f, if p.is_empty() { None } else { Some(p) })
        } else {
            (cmd, None)
        }
    } else if let Some(idx) = cmd.find(' ') {
        let f = &cmd[..idx];
        let p = cmd[idx + 1..].trim();
        (f, if p.is_empty() { None } else { Some(p) })
    } else {
        (cmd, None)
    };
    win_api::shell_execute(verb, file, params)
}

#[tauri::command]
fn launch_system_tool(tool: String) -> Result<(), String> {
    match tool.as_str() {
        "resmon" => win_api::shell_execute("open", "resmon.exe", None),
        "services" => win_api::shell_execute("open", "services.msc", None),
        "eventvwr" => win_api::shell_execute("open", "eventvwr.msc", None),
        "compmgmt" => win_api::shell_execute("open", "compmgmt.msc", None),
        "regedit" => win_api::shell_execute("open", "regedit.exe", None),
        "msinfo32" => win_api::shell_execute("open", "msinfo32.exe", None),
        "powershell" => win_api::shell_execute("open", "powershell.exe", None),
        "cmd" => win_api::shell_execute("open", "cmd.exe", None),
        "perfmon" => win_api::shell_execute("open", "perfmon.exe", None),
        _ => Err(format!("Неизвестная утилита: {tool}")),
    }
}

#[tauri::command]
fn search_online(query: String) -> Result<(), String> {
    let encoded: String = query
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let url = format!("https://www.bing.com/search?q=Windows+process+{encoded}");
    win_api::shell_execute("open", &url, None)
}

#[tauri::command]
fn restart_as_admin(app: tauri::AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("Не удалось получить путь к exe: {e}"))?;
    win_api::shell_execute("runas", &exe.to_string_lossy(), None)?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn set_always_on_top(window: tauri::Window, enabled: bool) -> Result<(), String> {
    window
        .set_always_on_top(enabled)
        .map_err(|e| format!("Не удалось изменить режим 'Поверх всех окон': {e}"))
}

#[tauri::command]
fn get_services() -> Result<Vec<ServiceInfo>, String> {
    win_api::enumerate_services()
}

#[tauri::command]
fn control_service_action(name: String, action: String) -> Result<String, String> {
    win_api::control_service(&name, &action)
}

#[tauri::command]
fn get_startup_items() -> Vec<StartupItem> {
    win_api::get_startup_items()
}

#[tauri::command]
fn toggle_startup_item(scope: String, name: String, enabled: bool) -> Result<bool, String> {
    win_api::set_startup_item_enabled(&scope, &name, enabled)
}

#[tauri::command]
fn get_default_taskmgr_status() -> win_api::DefaultTaskMgrStatus {
    win_api::get_default_taskmgr_status()
}

#[tauri::command]
fn set_default_taskmgr(enabled: bool) -> Result<win_api::DefaultTaskMgrStatus, String> {
    win_api::set_default_taskmgr(enabled)
}

#[tauri::command]
fn get_process_icons(
    state: tauri::State<'_, Mutex<AppState>>,
    paths: Vec<String>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut app_state = match state.lock() {
        Ok(s) => s,
        Err(_) => return out,
    };

    let mut seen = HashSet::new();
    for raw in paths.into_iter().take(80) {
        let trimmed = raw.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if !seen.insert(key.clone()) {
            continue;
        }
        let cached = if let Some(entry) = app_state.icon_cache.get(&key) {
            entry.clone()
        } else {
            let extracted = win_api::extract_file_icon_data_url(&trimmed, false);
            app_state.icon_cache.insert(key, extracted.clone());
            extracted
        };
        if let Some(url) = cached {
            out.insert(trimmed, url);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize)]
struct NetConnectionWithName {
    proto: String,
    local_addr: String,
    local_port: u16,
    remote_addr: String,
    remote_port: u16,
    state: String,
    pid: u32,
    process_name: String,
}

fn sha256_bytes(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut w = [0u32; 64];
    for chunk in msg.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(temp1);
            d = c; c = b; b = a; a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[tauri::command]
fn get_network_connections() -> Vec<NetConnectionWithName> {
    let name_map: HashMap<u32, String> = win_api::enumerate_processes()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.pid, p.name))
        .collect();
    win_api::get_network_connections()
        .into_iter()
        .map(|c| {
            let process_name = name_map
                .get(&c.pid)
                .cloned()
                .unwrap_or_else(|| if c.pid == 0 { "System Idle".to_string() } else { format!("PID {}", c.pid) });
            NetConnectionWithName {
                proto: c.proto,
                local_addr: c.local_addr,
                local_port: c.local_port,
                remote_addr: c.remote_addr,
                remote_port: c.remote_port,
                state: c.state,
                pid: c.pid,
                process_name,
            }
        })
        .collect()
}

#[tauri::command]
fn compute_process_sha256(path: String) -> Result<String, String> {
    let p = Path::new(path.trim());
    let meta = std::fs::metadata(p).map_err(|e| format!("Не удалось открыть файл: {e}"))?;
    if meta.len() > 200 * 1024 * 1024 {
        return Err("Файл слишком большой (> 200 МБ) для быстрого расчёта SHA-256".to_string());
    }
    let bytes = std::fs::read(p).map_err(|e| format!("Ошибка чтения файла: {e}"))?;
    Ok(sha256_bytes(&bytes))
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Разрешены только ссылки http/https".to_string());
    }
    win_api::shell_execute("open", trimmed, None)
}

fn shared_theme_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("RustSuite").join("theme.json")
}

#[tauri::command]
fn get_shared_theme() -> Option<String> {
    let txt = std::fs::read_to_string(shared_theme_path()).ok()?;
    let val: serde_json::Value = serde_json::from_str(txt.trim_start_matches('\u{feff}')).ok()?;
    val.get("theme")?.as_str().map(|s| s.to_string())
}

#[tauri::command]
fn set_shared_theme(theme: String) -> Result<(), String> {
    let p = shared_theme_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{e}"))?;
    }
    std::fs::write(p, serde_json::json!({ "theme": theme.trim() }).to_string()).map_err(|e| format!("{e}"))
}

#[tauri::command]
fn open_rust_taskbar() -> Result<(), String> {
    let p = Path::new("C:\\rust-taskbar\\src-tauri\\target\\release\\rust-taskbar.exe");
    if p.exists() {
        win_api::shell_execute("open", &p.to_string_lossy(), None)
    } else {
        Err("rust-taskbar.exe ещё не собран".to_string())
    }
}

#[tauri::command]
fn open_in_rust_explorer(path: Option<String>) -> Result<(), String> {
    let rust_exp = Path::new("C:\\rust-explorer\\src-tauri\\target\\release\\rust-explorer.exe");
    let target = path.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if rust_exp.exists() {
        let param = target.map(|p| format!("\"{p}\""));
        win_api::shell_execute("open", &rust_exp.to_string_lossy(), param.as_deref())
    } else if let Some(p) = target {
        open_file_location(p.to_string())
    } else {
        win_api::shell_execute("open", "explorer.exe", None)
    }
}

fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(AppState::new()))
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            kill_process,
            kill_process_tree,
            restart_process,
            suspend_process,
            set_process_priority,
            get_process_affinity,
            set_process_affinity,
            set_efficiency_mode,
            get_process_properties,
            open_file_location,
            open_windows_properties,
            create_dump_file,
            run_new_task,
            launch_system_tool,
            search_online,
            restart_as_admin,
            set_always_on_top,
            get_services,
            control_service_action,
            get_startup_items,
            toggle_startup_item,
            get_default_taskmgr_status,
            set_default_taskmgr,
            get_process_icons,
            open_in_rust_explorer,
            get_network_connections,
            compute_process_sha256,
            open_url,
            get_shared_theme,
            set_shared_theme,
            open_rust_taskbar
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
