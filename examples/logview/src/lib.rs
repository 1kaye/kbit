#![forbid(unsafe_code)]

use kbit_core::draw;
use kbit_core::font;
use kbit_core::kfmt;
use kbit_core::types::{
    BtnStyle, FONT_H, FONT_W, LabelStr, ScrollState, SmallStr, ValueStr, is_enter_key,
};
use kbit_core::ui::UiFrame;
use std::path::Path;

const TABS: [&str; 2] = ["Logs", "Summary"];
const LEVEL_LABELS: [&str; 4] = ["ALL", "ERR", "WARN", "INFO"];
const MAX_ERROR_EXCERPT_LINES: usize = 24;
const MAX_ERROR_EXCERPT_BYTES: usize = 4096;
const QUERY_MAX_BYTES: usize = 128;

const SAMPLE_LOG: &str = "\
2026-12-23T09:00:01.012Z INFO  [init] logview session started pid=4120 build=0.5.0
2026-12-23T09:00:01.044Z DEBUG [wl] connected to WAYLAND_DISPLAY=wayland-1 protocol=xdg_wm_base
2026-12-23T09:00:01.089Z INFO  [cfg] loaded /etc/xdg/kbit/theme.toml (dark monochrome)
2026-12-23T09:00:01.132Z TRACE [shm] allocated initial framebuffer pool 1880x1360 stride=7520
2026-12-23T09:00:02.215Z INFO  [svc] auth-gateway listening on 127.0.0.1:8443 tls=1.3
2026-12-23T09:00:02.418Z INFO  [svc] ingest-worker ready threads=1 queue_cap=4096
2026-12-23T09:00:03.004Z WARN  [cfg] deprecated key 'legacy_polling' ignored in profile 'desktop'
2026-12-23T09:00:03.512Z INFO  [sync] checkpoint loaded seq=98412 lag_ms=4
2026-12-23T09:00:04.102Z DEBUG [cache] warm hit ratio=0.942 entries=1280
2026-12-23T09:00:04.677Z WARN  [net] upstream latency spike host=edge-02 rtt_ms=418 threshold_ms=250
2026-12-23T09:00:05.003Z ERROR [db] connection pool exhausted waiting for slot (active=32/32, queued=19, timeout_ms=5000)
2026-12-23T09:00:05.019Z INFO  [db] retrying acquire attempt=1/3 backoff_ms=120
2026-12-23T09:00:05.144Z ERROR [db] retry failed: peer reset by remote host 10.42.0.14:5432
2026-12-23T09:00:05.280Z CRIT  [svc] degraded mode enabled for shard-03 pending replica promotion
2026-12-23T09:00:06.001Z INFO  [sched] triggered compaction job=c-881 bytes_pending=64MiB
2026-12-23T09:00:06.340Z TRACE [io] mmap segment /var/lib/store/000841.seg pages=256
2026-12-23T09:00:06.892Z WARN  [disk] /var free space below 15% (12.4% remaining, 6.2 GiB free)
2026-12-23T09:00:07.115Z INFO  [sched] compaction job=c-881 finished in 1114ms reclaimed=28MiB
2026-12-23T09:00:08.009Z ERROR [api] POST /v2/events 502 Bad Gateway request_id=req-7f3a1c09 upstream=ingest-04 duration_ms=1803 payload_bytes=48192 detail=\"unexpected EOF while reading frame trailer\"
2026-12-23T09:00:08.442Z DEBUG [api] circuit breaker half-open upstream=ingest-04 failures=3
2026-12-23T09:00:09.021Z INFO  [metrics] emitted 142 counters heap_bytes=0 steady_frames=60
2026-12-23T09:00:09.615Z WARN  [tls] certificate for internal.local expires in 14 days
2026-12-23T09:00:10.104Z INFO  [db] replica-02 promoted to primary term=41
2026-12-23T09:00:10.219Z INFO  [svc] shard-03 recovered healthy state lag_ms=0
2026-12-23T09:00:11.005Z ERROR [auth] token signature mismatch sub=svc-backup issuer=idp.local kid=k-2026-09
2026-12-23T09:00:11.412Z DEBUG [auth] refreshed jwks bundle keys=4 ttl_s=3600
2026-12-23T09:00:12.008Z INFO  [auth] svc-backup authenticated successfully kid=k-2026-12
2026-12-23T09:00:12.780Z FATAL [worker] unrecoverable checksum mismatch in journal segment 000902 expected=0x8f2c110a actual=0x8f2c910a action=halt_replica
2026-12-23T09:00:13.001Z WARN  [worker] supervisor scheduled clean restart attempt=1
2026-12-23T09:00:13.520Z INFO  [worker] restarted cleanly seq=98590 replay_ms=188
2026-12-23T09:00:14.044Z TRACE [ui] frame budget ok draw_us=112 dirty_regions=1
2026-12-23T09:00:14.519Z DEBUG [wl] output scale changed factor=2 logical=940x680 physical=1880x1360
2026-12-23T09:00:15.002Z INFO  [sync] snapshot uploaded bucket=archive-eu object=2026-12-23/0900.zst size=4.1MiB
2026-12-23T09:00:15.664Z ERROR [notify] webhook delivery failed target=https://hooks.internal/ops status=503 retry_in=30s
2026-12-23T09:00:16.110Z WARN  [queue] dead-letter count elevated topic=alerts depth=7
2026-12-23T09:00:16.803Z INFO  [audit] policy reload complete rules=64 checksum=a4d1e2
2026-12-23T09:00:17.291Z DEBUG [ipc] inspect socket closed cleanly client_pid=4208
2026-12-23T09:00:18.004Z INFO  [gc] idle sweep removed 0 stale buffers rss_kb=3120
2026-12-23T09:00:18.610Z WARN  [dns] resolver fallback triggered primary=10.0.0.2 fallback=10.0.0.3
2026-12-23T09:00:19.245Z ERROR [parser] malformed UTF-8 sequence skipped at file offset 18442 line=712
2026-12-23T09:00:19.772Z INFO  [parser] stream resumed cleanly next_offset=18448
2026-12-23T09:00:20.115Z CRIT  [power] thermal throttle warning cpu_pkg=89C limit=90C
2026-12-23T09:00:20.980Z INFO  [power] fan ramp completed cpu_pkg=74C throttle=off
2026-12-23T09:00:21.402Z DEBUG [net] keepalive ack received peer=edge-01 rtt_ms=11
2026-12-23T09:00:22.016Z TRACE [fs] inotify watch healthy paths=3 dropped=0
2026-12-23T09:00:22.640Z INFO  [session] idle ticks=0 wakeups=0 threads=1
2026-12-23T09:00:23.095Z WARN  [ui] very long diagnostic line intentionally retained to exercise wrap mode and modal line inspection across narrow 680x480 and wide 940x1018 viewports without truncating underlying bytes
2026-12-23T09:00:24.000Z INFO  [done] ready for file drop or Open picker selection
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Level {
    Error = 0,
    Warn = 1,
    Info = 2,
    Other = 3,
}

impl Level {
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Error => "ERR",
            Self::Warn => "WARN",
            Self::Info => "INFO",
            Self::Other => "LOG",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::Warn => "Warning",
            Self::Info => "Info",
            Self::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LineEntry {
    pub start: usize,
    pub end: usize,
    pub level: Level,
}

pub struct AppState {
    pub tab: usize,
    pub source_name: LabelStr,
    pub source_path: String,
    pub content: String,
    pub lines: Vec<LineEntry>,
    pub filtered: Vec<usize>,
    pub error_excerpt: String,
    pub query: String,
    pub level_filter: usize,
    pub wrap: bool,
    pub list: ScrollState,
    pub summary_scroll: i32,
    pub detail_scroll: i32,
    pub show_detail: bool,
    pub err_count: usize,
    pub warn_count: usize,
    pub info_count: usize,
    pub other_count: usize,
    pub status: LabelStr,
    pub pending_open: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let mut st = Self {
            tab: 0,
            source_name: LabelStr::from_str_trunc("sample.log"),
            source_path: String::with_capacity(256),
            content: String::new(),
            lines: Vec::new(),
            filtered: Vec::new(),
            error_excerpt: String::with_capacity(MAX_ERROR_EXCERPT_BYTES),
            query: String::with_capacity(QUERY_MAX_BYTES),
            level_filter: 0,
            wrap: false,
            list: ScrollState {
                selected_idx: 0,
                ..ScrollState::default()
            },
            summary_scroll: 0,
            detail_scroll: 0,
            show_detail: false,
            err_count: 0,
            warn_count: 0,
            info_count: 0,
            other_count: 0,
            status: LabelStr::from_str_trunc("Ready"),
            pending_open: false,
        };
        st.load_sample();
        st
    }

    pub fn load_sample(&mut self) {
        self.source_path.clear();
        self.set_content("sample.log", SAMPLE_LOG.to_string());
    }

    pub fn load_text(&mut self, name: &str, text: &str) {
        self.source_path.clear();
        self.set_content(name, text.to_string());
    }

    pub fn load_file(&mut self, path: &Path) -> Result<(), std::io::Error> {
        let data = std::fs::read(path)?;
        let content = match String::from_utf8(data) {
            Ok(s) => s,
            Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
        };
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.log");
        self.source_path.clear();
        self.source_path.push_str(&path.to_string_lossy());
        self.set_content(fname, content);
        Ok(())
    }

    pub fn set_content(&mut self, name: &str, content: String) {
        self.source_name.set(name);
        self.content = content;
        self.reindex();
        self.rebuild_filter();
        self.list.scroll_px = 0;
        self.summary_scroll = 0;
        self.detail_scroll = 0;
        self.show_detail = false;
        self.list.selected_idx = 0;
        let msg = kfmt!(
            "Loaded {} ({} lines)",
            truncate_str(name, 22),
            self.lines.len()
        );
        self.status.set(&msg);
    }

    fn reindex(&mut self) {
        self.lines.clear();
        self.err_count = 0;
        self.warn_count = 0;
        self.info_count = 0;
        self.other_count = 0;

        let bytes = self.content.as_bytes();
        let mut start = 0usize;
        while start < bytes.len() {
            let mut end = start;
            while end < bytes.len() && bytes[end] != b'\n' {
                end += 1;
            }
            let trim_end = if end > start && bytes[end - 1] == b'\r' {
                end - 1
            } else {
                end
            };
            let line = &self.content[start..trim_end];
            let level = classify_line(line);
            match level {
                Level::Error => self.err_count += 1,
                Level::Warn => self.warn_count += 1,
                Level::Info => self.info_count += 1,
                Level::Other => self.other_count += 1,
            }
            self.lines.push(LineEntry {
                start,
                end: trim_end,
                level,
            });
            start = if end < bytes.len() {
                end + 1
            } else {
                bytes.len()
            };
        }
        if self.content.is_empty() {
            self.lines.clear();
        }
    }

    pub fn rebuild_filter(&mut self) {
        self.filtered.clear();
        self.error_excerpt.clear();
        let needle = self.query.as_str();
        let lf = self.level_filter;
        let mut excerpt_lines = 0usize;

        for (i, entry) in self.lines.iter().enumerate() {
            let level_ok = match lf {
                1 => entry.level == Level::Error,
                2 => entry.level == Level::Warn,
                3 => entry.level == Level::Info,
                _ => true,
            };
            if !level_ok {
                continue;
            }
            let line = &self.content[entry.start..entry.end];
            if !contains_ascii_ci(line, needle) {
                continue;
            }
            self.filtered.push(i);
            if entry.level == Level::Error
                && excerpt_lines < MAX_ERROR_EXCERPT_LINES
                && self.error_excerpt.len() < MAX_ERROR_EXCERPT_BYTES
            {
                if excerpt_lines > 0 {
                    self.error_excerpt.push('\n');
                }
                let rem = MAX_ERROR_EXCERPT_BYTES.saturating_sub(self.error_excerpt.len());
                let take = floor_char_boundary(line, rem);
                self.error_excerpt.push_str(&line[..take]);
                excerpt_lines += 1;
            }
        }

        if self.filtered.is_empty() {
            self.list.selected_idx = 0;
            self.show_detail = false;
        } else if self.list.selected_idx >= self.filtered.len() {
            self.list.selected_idx = self.filtered.len() - 1;
        }
    }

    pub fn selected_entry(&self) -> Option<(usize, LineEntry)> {
        let line_idx = *self.filtered.get(self.list.selected_idx)?;
        let entry = *self.lines.get(line_idx)?;
        Some((line_idx, entry))
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (_, entry) = self.selected_entry()?;
        Some(&self.content[entry.start..entry.end])
    }

    pub fn set_status(&mut self, msg: &str) {
        self.status.set(msg);
    }

    pub fn handle_dropped_uris(&mut self, raw: &str) -> bool {
        let mut loaded = false;
        for line in raw.lines() {
            let Some(path_str) = decode_drop_uri(line) else {
                continue;
            };
            match self.load_file(Path::new(&path_str)) {
                Ok(()) => {
                    loaded = true;
                    break;
                }
                Err(_) => {
                    let mut buf = LabelStr::new();
                    let msg = kfmt!(&mut buf, "Open failed: {}", truncate_str(&path_str, 26));
                    self.status.set(msg);
                }
            }
        }
        if !loaded && self.status.is_empty() {
            self.status.set("Ignored invalid drop");
        }
        loaded
    }
}

pub fn decode_drop_uri(uri: &str) -> Option<String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return None;
    }
    let is_uri = trimmed.starts_with("file://");
    let raw = if is_uri {
        let rest = &trimmed[7..];
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        if !rest.starts_with('/') {
            return None;
        }
        rest
    } else {
        trimmed
    };

    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if is_uri
            && bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            let ch = (hi << 4) | lo;
            if ch == 0 {
                return None;
            }
            out.push(ch);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    while out.len() > 1 && out.last() == Some(&b'/') {
        out.pop();
    }
    if out.is_empty() || out.as_slice() == b"-" {
        return None;
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    let mut n = s.len().min(max_bytes);
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    n
}

fn truncate_str(s: &str, max_bytes: usize) -> &str {
    &s[..floor_char_boundary(s, max_bytes)]
}

pub fn classify_line(line: &str) -> Level {
    if has_tag_ci(line, b"ERROR")
        || has_tag_ci(line, b"FATAL")
        || has_tag_ci(line, b"CRIT")
        || has_tag_ci(line, b"CRITICAL")
    {
        Level::Error
    } else if has_tag_ci(line, b"WARN") || has_tag_ci(line, b"WARNING") {
        Level::Warn
    } else if has_tag_ci(line, b"INFO")
        || has_tag_ci(line, b"DEBUG")
        || has_tag_ci(line, b"TRACE")
    {
        Level::Info
    } else {
        Level::Other
    }
}

fn has_tag_ci(hay: &str, tag: &[u8]) -> bool {
    let hb = hay.as_bytes();
    if tag.is_empty() || tag.len() > hb.len() {
        return false;
    }
    let last = hb.len() - tag.len();
    for i in 0..=last {
        if !hb[i..i + tag.len()].eq_ignore_ascii_case(tag) {
            continue;
        }
        let left_ok = i == 0 || !hb[i - 1].is_ascii_alphanumeric();
        let right_idx = i + tag.len();
        let right_ok = right_idx == hb.len() || !hb[right_idx].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

fn contains_ascii_ci(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len()).any(|w| w.eq_ignore_ascii_case(nb))
}

fn fmt_bytes(buf: &mut ValueStr, bytes: usize) -> &str {
    if bytes >= 1024 * 1024 {
        let mib = bytes as f64 / (1024.0 * 1024.0);
        kfmt!(&mut *buf, "{mib:.2} MiB")
    } else if bytes >= 1024 {
        let kib = bytes as f64 / 1024.0;
        kfmt!(&mut *buf, "{kib:.1} KiB")
    } else {
        kfmt!(&mut *buf, "{bytes} B")
    }
}

fn level_color(t: &kbit_core::Theme, level: Level) -> u32 {
    match level {
        Level::Error => t.red,
        Level::Warn => t.amber,
        Level::Info => t.green,
        Level::Other => t.text_sec,
    }
}

fn logical_text_w(text: &str, sc: i32) -> i32 {
    (font::text_width(text, sc) + sc - 1) / sc
}

fn copy_line(frame: &mut UiFrame<'_, '_>, status: &mut LabelStr, line: &str) {
    let msg = if frame.ui.clipboard_write(line) {
        "Line copied"
    } else {
        "Copy unavailable"
    };
    status.set(msg);
    frame.toast(msg, 1500);
}

pub fn draw_app(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let t = frame.theme;
    let sc = frame.scale();

    frame.topbar("topbar", 34, |f| {
        f.label("brand", "logview", t.accent);
        f.badge(
            "file_badge",
            truncate_str(app.source_name.as_str(), 24),
            t.text_pri,
            t.pill_bg,
            t.pill_bdr,
            false,
        );

        let err_txt = kfmt!("{} ERR", app.err_count);
        let warn_txt = kfmt!("{} WARN", app.warn_count);
        let tail_w = f.measure_badge_w(&err_txt) + f.measure_badge_w(&warn_txt) + 8;
        f.right(tail_w, |f| {
            f.badge(
                "err_badge",
                &err_txt,
                if app.err_count > 0 { t.red } else { t.text_sec },
                if app.err_count > 0 { t.red_bg } else { t.pill_bg },
                if app.err_count > 0 { t.red_bdr } else { t.pill_bdr },
                false,
            );
            f.badge(
                "warn_badge",
                &warn_txt,
                if app.warn_count > 0 { t.amber } else { t.text_sec },
                if app.warn_count > 0 { t.amber_bg } else { t.pill_bg },
                if app.warn_count > 0 { t.amber_bdr } else { t.pill_bdr },
                false,
            );
        });
    });

    frame.body("body", 24, 12, 6, |f| {
        let drop_rect = f.available_rect();
        let mut dropped = String::new();
        if f.take_drop(drop_rect, &mut dropped) {
            let msg = if app.handle_dropped_uris(&dropped) {
                "File loaded"
            } else {
                "Skipped invalid drop"
            };
            f.toast(msg, 1600);
        }

        f.tabs("nav", &TABS, &mut app.tab);
        f.divider();

        match app.tab {
            0 => draw_logs(f, app),
            _ => draw_summary(f, app),
        }
    });

    if app.show_detail {
        draw_detail_modal(frame, app);
    }

    frame.statusbar("status", 24, |f| {
        let stat_txt = kfmt!(
            "{}/{} | {}E {}W {}I",
            app.filtered.len(),
            app.lines.len(),
            app.err_count,
            app.warn_count,
            app.info_count
        );
        f.label("status_msg", truncate_str(app.status.as_str(), 44), t.text_sec);
        f.right(logical_text_w(&stat_txt, sc) + 8, |f| {
            f.label("status_stats", &stat_txt, t.text_dim);
        });
    });
}

fn draw_logs(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let t = frame.theme;
    let sc = frame.scale();
    let gap = 6;
    let wrap_lbl = if app.wrap { "Wrap:On" } else { "Wrap:Off" };
    let btns_w = frame.measure_button_w("Open")
        + frame.measure_button_w("Copy")
        + frame.measure_button_w(wrap_lbl)
        + frame.measure_button_w("Inspect")
        + gap * 4;
    let search_w = (frame.remaining_w() - btns_w).clamp(120, 480);

    frame.row("toolbar", 28, gap, |f| {
        if f.text_input(
            "search_input",
            &mut app.query,
            QUERY_MAX_BYTES,
            Some("Filter logs..."),
            search_w,
        )
        .changed
        {
            app.rebuild_filter();
        }
        if f.button("btn_open", "Open", BtnStyle::Normal) {
            app.pending_open = true;
        }
        let has_sel = app.selected_entry().is_some();
        let sel_style = if has_sel {
            BtnStyle::Normal
        } else {
            BtnStyle::Disabled
        };
        if f.button("btn_copy", "Copy", sel_style)
            && let Some((_, entry)) = app.selected_entry()
        {
            let line = &app.content[entry.start..entry.end];
            copy_line(f, &mut app.status, line);
        }
        if f.button(
            "btn_wrap",
            wrap_lbl,
            if app.wrap {
                BtnStyle::Primary
            } else {
                BtnStyle::Normal
            },
        ) {
            app.wrap = !app.wrap;
        }
        if f.button(
            "btn_inspect",
            "Inspect",
            if has_sel {
                BtnStyle::Primary
            } else {
                BtnStyle::Disabled
            },
        ) {
            app.show_detail = true;
            app.detail_scroll = 0;
        }
    });

    frame.row("filter_row", 26, 8, |f| {
        if f.pills("level_pills", &LEVEL_LABELS, &mut app.level_filter) {
            app.rebuild_filter();
        }
        let count_txt = kfmt!("{} / {} lines", app.filtered.len(), app.lines.len());
        f.right(logical_text_w(&count_txt, sc) + 4, |f| {
            f.label("match_count", &count_txt, t.text_sec);
        });
    });

    frame.scroll_section("LOG LINES");

    if !app.show_detail
        && app.selected_entry().is_some()
        && frame.ui.has_key
        && is_enter_key(frame.ui.key_sym)
        && frame.ui.focused_id() == "log_list"
    {
        frame.ui.has_key = false;
        frame.ui.key_consumed = true;
        app.show_detail = true;
        app.detail_scroll = 0;
    }

    let row_h_log = if app.wrap { 38 } else { 22 };
    let list_h = frame.remaining_h().max(48);
    let line_num_w = FONT_W * sc * 5;
    let tag_w = FONT_W * sc * 4;
    let pad_x = frame.sc_px(8);
    let text_gap = frame.sc_px(8);
    let wrap_pad_y = frame.sc_px(3);
    let line_gap_y = frame.sc_px(1);
    let wrap_on = app.wrap;
    let mut gutter_buf = SmallStr::<12>::new();
    let mut open_detail = false;
    let mut clicked_status: Option<(usize, &'static str)> = None;

    frame.scroll_list(
        "log_list",
        &mut app.list,
        app.filtered.len(),
        row_h_log,
        list_h,
        |f, vis_idx, item| {
            let line_idx = app.filtered[vis_idx];
            let entry = app.lines[line_idx];
            let raw_line = &app.content[entry.start..entry.end];
            let rr = item.rect;
            let lcol = level_color(&t, entry.level);
            let txt_col = match entry.level {
                Level::Error => t.red,
                Level::Warn => t.amber,
                Level::Info => t.text_pri,
                Level::Other => t.text_sec,
            };
            let gtxt = kfmt!(&mut gutter_buf, "{:>4}", line_idx + 1);
            let text_x = rr.x + pad_x + line_num_w + text_gap + tag_w + text_gap;
            let max_tw = (rr.x + rr.w - pad_x - text_x).max(0);
            let level_tag = entry.level.tag();
            f.with_canvas(|c| {
                if !item.selected && entry.level == Level::Error {
                    draw::vline(c, rr.x, rr.y, rr.h, t.red, sc * 2);
                }
                let ty = if wrap_on {
                    rr.y + wrap_pad_y
                } else {
                    rr.y + (rr.h - FONT_H * sc) / 2
                };
                draw::text_clipped(c, rr.x + pad_x, ty, line_num_w, gtxt, t.text_dim);
                draw::text_clipped(
                    c,
                    rr.x + pad_x + line_num_w + text_gap,
                    ty,
                    tag_w,
                    level_tag,
                    lcol,
                );
                if wrap_on && max_tw > 0 {
                    let mut off = 0usize;
                    if let Some(len1) = font::wrap_next(raw_line, max_tw, sc, &mut off) {
                        draw::text_clipped(c, text_x, ty, max_tw, &raw_line[..len1], txt_col);
                    }
                    if off < raw_line.len() {
                        let start2 = off;
                        if let Some(len2) = font::wrap_next(raw_line, max_tw, sc, &mut off) {
                            let ty2 = ty + FONT_H * sc + line_gap_y;
                            draw::text_clipped(
                                c,
                                text_x,
                                ty2,
                                max_tw,
                                &raw_line[start2..start2 + len2],
                                txt_col,
                            );
                        }
                    }
                } else {
                    draw::text_clipped(c, text_x, ty, max_tw, raw_line, txt_col);
                }
            });
            if item.clicked {
                if f.ui.click_count() >= 2 {
                    open_detail = true;
                } else {
                    clicked_status = Some((line_idx + 1, entry.level.name()));
                }
            }
        },
    );

    if let Some((line_no, level_name)) = clicked_status {
        let msg = kfmt!("Line {line_no} ({level_name})");
        app.status.set(&msg);
    }
    if open_detail {
        app.show_detail = true;
        app.detail_scroll = 0;
    }
}

fn draw_summary(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let t = frame.theme;
    let col_w = ((frame.remaining_w() - 10) / 2).max(120);

    let mut size_buf = ValueStr::new();
    let size_txt = fmt_bytes(&mut size_buf, app.content.len());

    frame.hbox("sum_metrics", 0, 102, 0, 10, |f| {
        f.col("sum_col_l", col_w, 102, 0, 2, |f| {
            f.kv_row("kv_file", "File", truncate_str(app.source_name.as_str(), 22), t.text_pri, false);
            f.kv_row("kv_size", "Size", size_txt, t.text_pri, false);
            f.kv_row("kv_lines", "Lines", &kfmt!("{}", app.lines.len()), t.text_pri, false);
            f.kv_row("kv_filtered", "Filtered", &kfmt!("{}", app.filtered.len()), t.accent, false);
        });
        f.col("sum_col_r", col_w, 102, 0, 2, |f| {
            f.kv_row(
                "kv_errors",
                "Errors",
                &kfmt!("{}", app.err_count),
                if app.err_count > 0 { t.red } else { t.text_sec },
                false,
            );
            f.kv_row(
                "kv_warnings",
                "Warnings",
                &kfmt!("{}", app.warn_count),
                if app.warn_count > 0 { t.amber } else { t.text_sec },
                false,
            );
            f.kv_row(
                "kv_info",
                "Info",
                &kfmt!("{}", app.info_count),
                if app.info_count > 0 { t.green } else { t.text_sec },
                false,
            );
            f.kv_row("kv_other", "Other", &kfmt!("{}", app.other_count), t.text_sec, false);
        });
    });

    let denom = app.lines.len().max(1) as f32;
    let e_frac = app.err_count as f32 / denom;
    let w_frac = app.warn_count as f32 / denom;
    let i_frac = app.info_count as f32 / denom;
    let o_frac = app.other_count as f32 / denom;

    frame.hbox("sum_dist", 0, 56, 0, 10, |f| {
        f.col("dist_l", col_w, 56, 0, 4, |f| {
            f.progress(
                "bar_err",
                e_frac,
                6,
                t.red,
                Some(&kfmt!("Errors: {} ({:.0}%)", app.err_count, e_frac * 100.0)),
            );
            f.progress(
                "bar_warn",
                w_frac,
                6,
                t.amber,
                Some(&kfmt!("Warnings: {} ({:.0}%)", app.warn_count, w_frac * 100.0)),
            );
        });
        f.col("dist_r", col_w, 56, 0, 4, |f| {
            f.progress(
                "bar_info",
                i_frac,
                6,
                t.green,
                Some(&kfmt!("Info: {} ({:.0}%)", app.info_count, i_frac * 100.0)),
            );
            f.progress(
                "bar_other",
                o_frac,
                6,
                t.prog_queue,
                Some(&kfmt!("Other: {} ({:.0}%)", app.other_count, o_frac * 100.0)),
            );
        });
    });

    frame.label("err_excerpt_hdr", "First Matching Error Lines", t.text_sec);
    let excerpt = if app.error_excerpt.is_empty() {
        "No matching error lines."
    } else {
        app.error_excerpt.as_str()
    };
    let err_h = frame.remaining_h().max(48);
    frame.text_view("summary_errors", excerpt, err_h, &mut app.summary_scroll);
}

fn draw_detail_modal(frame: &mut UiFrame<'_, '_>, app: &mut AppState) {
    let t = frame.theme;
    let Some((line_idx, entry)) = app.selected_entry() else {
        app.show_detail = false;
        return;
    };
    let title = kfmt!("Line {} Detail", line_idx + 1);
    let meta_txt = kfmt!(
        "{} | offset {} | {} B",
        entry.level.name(),
        entry.start,
        entry.end.saturating_sub(entry.start)
    );
    let line_slice = &app.content[entry.start..entry.end];
    let mut do_copy = false;
    let mut do_close = false;

    frame.modal("detail_modal", &title, 560, 300, true, |f| {
        f.kv_row("detail_meta", "Metadata", &meta_txt, level_color(&t, entry.level), false);
        let view_h = (f.remaining_h() - 40).max(48);
        f.text_view("detail_text", line_slice, view_h, &mut app.detail_scroll);
        f.row("modal_btns", 30, 8, |f| {
            if f.button("modal_copy", "Copy Line", BtnStyle::Primary) {
                do_copy = true;
            }
            if f.button("modal_close", "Close", BtnStyle::Normal) {
                do_close = true;
            }
        });
    });

    if do_copy {
        copy_line(frame, &mut app.status, &app.content[entry.start..entry.end]);
    }
    if do_close {
        app.show_detail = false;
        app.detail_scroll = 0;
    }
}
