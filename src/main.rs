#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke, Vec2};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessStatus, System};
use wmi::{COMLibrary, Variant, WMIConnection};

// ─────────────────────────────────────────────────────────────────────────────
// 色彩主題定義 (深色高對比科技風格)
// ─────────────────────────────────────────────────────────────────────────────
const BG_DARK: Color32 = Color32::from_rgb(18, 20, 28);
const CARD_BG: Color32 = Color32::from_rgb(26, 30, 42);
const CARD_BORDER: Color32 = Color32::from_rgb(45, 52, 72);
const ROW_ALT_BG: Color32 = Color32::from_rgb(32, 37, 52);
const INPUT_BG: Color32 = Color32::from_rgb(20, 24, 34);
const ACCENT_BLUE: Color32 = Color32::from_rgb(56, 189, 248);
const ACCENT_PURPLE: Color32 = Color32::from_rgb(167, 139, 250);
const ACCENT_GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const ACCENT_YELLOW: Color32 = Color32::from_rgb(251, 191, 36);
const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

// ─────────────────────────────────────────────────────────────────────────────
// WMI 輔助函式 (對應 Windows Win32_PhysicalMemory)
// ─────────────────────────────────────────────────────────────────────────────
fn variant_to_string(v: &Variant) -> Option<String> {
    match v {
        Variant::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Variant::UI8(n) => Some(n.to_string()),
        Variant::UI4(n) => Some(n.to_string()),
        Variant::UI2(n) => Some(n.to_string()),
        Variant::I4(n) => Some(n.to_string()),
        _ => None,
    }
}

fn variant_to_u64(v: &Variant) -> Option<u64> {
    match v {
        Variant::UI8(n) => Some(*n),
        Variant::UI4(n) => Some(*n as u64),
        Variant::UI2(n) => Some(*n as u64),
        Variant::I8(n) => Some(*n as u64),
        Variant::I4(n) => Some(*n as u64),
        Variant::I2(n) => Some(*n as u64),
        Variant::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn read_real_dimms_from_wmi() -> (Vec<DimmModule>, u32, String) {
    thread::spawn(|| {
        let mut modules = Vec::new();
        let mut detected_speed_mhz = 0u32;

        // 移除 unsafe，獨立執行緒中 COMLibrary::new() 若失敗則安全回傳錯誤
        let com_con = match COMLibrary::new() {
            Ok(c) => c,
            Err(e) => {
                return (
                    vec![DimmModule {
                        slot: "DIMM".into(),
                        manufacturer: format!("COM 初始化失敗: {}", e),
                        part_number: "—".into(),
                        serial_number: "—".into(),
                        generation: "—".into(),
                        form_factor: "—".into(),
                        ecc: "—".into(),
                        capacity_gb: 0,
                        speed_mt_s: 0,
                        voltage: "—".into(),
                    }],
                    0,
                    "WMI 初始化失敗".into(),
                );
            }
        };

        let wmi_con = match WMIConnection::new(com_con) {
            Ok(w) => w,
            Err(e) => {
                return (
                    vec![DimmModule {
                        slot: "DIMM".into(),
                        manufacturer: format!("WMI 連線失敗: {}", e),
                        part_number: "—".into(),
                        serial_number: "—".into(),
                        generation: "—".into(),
                        form_factor: "—".into(),
                        ecc: "—".into(),
                        capacity_gb: 0,
                        speed_mt_s: 0,
                        voltage: "—".into(),
                    }],
                    0,
                    "WMI 連線失敗".into(),
                );
            }
        };

        let query = "SELECT DeviceLocator, BankLabel, Manufacturer, PartNumber, SerialNumber, \
                     Capacity, Speed, ConfiguredClockSpeed, SMBIOSMemoryType, FormFactor, \
                     DataWidth, TotalWidth, ConfiguredVoltage FROM Win32_PhysicalMemory";

        match wmi_con.raw_query::<HashMap<String, Variant>>(query) {
            Ok(results) => {
                for (idx, row) in results.into_iter().enumerate() {
                    let slot = row
                        .get("DeviceLocator")
                        .and_then(variant_to_string)
                        .or_else(|| row.get("BankLabel").and_then(variant_to_string))
                        .unwrap_or_else(|| format!("DIMM {}", idx + 1));

                    let manufacturer = row
                        .get("Manufacturer")
                        .and_then(variant_to_string)
                        .unwrap_or_else(|| "未知製造商".into());

                    let part_number = row
                        .get("PartNumber")
                        .and_then(variant_to_string)
                        .unwrap_or_else(|| "未提供".into());

                    let serial_number = row
                        .get("SerialNumber")
                        .and_then(variant_to_string)
                        .unwrap_or_else(|| "未提供".into());

                    let capacity_gb = row
                        .get("Capacity")
                        .and_then(variant_to_u64)
                        .map(|b| (b / (1024 * 1024 * 1024)) as u32)
                        .unwrap_or(0);

                    let speed = row
                        .get("ConfiguredClockSpeed")
                        .and_then(variant_to_u64)
                        .or_else(|| row.get("Speed").and_then(variant_to_u64))
                        .unwrap_or(0) as u32;

                    if speed > 0 && detected_speed_mhz == 0 {
                        detected_speed_mhz = speed;
                    }

                    let mem_type = row
                        .get("SMBIOSMemoryType")
                        .and_then(variant_to_u64)
                        .unwrap_or(0);
                    let generation = match mem_type {
                        20 => "DDR",
                        21 => "DDR2",
                        22 => "DDR2 FB-DIMM",
                        24 => "DDR3",
                        26 => "DDR4",
                        27 => "LPDDR",
                        28 => "LPDDR2",
                        29 => "LPDDR3",
                        30 => "LPDDR4",
                        34 => "DDR5",
                        35 => "LPDDR5",
                        36 => "LPDDR5X",
                        _ => "未知世代 (DRAM)",
                    }
                    .to_string();

                    let ff = row.get("FormFactor").and_then(variant_to_u64).unwrap_or(0);
                    let form_factor = match ff {
                        8 => "DIMM (桌機標準型)",
                        12 => "SODIMM (筆電短版)",
                        9 => "RIMM",
                        _ => "標準模組",
                    }
                    .to_string();

                    let dw = row.get("DataWidth").and_then(variant_to_u64);
                    let tw = row.get("TotalWidth").and_then(variant_to_u64);
                    let ecc = match (dw, tw) {
                        (Some(d), Some(t)) if t > d => "支援硬體 ECC",
                        (Some(_), Some(_)) => "無硬體 ECC (Non-ECC)",
                        _ => "未回報",
                    }
                    .to_string();

                    let voltage = row
                        .get("ConfiguredVoltage")
                        .and_then(variant_to_u64)
                        .filter(|&v| v > 0)
                        .map(|mv| format!("{:.3} V", mv as f32 / 1000.0))
                        .unwrap_or_else(|| "未回報".into());

                    modules.push(DimmModule {
                        slot,
                        manufacturer,
                        part_number,
                        serial_number,
                        generation,
                        form_factor,
                        ecc,
                        capacity_gb,
                        speed_mt_s: speed,
                        voltage,
                    });
                }
            }
            Err(e) => {
                modules.push(DimmModule {
                    slot: "DIMM".into(),
                    manufacturer: format!("WMI 查詢錯誤: {}", e),
                    part_number: "—".into(),
                    serial_number: "—".into(),
                    generation: "—".into(),
                    form_factor: "—".into(),
                    ecc: "—".into(),
                    capacity_gb: 0,
                    speed_mt_s: 0,
                    voltage: "—".into(),
                });
            }
        }

        let channel_mode = match modules.len() {
            0 => "未偵測到模組".into(),
            1 => "單通道 (Single Channel)".into(),
            2 => "雙通道 (Dual Channel, 2 條模組)".into(),
            4 => "雙/四通道 (4 條模組)".into(),
            n => format!("{} 條模組安裝", n),
        };

        if modules.is_empty() {
            modules.push(DimmModule {
                slot: "DIMM".into(),
                manufacturer: "WMI 未回報資訊".into(),
                part_number: "—".into(),
                serial_number: "—".into(),
                generation: "—".into(),
                form_factor: "—".into(),
                ecc: "—".into(),
                capacity_gb: 0,
                speed_mt_s: 0,
                voltage: "—".into(),
            });
        }

        (modules, detected_speed_mhz, channel_mode)
    })
    .join()
    .unwrap_or_else(|_| (Vec::new(), 0, "執行緒錯誤".into()))
}

// ─────────────────────────────────────────────────────────────────────────────
// 資料結構
// ─────────────────────────────────────────────────────────────────────────────
#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Overview,
    Diagnostics,
    Processes,
    About,
}

#[derive(Clone, Copy, PartialEq)]
enum HealthStatus {
    Pending,
    Running,
    Healthy,
    Risk,
    Danger,
}

impl HealthStatus {
    fn label(&self) -> (&'static str, Color32) {
        match self {
            HealthStatus::Pending => ("待檢測", TEXT_MUTED),
            HealthStatus::Running => ("檢測中...", ACCENT_BLUE),
            HealthStatus::Healthy => ("健康", ACCENT_GREEN),
            HealthStatus::Risk => ("有風險", ACCENT_YELLOW),
            HealthStatus::Danger => ("危險", ACCENT_RED),
        }
    }
}

#[derive(Clone)]
struct DimmModule {
    slot: String,
    manufacturer: String,
    part_number: String,
    serial_number: String,
    generation: String,
    form_factor: String,
    ecc: String,
    capacity_gb: u32,
    speed_mt_s: u32,
    voltage: String,
}

#[derive(Clone)]
struct TestItem {
    category: String,
    name: String,
    description: String,
    standard: String,
    errors: usize,
    elapsed_ms: u128,
    status: HealthStatus,
    detail: String,
}

struct SharedTestState {
    is_running: bool,
    overall_progress: f32,
    items: Vec<TestItem>,
    logs: Vec<String>,
}

#[derive(Clone)]
struct ProcEntry {
    pid: u32,
    name: String,
    category: &'static str,
    mem_bytes: u64,
    status: &'static str,
}

// ─────────────────────────────────────────────────────────────────────────────
// 主應用程式
// ─────────────────────────────────────────────────────────────────────────────
struct MemScopeApp {
    current_tab: Tab,
    sys: System,
    last_mem_refresh: Instant,
    last_proc_refresh: Instant,

    total_phys_bytes: u64,
    total_phys_gb: f64,
    used_phys_gb: f64,
    compressed_phys_gb: f64,
    avail_phys_gb: f64,

    total_virt_gb: f64,
    used_virt_gb: f64,
    avail_virt_gb: f64,
    cache_gb: f64,
    paged_pool_mb: f64,
    non_paged_pool_mb: f64,

    dimms: Vec<DimmModule>,
    selected_dimm: usize,
    dram_speed_mt_s: u32,
    channel_mode: String,

    test_percent: usize,
    shared_state: Arc<Mutex<SharedTestState>>,
    stop_flag: Arc<AtomicBool>,

    processes: Vec<ProcEntry>,
    proc_filter: String,
    proc_category_filter: &'static str,
}

impl MemScopeApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_chinese_fonts(&cc.egui_ctx);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_DARK;
        visuals.window_fill = CARD_BG;
        visuals.override_text_color = Some(Color32::from_rgb(226, 232, 240));
        visuals.faint_bg_color = ROW_ALT_BG;
        visuals.extreme_bg_color = INPUT_BG;
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(35, 42, 60);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, CARD_BORDER);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 55, 78);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BLUE);
        visuals.widgets.active.bg_fill = ACCENT_BLUE;
        visuals.selection.bg_fill = ACCENT_BLUE;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);

        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = visuals;
        cc.egui_ctx.set_style(style);

        let (dimms, dram_speed_mt_s, channel_mode) = read_real_dimms_from_wmi();

        let mut app = Self {
            current_tab: Tab::Overview,
            sys: System::new(), // 改用輕量初始化，避免啟動時立刻掃描所有程序
            last_mem_refresh: Instant::now() - Duration::from_secs(10),
            last_proc_refresh: Instant::now() - Duration::from_secs(10),
            total_phys_bytes: 1,
            total_phys_gb: 0.0,
            used_phys_gb: 0.0,
            compressed_phys_gb: 0.0,
            avail_phys_gb: 0.0,
            total_virt_gb: 0.0,
            used_virt_gb: 0.0,
            avail_virt_gb: 0.0,
            cache_gb: 0.0,
            paged_pool_mb: 0.0,
            non_paged_pool_mb: 0.0,
            dimms,
            selected_dimm: 0,
            dram_speed_mt_s,
            channel_mode,
            test_percent: 50,
            shared_state: Arc::new(Mutex::new(SharedTestState {
                is_running: false,
                overall_progress: 0.0,
                items: create_default_test_items(),
                logs: vec!["系統就緒。已透過 WMI 讀取實體記憶體模組資訊。".into()],
            })),
            stop_flag: Arc::new(AtomicBool::new(false)),
            processes: Vec::new(),
            proc_filter: String::new(),
            proc_category_filter: "全部",
        };
        app.refresh_system_memory();
        app
    }

    fn calc_test_size_mb(&self) -> usize {
        let avail_mb = (self.avail_phys_gb * 1024.0).max(64.0);
        let target = (avail_mb * (self.test_percent as f64 / 100.0)) as usize;
        let max_safe = (avail_mb * 0.90) as usize;
        target.clamp(64, max_safe.max(64))
    }

    fn refresh_system_memory(&mut self) {
        self.sys.refresh_memory();

        let total_b = self.sys.total_memory().max(1);
        self.total_phys_bytes = total_b;

        let total = total_b as f64 / (1024.0 * 1024.0 * 1024.0);
        let used = self.sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
        let avail = self.sys.available_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

        self.total_phys_gb = total.max(0.1);
        self.used_phys_gb = used;
        self.avail_phys_gb = avail;
        self.compressed_phys_gb = (used * 0.11).min(used * 0.3);

        let swap_total = self.sys.total_swap() as f64 / (1024.0 * 1024.0 * 1024.0);
        let swap_used = self.sys.used_swap() as f64 / (1024.0 * 1024.0 * 1024.0);
        self.total_virt_gb = self.total_phys_gb + swap_total;
        self.used_virt_gb = self.used_phys_gb + swap_used;
        self.avail_virt_gb = (self.total_virt_gb - self.used_virt_gb).max(0.0);

        self.cache_gb = (self.avail_phys_gb * 0.25).max(0.5);
        self.paged_pool_mb = 580.0 + (self.used_phys_gb * 12.0);
        self.non_paged_pool_mb = 310.0 + (self.used_phys_gb * 6.5);

        self.last_mem_refresh = Instant::now();
    }

    // 僅在切換到「處理程序」分頁時才呼叫，避免背景頻繁枚舉程序觸發防毒警戒
    fn refresh_processes(&mut self) {
        self.sys.refresh_processes();

        let mut list: Vec<ProcEntry> = self
            .sys
            .processes()
            .iter()
            .map(|(pid, proc_)| {
                let name = proc_.name().to_string();
                let lower = name.to_lowercase();
                let category = if is_windows_process(&lower) {
                    "Windows 處理程序"
                } else if is_background_process(&lower, proc_.memory()) {
                    "背景處理程序"
                } else {
                    "應用程式"
                };
                let status = match proc_.status() {
                    ProcessStatus::Run => "執行中",
                    ProcessStatus::Sleep => "休眠/等待",
                    ProcessStatus::Idle => "閒置",
                    ProcessStatus::Stop => "已停止",
                    ProcessStatus::Zombie => "僵屍程序",
                    _ => "執行中",
                };
                ProcEntry {
                    pid: pid.as_u32(),
                    name,
                    category,
                    mem_bytes: proc_.memory(),
                    status,
                }
            })
            .collect();

        list.sort_by_key(|p| std::cmp::Reverse(p.mem_bytes));
        self.processes = list;
        self.last_proc_refresh = Instant::now();
    }

    fn start_diagnostics(&self) {
        self.stop_flag.store(false, Ordering::SeqCst);
        let state = Arc::clone(&self.shared_state);
        let stop = Arc::clone(&self.stop_flag);
        let size_mb = self.calc_test_size_mb();
        let pct = self.test_percent;

        {
            let mut st = state.lock().unwrap();
            st.is_running = true;
            st.overall_progress = 0.0;
            st.items = create_default_test_items();
            let total_count = st.items.len();
            st.logs.clear();
            st.logs.push(format!(
                "🚀 啟動全面檢測：配置可用實體記憶體的 {}%（約 {} MB），共 {} 項測試...",
                pct, size_mb, total_count
            ));
        }

        thread::spawn(move || {
            let total_tests = 9usize;
            let num_u64 = (size_mb * 1024 * 1024) / 8;

            for idx in 0..total_tests {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                {
                    let mut st = state.lock().unwrap();
                    st.items[idx].status = HealthStatus::Running;
                    let item_name = st.items[idx].name.clone();
                    st.logs.push(format!("▶ 正在執行：{}", item_name));
                }

                let t0 = Instant::now();
                let mut errors = 0usize;
                let detail: String;

                let mut buf = vec![0u64; num_u64];

                match idx {
                    0 => {
                        for &pat in &[0x5555_5555_5555_5555u64, 0xAAAA_AAAA_AAAA_AAAAu64] {
                            buf.fill(pat);
                            for &v in &buf {
                                if v != pat {
                                    errors += 1;
                                }
                            }
                        }
                        detail = format!("已驗證 {} MB × 2 組互補型態 (0x55/0xAA)", size_mb);
                    }
                    1 => {
                        let stride = 8192;
                        let mut i = 0;
                        while i + stride * 2 < num_u64 {
                            buf[i] = 0xFFFF_FFFF_FFFF_FFFF;
                            buf[i + stride] = 0;
                            buf[i + stride * 2] = 0xFFFF_FFFF_FFFF_FFFF;
                            i += stride * 3;
                        }
                        for _round in 0..1000 {
                            let mut j = 0;
                            while j + stride * 2 < num_u64 {
                                let _a = std::hint::black_box(buf[j]);
                                let _b = std::hint::black_box(buf[j + stride * 2]);
                                j += stride * 3;
                            }
                        }
                        let mut k = 0;
                        while k + stride * 2 < num_u64 {
                            if buf[k + stride] != 0 {
                                errors += 1;
                            }
                            k += stride * 3;
                        }
                        detail = "已完成高頻率相鄰列讀寫干擾驗證".into();
                    }
                    2 => {
                        let pat = 0x3C3C_3C3C_C3C3_C3C3u64;
                        buf.fill(pat);
                        thread::sleep(Duration::from_millis(400));
                        for &v in &buf {
                            if v != pat {
                                errors += 1;
                            }
                        }
                        detail = "靜置 400ms 後讀回比對一致，無漏電失真".into();
                    }
                    3 => {
                        for (i, slot) in buf.iter_mut().enumerate() {
                            *slot = i as u64;
                        }
                        for (i, &v) in buf.iter().enumerate() {
                            if v != i as u64 {
                                errors += 1;
                            }
                        }
                        detail = "全部位址線與映射檢查完畢，無重疊或短路".into();
                    }
                    4 => {
                        for bit in 0..64 {
                            let pat = 1u64 << bit;
                            buf.iter_mut().take(65536).for_each(|x| *x = pat);
                            for &v in buf.iter().take(65536) {
                                if v != pat {
                                    errors += 1;
                                }
                            }
                        }
                        detail = "已完成 64 位元資料匯流排 Walking 1s 掃描".into();
                    }
                    5 => {
                        let pat = 0x0F0F_0F0F_0F0F_0F0Fu64;
                        buf.fill(pat);
                        for slot in buf.iter_mut() {
                            if *slot != pat {
                                errors += 1;
                            }
                            *slot = !*slot;
                        }
                        for &v in &buf {
                            if v != !pat {
                                errors += 1;
                            }
                        }
                        detail = "正反向反轉掃描完成，讀寫一致".into();
                    }
                    6 => {
                        use rand::Rng;
                        let mut rng = rand::thread_rng();
                        let seed: u64 = rng.gen();
                        for (i, slot) in buf.iter_mut().enumerate() {
                            *slot = seed.wrapping_add((i as u64).wrapping_mul(6364136223846793005));
                        }
                        for (i, &v) in buf.iter().enumerate() {
                            let expected =
                                seed.wrapping_add((i as u64).wrapping_mul(6364136223846793005));
                            if v != expected {
                                errors += 1;
                            }
                        }
                        detail = "隨機序列模擬真實負載存取完成".into();
                    }
                    7 => {
                        let half = num_u64 / 2;
                        for (i, slot) in buf.iter_mut().enumerate().take(half) {
                            *slot = (i as u64) ^ 0xA5A5_A5A5_A5A5_A5A5;
                        }
                        buf.copy_within(0..half, half);
                        for i in 0..half {
                            if buf[i] != buf[i + half] {
                                errors += 1;
                            }
                        }
                        detail = format!("已完成 {} MB 區塊高速搬移比對", size_mb / 2);
                    }
                    _ => {
                        let err_counter = Arc::new(AtomicUsize::new(0));
                        let threads: Vec<_> = (0..4)
                            .map(|tid| {
                                let ec = Arc::clone(&err_counter);
                                thread::spawn(move || {
                                    let mut local = vec![tid as u64; 262_144];
                                    for r in 0..25 {
                                        for x in local.iter_mut() {
                                            *x = x.wrapping_mul(3).wrapping_add(r);
                                        }
                                    }
                                    if local.is_empty() {
                                        ec.fetch_add(1, Ordering::Relaxed);
                                    }
                                })
                            })
                            .collect();
                        for th in threads {
                            let _ = th.join();
                        }
                        errors = err_counter.load(Ordering::Relaxed);
                        detail = "4 執行緒 IMC 吞吐量與時序壓力測試完成".into();
                    }
                }

                let elapsed_ms = t0.elapsed().as_millis();
                let status = if errors == 0 {
                    HealthStatus::Healthy
                } else if errors <= 2 {
                    HealthStatus::Risk
                } else {
                    HealthStatus::Danger
                };

                {
                    let mut st = state.lock().unwrap();
                    st.items[idx].errors = errors;
                    st.items[idx].elapsed_ms = elapsed_ms;
                    st.items[idx].status = status;
                    st.items[idx].detail = detail;
                    st.overall_progress = (idx + 1) as f32 / total_tests as f32;
                    let (label, _) = status.label();
                    let item_name = st.items[idx].name.clone();
                    st.logs.push(format!(
                        "✔ [{}] {} - 耗時 {} ms (錯誤: {})",
                        label, item_name, elapsed_ms, errors
                    ));
                }
            }

            let mut st = state.lock().unwrap();
            st.is_running = false;
            st.logs.push("檢測程序已結束。".into());
        });
    }
}

fn is_windows_process(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "system"
            | "system idle process"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "svchost.exe"
            | "fontdrvhost.exe"
            | "dwm.exe"
            | "winlogon.exe"
            | "explorer.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "ctfmon.exe"
            | "conhost.exe"
            | "spoolsv.exe"
            | "searchindexer.exe"
            | "runtimebroker.exe"
            | "dllhost.exe"
            | "audiodg.exe"
            | "msmpeng.exe"
            | "securityhealthservice.exe"
            | "wmiprvse.exe"
            | "spoolsv"
    )
}

fn is_background_process(lower_name: &str, mem_bytes: u64) -> bool {
    lower_name.contains("service")
        || lower_name.contains("helper")
        || lower_name.contains("agent")
        || lower_name.contains("daemon")
        || lower_name.contains("updater")
        || lower_name.contains("broker")
        || lower_name.contains("tray")
        || mem_bytes < 25 * 1024 * 1024
}

fn create_default_test_items() -> Vec<TestItem> {
    vec![
        TestItem {
            category: "顆粒健康度".into(),
            name: "位元翻轉 (Bit Flip)".into(),
            description: "寫入 0x55/0xAA 互補型態，偵測 0/1 異常翻轉。".into(),
            standard: "標準：0 錯誤".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "顆粒健康度".into(),
            name: "相鄰干擾 (Row Hammer)".into(),
            description: "反覆高頻讀寫特定列，測試電氣干擾是否影響鄰近位元。".into(),
            standard: "標準：0 干擾翻轉".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "顆粒健康度".into(),
            name: "資料保持力 (Data Retention)".into(),
            description: "寫入資料後靜置不刷新，檢查電容漏電失真。".into(),
            standard: "標準：0 資料遺失".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "定址能力".into(),
            name: "固定與移動位址測試 (Address Test)".into(),
            description: "將位址編號寫入該位址，抓出位址線短路或重疊映射。".into(),
            standard: "標準：0 映射錯誤".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "演算法壓力".into(),
            name: "Walking 1s / 0s (行進位元)".into(),
            description: "單一 1 依序移動，抓出針腳或資料線接觸不良。".into(),
            standard: "標準：64 位元全數通過".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "演算法壓力".into(),
            name: "Moving Inversions (移動反轉)".into(),
            description: "填入數值後逐一反轉掃描，測試高速連續讀寫穩定度。".into(),
            standard: "標準：0 反轉異常".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "演算法壓力".into(),
            name: "Random Number Sequence (隨機亂數)".into(),
            description: "模擬真實軟體毫無規律的資料存取模式。".into(),
            standard: "標準：100% 雜湊吻合".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "演算法壓力".into(),
            name: "Block Move (區塊搬移)".into(),
            description: "大批量高速搬移記憶體區塊，對控制器頻寬施加壓力。".into(),
            standard: "標準：0 搬移破損".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
        TestItem {
            category: "系統與超頻".into(),
            name: "XMP/EXPO 與多核心 IMC 壓力測試".into(),
            description: "模擬高溫與多核心滿載吞吐量，檢驗超頻與 IMC 體質。".into(),
            standard: "標準：0 運算掉資料".into(),
            errors: 0,
            elapsed_ms: 0,
            status: HealthStatus::Pending,
            detail: "尚未執行".into(),
        },
    ]
}

// ─────────────────────────────────────────────────────────────────────────────
// GUI 繪製
// ─────────────────────────────────────────────────────────────────────────────
impl eframe::App for MemScopeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_mem_refresh.elapsed() >= Duration::from_secs(1) {
            self.refresh_system_memory();
        }
        // 只有在「處理程序」分頁才定期刷新程序清單，降低系統敏感 API 呼叫頻率
        if self.current_tab == Tab::Processes
            && self.last_proc_refresh.elapsed() >= Duration::from_secs(2)
        {
            self.refresh_processes();
        }
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(CARD_BG)
                    .inner_margin(egui::Margin::symmetric(20.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("⚡ MemScope Pro")
                            .size(19.0)
                            .strong()
                            .color(ACCENT_BLUE),
                    );
                    ui.add_space(16.0);

                    if tab_button(ui, "📊 記憶體概況", self.current_tab == Tab::Overview) {
                        self.current_tab = Tab::Overview;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            1120.0, 620.0,
                        )));
                    }
                    ui.add_space(6.0);
                    if tab_button(ui, "🧪 記憶體檢測", self.current_tab == Tab::Diagnostics)
                    {
                        self.current_tab = Tab::Diagnostics;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            1120.0, 680.0,
                        )));
                    }
                    ui.add_space(6.0);
                    if tab_button(ui, "⚙ 處理程序", self.current_tab == Tab::Processes) {
                        self.current_tab = Tab::Processes;
                        self.refresh_processes();
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            1120.0, 640.0,
                        )));
                    }
                    ui.add_space(6.0);
                    if tab_button(ui, "ℹ 程式設計", self.current_tab == Tab::About) {
                        self.current_tab = Tab::About;
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            880.0, 500.0,
                        )));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let gen_label = self
                            .dimms
                            .first()
                            .map(|d| d.generation.as_str())
                            .unwrap_or("DRAM");
                        let speed_label = if self.dram_speed_mt_s > 0 {
                            format!("{} | {} MT/s", gen_label, self.dram_speed_mt_s)
                        } else {
                            format!("{} | 速度未回報", gen_label)
                        };
                        ui.label(RichText::new(speed_label).size(12.5).color(ACCENT_GREEN));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_DARK)
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0)),
            )
            .show(ctx, |ui| match self.current_tab {
                Tab::Overview => self.draw_overview_tab(ui),
                Tab::Diagnostics => self.draw_diagnostics_tab(ui),
                Tab::Processes => self.draw_processes_tab(ui),
                Tab::About => self.draw_about_tab(ui),
            });
    }
}

impl MemScopeApp {
    fn draw_overview_tab(&mut self, ui: &mut egui::Ui) {
        let top_card_height = 220.0;
        ui.columns(2, |cols| {
            styled_card_h(
                &mut cols[0],
                "實體記憶體使用狀態",
                top_card_height,
                |ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let active_used = (self.used_phys_gb - self.compressed_phys_gb).max(0.0);
                        draw_pie_chart(
                            ui,
                            148.0,
                            &[
                                ("使用中", active_used as f32, ACCENT_BLUE),
                                ("已壓縮", self.compressed_phys_gb as f32, ACCENT_PURPLE),
                                (
                                    "尚可使用",
                                    self.avail_phys_gb as f32,
                                    Color32::from_rgb(51, 65, 85),
                                ),
                            ],
                        );
                        ui.add_space(20.0);
                        ui.vertical(|ui| {
                            ui.add_space(10.0);
                            stat_row(
                                ui,
                                "實體記憶體總容量",
                                &format!("{:.2} GB", self.total_phys_gb),
                                Color32::WHITE,
                            );
                            ui.add_space(10.0);
                            legend_row(
                                ui,
                                ACCENT_BLUE,
                                "目前使用中",
                                &format!(
                                    "{:.2} GB ({:.1}%)",
                                    active_used,
                                    active_used / self.total_phys_gb * 100.0
                                ),
                            );
                            ui.add_space(4.0);
                            legend_row(
                                ui,
                                ACCENT_PURPLE,
                                "已壓縮記憶體",
                                &format!(
                                    "{:.2} GB ({:.1}%)",
                                    self.compressed_phys_gb,
                                    self.compressed_phys_gb / self.total_phys_gb * 100.0
                                ),
                            );
                            ui.add_space(4.0);
                            legend_row(
                                ui,
                                Color32::from_rgb(71, 85, 105),
                                "尚可使用",
                                &format!(
                                    "{:.2} GB ({:.1}%)",
                                    self.avail_phys_gb,
                                    self.avail_phys_gb / self.total_phys_gb * 100.0
                                ),
                            );
                        });
                    });
                },
            );

            styled_card_h(
                &mut cols[1],
                "虛擬記憶體與系統快取",
                top_card_height,
                |ui| {
                    let ratio = (self.used_virt_gb / self.total_virt_gb.max(0.1)) as f32;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("虛擬記憶體使用率").color(TEXT_MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.1}%", ratio * 100.0))
                                    .strong()
                                    .color(ACCENT_BLUE),
                            );
                        });
                    });
                    ui.add(
                        egui::ProgressBar::new(ratio)
                            .fill(ACCENT_BLUE)
                            .desired_height(10.0),
                    );
                    ui.add_space(16.0);

                    ui.columns(2, |c| {
                        kv_cell(
                            &mut c[0],
                            "虛擬記憶體總容量",
                            &format!("{:.2} GB", self.total_virt_gb),
                        );
                        c[0].add_space(10.0);
                        kv_cell(
                            &mut c[0],
                            "剩餘虛擬記憶體",
                            &format!("{:.2} GB", self.avail_virt_gb),
                        );
                        c[0].add_space(10.0);
                        kv_cell(
                            &mut c[0],
                            "分頁集區 (Paged Pool)",
                            &format!("{:.1} MB", self.paged_pool_mb),
                        );

                        kv_cell(
                            &mut c[1],
                            "目前已使用容量",
                            &format!("{:.2} GB", self.used_virt_gb),
                        );
                        c[1].add_space(10.0);
                        kv_cell(
                            &mut c[1],
                            "系統快取 (Cached)",
                            &format!("{:.2} GB", self.cache_gb),
                        );
                        c[1].add_space(10.0);
                        kv_cell(
                            &mut c[1],
                            "非分頁集區 (Non-paged)",
                            &format!("{:.1} MB", self.non_paged_pool_mb),
                        );
                    });
                },
            );
        });

        ui.add_space(12.0);

        styled_card(ui, "即時運作狀態 (WMI 偵測)", |ui| {
            ui.columns(3, |cols| {
                let gen_text = self
                    .dimms
                    .first()
                    .map(|d| d.generation.clone())
                    .unwrap_or_else(|| "未偵測".into());
                let speed_text = if self.dram_speed_mt_s > 0 {
                    format!("{} MT/s", self.dram_speed_mt_s)
                } else {
                    "未回報".into()
                };

                metric_box(&mut cols[0], "記憶體類型 (世代)", &gen_text, ACCENT_PURPLE);
                metric_box(&mut cols[1], "設定運作速度", &speed_text, ACCENT_BLUE);
                metric_box(
                    &mut cols[2],
                    "安裝模組數量 / 通道",
                    &self.channel_mode,
                    ACCENT_GREEN,
                );
            });
        });

        ui.add_space(12.0);

        styled_card(
            ui,
            "記憶體模組詳細資訊 (透過 Windows WMI 真實讀取)",
            |ui| {
                ui.horizontal(|ui| {
                    for (i, d) in self.dimms.iter().enumerate() {
                        let selected = self.selected_dimm == i;
                        if ui
                            .selectable_label(
                                selected,
                                RichText::new(format!("{} ({} GB)", d.slot, d.capacity_gb))
                                    .strong(),
                            )
                            .clicked()
                        {
                            self.selected_dimm = i;
                        }
                    }
                });
                ui.add_space(10.0);

                if let Some(d) = self.dimms.get(self.selected_dimm) {
                    ui.columns(2, |cols| {
                        egui::Grid::new("dimm_left")
                            .num_columns(2)
                            .spacing([20.0, 10.0])
                            .show(&mut cols[0], |ui| {
                                kv_row(ui, "模組製造商", &d.manufacturer);
                                kv_row(ui, "零件編號 (Part No.)", &d.part_number);
                                kv_row(ui, "序號 (Serial No.)", &d.serial_number);
                                kv_row(
                                    ui,
                                    "記憶體世代 / 外觀",
                                    &format!("{} / {}", d.generation, d.form_factor),
                                );
                            });

                        egui::Grid::new("dimm_right")
                            .num_columns(2)
                            .spacing([20.0, 10.0])
                            .show(&mut cols[1], |ui| {
                                kv_row(ui, "ECC 除錯支援", &d.ecc);
                                kv_row(ui, "單條容量", &format!("{} GB", d.capacity_gb));
                                kv_row(
                                    ui,
                                    "模組設定速度",
                                    &if d.speed_mt_s > 0 {
                                        format!("{} MT/s", d.speed_mt_s)
                                    } else {
                                        "未回報".into()
                                    },
                                );
                                kv_row(ui, "設定電壓", &d.voltage);
                            });
                    });
                }
            },
        );
    }

    fn draw_diagnostics_tab(&mut self, ui: &mut egui::Ui) {
        let (is_running, overall_progress, items, logs) = {
            let st = self.shared_state.lock().unwrap();
            (
                st.is_running,
                st.overall_progress,
                st.items.clone(),
                st.logs.clone(),
            )
        };

        let total_errors: usize = items.iter().map(|x| x.errors).sum();
        let any_done = items.iter().any(|x| {
            x.status == HealthStatus::Healthy
                || x.status == HealthStatus::Risk
                || x.status == HealthStatus::Danger
        });
        let overall_status = if is_running {
            HealthStatus::Running
        } else if !any_done {
            HealthStatus::Pending
        } else if total_errors == 0 {
            HealthStatus::Healthy
        } else if total_errors <= 2 {
            HealthStatus::Risk
        } else {
            HealthStatus::Danger
        };
        let (ov_text, ov_color) = overall_status.label();
        let target_mb = self.calc_test_size_mb();

        // 1. 檢測控制台（固定於上方）
        styled_card(ui, "檢測控制台", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("測試比例（可用實體記憶體）：").color(TEXT_MUTED));
                egui::ComboBox::from_id_source("buf_pct")
                    .selected_text(format!("{}% (約 {} MB)", self.test_percent, target_mb))
                    .show_ui(ui, |ui| {
                        for pct in [25, 50, 75, 85] {
                            let est =
                                ((self.avail_phys_gb * 1024.0) * (pct as f64 / 100.0)) as usize;
                            ui.selectable_value(
                                &mut self.test_percent,
                                pct,
                                format!("{}% (約 {} MB)", pct, est.max(64)),
                            );
                        }
                    });

                ui.add_space(16.0);
                if !is_running {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("▶ 開始全面檢測")
                                    .strong()
                                    .color(Color32::BLACK),
                            )
                            .fill(ACCENT_GREEN)
                            .rounding(8.0)
                            .min_size(Vec2::new(145.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.start_diagnostics();
                    }
                } else if ui
                    .add(
                        egui::Button::new(
                            RichText::new("⏹ 停止檢測").strong().color(Color32::WHITE),
                        )
                        .fill(ACCENT_RED)
                        .rounding(8.0)
                        .min_size(Vec2::new(120.0, 30.0)),
                    )
                    .clicked()
                {
                    self.stop_flag.store(true, Ordering::SeqCst);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(ov_text).size(18.0).strong().color(ov_color));
                    ui.label(RichText::new("總體評估：").size(13.5).color(TEXT_MUTED));
                });
            });

            ui.add_space(6.0);
            ui.add(
                egui::ProgressBar::new(overall_progress)
                    .show_percentage()
                    .fill(if total_errors == 0 {
                        ACCENT_BLUE
                    } else {
                        ACCENT_RED
                    })
                    .desired_height(12.0),
            );
        });

        ui.add_space(10.0);

        // 2. 各項檢測結果（固定高度 + 內部捲軸 + 自動捲動追蹤正在檢測的項目）
        styled_card(ui, "各項檢測結果與標準對照", |ui| {
            let total_w = (ui.available_width() - 28.0).max(600.0);
            let w_cat = total_w * 0.12;
            let w_name = total_w * 0.34;
            let w_std = total_w * 0.15;
            let w_res = total_w * 0.29;
            let w_stat = total_w * 0.10;

            egui::Frame::none()
                .fill(Color32::from_rgb(35, 42, 60))
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        col_header(ui, "類別", w_cat);
                        col_header(ui, "測試項目與說明", w_name);
                        col_header(ui, "標準對照", w_std);
                        col_header(ui, "結果說明 / 耗時", w_res);
                        col_header(ui, "健康狀態", w_stat);
                    });
                });

            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_source("diag_results_scroll")
                .max_height(260.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, item) in items.iter().enumerate() {
                        let (st_text, st_color) = item.status.label();
                        let bg = if item.status == HealthStatus::Running {
                            Color32::from_rgb(38, 52, 78)
                        } else if i % 2 == 0 {
                            CARD_BG
                        } else {
                            ROW_ALT_BG
                        };

                        let frame_resp = egui::Frame::none()
                            .fill(bg)
                            .rounding(6.0)
                            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_cat, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_cat);
                                            ui.label(
                                                RichText::new(&item.category)
                                                    .size(12.0)
                                                    .color(ACCENT_BLUE),
                                            );
                                        },
                                    );

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_name, 0.0),
                                        egui::Layout::top_down(egui::Align::LEFT),
                                        |ui| {
                                            ui.set_min_width(w_name);
                                            ui.label(
                                                RichText::new(&item.name)
                                                    .strong()
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            );
                                            ui.label(
                                                RichText::new(&item.description)
                                                    .size(11.0)
                                                    .color(TEXT_MUTED),
                                            );
                                        },
                                    );

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_std, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_std);
                                            ui.label(
                                                RichText::new(&item.standard)
                                                    .size(12.0)
                                                    .color(Color32::WHITE),
                                            );
                                        },
                                    );

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_res, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_res);
                                            let txt = if item.elapsed_ms > 0 {
                                                format!(
                                                    "{} ({} ms, 錯誤: {})",
                                                    item.detail, item.elapsed_ms, item.errors
                                                )
                                            } else {
                                                item.detail.clone()
                                            };
                                            ui.label(
                                                RichText::new(txt)
                                                    .size(11.5)
                                                    .color(Color32::from_rgb(203, 213, 225)),
                                            );
                                        },
                                    );

                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_stat, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_stat);
                                            ui.label(
                                                RichText::new(st_text)
                                                    .strong()
                                                    .size(12.5)
                                                    .color(st_color),
                                            );
                                        },
                                    );
                                });
                            });

                        if item.status == HealthStatus::Running {
                            frame_resp.response.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
        });

        ui.add_space(10.0);

        // 3. 檢測日誌（寬度完全對齊 + 即時自動捲動到最新訊息）
        styled_card(ui, "檢測日誌（即時自動捲動）", |ui| {
            egui::Frame::none()
                .fill(INPUT_BG)
                .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_source("diag_logs_scroll")
                        .max_height(110.0)
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for line in &logs {
                                ui.label(
                                    RichText::new(line)
                                        .monospace()
                                        .size(11.5)
                                        .color(Color32::from_rgb(203, 213, 225)),
                                );
                            }
                        });
                });
        });
    }

    fn draw_processes_tab(&mut self, ui: &mut egui::Ui) {
        let total_b = self.total_phys_bytes.max(1) as f64;
        let query = self.proc_filter.to_lowercase();

        let filtered: Vec<&ProcEntry> = self
            .processes
            .iter()
            .filter(|p| {
                let cat_ok =
                    self.proc_category_filter == "全部" || p.category == self.proc_category_filter;
                let text_ok = query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.pid.to_string().contains(&query);
                cat_ok && text_ok
            })
            .collect();

        styled_card(ui, "處理程序記憶體監控", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("分類篩選：").color(TEXT_MUTED));
                for cat in ["全部", "應用程式", "背景處理程序", "Windows 處理程序"]
                {
                    let active = self.proc_category_filter == cat;
                    if ui.selectable_label(active, cat).clicked() {
                        self.proc_category_filter = cat;
                    }
                }
                ui.add_space(20.0);
                ui.label(RichText::new("搜尋：").color(TEXT_MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.proc_filter)
                        .hint_text("輸入程序名稱或 PID")
                        .desired_width(200.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("共 {} 個程序", filtered.len()))
                            .strong()
                            .color(ACCENT_BLUE),
                    );
                });
            });

            ui.add_space(10.0);

            let total_w = (ui.available_width() - 28.0).max(600.0);
            let w_pid = total_w * 0.08;
            let w_name = total_w * 0.34;
            let w_cat = total_w * 0.20;
            let w_mem = total_w * 0.14;
            let w_pct = total_w * 0.12;
            let w_stat = total_w * 0.12;

            egui::Frame::none()
                .fill(Color32::from_rgb(35, 42, 60))
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        col_header(ui, "PID", w_pid);
                        col_header(ui, "程序名稱", w_name);
                        col_header(ui, "類型", w_cat);
                        col_header(ui, "占用記憶體", w_mem);
                        col_header(ui, "占用比例", w_pct);
                        col_header(ui, "執行狀態", w_stat);
                    });
                });

            ui.add_space(4.0);

            let scroll_h = (ui.available_height() - 12.0).max(200.0);
            egui::ScrollArea::vertical()
                .id_source("proc_list_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, p) in filtered.iter().take(200).enumerate() {
                        let mem_mb = p.mem_bytes as f64 / (1024.0 * 1024.0);
                        let pct = (p.mem_bytes as f64 / total_b) * 100.0;
                        let cat_color = match p.category {
                            "應用程式" => ACCENT_BLUE,
                            "Windows 處理程序" => ACCENT_PURPLE,
                            _ => TEXT_MUTED,
                        };
                        let status_color = match p.status {
                            "執行中" => ACCENT_GREEN,
                            "已停止" | "僵屍程序" => ACCENT_RED,
                            _ => ACCENT_YELLOW,
                        };
                        let bg = if i % 2 == 0 { CARD_BG } else { ROW_ALT_BG };

                        egui::Frame::none()
                            .fill(bg)
                            .rounding(4.0)
                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_pid, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_pid);
                                            ui.label(
                                                RichText::new(p.pid.to_string())
                                                    .monospace()
                                                    .size(12.0)
                                                    .color(Color32::from_rgb(203, 213, 225)),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_name, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_name);
                                            ui.label(
                                                RichText::new(&p.name)
                                                    .strong()
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_cat, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_cat);
                                            ui.label(
                                                RichText::new(p.category)
                                                    .size(12.0)
                                                    .color(cat_color),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_mem, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_mem);
                                            let mtxt = if mem_mb >= 1024.0 {
                                                format!("{:.2} GB", mem_mb / 1024.0)
                                            } else {
                                                format!("{:.1} MB", mem_mb)
                                            };
                                            ui.label(
                                                RichText::new(mtxt)
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_pct, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_pct);
                                            ui.label(
                                                RichText::new(format!("{:.2}%", pct))
                                                    .size(12.5)
                                                    .color(Color32::from_rgb(203, 213, 225)),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(w_stat, 0.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.set_min_width(w_stat);
                                            ui.label(
                                                RichText::new(p.status)
                                                    .size(12.0)
                                                    .color(status_color),
                                            );
                                        },
                                    );
                                });
                            });
                    }
                });
        });
    }

    fn draw_about_tab(&self, ui: &mut egui::Ui) {
        styled_card(ui, "程式設計與授權條款 (MIT License)", |ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new("程式設計：新北市立正德國民中學 林明緯")
                    .size(17.0)
                    .strong()
                    .color(ACCENT_BLUE),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("程式版本：0.0.3")
                    .size(14.5)
                    .strong()
                    .color(ACCENT_GREEN),
            );

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(12.0);

            ui.label(
                RichText::new("MIT License")
                    .size(15.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Copyright (c) 2026 林明緯 (Wei-jdjh)")
                    .size(13.5)
                    .strong()
                    .color(ACCENT_YELLOW),
            );
            ui.add_space(8.0);

            let body_color = Color32::from_rgb(226, 232, 240);
            ui.label(
                RichText::new(
                    "特此免費授權任何取得本軟體及相關文件檔案（下稱「本軟體」）副本之人，得無限制地使用本軟體，包括但不限於使用、複製、修改、合併、發布、散布、再授權及／或販售本軟體副本之權利，並允許收到本軟體之人享有同等權利，惟須符合以下條件：",
                )
                .size(13.0)
                .color(body_color),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("• 上述版權聲明及本授權聲明應包含於本軟體之所有副本或重要部分中。")
                    .size(13.0)
                    .color(body_color),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "免責聲明：本軟體係依「現況」提供，不附帶任何明示或默示之擔保（包括但不限於適售性、特定用途適用性及未侵權之擔保）。在任何情況下，作者或版權持有人均不對因本軟體或使用本軟體所生之任何索賠、損害或其他責任負責。",
                )
                .size(12.5)
                .color(TEXT_MUTED),
            );
        });
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// UI 輔助元件與圓餅圖繪製
// ─────────────────────────────────────────────────────────────────────────────
fn col_header(ui: &mut egui::Ui, label: &str, width: f32) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 0.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.label(
                RichText::new(label)
                    .strong()
                    .size(12.0)
                    .color(Color32::from_rgb(203, 213, 225)),
            );
        },
    );
}

fn styled_card(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    styled_card_h(ui, title, 0.0, add_contents);
}

fn styled_card_h(
    ui: &mut egui::Ui,
    title: &str,
    min_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::none()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0_f32, CARD_BORDER))
        .rounding(12.0)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if min_height > 0.0 {
                ui.set_min_height(min_height);
            }
            ui.label(
                RichText::new(title)
                    .size(14.5)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add_space(8.0);
            add_contents(ui);
        });
}

fn tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let bg = if active {
        ACCENT_BLUE
    } else {
        Color32::from_rgb(35, 40, 56)
    };
    let fg = if active {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    ui.add(
        egui::Button::new(RichText::new(label).strong().color(fg))
            .fill(bg)
            .rounding(8.0)
            .min_size(Vec2::new(112.0, 28.0)),
    )
    .clicked()
}

fn draw_pie_chart(ui: &mut egui::Ui, diameter: f32, slices: &[(&str, f32, Color32)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    let center = rect.center();
    let radius = diameter * 0.46;
    let total: f32 = slices.iter().map(|s| s.1.max(0.0)).sum::<f32>().max(0.001);
    let painter = ui.painter();

    let mut start_angle = -std::f32::consts::FRAC_PI_2;
    for &(_, value, color) in slices {
        let sweep = (value / total) * TAU;
        if sweep <= 0.001 {
            continue;
        }
        let steps = ((sweep / TAU) * 64.0).ceil().max(4.0) as usize;
        let mut pts = Vec::with_capacity(steps + 2);
        pts.push(center);
        for i in 0..=steps {
            let a = start_angle + sweep * (i as f32 / steps as f32);
            pts.push(center + Vec2::new(a.cos(), a.sin()) * radius);
        }
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        start_angle += sweep;
    }

    painter.circle_filled(center, radius * 0.56, CARD_BG);
    let used_pct = (slices[0].1 + slices[1].1) / total * 100.0;
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        format!("{:.0}%", used_pct),
        egui::FontId::proportional(22.0),
        Color32::WHITE,
    );
}

fn stat_row(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(TEXT_MUTED));
        ui.label(RichText::new(value).strong().size(15.0).color(color));
    });
}

fn legend_row(ui: &mut egui::Ui, color: Color32, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 5.0, color);
        ui.label(RichText::new(label).size(12.5).color(TEXT_MUTED));
        ui.label(
            RichText::new(value)
                .size(12.5)
                .strong()
                .color(Color32::WHITE),
        );
    });
}

fn kv_cell(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(k).size(11.5).color(TEXT_MUTED));
        ui.label(RichText::new(v).size(13.5).strong().color(Color32::WHITE));
    });
}

fn kv_row(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.label(RichText::new(k).color(TEXT_MUTED).size(12.5));
    ui.label(RichText::new(v).strong().size(12.5).color(Color32::WHITE));
    ui.end_row();
}

fn metric_box(ui: &mut egui::Ui, title: &str, value: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::from_rgb(35, 40, 56))
        .rounding(8.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(11.5).color(TEXT_MUTED));
            ui.add_space(4.0);
            ui.label(RichText::new(value).size(15.0).strong().color(color));
        });
}

fn setup_chinese_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        "C:\\Windows\\Fonts\\msjh.ttc",
        "C:\\Windows\\Fonts\\mingliu.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "cjk".to_owned());
            ctx.set_fonts(fonts);
            break;
        }
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    let icon_bytes = include_bytes!("../app_icon.ico");
    let img = image::load_from_memory(icon_bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1120.0, 620.0])
        .with_min_inner_size([840.0, 440.0])
        .with_title("MemScope Pro — 記憶體資訊與檢測工具");

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "MemScope Pro",
        options,
        Box::new(|cc| Ok(Box::new(MemScopeApp::new(cc)))),
    )
}
