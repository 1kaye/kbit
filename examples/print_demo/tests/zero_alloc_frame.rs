use kbit_core::print::{PrintJob, PrinterInfo, PrinterOption, PrinterState};
use kbit_core::test_harness::TestHarness;
use print_demo::{AppState, draw_app};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            REALLOCS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(new_size, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[test]
fn steady_state_frames_zero_alloc() {
    let mut t = TestHarness::new(1080, 700, 1).expect("harness init");
    let mut app = AppState::new();
    app.cups_ready = true;
    app.set_printers(vec![PrinterInfo {
        name: "Canon_G3010".to_string(),
        state: PrinterState::Idle,
        is_default: true,
        info: "is idle".to_string(),
    }]);
    app.set_ppd_options(vec![
        PrinterOption {
            key: "ColorModel".to_string(),
            label: "Color Model".to_string(),
            default_val: "RGB".to_string(),
            choices: vec!["RGB".to_string(), "Gray".to_string()],
        },
        PrinterOption {
            key: "MediaType".to_string(),
            label: "Media Type".to_string(),
            default_val: "Plain".to_string(),
            choices: vec!["Plain".to_string(), "Glossy".to_string()],
        },
        PrinterOption {
            key: "ScaleRatio".to_string(),
            label: "Scale Ratio".to_string(),
            default_val: "100".to_string(),
            choices: (10..=400).map(|v| v.to_string()).collect(),
        },
    ]);
    app.set_jobs(vec![PrintJob {
        id: "Canon_G3010-12".to_string(),
        printer: "Canon_G3010".to_string(),
        title: "test_pattern.pdf".to_string(),
        state: "active".to_string(),
        size_bytes: 131_072,
    }]);

    for tab in 0..2 {
        app.active_tab = tab;
        for _ in 0..3 {
            t.frame(|f| draw_app(f, &mut app));
        }
    }

    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);

    for i in 0..20 {
        app.active_tab = i % 2;
        t.frame(|f| draw_app(f, &mut app));
    }

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOCS.load(Ordering::Relaxed);
    let reallocs = REALLOCS.load(Ordering::Relaxed);
    let bytes = BYTES.load(Ordering::Relaxed);
    assert_eq!(allocs, 0, "expected 0 allocs, got {allocs}");
    assert_eq!(reallocs, 0, "expected 0 reallocs, got {reallocs}");
    assert_eq!(bytes, 0, "expected 0 bytes, got {bytes}");
}
