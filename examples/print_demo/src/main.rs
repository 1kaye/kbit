#![forbid(unsafe_code)]

use kbit::loop_ev::{EventLoop, LoopControl, handle_csd_control};
use kbit::print::{PrintTask, PrintTaskResult, cups_available, launch_kprint};
use kbit::wl::{WlCallbacks, WlConfig, WlWindow};
use kbit::{KEY_ESCAPE, MOD_CTRL, ToastStr, Ui, kfmt};
use print_demo::{AppAction, AppState, EXPORT_PDF_PATH, draw_app};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fs;
use std::os::fd::RawFd;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

const POLLIN: i16 = 0x0001;

enum PendingReq {
    ListPrinters,
    QueryOptions(String),
    ListJobs(Option<String>),
    SubmitPdf {
        pdf: Vec<u8>,
        opts: kbit::print::PrintOptions,
    },
    CancelJob(String),
}

struct TaskRunner {
    active: Option<PrintTask>,
    watched_fd: Option<RawFd>,
    ready: Rc<Cell<bool>>,
    queue: VecDeque<PendingReq>,
}

impl TaskRunner {
    fn new() -> Self {
        Self {
            active: None,
            watched_fd: None,
            ready: Rc::new(Cell::new(false)),
            queue: VecDeque::new(),
        }
    }

    fn enqueue(&mut self, req: PendingReq) {
        self.queue.push_back(req);
    }

    fn is_busy(&self) -> bool {
        self.active.is_some() || !self.queue.is_empty()
    }

    fn pump(
        &mut self,
        ev_loop: &mut EventLoop,
        ctrl: &LoopControl,
        ui: &Rc<RefCell<Ui>>,
        state: &Rc<RefCell<AppState>>,
    ) {
        if self.active.is_some() && self.ready.replace(false) {
            let done = self.active.as_mut().is_some_and(PrintTask::read_chunk);
            if done {
                if let Some(fd) = self.watched_fd.take() {
                    ev_loop.unwatch_fd(fd);
                }
                if let Some(task) = self.active.take() {
                    let res = task.finish();
                    self.apply_result(res, ui, state);
                    ctrl.mark_dirty();
                }
            }
        }

        while self.active.is_none() {
            let Some(req) = self.queue.pop_front() else {
                break;
            };
            let spawned = match req {
                PendingReq::ListPrinters => PrintTask::list_printers(),
                PendingReq::QueryOptions(p) => PrintTask::query_options(&p),
                PendingReq::ListJobs(p) => PrintTask::list_jobs(p.as_deref()),
                PendingReq::SubmitPdf { pdf, opts } => {
                    PrintTask::submit_pdf_bytes(&pdf, "kbit print_demo", &opts)
                }
                PendingReq::CancelJob(id) => PrintTask::cancel_job(&id),
            };
            match spawned {
                Ok(task) => {
                    let fd = task.fd();
                    if fd >= 0 {
                        self.ready.set(false);
                        self.watched_fd = Some(fd);
                        let flag = self.ready.clone();
                        let ctrl_cb = ctrl.clone();
                        ev_loop.watch_fd(
                            fd,
                            POLLIN,
                            Box::new(move |_fd, _rev| {
                                flag.set(true);
                                ctrl_cb.mark_dirty();
                            }),
                        );
                        self.active = Some(task);
                        break;
                    }
                    let res = task.finish();
                    self.apply_result(res, ui, state);
                    ctrl.mark_dirty();
                }
                Err(err) => {
                    show_status(ui, state, err.as_str(), 2600);
                    ctrl.mark_dirty();
                }
            }
        }

        state.borrow_mut().busy = self.is_busy();
    }

    fn apply_result(
        &mut self,
        res: PrintTaskResult,
        ui: &Rc<RefCell<Ui>>,
        state: &Rc<RefCell<AppState>>,
    ) {
        match res {
            PrintTaskResult::Printers(Ok(printers)) => {
                let count = printers.len();
                let active_printer = {
                    let mut app = state.borrow_mut();
                    app.set_printers(printers);
                    if app.options.printer.is_empty() {
                        None
                    } else {
                        Some(app.options.printer.clone())
                    }
                };
                let mut buf = ToastStr::new();
                let msg = if count == 0 {
                    kfmt!(&mut buf, "CUPS ready — no printers configured (PDF export enabled)")
                } else {
                    kfmt!(&mut buf, "Discovered {count} CUPS printer(s)")
                };
                show_status(ui, state, msg, 2000);
                if let Some(p) = active_printer {
                    self.queue.push_back(PendingReq::QueryOptions(p.clone()));
                    self.queue.push_back(PendingReq::ListJobs(Some(p)));
                } else {
                    self.queue.push_back(PendingReq::ListJobs(None));
                }
            }
            PrintTaskResult::Printers(Err(err)) => {
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "Printer scan: {err}");
                show_status(ui, state, msg, 2600);
            }
            PrintTaskResult::Options(Ok(opts)) => {
                let n = opts.len();
                state.borrow_mut().set_ppd_options(opts);
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "Loaded {n} PPD option(s)");
                state.borrow_mut().set_status(msg);
            }
            PrintTaskResult::Options(Err(err)) => {
                state.borrow_mut().set_ppd_options(Vec::new());
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "PPD query: {err}");
                state.borrow_mut().set_status(msg);
            }
            PrintTaskResult::Jobs(Ok(jobs)) => {
                state.borrow_mut().set_jobs(jobs);
            }
            PrintTaskResult::Jobs(Err(_)) => {
                state.borrow_mut().set_jobs(Vec::new());
            }
            PrintTaskResult::Submitted(Ok(job_id)) => {
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "Submitted print job: {job_id}");
                show_status(ui, state, msg, 2600);
                let p = {
                    let app = state.borrow();
                    if app.options.printer.is_empty() {
                        None
                    } else {
                        Some(app.options.printer.clone())
                    }
                };
                self.queue.push_back(PendingReq::ListJobs(p));
            }
            PrintTaskResult::Submitted(Err(err)) => {
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "Print failed: {err}");
                show_status(ui, state, msg, 3000);
            }
            PrintTaskResult::Cancelled(Ok(())) => {
                show_status(ui, state, "Cancelled CUPS job", 2000);
                let p = {
                    let app = state.borrow();
                    if app.options.printer.is_empty() {
                        None
                    } else {
                        Some(app.options.printer.clone())
                    }
                };
                self.queue.push_back(PendingReq::ListJobs(p));
            }
            PrintTaskResult::Cancelled(Err(err)) => {
                let mut buf = ToastStr::new();
                let msg = kfmt!(&mut buf, "Cancel failed: {err}");
                show_status(ui, state, msg, 2800);
            }
        }
    }

    fn shutdown(&mut self, ev_loop: &mut EventLoop) {
        if let Some(fd) = self.watched_fd.take() {
            ev_loop.unwatch_fd(fd);
        }
        if let Some(mut task) = self.active.take() {
            task.cancel();
        }
        self.queue.clear();
    }
}

fn show_status(ui: &Rc<RefCell<Ui>>, state: &Rc<RefCell<AppState>>, msg: &str, toast_ms: i64) {
    state.borrow_mut().set_status(msg);
    let mut u = ui.borrow_mut();
    u.set_time(kbit::now_ms());
    u.toast(msg, toast_ms);
}

fn export_pdf_to_disk(app: &AppState) -> Result<usize, String> {
    let pdf = app.compose_pdf();
    if pdf.is_empty() {
        return Err("failed to compose PDF".to_string());
    }
    fs::write(EXPORT_PDF_PATH, &pdf).map_err(|e| format!("write {EXPORT_PDF_PATH}: {e}"))?;
    Ok(pdf.len())
}

fn main() -> ExitCode {
    let mut initial = AppState::new();
    initial.cups_ready = cups_available();

    let ui = Rc::new(RefCell::new(Ui::new()));
    let ctrl = LoopControl::new();
    let state = Rc::new(RefCell::new(initial));

    let cfg = WlConfig {
        app_id: "print_demo".to_string(),
        title: "print_demo".to_string(),
        init_w: 1080,
        init_h: 700,
        min_w: 760,
        min_h: 520,
        enable_clipboard: true,
        ..WlConfig::default()
    };

    let cbs = WlCallbacks {
        on_key: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |sym, _utf32, mods, utf8| {
                if (mods & MOD_CTRL) != 0 && (sym == b'q' as u32 || sym == b'Q' as u32) {
                    ctrl.quit();
                    return;
                }
                if sym == KEY_ESCAPE && ui.borrow().focused_id().is_empty() {
                    ctrl.quit();
                    return;
                }
                ui.borrow_mut().key(sym, mods, utf8);
                ctrl.mark_dirty();
            })
        }),
        on_pointer_move: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y| {
                if ui.borrow_mut().mouse_move(x, y) {
                    ctrl.mark_dirty();
                }
            })
        }),
        on_pointer_button_time: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |x, y, btn, pressed, time_ms| {
                ui.borrow_mut()
                    .mouse_button_time(x, y, btn, pressed, time_ms);
                ctrl.mark_dirty();
            })
        }),
        on_pointer_leave: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move || {
                ui.borrow_mut().mouse_leave();
                ctrl.mark_dirty();
            })
        }),
        on_scroll_xy: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |dx, dy, _px, _py| {
                ui.borrow_mut().scroll_xy(dx, dy);
                ctrl.mark_dirty();
            })
        }),
        on_text_preedit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8, c0, c1| {
                ui.borrow_mut().ime_preedit(utf8, c0, c1);
                ctrl.mark_dirty();
            })
        }),
        on_text_commit: Some({
            let ui = ui.clone();
            let ctrl = ctrl.clone();
            Box::new(move |utf8| {
                ui.borrow_mut().ime_commit(utf8);
                ctrl.mark_dirty();
            })
        }),
        on_resize: Some({
            let ctrl = ctrl.clone();
            Box::new(move |_pw, _ph, _s120, _sc| ctrl.mark_dirty())
        }),
        on_close: Some({
            let ctrl = ctrl.clone();
            Box::new(move || ctrl.quit())
        }),
        ..WlCallbacks::default()
    };

    let Some(wl) = WlWindow::create(&cfg, cbs) else {
        eprintln!("print_demo: failed to connect to Wayland display");
        return ExitCode::FAILURE;
    };
    let wl = Rc::new(RefCell::new(wl));

    let mut ev_loop = EventLoop::with_shared(Some(wl.clone()), ctrl.clone());
    ev_loop.set_ui_shared(
        ui.clone(),
        Box::new({
            let wl = wl.clone();
            let ctrl = ctrl.clone();
            let state = state.clone();
            move |frame| {
                handle_csd_control(frame, &mut wl.borrow_mut(), &ctrl, "print_demo");
                let mut app = state.borrow_mut();
                draw_app(frame, &mut app);
            }
        }),
    );

    let mut runner = TaskRunner::new();
    if state.borrow().cups_ready && std::env::var("KBIT_INSPECT").as_deref() != Ok("1") {
        runner.enqueue(PendingReq::ListPrinters);
        runner.pump(&mut ev_loop, &ctrl, &ui, &state);
    }

    while ev_loop.running() {
        let rc = ev_loop.step(-1);
        if rc <= 0 {
            break;
        }

        let action = state.borrow_mut().take_action();
        if let Some(act) = action {
            match act {
                AppAction::RefreshPrinters => {
                    if cups_available() {
                        state.borrow_mut().cups_ready = true;
                        runner.enqueue(PendingReq::ListPrinters);
                    } else {
                        state.borrow_mut().cups_ready = false;
                        show_status(&ui, &state, "CUPS not available — PDF export ready", 2400);
                    }
                    ctrl.mark_dirty();
                }
                AppAction::QueryPrinterOptions(printer) => {
                    if cups_available() {
                        runner.enqueue(PendingReq::QueryOptions(printer.clone()));
                        runner.enqueue(PendingReq::ListJobs(Some(printer)));
                    }
                    ctrl.mark_dirty();
                }
                AppAction::ExportPdf => {
                    let res = export_pdf_to_disk(&state.borrow());
                    let mut buf = ToastStr::new();
                    match res {
                        Ok(bytes) => {
                            let kib = bytes as f64 / 1024.0;
                            let msg = kfmt!(&mut buf, "Saved {EXPORT_PDF_PATH} ({kib:.1} KiB)");
                            show_status(&ui, &state, msg, 2600);
                        }
                        Err(err) => {
                            let msg = kfmt!(&mut buf, "Export failed: {err}");
                            show_status(&ui, &state, msg, 3000);
                        }
                    }
                    ctrl.mark_dirty();
                }
                AppAction::PrintNow => {
                    let prep = {
                        let app = state.borrow();
                        match app.options.validate() {
                            Ok(()) => Ok((app.compose_pdf(), app.options.clone())),
                            Err(err) => Err(err),
                        }
                    };
                    match prep {
                        Ok((pdf, opts)) => {
                            runner.enqueue(PendingReq::SubmitPdf { pdf, opts });
                        }
                        Err(err) => {
                            let mut buf = ToastStr::new();
                            let msg = kfmt!(&mut buf, "Invalid print options: {err}");
                            show_status(&ui, &state, msg, 3000);
                        }
                    }
                    ctrl.mark_dirty();
                }
                AppAction::OpenInKprint => {
                    let res = export_pdf_to_disk(&state.borrow())
                        .and_then(|_| launch_kprint(Some(Path::new(EXPORT_PDF_PATH))));
                    let mut buf = ToastStr::new();
                    match res {
                        Ok(()) => {
                            let msg = kfmt!(&mut buf, "Launched kprint ({EXPORT_PDF_PATH})");
                            show_status(&ui, &state, msg, 2400);
                        }
                        Err(err) => {
                            let msg = kfmt!(&mut buf, "kprint: {err}");
                            show_status(&ui, &state, msg, 3000);
                        }
                    }
                    ctrl.mark_dirty();
                }
                AppAction::CancelJob(job_id) => {
                    runner.enqueue(PendingReq::CancelJob(job_id));
                    ctrl.mark_dirty();
                }
            }
        }

        runner.pump(&mut ev_loop, &ctrl, &ui, &state);
    }

    runner.shutdown(&mut ev_loop);
    ExitCode::SUCCESS
}
