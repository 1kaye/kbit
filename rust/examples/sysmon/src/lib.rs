#![forbid(unsafe_code)]

use core::cmp::Ordering;
use core::fmt::Write as _;
use kbit_core::{
    BtnStyle, Canvas, FONT_H, Grid, LabelStr, Rect, SmallStr, TableCol, TableSort, TableState,
    Theme, UiFrame, VERSION_STR, draw, font, kfmt,
};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};

pub const HISTORY_LEN: usize = 60;
pub const SNAP_PATH: &str = "/tmp/sysmon_snap.png";
pub const INTERVAL_MS: [i64; 3] = [500, 1000, 2000];
pub const INTERVAL_LABELS: [&str; 3] = ["0.5s", "1s", "2s"];
pub const TABS: [&str; 3] = ["Overview", "Processes", "System"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTicks {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuTicks {
    pub fn total(self) -> u64 {
        self.user
            .saturating_add(self.nice)
            .saturating_add(self.system)
            .saturating_add(self.idle)
            .saturating_add(self.iowait)
            .saturating_add(self.irq)
            .saturating_add(self.softirq)
            .saturating_add(self.steal)
    }

    pub fn busy(self) -> u64 {
        self.total()
            .saturating_sub(self.idle)
            .saturating_sub(self.iowait)
    }

    pub fn usage_since(self, prev: Self) -> f32 {
        let dt = self.total().saturating_sub(prev.total());
        if dt == 0 {
            return 0.0;
        }
        let db = self.busy().saturating_sub(prev.busy());
        ((db as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) as f32
    }
}

#[derive(Clone, Debug, Default)]
pub struct StatSnapshot {
    pub total: CpuTicks,
    pub cores: Vec<CpuTicks>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemInfo {
    pub total_kib: u64,
    pub free_kib: u64,
    pub available_kib: u64,
    pub buffers_kib: u64,
    pub cached_kib: u64,
    pub swap_total_kib: u64,
    pub swap_free_kib: u64,
}

impl MemInfo {
    pub fn used_kib(self) -> u64 {
        if self.available_kib > 0 && self.available_kib <= self.total_kib {
            self.total_kib.saturating_sub(self.available_kib)
        } else {
            self.total_kib
                .saturating_sub(self.free_kib)
                .saturating_sub(self.buffers_kib)
                .saturating_sub(self.cached_kib)
        }
    }

    pub fn buf_cache_kib(self) -> u64 {
        self.buffers_kib.saturating_add(self.cached_kib)
    }

    pub fn swap_used_kib(self) -> u64 {
        self.swap_total_kib.saturating_sub(self.swap_free_kib)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LoadAvg {
    pub one: f32,
    pub five: f32,
    pub fifteen: f32,
}

#[derive(Clone, Debug, Default)]
pub struct ProcEntry {
    pub pid: i32,
    pub name: String,
    pub state: char,
    pub threads: u32,
    pub rss_kib: u64,
    pub cpu_jiffies: u64,
    pub cpu_pct: f32,
}

#[derive(Clone, Debug, Default)]
pub struct ProcDetail {
    pub pid: i32,
    pub name: String,
    pub state: char,
    pub threads: u32,
    pub rss_kib: u64,
    pub cpu_pct: f32,
    pub cmdline: String,
}

#[derive(Clone, Debug)]
pub struct RingHist {
    samples: [f32; HISTORY_LEN],
    head: usize,
    pub len: usize,
}

impl Default for RingHist {
    fn default() -> Self {
        Self {
            samples: [0.0; HISTORY_LEN],
            head: 0,
            len: 0,
        }
    }
}

impl RingHist {
    pub fn push(&mut self, val: f32) {
        let v = if val.is_finite() {
            val.clamp(0.0, 100.0)
        } else {
            0.0
        };
        if self.len < HISTORY_LEN {
            self.samples[(self.head + self.len) % HISTORY_LEN] = v;
            self.len += 1;
        } else {
            self.samples[self.head] = v;
            self.head = (self.head + 1) % HISTORY_LEN;
        }
    }

    pub fn clear(&mut self) {
        self.samples = [0.0; HISTORY_LEN];
        self.head = 0;
        self.len = 0;
    }

    pub fn get(&self, idx: usize) -> f32 {
        self.samples[(self.head + idx) % HISTORY_LEN]
    }

    pub fn stats(&self) -> (f32, f32) {
        if self.len == 0 {
            return (0.0, 0.0);
        }
        let mut sum = 0.0f64;
        let mut peak = 0.0f32;
        for i in 0..self.len {
            let v = self.get(i);
            sum += v as f64;
            if v > peak {
                peak = v;
            }
        }
        ((sum / self.len as f64) as f32, peak)
    }
}

pub fn parse_cpu_ticks(line: &str) -> Option<CpuTicks> {
    let mut it = line.split_ascii_whitespace();
    let _label = it.next()?;
    let user = it.next()?.parse().ok()?;
    let nice = it.next()?.parse().ok()?;
    let system = it.next()?.parse().ok()?;
    let idle = it.next()?.parse().ok()?;
    let iowait = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let irq = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let softirq = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let steal = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Some(CpuTicks {
        user,
        nice,
        system,
        idle,
        iowait,
        irq,
        softirq,
        steal,
    })
}

pub fn parse_proc_stat_file(text: &str) -> Option<StatSnapshot> {
    let mut snap = StatSnapshot::default();
    let mut found_total = false;
    for line in text.lines() {
        if line.starts_with("cpu ") {
            snap.total = parse_cpu_ticks(line)?;
            found_total = true;
        } else if let Some(rest) = line.strip_prefix("cpu")
            && rest.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && let Some(t) = parse_cpu_ticks(line)
        {
            snap.cores.push(t);
        } else if found_total && !line.starts_with("cpu") {
            break;
        }
    }
    if found_total { Some(snap) } else { None }
}

pub fn parse_meminfo(text: &str) -> MemInfo {
    let mut m = MemInfo::default();
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let Some(val) = rest
            .split_ascii_whitespace()
            .next()
            .and_then(|s| s.parse::<u64>().ok())
        else {
            continue;
        };
        match key {
            "MemTotal" => m.total_kib = val,
            "MemFree" => m.free_kib = val,
            "MemAvailable" => m.available_kib = val,
            "Buffers" => m.buffers_kib = val,
            "Cached" => m.cached_kib = val,
            "SwapTotal" => m.swap_total_kib = val,
            "SwapFree" => m.swap_free_kib = val,
            _ => {}
        }
    }
    m
}

pub fn parse_loadavg(text: &str) -> LoadAvg {
    let mut it = text.split_ascii_whitespace();
    LoadAvg {
        one: it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
        five: it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
        fifteen: it.next().and_then(|s| s.parse().ok()).unwrap_or(0.0),
    }
}

pub fn parse_uptime_secs(text: &str) -> u64 {
    text.split_ascii_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v as u64)
        .unwrap_or(0)
}

pub fn parse_pid_stat(text: &str, page_size_bytes: u64) -> Option<ProcEntry> {
    let lparen = text.find('(')?;
    let rparen = text.rfind(')')?;
    if rparen <= lparen {
        return None;
    }
    let pid: i32 = text[..lparen].trim().parse().ok()?;
    let name = text[lparen + 1..rparen].to_string();
    let tail = text.get(rparen + 1..)?;
    let mut state = '?';
    let mut utime = 0u64;
    let mut stime = 0u64;
    let mut threads = 1u32;
    let mut rss_pages = 0u64;
    let mut count = 0usize;
    for (idx, tok) in tail.split_ascii_whitespace().enumerate() {
        count = idx + 1;
        match idx {
            0 => state = tok.chars().next().unwrap_or('?'),
            11 => utime = tok.parse().ok()?,
            12 => stime = tok.parse().ok()?,
            17 => threads = tok.parse::<i64>().ok()?.max(0) as u32,
            21 => {
                rss_pages = tok.parse::<i64>().ok()?.max(0) as u64;
                break;
            }
            _ => {}
        }
    }
    if count < 22 {
        return None;
    }
    let rss_kib = rss_pages.saturating_mul(page_size_bytes) / 1024;
    Some(ProcEntry {
        pid,
        name,
        state,
        threads,
        rss_kib,
        cpu_jiffies: utime.saturating_add(stime),
        cpu_pct: 0.0,
    })
}

pub fn parse_vmrss_kib(status_text: &str) -> Option<u64> {
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return rest
                .split_ascii_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
        }
    }
    None
}

pub fn parse_cmdline(bytes: &[u8]) -> String {
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == 0 {
        end -= 1;
    }
    if end == 0 {
        return String::new();
    }
    let max_len = end.min(4096);
    let mut out = String::with_capacity(max_len);
    for &b in &bytes[..max_len] {
        if b == 0 {
            out.push(' ');
        } else if b.is_ascii_control() && b != b'\t' {
            out.push('?');
        } else if b.is_ascii() {
            out.push(b as char);
        } else {
            out.push('.');
        }
    }
    if end > max_len {
        out.push_str(" ...");
    }
    out.trim().to_string()
}

fn detect_page_size_bytes() -> u64 {
    if let Ok(file) = File::open("/proc/self/smaps") {
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("KernelPageSize:")
                && let Some(kib) = rest
                    .split_ascii_whitespace()
                    .next()
                    .and_then(|s| s.parse::<u64>().ok())
                && kib > 0
            {
                return kib.saturating_mul(1024);
            }
        }
    }
    4096
}

fn read_cmdline_for_pid(pid: i32) -> String {
    let path = format!("/proc/{pid}/cmdline");
    match fs::read(path) {
        Ok(bytes) => {
            let s = parse_cmdline(&bytes);
            if s.is_empty() {
                "(kernel thread / empty cmdline)".to_string()
            } else {
                s
            }
        }
        Err(_) => "(unreadable)".to_string(),
    }
}

fn read_vmrss_for_pid(pid: i32) -> Option<u64> {
    let path = format!("/proc/{pid}/status");
    let text = fs::read_to_string(path).ok()?;
    parse_vmrss_kib(&text)
}

pub fn format_kib_short(kib: u64) -> SmallStr<32> {
    let mut buf = SmallStr::<32>::new();
    if kib >= 1024 * 1024 {
        let _ = write!(buf, "{:.2} GiB", kib as f64 / (1024.0 * 1024.0));
    } else if kib >= 1024 {
        let _ = write!(buf, "{:.1} MiB", kib as f64 / 1024.0);
    } else {
        let _ = write!(buf, "{kib} KiB");
    }
    buf
}

pub fn format_uptime(secs: u64) -> SmallStr<32> {
    let days = secs / 86400;
    let hrs = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    let s = secs % 60;
    let mut buf = SmallStr::<32>::new();
    if days > 0 {
        let _ = write!(buf, "{days}d {hrs:02}:{mins:02}:{s:02}");
    } else {
        let _ = write!(buf, "{hrs:02}:{mins:02}:{s:02}");
    }
    buf
}

fn state_desc(ch: char) -> &'static str {
    match ch {
        'R' => "R (running)",
        'S' => "S (sleeping)",
        'D' => "D (disk wait)",
        'Z' => "Z (zombie)",
        'T' => "T (stopped)",
        't' => "t (tracing)",
        'I' => "I (idle)",
        _ => "? (other)",
    }
}

fn cpu_color(pct: f32, theme: Theme) -> u32 {
    if pct >= 80.0 {
        theme.red
    } else if pct >= 50.0 {
        theme.amber
    } else {
        theme.green
    }
}

fn compare_procs(a: &ProcEntry, b: &ProcEntry, sort: TableSort) -> Ordering {
    let cmp = match sort.sort_col {
        0 => a.pid.cmp(&b.pid),
        1 => a
            .name
            .bytes()
            .map(|x| x.to_ascii_lowercase())
            .cmp(b.name.bytes().map(|x| x.to_ascii_lowercase()))
            .then_with(|| a.pid.cmp(&b.pid)),
        2 => a.state.cmp(&b.state).then_with(|| a.pid.cmp(&b.pid)),
        3 => a.threads.cmp(&b.threads).then_with(|| a.pid.cmp(&b.pid)),
        4 => a.rss_kib.cmp(&b.rss_kib).then_with(|| a.pid.cmp(&b.pid)),
        _ => a
            .cpu_pct
            .total_cmp(&b.cpu_pct)
            .then_with(|| a.rss_kib.cmp(&b.rss_kib))
            .then_with(|| a.pid.cmp(&b.pid)),
    };
    if sort.sort_desc { cmp.reverse() } else { cmp }
}

fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len()).any(|w| {
        w.iter()
            .zip(nb.iter())
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    })
}

pub struct Telemetry {
    pub kernel: String,
    pub page_size_bytes: u64,
    prev_stat: Option<StatSnapshot>,
    prev_proc_ticks: HashMap<i32, u64>,
    pub cpu_total_pct: f32,
    pub core_pcts: Vec<f32>,
    pub history: RingHist,
    pub mem: MemInfo,
    pub load: LoadAvg,
    pub uptime_secs: u64,
    pub procs: Vec<ProcEntry>,
    pub top_mem_text: String,
    pub sample_count: u64,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl Telemetry {
    pub fn new() -> Self {
        let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        Self {
            kernel,
            page_size_bytes: detect_page_size_bytes(),
            prev_stat: None,
            prev_proc_ticks: HashMap::new(),
            cpu_total_pct: 0.0,
            core_pcts: Vec::new(),
            history: RingHist::default(),
            mem: MemInfo::default(),
            load: LoadAvg::default(),
            uptime_secs: 0,
            procs: Vec::new(),
            top_mem_text: String::new(),
            sample_count: 0,
        }
    }

    pub fn sample(&mut self) {
        let mut total_delta_jiffies = 0u64;
        let mut ncpus = self.core_pcts.len().max(1);

        if let Ok(stat_txt) = fs::read_to_string("/proc/stat")
            && let Some(cur) = parse_proc_stat_file(&stat_txt)
        {
            ncpus = cur.cores.len().max(1);
            if let Some(prev) = &self.prev_stat {
                total_delta_jiffies = cur.total.total().saturating_sub(prev.total.total());
                self.cpu_total_pct = cur.total.usage_since(prev.total);
                self.history.push(self.cpu_total_pct);
                self.core_pcts.resize(cur.cores.len(), 0.0);
                for (i, c) in cur.cores.iter().enumerate() {
                    let p = prev.cores.get(i).copied().unwrap_or(*c);
                    self.core_pcts[i] = c.usage_since(p);
                }
            } else {
                self.core_pcts.resize(cur.cores.len(), 0.0);
            }
            self.prev_stat = Some(cur);
        }

        if let Ok(mem_txt) = fs::read_to_string("/proc/meminfo") {
            self.mem = parse_meminfo(&mem_txt);
        }
        if let Ok(load_txt) = fs::read_to_string("/proc/loadavg") {
            self.load = parse_loadavg(&load_txt);
        }
        if let Ok(up_txt) = fs::read_to_string("/proc/uptime") {
            self.uptime_secs = parse_uptime_secs(&up_txt);
        }

        let mut next_procs = Vec::with_capacity(self.procs.len().max(64));
        let mut next_ticks = HashMap::with_capacity(self.prev_proc_ticks.len().max(64));
        if let Ok(entries) = fs::read_dir("/proc") {
            for ent in entries.flatten() {
                let fname = ent.file_name();
                let Some(s) = fname.to_str() else {
                    continue;
                };
                if !s.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let Ok(pid) = s.parse::<i32>() else {
                    continue;
                };
                let Ok(stat_txt) = fs::read_to_string(ent.path().join("stat")) else {
                    continue;
                };
                let Some(mut p) = parse_pid_stat(&stat_txt, self.page_size_bytes) else {
                    continue;
                };
                if total_delta_jiffies > 0
                    && let Some(&prev_j) = self.prev_proc_ticks.get(&pid)
                {
                    let dj = p.cpu_jiffies.saturating_sub(prev_j);
                    let pct = (dj as f64 / total_delta_jiffies as f64) * (ncpus as f64) * 100.0;
                    p.cpu_pct = pct.clamp(0.0, ncpus as f64 * 100.0) as f32;
                }
                next_ticks.insert(pid, p.cpu_jiffies);
                next_procs.push(p);
            }
        }
        self.prev_proc_ticks = next_ticks;
        self.procs = next_procs;
        self.rebuild_top_mem();
        self.sample_count = self.sample_count.saturating_add(1);
    }

    fn rebuild_top_mem(&mut self) {
        let mut idxs: Vec<usize> = (0..self.procs.len()).collect();
        idxs.sort_by(|&a, &b| {
            self.procs[b]
                .rss_kib
                .cmp(&self.procs[a].rss_kib)
                .then_with(|| self.procs[a].pid.cmp(&self.procs[b].pid))
        });
        let mut out = String::with_capacity(512);
        out.push_str("  PID       RSS    CPU%  NAME\n");
        out.push_str("-----  --------  ------  --------------------\n");
        for &idx in idxs.iter().take(10) {
            let p = &self.procs[idx];
            let rss = format_kib_short(p.rss_kib);
            let _ = writeln!(
                out,
                "{:>5}  {:>8}  {:>5.1}%  {}",
                p.pid,
                rss.as_str(),
                p.cpu_pct,
                p.name
            );
        }
        self.top_mem_text = out;
    }

    pub fn inspect_pid(&self, entry: &ProcEntry) -> ProcDetail {
        let rss_kib = read_vmrss_for_pid(entry.pid).unwrap_or(entry.rss_kib);
        ProcDetail {
            pid: entry.pid,
            name: entry.name.clone(),
            state: entry.state,
            threads: entry.threads,
            rss_kib,
            cpu_pct: entry.cpu_pct,
            cmdline: read_cmdline_for_pid(entry.pid),
        }
    }
}

pub struct SysmonState {
    pub tel: Telemetry,
    pub active_tab: usize,
    pub paused: bool,
    pub interval_idx: usize,
    pub overview_split: f32,
    pub system_split: f32,

    pub filter: String,
    last_filter: String,
    last_sort: TableSort,
    last_sample_gen: u64,
    pub filtered_order: Vec<usize>,
    cols: [TableCol<'static>; 6],
    pub sort: TableSort,
    table_scroll: i32,
    table_scroll_x: i32,
    pub selected_row: i32,

    pub detail: Option<ProcDetail>,
    detail_scroll: i32,
    top_mem_scroll: i32,
    sys_acc_open: bool,

    pub pending_snap: bool,
}

impl SysmonState {
    pub fn new(mut tel: Telemetry) -> Self {
        tel.sample();
        let sort = TableSort {
            sort_col: 5,
            sort_desc: true,
        };
        let mut st = Self {
            tel,
            active_tab: 0,
            paused: false,
            interval_idx: 1,
            overview_split: 0.50,
            system_split: 0.46,

            filter: String::new(),
            last_filter: String::new(),
            last_sort: sort,
            last_sample_gen: 0,
            filtered_order: Vec::new(),
            cols: [
                TableCol {
                    label: "PID",
                    width: 72.0,
                    min_width: 56.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Name",
                    width: 190.0,
                    min_width: 90.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "State",
                    width: 62.0,
                    min_width: 48.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "Thr",
                    width: 54.0,
                    min_width: 42.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "RSS",
                    width: 104.0,
                    min_width: 76.0,
                    resizable: true,
                    sortable: true,
                },
                TableCol {
                    label: "CPU%",
                    width: 84.0,
                    min_width: 64.0,
                    resizable: true,
                    sortable: true,
                },
            ],
            sort,
            table_scroll: 0,
            table_scroll_x: 0,
            selected_row: 0,

            detail: None,
            detail_scroll: 0,
            top_mem_scroll: 0,
            sys_acc_open: true,

            pending_snap: false,
        };
        st.ensure_filtered_sorted();
        st
    }

    pub fn interval_ms(&self) -> i64 {
        INTERVAL_MS[self.interval_idx.min(INTERVAL_MS.len() - 1)]
    }

    pub fn ensure_filtered_sorted(&mut self) {
        if self.last_sample_gen == self.tel.sample_count
            && self.last_sort == self.sort
            && self.last_filter == self.filter
        {
            return;
        }
        let q = self.filter.trim();
        let mut order = Vec::with_capacity(self.tel.procs.len());
        let mut pid_buf = SmallStr::<16>::new();
        for (i, p) in self.tel.procs.iter().enumerate() {
            if q.is_empty() {
                order.push(i);
                continue;
            }
            let pid_s = kfmt!(&mut pid_buf, "{}", p.pid);
            if pid_s.contains(q) || contains_ascii_ci(&p.name, q) {
                order.push(i);
            }
        }
        let procs = &self.tel.procs;
        let sort = self.sort;
        order.sort_by(|&a, &b| compare_procs(&procs[a], &procs[b], sort));
        self.filtered_order = order;
        self.last_sample_gen = self.tel.sample_count;
        self.last_sort = self.sort;
        self.last_filter.clear();
        self.last_filter.push_str(&self.filter);
        if self.filtered_order.is_empty() {
            self.selected_row = -1;
        } else if self.selected_row < 0 {
            self.selected_row = 0;
        } else if (self.selected_row as usize) >= self.filtered_order.len() {
            self.selected_row = (self.filtered_order.len() - 1) as i32;
        }
    }

    pub fn open_selected_detail(&mut self) {
        if self.selected_row < 0 {
            return;
        }
        let Some(&idx) = self.filtered_order.get(self.selected_row as usize) else {
            return;
        };
        if let Some(entry) = self.tel.procs.get(idx) {
            self.detail = Some(self.tel.inspect_pid(entry));
            self.detail_scroll = 0;
        }
    }
}

fn draw_cpu_chart(frame: &mut UiFrame<'_, '_>, app: &SysmonState, h_log: i32) {
    let sc = frame.scale();
    let theme = frame.theme;
    let Some(cs) = frame.canvas_begin("cpu_chart", 0, h_log * sc) else {
        return;
    };
    let (avg, peak) = app.tel.history.stats();
    let mut hud = LabelStr::new();
    let hud_s = kfmt!(
        &mut hud,
        "CPU {:>5.1}%   avg {:>4.1}%   peak {:>4.1}%   ({}/{} samples)",
        app.tel.cpu_total_pct,
        avg,
        peak,
        app.tel.history.len,
        HISTORY_LEN
    );
    frame.with_canvas(|c| {
        draw::rect(c, cs.rect, theme.sub_bg);
        let pad_top = 26 * sc;
        let pad_bot = 8 * sc;
        let pad_l = 10 * sc;
        let pad_r = 44 * sc;
        let px = cs.rect.x + pad_l;
        let py = cs.rect.y + pad_top;
        let pw = (cs.rect.w - pad_l - pad_r).max(1);
        let ph = (cs.rect.h - pad_top - pad_bot).max(1);

        for (pct, lbl) in [(100, "100%"), (75, ""), (50, "50%"), (25, ""), (0, "0%")] {
            let gy = py + ph - (ph * pct) / 100;
            draw::hline(c, px, gy, pw, theme.row_sep, sc);
            if !lbl.is_empty() {
                let ly = (gy - FONT_H * sc / 2)
                    .clamp(cs.rect.y + 2 * sc, cs.rect.y + cs.rect.h - FONT_H * sc);
                draw::text(c, px + pw + 6 * sc, ly, lbl, theme.text_dim);
            }
        }
        for i in 1..6 {
            let gx = px + (pw * i) / 6;
            draw::vline(c, gx, py, ph, theme.row_sep, sc);
        }

        let len = app.tel.history.len;
        if len > 0 {
            let slot_w = (pw as f32) / (HISTORY_LEN as f32);
            let start_slot = HISTORY_LEN - len;
            for i in 0..len {
                let val = app.tel.history.get(i);
                let x0 = px + ((start_slot + i) as f32 * slot_w) as i32;
                let x1 = px + ((start_slot + i + 1) as f32 * slot_w) as i32;
                let bw = (x1 - x0 - sc).max(sc);
                let bh = ((val / 100.0) * (ph as f32)).round() as i32;
                let bh = bh.clamp(if val > 0.0 { sc } else { 0 }, ph);
                if bh > 0 {
                    let top_y = py + ph - bh;
                    let col = cpu_color(val, theme);
                    let shade = (col >> 2) & 0x003F_3F3F;
                    draw::rect(c, Rect::new(x0, top_y, bw, bh), shade);
                    draw::hline(c, x0, top_y, bw, col, (2 * sc).min(bh));
                }
            }
        }

        draw::rect_outline(c, cs.rect, theme.hairline, sc);
        let hud_col = cpu_color(app.tel.cpu_total_pct, theme);
        draw::text_clipped(
            c,
            cs.rect.x + 10 * sc,
            cs.rect.y + 6 * sc,
            (cs.rect.w - 20 * sc).max(0),
            hud_s,
            hud_col,
        );
    });
    frame.canvas_end();
}

fn draw_core_bars(frame: &mut UiFrame<'_, '_>, app: &SysmonState) {
    let sc = frame.scale();
    let theme = frame.theme;
    let n = app.tel.core_pcts.len();
    let mut hdr = LabelStr::new();
    let hdr_s = kfmt!(&mut hdr, "PER-CORE CPU ({n} logical)");
    frame.label("hdr_cores", hdr_s, theme.text_sec);
    if n == 0 {
        frame.label("no_cores", "No per-core /proc/stat data", theme.text_dim);
        return;
    }
    if n <= 16 {
        let mut grid = Grid::default();
        let cols = if n > 6 { 2 } else { 1 };
        frame.grid_begin("core_grid", &mut grid, cols, 8, 28);
        let mut lbl_buf = SmallStr::<32>::new();
        for (i, &pct) in app.tel.core_pcts.iter().enumerate() {
            let r = frame.grid_cell(&mut grid, 1);
            let lbl = kfmt!(&mut lbl_buf, "CPU{i:<2} {:>5.1}%", pct);
            let bar_h = 7 * sc;
            let bar_y = r.y + r.h - bar_h - 3 * sc;
            let bar = Rect::new(r.x, bar_y, r.w, bar_h);
            let col = cpu_color(pct, theme);
            frame.with_canvas(|c| {
                draw::text_clipped(c, r.x, r.y + sc, r.w, lbl, theme.text_sec);
                draw::progress(c, bar, pct / 100.0, theme.track_bg, col);
            });
        }
        frame.grid_end(&mut grid);
        return;
    }
    let Some(cs) = frame.canvas_begin("core_canvas", 0, 0) else {
        return;
    };
    frame.with_canvas(|c| {
        draw::rect(c, cs.rect, theme.sub_bg);
        let cols = if n > 32 { 4 } else { 2 };
        let rows = n.div_ceil(cols);
        let cw = (cs.rect.w / cols as i32).max(1);
        let rh = ((cs.rect.h - 4 * sc) / rows as i32).max(FONT_H * sc);
        let mut lbl_buf = SmallStr::<24>::new();
        let tw = font::text_width("99:100%", sc) + 6 * sc;
        for (i, &pct) in app.tel.core_pcts.iter().enumerate() {
            let cx = cs.rect.x + ((i % cols) as i32) * cw + 6 * sc;
            let cy = cs.rect.y + 2 * sc + ((i / cols) as i32) * rh;
            let lbl = kfmt!(&mut lbl_buf, "{i:>2}:{pct:>3.0}%");
            draw::text_clipped(c, cx, cy, tw, lbl, theme.text_sec);
            let bx = cx + tw;
            let bw = (cw - tw - 12 * sc).max(1);
            let bh = (rh - 6 * sc).clamp(4 * sc, 10 * sc);
            let by = cy + (rh - bh) / 2;
            draw::progress(
                c,
                Rect::new(bx, by, bw, bh),
                pct / 100.0,
                theme.track_bg,
                cpu_color(pct, theme),
            );
        }
        draw::rect_outline(c, cs.rect, theme.hairline, sc);
    });
    frame.canvas_end();
}

fn draw_right_aligned_cell(
    c: &mut Canvas<'_>,
    r: Rect,
    ty: i32,
    text: &str,
    color: u32,
    sc: i32,
) {
    let tw = font::text_width(text, sc);
    let x = if tw < r.w { r.x + r.w - tw } else { r.x };
    draw::text_clipped(c, x, ty, r.w, text, color);
}

fn draw_overview(frame: &mut UiFrame<'_, '_>, app: &mut SysmonState) {
    let theme = frame.theme;
    let sc = frame.scale();
    let meta_h_log = frame.canvas_meta().h / sc;
    let compact = meta_h_log < 560;
    let chart_h_log = if meta_h_log >= 620 {
        178
    } else if compact {
        96
    } else {
        120
    };
    let chart_panel_h_log = chart_h_log + 54;

    frame.panel_begin(
        "ov_chart_panel",
        0,
        chart_panel_h_log * sc,
        10,
        6,
        theme.panel_bg,
        theme.hairline,
    );
    draw_cpu_chart(frame, app, chart_h_log);
    frame.row_begin("ov_ctrl_row", 28, 8);
    frame.label("lbl_interval", "Interval", theme.text_sec);
    let mut idx = app.interval_idx;
    if frame.pills("int_pills", &INTERVAL_LABELS, &mut idx) {
        app.interval_idx = idx;
    }
    let rst_w = frame.measure_button_w("Reset history");
    frame.spacer_flex(rst_w);
    if frame.button("btn_reset_hist", "Reset history", BtnStyle::Normal) {
        app.tel.history.clear();
        frame.toast("CPU history cleared", 1600);
    }
    frame.row_end();
    frame.panel_end();

    frame.split_begin_drag("ov_split", false, &mut app.overview_split, 0.34, 0.66, 10);

    frame.panel_begin(
        "ov_cores_panel",
        0,
        0,
        10,
        5,
        theme.panel_bg,
        theme.hairline,
    );
    draw_core_bars(frame, app);
    frame.panel_end();

    frame.split_next();

    frame.panel_begin(
        "ov_mem_panel",
        0,
        0,
        if compact { 8 } else { 10 },
        if compact { 3 } else { 6 },
        theme.panel_bg,
        theme.hairline,
    );
    if !compact {
        frame.label("hdr_mem", "MEMORY & SUMMARY", theme.text_sec);
    }
    let m = app.tel.mem;
    let ram_frac = if m.total_kib > 0 {
        m.used_kib() as f32 / m.total_kib as f32
    } else {
        0.0
    };
    let ram_used = format_kib_short(m.used_kib());
    let ram_tot = format_kib_short(m.total_kib);
    let mut ram_buf = LabelStr::new();
    let ram_lbl = kfmt!(
        &mut ram_buf,
        "RAM {} / {} ({:.0}%)",
        ram_used.as_str(),
        ram_tot.as_str(),
        ram_frac * 100.0
    );
    let bar_h = if compact { 5 } else { 8 };
    frame.progress(
        "prog_ram",
        ram_frac,
        bar_h,
        cpu_color(ram_frac * 100.0, theme),
        Some(ram_lbl),
    );

    let bc_frac = if m.total_kib > 0 {
        m.buf_cache_kib() as f32 / m.total_kib as f32
    } else {
        0.0
    };
    let bc_sz = format_kib_short(m.buf_cache_kib());
    let mut bc_buf = LabelStr::new();
    let bc_lbl = kfmt!(
        &mut bc_buf,
        "Buffers+Cache {} ({:.0}%)",
        bc_sz.as_str(),
        bc_frac * 100.0
    );
    frame.progress("prog_bc", bc_frac, bar_h, theme.prog_run, Some(bc_lbl));

    let sw_frac = if m.swap_total_kib > 0 {
        m.swap_used_kib() as f32 / m.swap_total_kib as f32
    } else {
        0.0
    };
    let mut sw_buf = LabelStr::new();
    let sw_lbl = if m.swap_total_kib > 0 {
        let sw_used = format_kib_short(m.swap_used_kib());
        let sw_tot = format_kib_short(m.swap_total_kib);
        kfmt!(
            &mut sw_buf,
            "Swap {} / {} ({:.0}%)",
            sw_used.as_str(),
            sw_tot.as_str(),
            sw_frac * 100.0
        )
    } else {
        "Swap (disabled)"
    };
    frame.progress("prog_swap", sw_frac, bar_h, theme.amber, Some(sw_lbl));

    frame.divider();
    let mut load_buf = SmallStr::<48>::new();
    let load_s = kfmt!(
        &mut load_buf,
        "{:.2} / {:.2} / {:.2}",
        app.tel.load.one,
        app.tel.load.five,
        app.tel.load.fifteen
    );
    frame.kv_row("kv_ov_load", "Load", load_s, theme.text_pri, false);
    let up_s = format_uptime(app.tel.uptime_secs);
    frame.kv_row("kv_ov_up", "Uptime", up_s.as_str(), theme.text_pri, false);
    if !compact {
        let mut procs_buf = SmallStr::<16>::new();
        let procs_s = kfmt!(&mut procs_buf, "{}", app.tel.procs.len());
        frame.kv_row("kv_ov_procs", "Procs", procs_s, theme.accent, false);
        frame.kv_row("kv_ov_kern", "Kernel", &app.tel.kernel, theme.text_sec, false);
    }
    frame.panel_end();
    frame.split_end();
}

fn draw_processes(frame: &mut UiFrame<'_, '_>, app: &mut SysmonState) {
    let sc = frame.scale();
    let theme = frame.theme;

    frame.row_begin("proc_toolbar", 28, 8);
    let mut sub = false;
    frame.text_input(
        "proc_filter",
        &mut app.filter,
        64,
        Some("Filter by PID or name..."),
        280,
        Some(&mut sub),
    );
    app.ensure_filtered_sorted();
    let mut count_buf = SmallStr::<32>::new();
    let count_txt = kfmt!(
        &mut count_buf,
        "{}/{}",
        app.filtered_order.len(),
        app.tel.procs.len()
    );
    frame.label("proc_count", count_txt, theme.text_sec);
    let clear_w = if app.filter.is_empty() {
        0
    } else {
        frame.measure_button_w("Clear") + 8 * sc
    };
    let inspect_w = frame.measure_button_w("Inspect");
    frame.spacer_flex(clear_w + inspect_w);
    if !app.filter.is_empty() && frame.button("btn_clear_filter", "Clear", BtnStyle::Normal) {
        app.filter.clear();
        app.ensure_filtered_sorted();
    }
    if frame.button("btn_inspect", "Inspect", BtnStyle::Primary) {
        app.open_selected_detail();
    }
    frame.row_end();

    if sub && !app.filtered_order.is_empty() {
        app.open_selected_detail();
    }

    let nrows = app.filtered_order.len();
    let row_h_log = 24;
    let mut tbl = TableState::default();
    let mut open_detail = false;
    UiFrame::table_set_scroll_x(&mut tbl, app.table_scroll_x);
    if frame.table_begin(
        "proc_table",
        &mut tbl,
        &mut app.cols,
        &mut app.table_scroll,
        (nrows as i32) * row_h_log * sc,
        Some(&mut app.sort),
        0,
    ) {
        app.ensure_filtered_sorted();
        let nrows = app.filtered_order.len();
        let mut pid_buf = SmallStr::<16>::new();
        let mut st_buf = SmallStr::<4>::new();
        let mut thr_buf = SmallStr::<16>::new();
        let mut cpu_buf = SmallStr::<16>::new();
        for i in 0..nrows {
            let p = &app.tel.procs[app.filtered_order[i]];
            let mut clk = false;
            if frame.table_row_begin(
                &mut tbl,
                i as i32,
                row_h_log,
                i as i32 == app.selected_row,
                Some(&mut clk),
            ) {
                let c0 = frame.table_cell(&tbl, 0);
                let c1 = frame.table_cell(&tbl, 1);
                let c2 = frame.table_cell(&tbl, 2);
                let c3 = frame.table_cell(&tbl, 3);
                let c4 = frame.table_cell(&tbl, 4);
                let c5 = frame.table_cell(&tbl, 5);
                let ty = c0.y + (c0.h - FONT_H * sc) / 2;

                let pid_s = kfmt!(&mut pid_buf, "{}", p.pid);
                let st_s = kfmt!(&mut st_buf, "{}", p.state);
                let thr_s = kfmt!(&mut thr_buf, "{}", p.threads);
                let rss_s = format_kib_short(p.rss_kib);
                let cpu_s = kfmt!(&mut cpu_buf, "{:.1}%", p.cpu_pct);
                let st_col = if p.state == 'R' {
                    theme.green
                } else if p.state == 'Z' || p.state == 'D' {
                    theme.amber
                } else {
                    theme.text_sec
                };
                let c_col = cpu_color(p.cpu_pct, theme);

                frame.with_canvas(|c| {
                    draw_right_aligned_cell(c, c0, ty, pid_s, theme.text_sec, sc);
                    draw::text_clipped(c, c1.x, ty, c1.w, &p.name, theme.text_pri);
                    draw::text_clipped(c, c2.x, ty, c2.w, st_s, st_col);
                    draw_right_aligned_cell(c, c3, ty, thr_s, theme.text_sec, sc);
                    draw_right_aligned_cell(c, c4, ty, rss_s.as_str(), theme.text_pri, sc);
                    draw_right_aligned_cell(c, c5, ty, cpu_s, c_col, sc);
                });
                if clk {
                    app.selected_row = i as i32;
                    open_detail = true;
                }
                frame.table_row_end(&mut tbl);
            }
        }
        let mut activated = false;
        frame.table_nav(
            &mut tbl,
            nrows as i32,
            row_h_log * sc,
            &mut app.selected_row,
            Some(&mut activated),
        );
        if activated {
            open_detail = true;
        }
        frame.table_end(&mut tbl, &mut app.table_scroll, Some(&mut app.table_scroll_x));
    }

    if open_detail {
        app.open_selected_detail();
    }
}

fn draw_system(frame: &mut UiFrame<'_, '_>, app: &mut SysmonState) {
    let sc = frame.scale();
    let theme = frame.theme;
    let m = app.tel.mem;

    frame.split_begin_drag("sys_split", false, &mut app.system_split, 0.36, 0.64, 10);

    frame.panel_begin("sys_left", 0, 0, 10, 4, theme.panel_bg, theme.hairline);
    frame.label("hdr_sys_info", "SYSTEM & RUNTIME", theme.text_sec);
    frame.divider();
    frame.kv_row("kv_sys_kern", "Kernel", &app.tel.kernel, theme.accent, false);
    let up_s = format_uptime(app.tel.uptime_secs);
    frame.kv_row("kv_sys_up", "Uptime", up_s.as_str(), theme.text_pri, false);
    let mut num_buf = SmallStr::<32>::new();
    let cpus_s = kfmt!(&mut num_buf, "{}", app.tel.core_pcts.len());
    frame.kv_row("kv_sys_cpus", "Logical CPUs", cpus_s, theme.text_pri, false);
    let pg_s = kfmt!(&mut num_buf, "{} B", app.tel.page_size_bytes);
    frame.kv_row("kv_sys_pg", "Page size", pg_s, theme.text_pri, false);
    let tot_s = format_kib_short(m.total_kib);
    frame.kv_row("kv_sys_tot", "Total RAM", tot_s.as_str(), theme.text_pri, false);
    let avl_s = format_kib_short(m.available_kib);
    frame.kv_row("kv_sys_avl", "Available RAM", avl_s.as_str(), theme.green, false);
    let free_s = format_kib_short(m.free_kib);
    frame.kv_row("kv_sys_free", "Free RAM", free_s.as_str(), theme.text_sec, false);
    let mut swap_buf = LabelStr::new();
    let swap_val = if m.swap_total_kib > 0 {
        let su = format_kib_short(m.swap_used_kib());
        let st = format_kib_short(m.swap_total_kib);
        kfmt!(&mut swap_buf, "{} / {}", su.as_str(), st.as_str())
    } else {
        "disabled"
    };
    frame.kv_row("kv_sys_swap", "Swap", swap_val, theme.text_pri, false);
    let samp_s = kfmt!(&mut num_buf, "{}", app.tel.sample_count);
    frame.kv_row("kv_sys_samp", "Samples", samp_s, theme.text_pri, false);
    frame.kv_row("kv_sys_kbit", "kbit", VERSION_STR, theme.accent, false);
    frame.kv_row("kv_sys_thr", "Runtime", "Threads=1", theme.green, false);
    frame.kv_row("kv_sys_safe", "Safety", "forbid(unsafe_code)", theme.green, false);
    frame.panel_end();

    frame.split_next();

    frame.panel_begin("sys_right", 0, 0, 10, 6, theme.panel_bg, theme.hairline);
    frame.label("hdr_top_mem", "TOP 10 MEMORY CONSUMERS", theme.text_sec);
    let tv_h = if frame.canvas_meta().h / sc < 560 {
        168
    } else {
        236
    };
    frame.text_view(
        "top_mem_tv",
        &app.tel.top_mem_text,
        tv_h * sc,
        &mut app.top_mem_scroll,
    );
    frame.divider();
    if frame.accordion_begin("acc_sampler", "Sampler Details", &mut app.sys_acc_open) {
        let state_txt = if app.paused {
            "PAUSED (0 timer wakeups)"
        } else {
            "LIVE"
        };
        let state_col = if app.paused {
            theme.amber
        } else {
            theme.green
        };
        frame.kv_row("kv_sm_state", "State", state_txt, state_col, false);
        frame.kv_row(
            "kv_sm_int",
            "Interval",
            INTERVAL_LABELS[app.interval_idx.min(INTERVAL_LABELS.len() - 1)],
            theme.text_pri,
            false,
        );
        let procs_s = kfmt!(&mut num_buf, "{}", app.tel.procs.len());
        frame.kv_row("kv_sm_procs", "Readable PIDs", procs_s, theme.text_pri, false);
        frame.kv_row("kv_sm_snap", "Snapshot path", SNAP_PATH, theme.text_sec, false);
        frame.accordion_end();
    }
    frame.panel_end();
    frame.split_end();
}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut SysmonState) {
    let sc = frame.scale();
    let theme = frame.theme;

    frame.topbar_begin("topbar", 34);
    frame.label("brand", "sysmon", theme.accent);
    let b_txt = if app.paused { "PAUSED" } else { "LIVE" };
    if frame.badge(
        "live_badge",
        b_txt,
        if app.paused { theme.amber } else { theme.green },
        if app.paused {
            theme.amber_bg
        } else {
            theme.green_bg
        },
        if app.paused {
            theme.amber_bdr
        } else {
            theme.green_bdr
        },
        true,
    ) {
        app.paused = !app.paused;
        frame.toast(
            if app.paused {
                "Sampling paused"
            } else {
                "Sampling resumed"
            },
            1400,
        );
    }
    frame.tabs("main_tabs", &TABS, &mut app.active_tab);
    let p_lbl = if app.paused { "Resume" } else { "Pause" };
    let p_w = frame.measure_button_w(p_lbl);
    let s_w = frame.measure_button_w("Snap");
    frame.spacer_flex(p_w + 8 * sc + s_w);
    if frame.button("btn_pause", p_lbl, BtnStyle::Normal) {
        app.paused = !app.paused;
    }
    if frame.button("btn_snap", "Snap", BtnStyle::Primary) {
        app.pending_snap = true;
    }
    frame.topbar_end();

    frame.body_begin("body", 26, 10, 8);
    match app.active_tab {
        0 => draw_overview(frame, app),
        1 => draw_processes(frame, app),
        _ => draw_system(frame, app),
    }
    frame.body_end();

    frame.statusbar_begin("statusbar", 26);
    let ram_used = format_kib_short(app.tel.mem.used_kib());
    let ram_tot = format_kib_short(app.tel.mem.total_kib);
    let mut status_buf = SmallStr::<160>::new();
    let status = kfmt!(
        &mut status_buf,
        "{} {}  CPU {:.1}%  RAM {}/{}  Procs {}  Esc/Ctrl+Q: quit",
        if app.paused { "PAUSED" } else { "LIVE" },
        INTERVAL_LABELS[app.interval_idx.min(INTERVAL_LABELS.len() - 1)],
        app.tel.cpu_total_pct,
        ram_used.as_str(),
        ram_tot.as_str(),
        app.tel.procs.len(),
    );
    frame.label("status_lbl", status, theme.text_sec);
    frame.statusbar_end();

    if let Some(d) = app.detail.as_ref() {
        let mut close_modal = false;
        let mut detail_scroll = app.detail_scroll;
        let mut title_buf = SmallStr::<32>::new();
        let title = kfmt!(&mut title_buf, "Process {}", d.pid);
        let mut pid_buf = SmallStr::<16>::new();
        let pid_s = kfmt!(&mut pid_buf, "{}", d.pid);
        let mut thr_buf = SmallStr::<16>::new();
        let thr_s = kfmt!(&mut thr_buf, "{}", d.threads);
        let rss_s = format_kib_short(d.rss_kib);
        let mut cpu_buf = SmallStr::<16>::new();
        let cpu_s = kfmt!(&mut cpu_buf, "{:.1}%", d.cpu_pct);
        frame.modal_begin("proc_modal", title, 500, 396);
        frame.kv_row("md_pid", "PID", pid_s, theme.accent, false);
        frame.kv_row("md_name", "Name", &d.name, theme.text_pri, false);
        frame.kv_row("md_state", "State", state_desc(d.state), theme.text_pri, false);
        frame.kv_row("md_thr", "Threads", thr_s, theme.text_pri, false);
        frame.kv_row("md_rss", "VmRSS", rss_s.as_str(), theme.text_pri, false);
        frame.kv_row("md_cpu", "CPU%", cpu_s, theme.green, false);
        frame.label("md_cmd_lbl", "Cmdline", theme.text_sec);
        frame.text_view("md_cmd_tv", &d.cmdline, 66 * sc, &mut detail_scroll);
        frame.spacer_flex(28 * sc);
        frame.row_begin("md_btns", 28, 8);
        frame.spacer_flex(frame.measure_button_w("Close"));
        if frame.button("btn_md_close", "Close", BtnStyle::Primary) {
            close_modal = true;
        }
        frame.row_end();
        frame.modal_end();
        app.detail_scroll = detail_scroll;
        if close_modal {
            app.detail = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_stat_meminfo_load_and_uptime() {
        let stat = "\
cpu  100 10 40 850 5 2 3 0 0 0
cpu0 60 5 20 415 3 1 2 0 0 0
cpu1 40 5 20 435 2 1 1 0 0 0
intr 12345
";
        let s = parse_proc_stat_file(stat).expect("stat");
        assert_eq!(s.cores.len(), 2);
        assert_eq!(s.total.total(), 1010);
        assert_eq!(s.total.busy(), 155);

        let prev = CpuTicks {
            user: 50,
            idle: 800,
            ..CpuTicks::default()
        };
        let cur = CpuTicks {
            user: 75,
            idle: 875,
            ..CpuTicks::default()
        };
        assert!((cur.usage_since(prev) - 25.0).abs() < 0.01);

        let mem = parse_meminfo(
            "MemTotal: 16000000 kB\nMemFree: 2000000 kB\nMemAvailable: 12000000 kB\nBuffers: 100000 kB\nCached: 5000000 kB\nSwapTotal: 4000000 kB\nSwapFree: 3500000 kB\n",
        );
        assert_eq!(mem.used_kib(), 4000000);
        assert_eq!(mem.buf_cache_kib(), 5100000);
        assert_eq!(mem.swap_used_kib(), 500000);

        let load = parse_loadavg("0.42 1.25 0.88 1/512 999\n");
        assert!((load.one - 0.42).abs() < 0.001);
        assert!((load.fifteen - 0.88).abs() < 0.001);
        assert_eq!(parse_uptime_secs("3661.75 12345.00\n"), 3661);
        assert_eq!(format_uptime(90061).as_str(), "1d 01:01:01");
        assert_eq!(format_kib_short(512).as_str(), "512 KiB");
        assert_eq!(format_kib_short(2048).as_str(), "2.0 MiB");
        assert_eq!(format_kib_short(2 * 1024 * 1024).as_str(), "2.00 GiB");
    }

    #[test]
    fn parse_pid_stat_weird_comm_and_cmdline() {
        let line = "4242 (my (weird) proc ) S 1 1 1 0 -1 4194304 10 0 0 0 120 30 0 0 20 0 7 0 100 0 256 18446744073709551615\n";
        let p = parse_pid_stat(line, 4096).expect("proc");
        assert_eq!(p.pid, 4242);
        assert_eq!(p.name, "my (weird) proc ");
        assert_eq!(p.state, 'S');
        assert_eq!(p.threads, 7);
        assert_eq!(p.cpu_jiffies, 150);
        assert_eq!(p.rss_kib, 1024);

        assert!(parse_pid_stat("123 (short) S 1\n", 4096).is_none());
        assert!(parse_pid_stat("garbage", 4096).is_none());
        assert_eq!(parse_vmrss_kib("Name:\ttest\nVmRSS:\t  8192 kB\n"), Some(8192));
        assert_eq!(
            parse_cmdline(b"/usr/bin/foo\0--flag\0bar\0"),
            "/usr/bin/foo --flag bar"
        );
        assert_eq!(parse_cmdline(b""), "");
    }

    #[test]
    fn ring_history_wraps_and_computes_stats() {
        let mut h = RingHist::default();
        for i in 0..(HISTORY_LEN + 10) {
            h.push(i as f32);
        }
        assert_eq!(h.len, HISTORY_LEN);
        assert_eq!(h.get(0), 10.0);
        assert_eq!(h.get(HISTORY_LEN - 1), 69.0);
        let (avg, peak) = h.stats();
        assert!((avg - 39.5).abs() < 0.01);
        assert_eq!(peak, 69.0);
        h.clear();
        assert_eq!(h.len, 0);
        assert_eq!(h.stats(), (0.0, 0.0));
    }
}
