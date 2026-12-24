use kbit_core::test_harness::TestHarness;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use sysmon::{SysmonState, Telemetry, draw_app};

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
    let mut th = TestHarness::new(940, 680, 1).expect("harness init");
    let mut tel = Telemetry::new();
    tel.sample();
    tel.sample();
    let mut st = SysmonState::new(tel);

    for tab in 0..3 {
        st.active_tab = tab;
        st.detail = None;
        for _ in 0..3 {
            th.frame(|f| draw_app(f, &mut st));
        }
    }
    st.active_tab = 1;
    st.open_selected_detail();
    let detail = st.detail.take();
    assert!(detail.is_some());

    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);

    for i in 0..20 {
        st.active_tab = i % 3;
        th.frame(|f| draw_app(f, &mut st));
    }

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOCS.load(Ordering::Relaxed);
    let reallocs = REALLOCS.load(Ordering::Relaxed);
    let bytes = BYTES.load(Ordering::Relaxed);
    assert_eq!(allocs, 0, "expected 0 allocs, got {allocs}");
    assert_eq!(reallocs, 0, "expected 0 reallocs, got {reallocs}");
    assert_eq!(bytes, 0, "expected 0 bytes, got {bytes}");

    st.detail = detail;
    st.active_tab = 1;
    for _ in 0..2 {
        th.frame(|f| draw_app(f, &mut st));
    }

    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);

    for _ in 0..20 {
        th.frame(|f| draw_app(f, &mut st));
    }

    TRACKING.store(false, Ordering::SeqCst);
    let m_allocs = ALLOCS.load(Ordering::Relaxed);
    let m_reallocs = REALLOCS.load(Ordering::Relaxed);
    let m_bytes = BYTES.load(Ordering::Relaxed);
    assert_eq!(m_allocs, 0, "expected 0 modal allocs, got {m_allocs}");
    assert_eq!(m_reallocs, 0, "expected 0 modal reallocs, got {m_reallocs}");
    assert_eq!(m_bytes, 0, "expected 0 modal bytes, got {m_bytes}");
}
