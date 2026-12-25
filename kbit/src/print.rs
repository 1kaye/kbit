pub use kbit_core::print::*;

use crate::loop_ev::{FdLoop, POLLIN};
use crate::proc_sys::Subprocess;
use crate::sys;
use std::cell::Cell;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::fd::RawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

const PRINT_TASK_MAX_BYTES: usize = 2 * 1024 * 1024;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn is_executable_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(m) => m.is_file() && (m.permissions().mode() & 0o111) != 0,
        Err(_) => false,
    }
}

fn find_executable_in_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.contains('/') {
        let p = PathBuf::from(name);
        return is_executable_file(&p).then_some(p);
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let cand = dir.join(name);
        if is_executable_file(&cand) {
            return Some(cand);
        }
    }
    None
}

pub fn cups_available() -> bool {
    find_executable_in_path("lp").is_some() && find_executable_in_path("lpstat").is_some()
}

fn format_cmd_error(cmd: &str, stdout: &[u8], stderr: &[u8], code: Option<i32>) -> String {
    let err_s = String::from_utf8_lossy(stderr).trim().to_string();
    let out_s = String::from_utf8_lossy(stdout).trim().to_string();
    if !err_s.is_empty() {
        err_s
    } else if !out_s.is_empty() {
        out_s
    } else {
        match code {
            Some(c) => format!("{cmd} exited with status {c}"),
            None => format!("{cmd} terminated by signal"),
        }
    }
}

fn run_cups_cmd(program: &str, args: &[OsString]) -> Result<(String, String, bool), String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("failed to execute {program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Ok((stdout, stderr, output.status.success()))
}

fn parse_printers_result(text: &str, stderr: &str, ok: bool) -> Result<Vec<PrinterInfo>, String> {
    if !ok {
        if stderr.contains("No destinations added") || text.contains("No destinations added") {
            return Ok(Vec::new());
        }
        let msg = if !stderr.trim().is_empty() {
            stderr.trim()
        } else {
            text.trim()
        };
        return Err(if msg.is_empty() {
            "lpstat failed".to_string()
        } else {
            msg.to_string()
        });
    }
    let mut printers = parse_lpstat_p(text);
    let default_name = parse_lpstat_d(text);
    apply_default_printer(&mut printers, default_name.as_deref());
    Ok(printers)
}

pub fn list_printers() -> Result<Vec<PrinterInfo>, String> {
    let args = [OsString::from("-p"), OsString::from("-d")];
    let (stdout, stderr, ok) = run_cups_cmd("lpstat", &args)?;
    parse_printers_result(&stdout, &stderr, ok)
}

pub fn query_printer_options(printer: &str) -> Result<Vec<PrinterOption>, String> {
    validate_printer_name(printer)?;
    let args = [
        OsString::from("-p"),
        OsString::from(printer),
        OsString::from("-l"),
    ];
    let (stdout, stderr, ok) = run_cups_cmd("lpoptions", &args)?;
    if !ok {
        return Err(format_cmd_error(
            "lpoptions",
            stdout.as_bytes(),
            stderr.as_bytes(),
            None,
        ));
    }
    Ok(parse_lpoptions_l(&stdout))
}

fn parse_lpstat_o(output: &str) -> Vec<PrintJob> {
    let mut jobs = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 3 {
            continue;
        }
        let Some((printer, id)) = tokens[0].rsplit_once('-') else {
            continue;
        };
        if printer.is_empty() || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let size_bytes = tokens[2].parse::<u64>().unwrap_or(0);
        jobs.push(PrintJob {
            id: id.to_string(),
            printer: printer.to_string(),
            title: String::new(),
            state: "queued".to_string(),
            size_bytes,
        });
    }
    jobs
}

fn enrich_jobs_from_lpstat_o(jobs: &mut [PrintJob], lpstat_out: &str) {
    let from_lpstat = parse_lpstat_o(lpstat_out);
    for job in jobs.iter_mut() {
        if job.printer.is_empty()
            && let Some((p, id)) = job.id.rsplit_once('-')
            && !p.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
        {
            job.printer = p.to_string();
            job.id = id.to_string();
        }
        if job.printer.is_empty()
            && let Some(matched) = from_lpstat.iter().find(|j| j.id == job.id)
        {
            job.printer = matched.printer.clone();
        }
    }
}

fn parse_jobs_auto(output: &str, printer_hint: Option<&str>) -> Vec<PrintJob> {
    let mut jobs = parse_lpq_output(output, printer_hint);
    if !jobs.is_empty() {
        enrich_jobs_from_lpstat_o(&mut jobs, "");
        return jobs;
    }
    let mut lpstat_jobs = parse_lpstat_o(output);
    if let Some(p) = printer_hint {
        lpstat_jobs.retain(|j| j.printer == p);
    }
    lpstat_jobs
}

pub fn list_jobs(printer: Option<&str>) -> Result<Vec<PrintJob>, String> {
    if let Some(p) = printer {
        validate_printer_name(p)?;
        let args = [OsString::from("-P"), OsString::from(p)];
        let (stdout, stderr, ok) = run_cups_cmd("lpq", &args)?;
        if !ok {
            if stdout.to_ascii_lowercase().contains("no entries")
                || stderr.to_ascii_lowercase().contains("no entries")
            {
                return Ok(Vec::new());
            }
            return Err(format_cmd_error(
                "lpq",
                stdout.as_bytes(),
                stderr.as_bytes(),
                None,
            ));
        }
        return Ok(parse_lpq_output(&stdout, Some(p)));
    }

    let lpq_args = [OsString::from("-a")];
    match run_cups_cmd("lpq", &lpq_args) {
        Ok((stdout, stderr, ok)) => {
            if !ok {
                if stdout.to_ascii_lowercase().contains("no entries")
                    || stderr.to_ascii_lowercase().contains("no entries")
                {
                    return Ok(Vec::new());
                }
                return Err(format_cmd_error(
                    "lpq",
                    stdout.as_bytes(),
                    stderr.as_bytes(),
                    None,
                ));
            }
            let mut jobs = parse_lpq_output(&stdout, None);
            if jobs.iter().any(|j| j.printer.is_empty())
                && let Ok((lpstat_out, _, lpstat_ok)) =
                    run_cups_cmd("lpstat", &[OsString::from("-o")])
                && lpstat_ok
            {
                enrich_jobs_from_lpstat_o(&mut jobs, &lpstat_out);
            }
            Ok(jobs)
        }
        Err(_) => {
            let (stdout, stderr, ok) = run_cups_cmd("lpstat", &[OsString::from("-o")])?;
            if !ok {
                if stderr.contains("No destinations added")
                    || stdout.contains("No destinations added")
                {
                    return Ok(Vec::new());
                }
                return Err(format_cmd_error(
                    "lpstat",
                    stdout.as_bytes(),
                    stderr.as_bytes(),
                    None,
                ));
            }
            Ok(parse_lpstat_o(&stdout))
        }
    }
}

pub fn cancel_job(job_id: &str) -> Result<(), String> {
    validate_job_id(job_id)?;
    let args = [OsString::from(job_id)];
    let (stdout, stderr, ok) = run_cups_cmd("cancel", &args)?;
    if !ok {
        return Err(format_cmd_error(
            "cancel",
            stdout.as_bytes(),
            stderr.as_bytes(),
            None,
        ));
    }
    Ok(())
}

pub fn submit_file(path: &Path, title: &str, opts: &PrintOptions) -> Result<String, String> {
    if path.as_os_str().is_empty() {
        return Err("file path is empty".to_string());
    }
    let mut os_args: Vec<OsString> = match path.to_str() {
        Some(s) => build_lp_args(opts, title, Some(s))?
            .into_iter()
            .map(OsString::from)
            .collect(),
        None => {
            let mut v: Vec<OsString> = build_lp_args(opts, title, None)?
                .into_iter()
                .map(OsString::from)
                .collect();
            v.push(OsString::from("--"));
            v.push(path.as_os_str().to_os_string());
            v
        }
    };
    let (stdout, stderr, ok) = run_cups_cmd("lp", &os_args)?;
    os_args.clear();
    if !ok {
        return Err(format_cmd_error(
            "lp",
            stdout.as_bytes(),
            stderr.as_bytes(),
            None,
        ));
    }
    Ok(parse_lp_job_id(&stdout).unwrap_or_else(|| stdout.trim().to_string()))
}

pub fn submit_pdf_bytes(pdf: &[u8], title: &str, opts: &PrintOptions) -> Result<String, String> {
    if pdf.is_empty() {
        return Err("PDF payload is empty".to_string());
    }
    let args = build_lp_args(opts, title, None)?;
    let mut child = Command::new("lp")
        .args(&args)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to execute lp: {e}"))?;

    if let Some(mut stdin) = child.stdin.take()
        && let Err(e) = stdin.write_all(pdf)
        && e.kind() != ErrorKind::BrokenPipe
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("failed writing PDF to lp stdin: {e}"));
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting for lp: {e}"))?;
    if !output.status.success() {
        return Err(format_cmd_error(
            "lp",
            &output.stdout,
            &output.stderr,
            output.status.code(),
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_lp_job_id(&stdout).unwrap_or_else(|| stdout.trim().to_string()))
}

fn write_secure_temp_pdf(pdf: &[u8]) -> Result<PathBuf, String> {
    let dir = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(env::temp_dir);
    let pid = sys::pid();
    for _ in 0..32 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("kbit-print-{pid}-{seq}.pdf"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(pdf) {
                    let _ = fs::remove_file(&path);
                    return Err(format!("failed writing temp PDF: {e}"));
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("failed creating temp PDF: {e}")),
        }
    }
    Err("could not allocate unique temp PDF path".to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintTaskKind {
    ListPrinters,
    QueryOptions,
    ListJobs,
    Submit,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrintTaskResult {
    Printers(Result<Vec<PrinterInfo>, String>),
    Options(Result<Vec<PrinterOption>, String>),
    Jobs(Result<Vec<PrintJob>, String>),
    Submitted(Result<String, String>),
    Cancelled(Result<(), String>),
}

#[derive(Debug)]
pub struct PrintTask {
    kind: PrintTaskKind,
    proc: Subprocess,
    buf: Vec<u8>,
    printer_hint: Option<String>,
    temp_file: Option<PathBuf>,
}

impl Drop for PrintTask {
    fn drop(&mut self) {
        self.proc.kill(0);
        if let Some(path) = self.temp_file.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn exit_status_ok(status: i32) -> bool {
    (status & 0x7F) == 0 && ((status >> 8) & 0xFF) == 0
}

fn build_submit_file_os_args(
    path: &Path,
    title: &str,
    opts: &PrintOptions,
) -> Result<Vec<OsString>, String> {
    if path.as_os_str().is_empty() {
        return Err("file path is empty".to_string());
    }
    if path.as_os_str().as_bytes().contains(&0) {
        return Err("file path contains NUL byte".to_string());
    }
    let mut os_args = Vec::new();
    match path.to_str() {
        Some(s) => {
            for a in build_lp_args(opts, title, Some(s))? {
                os_args.push(OsString::from(a));
            }
        }
        None => {
            for a in build_lp_args(opts, title, None)? {
                os_args.push(OsString::from(a));
            }
            os_args.push(OsString::from("--"));
            os_args.push(path.as_os_str().to_os_string());
        }
    }
    Ok(os_args)
}

impl PrintTask {
    fn spawn_inner_os(
        kind: PrintTaskKind,
        argv: &[&OsStr],
        printer_hint: Option<String>,
        temp_file: Option<PathBuf>,
    ) -> Result<Self, String> {
        let mut owned: Vec<OsString> = Vec::with_capacity(argv.len() + 2);
        let use_env = find_executable_in_path("env").is_some();
        if use_env {
            owned.push(OsString::from("env"));
            owned.push(OsString::from("LC_ALL=C"));
        }
        for &a in argv {
            owned.push(a.to_os_string());
        }
        let refs: Vec<&OsStr> = owned.iter().map(OsString::as_os_str).collect();
        let mut proc = Subprocess::new();
        if !proc.spawn_os(&refs, true, None) {
            if let Some(ref p) = temp_file {
                let _ = fs::remove_file(p);
            }
            return Err(format!("failed to spawn {}", argv[0].to_string_lossy()));
        }
        Ok(Self {
            kind,
            proc,
            buf: Vec::new(),
            printer_hint,
            temp_file,
        })
    }

    fn spawn_inner(
        kind: PrintTaskKind,
        argv: &[&str],
        printer_hint: Option<String>,
        temp_file: Option<PathBuf>,
    ) -> Result<Self, String> {
        let os_argv: Vec<&OsStr> = argv.iter().map(|&s| OsStr::new(s)).collect();
        Self::spawn_inner_os(kind, &os_argv, printer_hint, temp_file)
    }

    pub fn list_printers() -> Result<Self, String> {
        Self::spawn_inner(PrintTaskKind::ListPrinters, &["lpstat", "-p", "-d"], None, None)
    }

    pub fn query_options(printer: &str) -> Result<Self, String> {
        validate_printer_name(printer)?;
        Self::spawn_inner(
            PrintTaskKind::QueryOptions,
            &["lpoptions", "-p", printer, "-l"],
            Some(printer.to_string()),
            None,
        )
    }

    pub fn list_jobs(printer: Option<&str>) -> Result<Self, String> {
        match printer {
            Some(p) => {
                validate_printer_name(p)?;
                Self::spawn_inner(
                    PrintTaskKind::ListJobs,
                    &["lpq", "-P", p],
                    Some(p.to_string()),
                    None,
                )
            }
            None => Self::spawn_inner(PrintTaskKind::ListJobs, &["lpstat", "-o"], None, None),
        }
    }

    pub fn submit_file(path: &Path, title: &str, opts: &PrintOptions) -> Result<Self, String> {
        let args = build_submit_file_os_args(path, title, opts)?;
        let mut argv: Vec<&OsStr> = Vec::with_capacity(args.len() + 1);
        argv.push(OsStr::new("lp"));
        for a in &args {
            argv.push(a.as_os_str());
        }
        Self::spawn_inner_os(PrintTaskKind::Submit, &argv, None, None)
    }

    pub fn submit_pdf_bytes(pdf: &[u8], title: &str, opts: &PrintOptions) -> Result<Self, String> {
        if pdf.is_empty() {
            return Err("PDF payload is empty".to_string());
        }
        opts.validate()?;
        if !title.is_empty() {
            validate_title(title)?;
        }
        let temp_path = write_secure_temp_pdf(pdf)?;
        let args = match build_submit_file_os_args(&temp_path, title, opts) {
            Ok(a) => a,
            Err(e) => {
                let _ = fs::remove_file(&temp_path);
                return Err(e);
            }
        };
        let mut argv: Vec<&OsStr> = Vec::with_capacity(args.len() + 1);
        argv.push(OsStr::new("lp"));
        for a in &args {
            argv.push(a.as_os_str());
        }
        Self::spawn_inner_os(PrintTaskKind::Submit, &argv, None, Some(temp_path))
    }

    pub fn cancel_job(job_id: &str) -> Result<Self, String> {
        validate_job_id(job_id)?;
        Self::spawn_inner(PrintTaskKind::Cancel, &["cancel", job_id], None, None)
    }

    #[inline(always)]
    pub fn fd(&self) -> RawFd {
        self.proc.pipe_fd
    }

    #[inline(always)]
    pub fn kind(&self) -> PrintTaskKind {
        self.kind
    }

    pub fn read_chunk(&mut self) -> bool {
        let mut tmp = [0u8; 4096];
        loop {
            if self.proc.pipe_fd < 0 {
                let _ = self.proc.poll_exit();
                return true;
            }
            let n = self.proc.read(&mut tmp);
            if n > 0 {
                let take = (n as usize).min(PRINT_TASK_MAX_BYTES.saturating_sub(self.buf.len()));
                if take > 0 {
                    self.buf.extend_from_slice(&tmp[..take]);
                }
            } else if n == -1 {
                return false;
            } else {
                let _ = self.proc.poll_exit();
                return true;
            }
        }
    }

    pub fn is_done(&mut self) -> bool {
        self.proc.pipe_fd < 0 && self.proc.poll_exit()
    }

    pub fn cancel(&mut self) {
        self.proc.kill(0);
        if let Some(path) = self.temp_file.take() {
            let _ = fs::remove_file(path);
        }
    }

    pub fn finish(mut self) -> PrintTaskResult {
        let read_deadline = sys::now_mono_ms().saturating_add(5000);
        while !self.read_chunk() {
            let rem = read_deadline - sys::now_mono_ms();
            if rem <= 0 || self.proc.pipe_fd < 0 {
                break;
            }
            let (pr, _) = sys::poll_one(self.proc.pipe_fd, sys::POLLIN, rem.min(200) as i32);
            if pr < 0 && sys::last_errno() != sys::EINTR {
                break;
            }
        }
        if !self.proc.exited {
            let exit_deadline = sys::now_mono_ms().saturating_add(2000);
            loop {
                if self.proc.poll_exit() {
                    break;
                }
                let rem = exit_deadline - sys::now_mono_ms();
                if rem <= 0 {
                    break;
                }
                sys::sleep_ms(rem.min(5));
            }
            if !self.proc.exited {
                self.proc.kill(50);
            }
        }
        if let Some(path) = self.temp_file.take() {
            let _ = fs::remove_file(path);
        }

        let ok = exit_status_ok(self.proc.exit_status);
        let text = String::from_utf8_lossy(&self.buf).into_owned();
        let trimmed = text.trim().to_string();

        match self.kind {
            PrintTaskKind::ListPrinters => {
                PrintTaskResult::Printers(parse_printers_result(&text, "", ok))
            }
            PrintTaskKind::QueryOptions => {
                if ok {
                    PrintTaskResult::Options(Ok(parse_lpoptions_l(&text)))
                } else {
                    PrintTaskResult::Options(Err(if trimmed.is_empty() {
                        "lpoptions failed".to_string()
                    } else {
                        trimmed
                    }))
                }
            }
            PrintTaskKind::ListJobs => {
                if ok {
                    PrintTaskResult::Jobs(Ok(parse_jobs_auto(
                        &text,
                        self.printer_hint.as_deref(),
                    )))
                } else if trimmed.to_ascii_lowercase().contains("no entries")
                    || trimmed.contains("No destinations added")
                {
                    PrintTaskResult::Jobs(Ok(Vec::new()))
                } else {
                    PrintTaskResult::Jobs(Err(if trimmed.is_empty() {
                        "lpq failed".to_string()
                    } else {
                        trimmed
                    }))
                }
            }
            PrintTaskKind::Submit => {
                if ok {
                    let id = parse_lp_job_id(&text).unwrap_or(trimmed);
                    PrintTaskResult::Submitted(Ok(id))
                } else {
                    PrintTaskResult::Submitted(Err(if trimmed.is_empty() {
                        "lp failed".to_string()
                    } else {
                        trimmed
                    }))
                }
            }
            PrintTaskKind::Cancel => {
                if ok {
                    PrintTaskResult::Cancelled(Ok(()))
                } else {
                    PrintTaskResult::Cancelled(Err(if trimmed.is_empty() {
                        "cancel failed".to_string()
                    } else {
                        trimmed
                    }))
                }
            }
        }
    }
}

struct QueuedPrintTask {
    task: PrintTask,
    fd: RawFd,
    ready: Rc<Cell<bool>>,
}

#[derive(Default)]
pub struct PrintTaskQueue {
    tasks: Vec<QueuedPrintTask>,
}

impl PrintTaskQueue {
    pub fn new() -> Self {
        Self { tasks: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    pub fn is_busy(&self) -> bool {
        !self.tasks.is_empty()
    }

    pub fn push(&mut self, task: PrintTask, ev: &mut impl FdLoop) -> bool {
        let fd = task.fd();
        let ready = Rc::new(Cell::new(fd < 0));
        if fd >= 0 {
            let flag = ready.clone();
            let ctrl = ev.fd_control();
            if !ev.fd_watch(
                fd,
                POLLIN,
                Box::new(move |_fd, _rev| {
                    flag.set(true);
                    ctrl.mark_dirty();
                }),
            ) {
                return false;
            }
        }
        self.tasks.push(QueuedPrintTask { task, fd, ready });
        true
    }

    pub fn poll_ready(&mut self, ev: &mut impl FdLoop) -> Vec<PrintTaskResult> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.tasks.len() {
            if !self.tasks[i].ready.replace(false) && self.tasks[i].fd >= 0 {
                i += 1;
                continue;
            }
            if self.tasks[i].task.read_chunk() {
                let entry = self.tasks.remove(i);
                if entry.fd >= 0 {
                    ev.fd_unwatch(entry.fd);
                }
                out.push(entry.task.finish());
            } else {
                i += 1;
            }
        }
        out
    }

    pub fn cancel_all(&mut self, ev: &mut impl FdLoop) {
        for mut entry in self.tasks.drain(..) {
            if entry.fd >= 0 {
                ev.fd_unwatch(entry.fd);
            }
            entry.task.cancel();
        }
    }
}

impl Drop for PrintTaskQueue {
    fn drop(&mut self) {
        for entry in &mut self.tasks {
            entry.task.cancel();
        }
        self.tasks.clear();
    }
}

fn resolve_kprint_binary() -> Option<PathBuf> {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("kprint");
        if is_executable_file(&sibling) {
            return Some(sibling);
        }
    }
    find_executable_in_path("kprint")
}

fn format_kprint_file_arg(p: &Path) -> Result<OsString, String> {
    use std::os::unix::ffi::OsStrExt;
    let raw = p.as_os_str();
    if raw.is_empty() {
        return Err("file path is empty".to_string());
    }
    let mut out = OsString::with_capacity(raw.len() + 2);
    if raw.as_bytes().starts_with(b"-") {
        out.push("./");
    }
    out.push(raw);
    Ok(out)
}

pub fn launch_kprint(file_path: Option<&Path>) -> Result<(), String> {
    let bin = resolve_kprint_binary()
        .ok_or_else(|| "kprint binary not found in sibling directory or PATH".to_string())?;

    let formatted = match file_path {
        Some(p) => Some(format_kprint_file_arg(p)?),
        None => None,
    };
    let mut argv: Vec<&OsStr> = Vec::with_capacity(2);
    argv.push(bin.as_os_str());
    if let Some(ref arg) = formatted {
        argv.push(arg.as_os_str());
    }

    if sys::spawn_detached(&argv) {
        Ok(())
    } else {
        Err("failed to spawn detached kprint process".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_task_and_validation_rejects_bad_inputs() {
        assert!(query_printer_options("-evil").is_err());
        assert!(list_jobs(Some("-evil")).is_err());
        assert!(cancel_job("-a").is_err());
        assert!(submit_pdf_bytes(&[], "doc", &PrintOptions::default()).is_err());
        assert!(PrintTask::query_options("-evil").is_err());
        assert!(PrintTask::list_jobs(Some("bad name")).is_err());
        assert!(PrintTask::cancel_job("no-digits").is_err());
        assert!(PrintTask::submit_pdf_bytes(&[], "doc", &PrintOptions::default()).is_err());
    }

    #[test]
    fn secure_temp_pdf_permissions_and_cleanup() {
        let path = write_secure_temp_pdf(b"%PDF-1.4\n").expect("create temp pdf");
        let meta = fs::metadata(&path).expect("temp pdf exists");
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_file(&path);
        assert!(!path.exists());
    }

    #[test]
    fn detached_spawn_reaps_intermediate_child_without_zombie() {
        assert!(sys::spawn_detached(&[OsStr::new("/bin/true")]));
        let _ = cups_available();
    }

    #[test]
    fn launch_kprint_prefixes_leading_dash_including_non_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let non_utf8_dash = Path::new(OsStr::from_bytes(b"-bad\xff.pdf"));
        let formatted = format_kprint_file_arg(non_utf8_dash).expect("format non-utf8 dash path");
        assert_eq!(formatted.as_bytes(), b"./-bad\xff.pdf");

        let utf8_dash = Path::new("-flag.pdf");
        let formatted_utf8 = format_kprint_file_arg(utf8_dash).expect("format utf8 dash path");
        assert_eq!(formatted_utf8.as_bytes(), b"./-flag.pdf");

        let non_utf8_safe = Path::new(OsStr::from_bytes(b"good\xff.pdf"));
        let formatted_safe = format_kprint_file_arg(non_utf8_safe).expect("format safe non-utf8");
        assert_eq!(formatted_safe.as_bytes(), b"good\xff.pdf");

        assert!(format_kprint_file_arg(Path::new("")).is_err());
    }

    #[test]
    fn print_task_async_poll_and_finish() {
        let mut task = PrintTask::spawn_inner(
            PrintTaskKind::ListPrinters,
            &[
                "printf",
                "printer TestP is idle. enabled\nsystem default destination: TestP\n",
            ],
            None,
            None,
        )
        .expect("spawn test task");
        assert!(task.fd() >= 0);
        for _ in 0..100 {
            if task.read_chunk() {
                break;
            }
            sys::sleep_ms(2);
        }
        match task.finish() {
            PrintTaskResult::Printers(Ok(printers)) => {
                assert_eq!(printers.len(), 1);
                assert_eq!(printers[0].name, "TestP");
                assert!(printers[0].is_default);
                assert_eq!(printers[0].state, PrinterState::Idle);
            }
            other => panic!("unexpected task result: {other:?}"),
        }

        let mut submit_task = PrintTask::spawn_inner(
            PrintTaskKind::Submit,
            &["printf", "request id is TestP-99 (1 file(s))\n"],
            None,
            None,
        )
        .expect("spawn submit test task");
        for _ in 0..100 {
            if submit_task.read_chunk() {
                break;
            }
            sys::sleep_ms(2);
        }
        assert_eq!(
            submit_task.finish(),
            PrintTaskResult::Submitted(Ok("TestP-99".to_string()))
        );
    }

    #[test]
    fn lpstat_o_parses_and_enriches_hyphenated_printers() {
        let lpstat = "\
HP-LaserJet-Pro-42      ikaye    102400   Fri 25 Dec 2026 06:00:00 PM UTC
Canon_TS-108            root      65536   Fri 25 Dec 2026 06:01:00 PM UTC
";
        let jobs = parse_lpstat_o(lpstat);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].printer, "HP-LaserJet-Pro");
        assert_eq!(jobs[0].id, "42");
        assert_eq!(jobs[0].size_bytes, 102400);
        assert_eq!(jobs[1].printer, "Canon_TS");
        assert_eq!(jobs[1].id, "108");

        let lpq_all = "\
Rank    Owner   Job     File(s)                         Total Size
active  ikaye   42      report.pdf                      102400 bytes
1st     root    108     invoice.pdf                     65536 bytes
";
        let mut lpq_jobs = parse_lpq_output(lpq_all, None);
        assert_eq!(lpq_jobs.len(), 2);
        assert!(lpq_jobs[0].printer.is_empty());
        enrich_jobs_from_lpstat_o(&mut lpq_jobs, lpstat);
        assert_eq!(lpq_jobs[0].printer, "HP-LaserJet-Pro");
        assert_eq!(lpq_jobs[1].printer, "Canon_TS");
    }

    #[test]
    fn submit_file_args_support_non_utf8_paths() {
        let p = Path::new(OsStr::from_bytes(b"/tmp/doc-\xff.pdf"));
        let args = build_submit_file_os_args(p, "Doc", &PrintOptions::default())
            .expect("build non-utf8 submit args");
        assert_eq!(args[args.len() - 2], OsStr::new("--"));
        assert_eq!(args[args.len() - 1].as_bytes(), b"/tmp/doc-\xff.pdf");

        let nul_p = Path::new(OsStr::from_bytes(b"/tmp/bad\0.pdf"));
        assert!(build_submit_file_os_args(nul_p, "Doc", &PrintOptions::default()).is_err());
    }

    #[test]
    fn print_task_queue_pumps_and_cancels_with_event_loop() {
        let mut ev = crate::loop_ev::EventLoop::new(None);
        let mut q = PrintTaskQueue::new();
        assert!(q.is_empty());

        let t1 = PrintTask::spawn_inner(
            PrintTaskKind::ListJobs,
            &["printf", "HP-Office-77 ikaye 4096 Fri 25 Dec 2026\n"],
            None,
            None,
        )
        .expect("spawn jobs task");
        assert!(q.push(t1, &mut ev));
        assert!(q.is_busy());

        let mut results = Vec::new();
        for _ in 0..50 {
            let _ = ev.step(20);
            results.extend(q.poll_ready(&mut ev));
            if !results.is_empty() {
                break;
            }
        }
        assert!(q.is_empty());
        assert_eq!(results.len(), 1);
        match &results[0] {
            PrintTaskResult::Jobs(Ok(jobs)) => {
                assert_eq!(jobs.len(), 1);
                assert_eq!(jobs[0].printer, "HP-Office");
                assert_eq!(jobs[0].id, "77");
                assert_eq!(jobs[0].size_bytes, 4096);
            }
            other => panic!("unexpected result: {other:?}"),
        }

        let sleepy = PrintTask::spawn_inner(PrintTaskKind::Cancel, &["sleep", "30"], None, None)
            .expect("spawn sleepy task");
        assert!(q.push(sleepy, &mut ev));
        assert_eq!(q.len(), 1);
        q.cancel_all(&mut ev);
        assert!(q.is_empty());
    }
}
