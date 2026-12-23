use demo::{DemoState, draw_demo};
use kbit_core::test_harness::TestHarness;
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
    let mut t = TestHarness::new(1020, 640, 1).expect("harness init");
    let mut d = DemoState::new();

    for tab in 0..5 {
        d.active_tab = tab;
        for _ in 0..3 {
            t.frame(|f| draw_demo(f, &mut d));
        }
    }

    ALLOCS.store(0, Ordering::Relaxed);
    REALLOCS.store(0, Ordering::Relaxed);
    BYTES.store(0, Ordering::Relaxed);
    TRACKING.store(true, Ordering::SeqCst);

    for i in 0..20 {
        d.active_tab = i % 5;
        t.frame(|f| draw_demo(f, &mut d));
    }

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOCS.load(Ordering::Relaxed);
    let reallocs = REALLOCS.load(Ordering::Relaxed);
    let bytes = BYTES.load(Ordering::Relaxed);
    assert_eq!(allocs, 0, "expected 0 allocs, got {allocs}");
    assert_eq!(reallocs, 0, "expected 0 reallocs, got {reallocs}");
    assert_eq!(bytes, 0, "expected 0 bytes, got {bytes}");
}
