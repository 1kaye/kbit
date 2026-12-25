#![forbid(unsafe_code)]

use kbit::app::{AppConfig, AppCtx, run_app_with};
use kbit::print::{PrintTask, PrintTaskQueue, PrintTaskResult, cups_available, launch_kprint};
use kbit::{MOD_CTRL, ToastStr, kfmt};
use print_demo::{AppAction, AppState, EXPORT_PDF_PATH, draw_app};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn show_status(app: &mut AppState, ctx: &AppCtx<'_>, msg: &str, toast_ms: i32) {
    app.set_status(msg);
    ctx.toast(msg, toast_ms);
}

fn push_task(
    queue: &mut PrintTaskQueue,
    res: Result<PrintTask, String>,
    app: &mut AppState,
    ctx: &mut AppCtx<'_>,
) {
    match res {
        Ok(task) => {
            if !queue.push(task, ctx) {
                show_status(app, ctx, "Failed to watch CUPS task fd", 2600);
            }
        }
        Err(err) => show_status(app, ctx, err.as_str(), 2600),
    }
}

fn apply_result(
    res: PrintTaskResult,
    queue: &mut PrintTaskQueue,
    app: &mut AppState,
    ctx: &mut AppCtx<'_>,
) {
    match res {
        PrintTaskResult::Printers(Ok(printers)) => {
            let count = printers.len();
            app.set_printers(printers);
            let active_printer = (!app.options.printer.is_empty()).then(|| app.options.printer.clone());
            let mut buf = ToastStr::new();
            let msg = if count == 0 {
                kfmt!(&mut buf, "CUPS ready — no printers configured (PDF export enabled)")
            } else {
                kfmt!(&mut buf, "Discovered {count} CUPS printer(s)")
            };
            show_status(app, ctx, msg, 2000);
            if let Some(p) = active_printer {
                push_task(queue, PrintTask::query_options(&p), app, ctx);
                push_task(queue, PrintTask::list_jobs(Some(&p)), app, ctx);
            } else {
                push_task(queue, PrintTask::list_jobs(None), app, ctx);
            }
        }
        PrintTaskResult::Printers(Err(err)) => {
            let mut buf = ToastStr::new();
            let msg = kfmt!(&mut buf, "Printer scan: {err}");
            show_status(app, ctx, msg, 2600);
        }
        PrintTaskResult::Options(Ok(opts)) => {
            let n = opts.len();
            app.set_ppd_options(opts);
            let mut buf = ToastStr::new();
            app.set_status(kfmt!(&mut buf, "Loaded {n} PPD option(s)"));
        }
        PrintTaskResult::Options(Err(err)) => {
            app.set_ppd_options(Vec::new());
            let mut buf = ToastStr::new();
            app.set_status(kfmt!(&mut buf, "PPD query: {err}"));
        }
        PrintTaskResult::Jobs(Ok(jobs)) => app.set_jobs(jobs),
        PrintTaskResult::Jobs(Err(_)) => app.set_jobs(Vec::new()),
        PrintTaskResult::Submitted(Ok(job_id)) => {
            let mut buf = ToastStr::new();
            let msg = kfmt!(&mut buf, "Submitted print job: {job_id}");
            show_status(app, ctx, msg, 2600);
            let p = (!app.options.printer.is_empty()).then(|| app.options.printer.clone());
            push_task(queue, PrintTask::list_jobs(p.as_deref()), app, ctx);
        }
        PrintTaskResult::Submitted(Err(err)) => {
            let mut buf = ToastStr::new();
            let msg = kfmt!(&mut buf, "Print failed: {err}");
            show_status(app, ctx, msg, 3000);
        }
        PrintTaskResult::Cancelled(Ok(())) => {
            show_status(app, ctx, "Cancelled CUPS job", 2000);
            let p = (!app.options.printer.is_empty()).then(|| app.options.printer.clone());
            push_task(queue, PrintTask::list_jobs(p.as_deref()), app, ctx);
        }
        PrintTaskResult::Cancelled(Err(err)) => {
            let mut buf = ToastStr::new();
            let msg = kfmt!(&mut buf, "Cancel failed: {err}");
            show_status(app, ctx, msg, 2800);
        }
    }
    ctx.mark_dirty();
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

    let cfg = AppConfig {
        app_id: "print_demo".to_string(),
        title: "print_demo".to_string(),
        init_w: 1080,
        init_h: 700,
        min_w: 760,
        min_h: 520,
        ..AppConfig::default()
    };

    let mut queue = PrintTaskQueue::new();
    run_app_with(
        cfg,
        (initial, false),
        |frame, (app, quit)| {
            if frame.ui.shortcut(b'q' as u32, MOD_CTRL) {
                *quit = true;
            }
            draw_app(frame, app);
        },
        move |(app, quit), ctx, init| {
            if init {
                if app.cups_ready && std::env::var("KBIT_INSPECT").as_deref() != Ok("1") {
                    push_task(&mut queue, PrintTask::list_printers(), app, ctx);
                }
                app.busy = queue.is_busy();
                return;
            }
            if *quit {
                queue.cancel_all(ctx);
                ctx.quit();
                return;
            }
            if let Some(act) = app.take_action() {
                match act {
                    AppAction::RefreshPrinters => {
                        if cups_available() {
                            app.cups_ready = true;
                            push_task(&mut queue, PrintTask::list_printers(), app, ctx);
                        } else {
                            app.cups_ready = false;
                            show_status(app, ctx, "CUPS not available — PDF export ready", 2400);
                        }
                    }
                    AppAction::QueryPrinterOptions(printer) => {
                        if cups_available() {
                            push_task(&mut queue, PrintTask::query_options(&printer), app, ctx);
                            push_task(&mut queue, PrintTask::list_jobs(Some(&printer)), app, ctx);
                        }
                    }
                    AppAction::ExportPdf => {
                        let mut buf = ToastStr::new();
                        match export_pdf_to_disk(app) {
                            Ok(bytes) => {
                                let kib = bytes as f64 / 1024.0;
                                let msg = kfmt!(&mut buf, "Saved {EXPORT_PDF_PATH} ({kib:.1} KiB)");
                                show_status(app, ctx, msg, 2600);
                            }
                            Err(err) => {
                                let msg = kfmt!(&mut buf, "Export failed: {err}");
                                show_status(app, ctx, msg, 3000);
                            }
                        }
                    }
                    AppAction::PrintNow => match app.options.validate() {
                        Ok(()) => {
                            let pdf = app.compose_pdf();
                            let opts = app.options.clone();
                            push_task(
                                &mut queue,
                                PrintTask::submit_pdf_bytes(&pdf, "kbit print_demo", &opts),
                                app,
                                ctx,
                            );
                        }
                        Err(err) => {
                            let mut buf = ToastStr::new();
                            let msg = kfmt!(&mut buf, "Invalid print options: {err}");
                            show_status(app, ctx, msg, 3000);
                        }
                    },
                    AppAction::OpenInKprint => {
                        let res = export_pdf_to_disk(app)
                            .and_then(|_| launch_kprint(Some(Path::new(EXPORT_PDF_PATH))));
                        let mut buf = ToastStr::new();
                        match res {
                            Ok(()) => {
                                let msg = kfmt!(&mut buf, "Launched kprint ({EXPORT_PDF_PATH})");
                                show_status(app, ctx, msg, 2400);
                            }
                            Err(err) => {
                                let msg = kfmt!(&mut buf, "kprint: {err}");
                                show_status(app, ctx, msg, 3000);
                            }
                        }
                    }
                    AppAction::CancelJob(job_id) => {
                        push_task(&mut queue, PrintTask::cancel_job(&job_id), app, ctx);
                    }
                }
                ctx.mark_dirty();
            }
            for res in queue.poll_ready(ctx) {
                apply_result(res, &mut queue, app, ctx);
            }
            app.busy = queue.is_busy();
        },
    )
}
