use crate::sys::{self, OwnedFd, ReadOnlyMap, ShmMap, SigPipeGuard};
use crate::wl_ffi::{
    self, WlArg, WlArray, WlCursorTheme, WlDisplay, WlFixed, WlInterface, WlProxy, WlProxyRaw,
    WlProxyWrapper, XkbContext, XkbKeymap, XkbState, wl_fixed_from_double, wl_fixed_from_int,
    wl_fixed_to_double,
};
use kbit_core::{BTN_LEFT, Cursor, MOD_ALT, MOD_CTRL, MOD_LOGO, MOD_SHIFT, PixFmt, ResizeEdge};
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::fd::RawFd;
use std::ptr::{self, NonNull};

const WL_MIN_DIM: i32 = 1;
const WL_MAX_DIM: i32 = 16384;
const WL_FIXED_MAX_INT: i32 = 8_388_607;
const WL_SHM_SLOTS: usize = 2;
const WL_SUB_LAYERS: usize = 3;
const WL_DROP_MAX_BYTES: usize = 256 * 1024;
const WL_DROP_TIMEOUT_MS: i32 = 500;
const WL_CLIP_TIMEOUT_MS: i32 = 300;
const WL_SEND_TIMEOUT_MS: i32 = 200;

#[derive(Clone, Debug, Default)]
pub struct WlConfig {
    pub app_id: String,
    pub title: String,
    pub init_w: i32,
    pub init_h: i32,
    pub min_w: i32,
    pub min_h: i32,
    pub fullscreen: bool,
    pub enable_dnd: bool,
    pub enable_clipboard: bool,
    pub subsurface_mode: bool,
}

#[allow(clippy::type_complexity)]
#[derive(Default)]
pub struct WlCallbacks {
    pub on_key: Option<Box<dyn FnMut(u32, u32, u32, &str)>>,
    pub on_pointer_move: Option<Box<dyn FnMut(i32, i32)>>,
    pub on_pointer_button: Option<Box<dyn FnMut(i32, i32, u32, bool)>>,
    pub on_pointer_button_time: Option<Box<dyn FnMut(i32, i32, u32, bool, u32)>>,
    pub on_pointer_leave: Option<Box<dyn FnMut()>>,
    pub on_pointer_drag: Option<Box<dyn FnMut(f64, f64)>>,
    pub on_scroll: Option<Box<dyn FnMut(f64, f64, f64)>>,
    pub on_scroll_xy: Option<Box<dyn FnMut(f64, f64, f64, f64)>>,
    pub on_resize: Option<Box<dyn FnMut(i32, i32, i32, i32)>>,
    pub on_drop: Option<Box<dyn FnMut(&[u8])>>,
    pub on_close: Option<Box<dyn FnMut()>>,
    pub on_text_commit: Option<Box<dyn FnMut(&str)>>,
    pub on_text_preedit: Option<Box<dyn FnMut(&str, i32, i32)>>,
}

#[derive(Clone, Copy, Debug)]
pub struct WlContent<'a> {
    pub gen_id: u64,
    pub shm_fd: RawFd,
    pub pixels: Option<&'a [u32]>,
    pub bytes: usize,
    pub buf_w: i32,
    pub buf_h: i32,
    pub fmt: PixFmt,
    pub wl_transform: i32,
    pub src_x: f64,
    pub src_y: f64,
    pub src_w: f64,
    pub src_h: f64,
    pub dst_x: i32,
    pub dst_y: i32,
    pub dst_w: i32,
    pub dst_h: i32,
    pub visible: bool,
}

impl Default for WlContent<'_> {
    fn default() -> Self {
        Self {
            gen_id: 0,
            shm_fd: -1,
            pixels: None,
            bytes: 0,
            buf_w: 0,
            buf_h: 0,
            fmt: PixFmt::Xrgb8888,
            wl_transform: 0,
            src_x: 0.0,
            src_y: 0.0,
            src_w: 0.0,
            src_h: 0.0,
            dst_x: 0,
            dst_y: 0,
            dst_w: 0,
            dst_h: 0,
            visible: false,
        }
    }
}

pub fn keysym_name(sym: u32) -> Option<String> {
    wl_ffi::xkb_keysym_name(sym)
}

pub struct ShmBuffer {
    fd: sys::OwnedFd,
    map: ShmMap,
}

impl ShmBuffer {
    pub fn alloc_u32(len_u32: usize) -> Option<Self> {
        let byte_len = len_u32.checked_mul(4)?;
        if byte_len == 0 || byte_len > i32::MAX as usize {
            return None;
        }
        let fd = sys::memfd_create_sized(c"kbit-img", byte_len)?;
        let map = ShmMap::map_rw(fd.raw(), len_u32)?;
        Some(Self { fd, map })
    }

    pub fn fd(&self) -> RawFd {
        self.fd.raw()
    }

    pub fn byte_len(&self) -> usize {
        self.map.byte_len()
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.map.as_bytes()
    }

    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        self.map.as_bytes_mut()
    }

    pub fn as_u32(&self) -> &[u32] {
        self.map.as_slice()
    }

    pub fn as_u32_mut(&mut self) -> &mut [u32] {
        self.map.as_mut_slice()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WlFrameMeta {
    pub phys_w: i32,
    pub phys_h: i32,
    pub stride_px: i32,
    pub ui_scale: i32,
}

fn effective_min_size(
    min_w: i32,
    min_h: i32,
    tiled: bool,
    fullscreen: bool,
    maximized: bool,
) -> (i32, i32) {
    if tiled || fullscreen || maximized {
        (0, 0)
    } else {
        (min_w.max(0), min_h.max(0))
    }
}

fn clamp_dim(mut v: i32, fb: i32) -> i32 {
    if v <= 0 {
        v = fb;
    }
    v.clamp(WL_MIN_DIM, WL_MAX_DIM)
}

fn clamp_fx(v: f64, lo: WlFixed, hi: WlFixed) -> WlFixed {
    if !v.is_finite() {
        return if !v.is_nan() && v > 0.0 { hi } else { lo };
    }
    if v <= wl_fixed_to_double(lo) {
        return lo;
    }
    if v >= wl_fixed_to_double(hi) {
        return hi;
    }
    wl_fixed_from_double(v).clamp(lo, hi)
}

fn utf8_trunc_len(s: &[u8], n: usize, total: usize) -> usize {
    if n >= total || n == 0 {
        return n;
    }
    let mut i = n;
    while i > 0 && (s[i - 1] & 0xC0) == 0x80 {
        i -= 1;
    }
    if i == 0 {
        return n;
    }
    let lead = s[i - 1];
    if (lead & 0x80) == 0 {
        return n;
    }
    let need = if (lead & 0xE0) == 0xC0 {
        2
    } else if (lead & 0xF0) == 0xE0 {
        3
    } else if (lead & 0xF8) == 0xF0 {
        4
    } else {
        1
    };
    if n - (i - 1) < need { i - 1 } else { n }
}

fn compute_dirty_bbox(
    cur_px: &[u32],
    cur_w: i32,
    cur_h: i32,
    cur_fmt: u32,
    prev: Option<(&[u32], i32, i32, u32)>,
) -> Option<(i32, i32, i32, i32)> {
    let Some((prev_px, pw, ph, pfmt)) = prev else {
        return Some((0, 0, cur_w, cur_h));
    };
    if pw != cur_w || ph != cur_h || pfmt != cur_fmt || cur_w <= 0 || cur_h <= 0 {
        return Some((0, 0, cur_w, cur_h));
    }
    let w = cur_w as usize;
    let h = cur_h as usize;
    if cur_px.len() < w * h || prev_px.len() < w * h {
        return Some((0, 0, cur_w, cur_h));
    }

    let mut y0 = 0usize;
    while y0 < h && cur_px[y0 * w..(y0 + 1) * w] == prev_px[y0 * w..(y0 + 1) * w] {
        y0 += 1;
    }
    if y0 >= h {
        return None;
    }
    let mut y1 = h - 1;
    while y1 > y0 && cur_px[y1 * w..(y1 + 1) * w] == prev_px[y1 * w..(y1 + 1) * w] {
        y1 -= 1;
    }

    let mut x0 = w;
    let mut x1 = 0usize;
    let mut any = false;
    for y in y0..=y1 {
        let a = &cur_px[y * w..(y + 1) * w];
        let b = &prev_px[y * w..(y + 1) * w];
        if x0 > 0 && a[..x0] != b[..x0] {
            let mut lx = 0usize;
            while lx + 8 <= x0 && a[lx..lx + 8] == b[lx..lx + 8] {
                lx += 8;
            }
            while lx < x0 && a[lx] == b[lx] {
                lx += 1;
            }
            if lx < x0 {
                x0 = lx;
                any = true;
            }
        }
        let rstart = if any { (x1 + 1).max(x0) } else { 0 };
        if rstart < w && a[rstart..w] != b[rstart..w] {
            let mut rx = w;
            while rx >= rstart + 8 && a[rx - 8..rx] == b[rx - 8..rx] {
                rx -= 8;
            }
            while rx > rstart && a[rx - 1] == b[rx - 1] {
                rx -= 1;
            }
            if rx > rstart {
                x1 = rx - 1;
                any = true;
            }
        }
        if x0 == 0 && x1 == w - 1 {
            break;
        }
    }
    if !any || x0 > x1 {
        return None;
    }
    Some((x0 as i32, y0 as i32, (x1 - x0 + 1) as i32, (y1 - y0 + 1) as i32))
}

pub fn csd_resize_edge(x: i32, y: i32, w: i32, h: i32, border: i32) -> ResizeEdge {
    if w <= 0 || h <= 0 || border <= 0 || x < 0 || y < 0 || x >= w || y >= h {
        return ResizeEdge::None;
    }
    let bx = border.min(w / 4);
    let by = border.min(h / 4);
    if bx <= 0 || by <= 0 {
        return ResizeEdge::None;
    }
    let on_l = x < bx;
    let on_r = x >= w - bx;
    let on_t = y < by;
    let on_b = y >= h - by;
    if !(on_l || on_r || on_t || on_b) {
        return ResizeEdge::None;
    }
    let cx = (bx * 2).min(w / 3);
    let cy = (by * 2).min(h / 3);
    let l = on_l || ((on_t || on_b) && x < cx);
    let r = on_r || ((on_t || on_b) && x >= w - cx);
    let t = on_t || ((on_l || on_r) && y < cy);
    let b = on_b || ((on_l || on_r) && y >= h - cy);
    match (l, r, t, b) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (_, true, true, _) => ResizeEdge::TopRight,
        (true, _, _, true) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, _, _, _) => ResizeEdge::Left,
        (_, true, _, _) => ResizeEdge::Right,
        (_, _, true, _) => ResizeEdge::Top,
        (_, _, _, true) => ResizeEdge::Bottom,
        _ => ResizeEdge::None,
    }
}

pub fn csd_resize_cursor(edge: ResizeEdge) -> Cursor {
    match edge {
        ResizeEdge::Left | ResizeEdge::Right => Cursor::EwResize,
        ResizeEdge::Top | ResizeEdge::Bottom => Cursor::NsResize,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => Cursor::NwseResize,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => Cursor::NeswResize,
        ResizeEdge::None => Cursor::Default,
    }
}

fn fallback_cursor_scale(sc: i32, cw: u32, ch: u32) -> i32 {
    if sc > 1 && cw > 0 && ch > 0 && cw.is_multiple_of(sc as u32) && ch.is_multiple_of(sc as u32) {
        sc
    } else {
        1
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_configure_size(
    pending_w: i32,
    pending_h: i32,
    cur_w: i32,
    cur_h: i32,
    init_w: i32,
    init_h: i32,
    saved_w: &mut i32,
    saved_h: &mut i32,
    was_max_or_fs: bool,
    now_max_or_fs: bool,
    configured: bool,
) -> (i32, i32) {
    if !was_max_or_fs && now_max_or_fs && configured {
        *saved_w = cur_w;
        *saved_h = cur_h;
    }
    let leaving = was_max_or_fs && !now_max_or_fs;
    let fallback_w = if leaving && *saved_w > 0 { *saved_w } else { cur_w };
    let fallback_h = if leaving && *saved_h > 0 { *saved_h } else { cur_h };
    let nw = clamp_dim(if pending_w > 0 { pending_w } else { fallback_w }, init_w);
    let nh = clamp_dim(if pending_h > 0 { pending_h } else { fallback_h }, init_h);
    if !now_max_or_fs {
        *saved_w = nw;
        *saved_h = nh;
    }
    (nw, nh)
}

fn ptr_phys_coord(logical: f64, phys_dim: i32, logical_dim: i32) -> i32 {
    if logical_dim > 0 {
        (logical * (phys_dim as f64 / logical_dim as f64)).round() as i32
    } else {
        logical.round() as i32
    }
}

struct ShmSlot {
    buf: Option<WlProxy>,
    map: Option<ShmMap>,
    w: i32,
    h: i32,
    fmt: u32,
    busy: bool,
    destroy_on_release: bool,
}

impl ShmSlot {
    fn new() -> Box<Self> {
        Box::new(Self {
            buf: None,
            map: None,
            w: 0,
            h: 0,
            fmt: 0,
            busy: false,
            destroy_on_release: false,
        })
    }

    fn destroy(&mut self) {
        if let Some(b) = self.buf.take() {
            b.marshal_destroy(0);
        }
        self.map = None;
        self.w = 0;
        self.h = 0;
        self.fmt = 0;
        self.busy = false;
        self.destroy_on_release = false;
    }
}

#[derive(Clone, Copy)]
struct SurfCache {
    vp_w: i32,
    vp_h: i32,
    buf_scale: i32,
    op_w: i32,
    op_h: i32,
}

impl SurfCache {
    fn reset() -> Self {
        Self {
            vp_w: -1,
            vp_h: -1,
            buf_scale: -1,
            op_w: -1,
            op_h: -1,
        }
    }
}

struct SubLayer {
    surf: Option<WlProxy>,
    sub: Option<WlProxy>,
    vp: Option<WlProxy>,
    slots: [Box<ShmSlot>; WL_SHM_SLOTS],
    active_slot: Option<usize>,
    op_w: i32,
    op_h: i32,
    dst_w: i32,
    dst_h: i32,
    pos_x: i32,
    pos_y: i32,
    transform: i32,
    sx: WlFixed,
    sy: WlFixed,
    sw: WlFixed,
    sh: WlFixed,
    attached: bool,
    state_valid: bool,
}

impl SubLayer {
    fn new() -> Self {
        Self {
            surf: None,
            sub: None,
            vp: None,
            slots: [ShmSlot::new(), ShmSlot::new()],
            active_slot: None,
            op_w: -1,
            op_h: -1,
            dst_w: 0,
            dst_h: 0,
            pos_x: 0,
            pos_y: 0,
            transform: 0,
            sx: 0,
            sy: 0,
            sw: 0,
            sh: 0,
            attached: false,
            state_valid: false,
        }
    }
}

struct OfferNode {
    offer: WlProxy,
    has_uri_list: bool,
    has_utf8: bool,
    has_plain: bool,
}

impl OfferNode {
    fn record_mime(&mut self, mime: &str) {
        if mime == "text/uri-list" {
            self.has_uri_list = true;
        } else if mime == "text/plain;charset=utf-8" {
            self.has_utf8 = true;
        } else if mime == "text/plain" {
            self.has_plain = true;
        }
    }

    fn pick_mime(&self, prefer_uri: bool) -> Option<&'static CStr> {
        if prefer_uri && self.has_uri_list {
            return Some(c"text/uri-list");
        }
        if self.has_utf8 {
            return Some(c"text/plain;charset=utf-8");
        }
        if self.has_plain {
            return Some(c"text/plain");
        }
        if !prefer_uri && self.has_uri_list {
            return Some(c"text/uri-list");
        }
        None
    }
}

#[allow(clippy::vec_box)]
#[derive(Default)]
struct SelState {
    offers: Vec<Box<OfferNode>>,
    cur_offer: Option<WlProxy>,
    source: Option<WlProxy>,
    text: Vec<u8>,
}

struct PopupInner {
    wl: *mut WlInner,
    surface: Option<WlProxy>,
    xdg_surf: Option<WlProxy>,
    popup: Option<WlProxy>,
    vp: Option<WlProxy>,
    slots: [Box<ShmSlot>; WL_SHM_SLOTS],
    scache: SurfCache,
    active_slot: Option<usize>,
    logical_w: i32,
    logical_h: i32,
    phys_w: i32,
    phys_h: i32,
    pending_w: i32,
    pending_h: i32,
    configured: bool,
    dismissed: bool,
    attached: bool,
    pending_present: bool,
    pending_resize: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WlPopupId {
    slot: usize,
    gen_id: u64,
}

struct PopupSlot {
    gen_id: u64,
    inner: Option<Box<PopupInner>>,
}

struct WlInner {
    display: Option<WlDisplay>,
    registry: Option<WlProxy>,
    compositor: Option<WlProxy>,
    subcomp: Option<WlProxy>,
    shm: Option<WlProxy>,
    wm_base: Option<WlProxy>,
    seat: Option<WlProxy>,
    viewporter: Option<WlProxy>,
    frac_mgr: Option<WlProxy>,
    deco_mgr: Option<WlProxy>,
    cursor_shape_mgr: Option<WlProxy>,
    data_dev_mgr: Option<WlProxy>,
    primary_mgr: Option<WlProxy>,
    ti_mgr: Option<WlProxy>,
    exporter: Option<WlProxy>,

    surface: Option<WlProxy>,
    cursor_surf: Option<WlProxy>,
    ti_surface: Option<WlProxy>,
    xdg_surf: Option<WlProxy>,
    toplevel: Option<WlProxy>,
    deco: Option<WlProxy>,
    parent_vp: Option<WlProxy>,
    frac_scale: Option<WlProxy>,
    exported: Option<WlProxy>,
    frame_cb: Option<WlProxy>,
    empty_reg: Option<WlProxy>,
    img_buf: Option<WlProxy>,
    keyboard: Option<WlProxy>,
    pointer: Option<WlProxy>,
    cursor_shape_dev: Option<WlProxy>,
    data_dev: Option<WlProxy>,
    primary_dev: Option<WlProxy>,
    text_input: Option<WlProxy>,
    cursor_theme: Option<WlCursorTheme>,
    xkb_ctx: Option<XkbContext>,
    xkb_keymap: Option<XkbKeymap>,
    xkb_state: Option<XkbState>,

    export_handle: String,
    layers: [SubLayer; WL_SUB_LAYERS],
    parent_slots: [Box<ShmSlot>; WL_SHM_SLOTS],
    #[allow(clippy::vec_box)]
    retired_slots: Vec<Box<ShmSlot>>,
    parent_cache: SurfCache,
    clip: SelState,
    prim: SelState,
    dnd_offer: Option<WlProxy>,
    popups: Vec<PopupSlot>,
    popup_next_gen: u64,

    bound_img_gen: u64,
    last_bg_rgb: u32,
    data_dev_mgr_ver: u32,
    mods: u32,
    repeat_keycode: u32,
    ptr_down_mask: u32,
    ptr_enter_serial: u32,
    last_btn_serial: u32,
    last_input_serial: u32,
    dnd_serial: u32,
    ti_commit_serial: u32,
    repeat_next_ms: i64,
    ptr_lx: f64,
    ptr_ly: f64,
    scroll_accum: f64,
    scroll_accum_x: f64,
    want_cursor: Cursor,
    active_cursor: Cursor,
    ti_pending_preedit: Option<String>,
    ti_pending_commit: Option<String>,
    ti_pending_c0: i32,
    ti_pending_c1: i32,
    anim_cur: usize,
    last_bg_lw: i32,
    last_bg_lh: i32,
    parent_active_slot: Option<usize>,
    parent_last_slot: Option<usize>,
    cursor_theme_scale: i32,
    repeat_rate: i32,
    repeat_delay: i32,
    ptr_px: i32,
    ptr_py: i32,
    ti_want_x: i32,
    ti_want_y: i32,
    ti_want_w: i32,
    ti_want_h: i32,
    ti_sent_x: i32,
    ti_sent_y: i32,
    ti_sent_w: i32,
    ti_sent_h: i32,
    init_w: i32,
    init_h: i32,
    min_w: i32,
    min_h: i32,
    sent_min_w: i32,
    sent_min_h: i32,
    max_w: i32,
    max_h: i32,
    logical_w: i32,
    logical_h: i32,
    saved_floating_w: i32,
    saved_floating_h: i32,
    pending_w: i32,
    pending_h: i32,
    phys_w: i32,
    phys_h: i32,
    scale_120: i32,
    int_scale: i32,
    ui_scale: i32,
    last_rep_pw: i32,
    last_rep_ph: i32,
    last_rep_s120: i32,
    last_rep_ui: i32,
    sub_mode: bool,
    sub_ready: bool,
    bg_valid: bool,
    last_bg_checks: bool,
    want_data_dev: bool,
    enable_dnd: bool,
    repeating: bool,
    ptr_inside: bool,
    dragging: bool,
    destroying: bool,
    ti_want_enabled: bool,
    ti_sent_enabled: bool,
    ti_sent_has_rect: bool,
    ti_preedit_active: bool,
    ti_has_preedit: bool,
    ti_has_commit: bool,
    configured: bool,
    configure_pending: bool,
    frame_pending: bool,
    needs_flush: bool,
    read_prepared: bool,
    uses_csd: bool,
    fullscreen: bool,
    pending_fs: bool,
    maximized: bool,
    pending_max: bool,
    tiled: bool,
    pending_tiled: bool,

    cbs: WlCallbacks,
}

pub struct WlWindow {
    inner: NonNull<WlInner>,
}


#[repr(C)]
struct WlBufferListener {
    release: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
}

#[repr(C)]
struct WlSurfaceListener {
    enter: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    leave: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    preferred_buffer_scale: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, i32)>,
    preferred_buffer_transform: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct WpFractionalScaleListener {
    preferred_scale: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct ZxdgDecoListener {
    configure: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct XdgWmBaseListener {
    ping: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct XdgSurfaceListener {
    configure: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct XdgToplevelListener {
    configure: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, i32, i32, *mut WlArray)>,
    close: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    configure_bounds: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, i32, i32)>,
    wm_capabilities: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlArray)>,
}

#[repr(C)]
struct XdgPopupListener {
    configure: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, i32, i32, i32, i32)>,
    popup_done: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    repositioned: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct WlKeyboardListener {
    keymap: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, i32, u32)>,
    enter: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *mut WlProxyRaw, *mut WlArray)>,
    leave: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *mut WlProxyRaw)>,
    key: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32, u32, u32)>,
    modifiers: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32, u32, u32, u32)>,
    repeat_info: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, i32, i32)>,
}

#[repr(C)]
struct WlPointerListener {
    enter: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *mut WlProxyRaw, WlFixed, WlFixed)>,
    leave: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *mut WlProxyRaw)>,
    motion: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, WlFixed, WlFixed)>,
    button: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32, u32, u32)>,
    axis: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32, WlFixed)>,
    frame: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    axis_source: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
    axis_stop: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32)>,
    axis_discrete: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, i32)>,
    axis_value120: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, i32)>,
    axis_relative_direction: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32)>,
    warp: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, WlFixed, WlFixed)>,
}

#[repr(C)]
struct WlSeatListener {
    capabilities: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
    name: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
}

#[repr(C)]
struct WlDataOfferListener {
    offer: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
    source_actions: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
    action: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct ZwpPrimaryOfferListener {
    offer: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
}

#[repr(C)]
struct WlDataDeviceListener {
    data_offer: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    enter: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *mut WlProxyRaw, WlFixed, WlFixed, *mut WlProxyRaw)>,
    leave: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    motion: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, WlFixed, WlFixed)>,
    drop: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    selection: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
}

#[repr(C)]
struct WlDataSourceListener {
    target: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
    send: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char, i32)>,
    cancelled: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    dnd_drop_performed: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    dnd_finished: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
    action: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct ZwpPrimaryDeviceListener {
    data_offer: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    selection: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
}

#[repr(C)]
struct ZwpPrimarySourceListener {
    send: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char, i32)>,
    cancelled: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw)>,
}

#[repr(C)]
struct ZwpTextInputListener {
    enter: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    leave: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *mut WlProxyRaw)>,
    preedit_string: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char, i32, i32)>,
    commit_string: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
    delete_surrounding_text: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32)>,
    done: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
    action: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32)>,
    language: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
    preedit_hint: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, u32, u32)>,
}

#[repr(C)]
struct WlRegistryListener {
    global: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32, *const c_char, u32)>,
    global_remove: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct WlCallbackListener {
    done: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, u32)>,
}

#[repr(C)]
struct ZxdgExportedListener {
    handle: Option<unsafe extern "C" fn(*mut c_void, *mut WlProxyRaw, *const c_char)>,
}


unsafe extern "C" fn cb_noop(_d: *mut c_void, _p: *mut WlProxyRaw) {}
unsafe extern "C" fn cb_noop_u32(_d: *mut c_void, _p: *mut WlProxyRaw, _a: u32) {}
unsafe extern "C" fn cb_noop_u32_2(_d: *mut c_void, _p: *mut WlProxyRaw, _a: u32, _b: u32) {}
unsafe extern "C" fn cb_noop_u32_3(_d: *mut c_void, _p: *mut WlProxyRaw, _a: u32, _b: u32, _c: u32) {}
unsafe extern "C" fn cb_noop_u32_i32(_d: *mut c_void, _p: *mut WlProxyRaw, _a: u32, _b: i32) {}
unsafe extern "C" fn cb_noop_i32_2(_d: *mut c_void, _p: *mut WlProxyRaw, _a: i32, _b: i32) {}
unsafe extern "C" fn cb_noop_fx_2(_d: *mut c_void, _p: *mut WlProxyRaw, _x: WlFixed, _y: WlFixed) {}
unsafe extern "C" fn cb_noop_ptr(_d: *mut c_void, _p: *mut WlProxyRaw, _o: *mut WlProxyRaw) {}
unsafe extern "C" fn cb_noop_arr(_d: *mut c_void, _p: *mut WlProxyRaw, _a: *mut WlArray) {}
unsafe extern "C" fn cb_noop_str(_d: *mut c_void, _p: *mut WlProxyRaw, _s: *const c_char) {}
unsafe extern "C" fn cb_noop_kbd_enter(
    _d: *mut c_void,
    _p: *mut WlProxyRaw,
    _serial: u32,
    _surf: *mut WlProxyRaw,
    _keys: *mut WlArray,
) {
}

static BUF_LISTENER: WlBufferListener = WlBufferListener {
    release: Some(cb_buf_release),
};

static SURF_LISTENER: WlSurfaceListener = WlSurfaceListener {
    enter: Some(cb_noop_ptr),
    leave: Some(cb_noop_ptr),
    preferred_buffer_scale: Some(cb_surf_preferred_scale),
    preferred_buffer_transform: Some(cb_noop_u32),
};

static FRAC_LISTENER: WpFractionalScaleListener = WpFractionalScaleListener {
    preferred_scale: Some(cb_frac_preferred_scale),
};

static DECO_LISTENER: ZxdgDecoListener = ZxdgDecoListener {
    configure: Some(cb_deco_configure),
};

static WM_LISTENER: XdgWmBaseListener = XdgWmBaseListener {
    ping: Some(cb_wm_ping),
};

static XDG_SURF_LISTENER: XdgSurfaceListener = XdgSurfaceListener {
    configure: Some(cb_xdg_surf_configure),
};

static TL_LISTENER: XdgToplevelListener = XdgToplevelListener {
    configure: Some(cb_tl_configure),
    close: Some(cb_tl_close),
    configure_bounds: Some(cb_noop_i32_2),
    wm_capabilities: Some(cb_noop_arr),
};

static POPUP_XDG_SURF_LISTENER: XdgSurfaceListener = XdgSurfaceListener {
    configure: Some(cb_popup_xdg_surf_configure),
};

static POPUP_LISTENER: XdgPopupListener = XdgPopupListener {
    configure: Some(cb_popup_configure),
    popup_done: Some(cb_popup_done),
    repositioned: Some(cb_noop_u32),
};

static KBD_LISTENER: WlKeyboardListener = WlKeyboardListener {
    keymap: Some(cb_kbd_keymap),
    enter: Some(cb_noop_kbd_enter),
    leave: Some(cb_kbd_leave),
    key: Some(cb_kbd_key),
    modifiers: Some(cb_kbd_modifiers),
    repeat_info: Some(cb_kbd_repeat_info),
};

static PTR_LISTENER: WlPointerListener = WlPointerListener {
    enter: Some(cb_ptr_enter),
    leave: Some(cb_ptr_leave),
    motion: Some(cb_ptr_motion),
    button: Some(cb_ptr_button),
    axis: Some(cb_ptr_axis),
    frame: Some(cb_ptr_frame),
    axis_source: Some(cb_noop_u32),
    axis_stop: Some(cb_noop_u32_2),
    axis_discrete: Some(cb_noop_u32_i32),
    axis_value120: Some(cb_noop_u32_i32),
    axis_relative_direction: Some(cb_noop_u32_2),
    warp: Some(cb_noop_fx_2),
};

static SEAT_LISTENER: WlSeatListener = WlSeatListener {
    capabilities: Some(cb_seat_capabilities),
    name: Some(cb_noop_str),
};

static DD_OFFER_LISTENER: WlDataOfferListener = WlDataOfferListener {
    offer: Some(cb_offer_mime),
    source_actions: Some(cb_noop_u32),
    action: Some(cb_noop_u32),
};

static PD_OFFER_LISTENER: ZwpPrimaryOfferListener = ZwpPrimaryOfferListener {
    offer: Some(cb_offer_mime),
};

static DD_LISTENER: WlDataDeviceListener = WlDataDeviceListener {
    data_offer: Some(cb_dd_offer),
    enter: Some(cb_dd_enter),
    leave: Some(cb_dd_leave),
    motion: Some(cb_dd_motion),
    drop: Some(cb_dd_drop),
    selection: Some(cb_dd_selection),
};

static DS_LISTENER: WlDataSourceListener = WlDataSourceListener {
    target: Some(cb_noop_str),
    send: Some(cb_ds_send),
    cancelled: Some(cb_ds_cancelled),
    dnd_drop_performed: Some(cb_noop),
    dnd_finished: Some(cb_noop),
    action: Some(cb_noop_u32),
};

static PD_LISTENER: ZwpPrimaryDeviceListener = ZwpPrimaryDeviceListener {
    data_offer: Some(cb_pd_offer),
    selection: Some(cb_pd_selection),
};

static PS_LISTENER: ZwpPrimarySourceListener = ZwpPrimarySourceListener {
    send: Some(cb_ps_send),
    cancelled: Some(cb_ps_cancelled),
};

static TI_LISTENER: ZwpTextInputListener = ZwpTextInputListener {
    enter: Some(cb_ti_enter),
    leave: Some(cb_ti_leave),
    preedit_string: Some(cb_ti_preedit),
    commit_string: Some(cb_ti_commit),
    delete_surrounding_text: Some(cb_noop_u32_2),
    done: Some(cb_ti_done),
    action: Some(cb_noop_u32_2),
    language: Some(cb_noop_str),
    preedit_hint: Some(cb_noop_u32_3),
};

static REG_LISTENER: WlRegistryListener = WlRegistryListener {
    global: Some(cb_reg_global),
    global_remove: Some(cb_noop_u32),
};

static FRAME_LISTENER: WlCallbackListener = WlCallbackListener {
    done: Some(cb_frame_done),
};

static EXP_LISTENER: ZxdgExportedListener = ZxdgExportedListener {
    handle: Some(cb_exp_handle),
};


fn shm_free_pair(sl: &mut [Box<ShmSlot>; WL_SHM_SLOTS], force: bool) {
    for s in sl.iter_mut() {
        if s.buf.is_none() {
            continue;
        }
        if !force && s.busy {
            s.destroy_on_release = true;
        } else {
            s.destroy();
        }
    }
}

fn shm_reclaim_mismatched(sl: &mut [Box<ShmSlot>; WL_SHM_SLOTS], w: i32, h: i32) {
    for s in sl.iter_mut() {
        if s.buf.is_none() || (s.w == w && s.h == h) {
            continue;
        }
        if s.busy {
            s.destroy_on_release = true;
        } else {
            s.destroy();
        }
    }
}

fn shm_wrap_fd(
    shm: WlProxy,
    fd: RawFd,
    bytes: usize,
    w: i32,
    h: i32,
    fmt: u32,
) -> Option<WlProxy> {
    if fd < 0 || w <= 0 || h <= 0 {
        return None;
    }
    let stride = (w as u64).checked_mul(4)?;
    let need = stride.checked_mul(h as u64)?;
    if stride > i32::MAX as u64 || need == 0 || (bytes as u64) < need || bytes > i32::MAX as usize {
        return None;
    }
    let pool = shm.marshal_new(
        0,
        unsafe { &wl_ffi::wl_shm_pool_interface },
        &mut [WlArg::new_id(), WlArg::h(fd), WlArg::i(bytes as i32)],
    )?;
    let buf = pool.marshal_new(
        0,
        unsafe { &wl_ffi::wl_buffer_interface },
        &mut [
            WlArg::new_id(),
            WlArg::i(0),
            WlArg::i(w),
            WlArg::i(h),
            WlArg::i(stride as i32),
            WlArg::u(fmt),
        ],
    );
    pool.marshal_destroy(1);
    buf
}

const WL_MAX_RETIRED_SLOTS: usize = 16;

#[allow(clippy::vec_box)]
fn sweep_retired_slots(retired: &mut Vec<Box<ShmSlot>>) {
    retired.retain(|s| s.buf.is_some());
}

#[allow(clippy::vec_box)]
fn retire_busy_slot(slot: &mut Box<ShmSlot>, retired: &mut Vec<Box<ShmSlot>>) -> bool {
    sweep_retired_slots(retired);
    if !slot.busy {
        return true;
    }
    if retired.len() >= WL_MAX_RETIRED_SLOTS {
        return false;
    }
    slot.destroy_on_release = true;
    let old = std::mem::replace(slot, ShmSlot::new());
    retired.push(old);
    true
}

fn shm_alloc_slot(shm: WlProxy, s: &mut Box<ShmSlot>, w: i32, h: i32, fmt: u32) -> bool {
    if s.busy {
        return false;
    }
    s.destroy();
    if !(WL_MIN_DIM..=WL_MAX_DIM).contains(&w) || !(WL_MIN_DIM..=WL_MAX_DIM).contains(&h) {
        return false;
    }
    let Some(len_u32) = (w as usize).checked_mul(h as usize) else {
        return false;
    };
    let Some(bytes) = len_u32.checked_mul(4) else {
        return false;
    };
    if bytes == 0 || bytes > i32::MAX as usize {
        return false;
    }
    let Some(fd) = sys::memfd_create_sized(c"kbit-shm", bytes) else {
        return false;
    };
    let Some(map) = ShmMap::map_rw(fd.raw(), len_u32) else {
        return false;
    };
    let Some(buf) = shm_wrap_fd(shm, fd.raw(), bytes, w, h, fmt) else {
        return false;
    };
    drop(fd);
    let slot_ptr = (&mut **s as *mut ShmSlot).cast::<c_void>();
    unsafe {
        buf.add_listener(&BUF_LISTENER, slot_ptr);
    }
    s.buf = Some(buf);
    s.map = Some(map);
    s.w = w;
    s.h = h;
    s.fmt = fmt;
    s.busy = false;
    s.destroy_on_release = false;
    true
}

#[allow(clippy::too_many_arguments, clippy::vec_box)]
fn shm_pick(
    shm: WlProxy,
    sl: &mut [Box<ShmSlot>; WL_SHM_SLOTS],
    retired: Option<&mut Vec<Box<ShmSlot>>>,
    w: i32,
    h: i32,
    fmt: u32,
    allow_replace: bool,
    prefer: Option<usize>,
) -> Option<usize> {
    if !(WL_MIN_DIM..=WL_MAX_DIM).contains(&w) || !(WL_MIN_DIM..=WL_MAX_DIM).contains(&h) {
        return None;
    }
    let mut retired = retired;
    if let Some(ref mut r) = retired {
        sweep_retired_slots(r);
    }
    let mut chosen: Option<usize> = None;
    if let Some(p) = prefer
        && p < WL_SHM_SLOTS
        && !sl[p].busy
        && sl[p].buf.is_some()
        && sl[p].w == w
        && sl[p].h == h
        && sl[p].fmt == fmt
    {
        chosen = Some(p);
    }
    if chosen.is_none() {
        for (i, s) in sl.iter().enumerate() {
            if !s.busy && s.buf.is_some() && s.w == w && s.h == h && s.fmt == fmt {
                chosen = Some(i);
                break;
            }
        }
    }
    if chosen.is_none() {
        for (i, s) in sl.iter().enumerate() {
            if !s.busy {
                chosen = Some(i);
                break;
            }
        }
    }
    if chosen.is_none() && allow_replace {
        for (i, s) in sl.iter().enumerate() {
            if s.w != w || s.h != h || s.fmt != fmt {
                chosen = Some(i);
                break;
            }
        }
    }
    let idx = chosen?;
    let s = &mut sl[idx];
    if s.busy {
        let r = retired?;
        if !retire_busy_slot(s, r) {
            return None;
        }
    }
    if (s.buf.is_none() || s.w != w || s.h != h || s.fmt != fmt)
        && !shm_alloc_slot(shm, s, w, h, fmt)
    {
        return None;
    }
    Some(idx)
}


fn cursor_to_shape(c: Cursor) -> u32 {
    match c {
        Cursor::Default => wl_ffi::WP_CURSOR_SHAPE_DEFAULT,
        Cursor::Pointer => wl_ffi::WP_CURSOR_SHAPE_POINTER,
        Cursor::Text => wl_ffi::WP_CURSOR_SHAPE_TEXT,
        Cursor::Grabbing => wl_ffi::WP_CURSOR_SHAPE_GRABBING,
        Cursor::EwResize => wl_ffi::WP_CURSOR_SHAPE_EW_RESIZE,
        Cursor::NsResize => wl_ffi::WP_CURSOR_SHAPE_NS_RESIZE,
        Cursor::NwseResize => wl_ffi::WP_CURSOR_SHAPE_NWSE_RESIZE,
        Cursor::NeswResize => wl_ffi::WP_CURSOR_SHAPE_NESW_RESIZE,
        Cursor::Grab => wl_ffi::WP_CURSOR_SHAPE_GRAB,
        Cursor::ColResize => wl_ffi::WP_CURSOR_SHAPE_COL_RESIZE,
        Cursor::RowResize => wl_ffi::WP_CURSOR_SHAPE_ROW_RESIZE,
        Cursor::Crosshair => wl_ffi::WP_CURSOR_SHAPE_CROSSHAIR,
        Cursor::NotAllowed => wl_ffi::WP_CURSOR_SHAPE_NOT_ALLOWED,
    }
}

fn fallback_cursor_names(c: Cursor) -> &'static [&'static CStr] {
    match c {
        Cursor::Default => &[c"left_ptr", c"default"],
        Cursor::Pointer => &[c"pointer", c"hand2", c"left_ptr"],
        Cursor::Text => &[c"text", c"xterm", c"left_ptr"],
        Cursor::Grabbing => &[c"grabbing", c"closedhand", c"left_ptr"],
        Cursor::EwResize => &[c"ew-resize", c"sb_h_double_arrow", c"left_ptr"],
        Cursor::NsResize => &[c"ns-resize", c"sb_v_double_arrow", c"left_ptr"],
        Cursor::NwseResize => &[c"nwse-resize", c"bd_double_arrow", c"left_ptr"],
        Cursor::NeswResize => &[c"nesw-resize", c"fd_double_arrow", c"left_ptr"],
        Cursor::Grab => &[c"grab", c"hand1", c"left_ptr"],
        Cursor::ColResize => &[c"col-resize", c"ew-resize", c"sb_h_double_arrow"],
        Cursor::RowResize => &[c"row-resize", c"ns-resize", c"sb_v_double_arrow"],
        Cursor::Crosshair => &[c"crosshair", c"cross", c"left_ptr"],
        Cursor::NotAllowed => &[c"not-allowed", c"crossed_circle", c"left_ptr"],
    }
}


fn is_text_mime(m: &str) -> bool {
    matches!(
        m,
        "text/plain;charset=utf-8" | "text/plain" | "UTF8_STRING" | "STRING"
    )
}

fn read_pipe_bounded(rfd: OwnedFd, max_bytes: usize, timeout_ms: i32) -> Vec<u8> {
    let max_read = max_bytes.min(WL_DROP_MAX_BYTES);
    let mut out = Vec::new();
    let mut hit_limit = false;
    let end = sys::now_mono_ms().saturating_add(timeout_ms as i64);
    let mut tmp = [0u8; 4096];
    loop {
        let rem = (end - sys::now_mono_ms()).max(0).min(i32::MAX as i64) as i32;
        let (pr, revents) = sys::poll_one(rfd.raw(), sys::POLLIN, rem);
        if pr < 0 {
            if sys::last_errno() == sys::EINTR {
                continue;
            }
            break;
        }
        if pr == 0 {
            break;
        }
        if (revents & (sys::POLLIN | sys::POLLHUP)) != 0 {
            let take = (max_read.saturating_sub(out.len())).min(tmp.len());
            if take == 0 {
                hit_limit = true;
                break;
            }
            let r = sys::read_fd(rfd.raw(), &mut tmp[..take]);
            if r > 0 {
                out.extend_from_slice(&tmp[..r as usize]);
                if out.len() >= max_read {
                    hit_limit = true;
                    break;
                }
            } else if r == 0 {
                break;
            } else {
                let err = sys::last_errno();
                if err != sys::EAGAIN && err != sys::EWOULDBLOCK && err != sys::EINTR {
                    break;
                }
            }
        }
        if (revents & sys::POLLERR) != 0 {
            break;
        }
    }
    if hit_limit {
        let len = utf8_trunc_len(&out, out.len(), out.len() + 1);
        out.truncate(len);
    }
    out
}

fn write_all_nosigpipe(fd: RawFd, data: &[u8]) {
    let _guard = SigPipeGuard::ignore();
    sys::set_nonblock(fd, true);
    let mut off = 0usize;
    let end = sys::now_mono_ms().saturating_add(WL_SEND_TIMEOUT_MS as i64);
    while off < data.len() {
        let n = sys::write_fd(fd, &data[off..]);
        if n > 0 {
            off += n as usize;
            continue;
        }
        if n < 0 {
            let err = sys::last_errno();
            if err == sys::EINTR {
                continue;
            }
            if err == sys::EAGAIN || err == sys::EWOULDBLOCK {
                let rem = end - sys::now_mono_ms();
                if rem <= 0 {
                    break;
                }
                let (pr, rev) = sys::poll_one(fd, sys::POLLOUT, rem.min(i32::MAX as i64) as i32);
                if (pr < 0 && sys::last_errno() == sys::EINTR)
                    || (pr > 0 && (rev & (sys::POLLERR | sys::POLLHUP | sys::POLLNVAL)) == 0)
                {
                    continue;
                }
            }
        }
        break;
    }
}


impl WlInner {
    fn compute_phys_dims(&self, has_vp: bool, lw: i32, lh: i32) -> (i32, i32) {
        if has_vp && self.frac_scale.is_some() {
            let s120 = self.scale_120.clamp(60, 1920) as i64;
            let pw = clamp_dim((((lw as i64) * s120 + 60) / 120) as i32, 1);
            let ph = clamp_dim((((lh as i64) * s120 + 60) / 120) as i32, 1);
            (pw, ph)
        } else {
            let sc = self.int_scale.clamp(1, 16);
            (clamp_dim(lw.saturating_mul(sc), 1), clamp_dim(lh.saturating_mul(sc), 1))
        }
    }

    fn update_ptr_phys(&mut self) {
        self.ptr_px = ptr_phys_coord(self.ptr_lx, self.phys_w, self.logical_w);
        self.ptr_py = ptr_phys_coord(self.ptr_ly, self.phys_h, self.logical_h);
    }

    fn sync_min_size(&mut self) -> bool {
        let (w, h) = effective_min_size(
            self.min_w,
            self.min_h,
            self.tiled,
            self.fullscreen,
            self.maximized,
        );
        if w == self.sent_min_w && h == self.sent_min_h {
            return false;
        }
        if let Some(tl) = self.toplevel {
            tl.marshal_void(8, &mut [WlArg::i(w), WlArg::i(h)]);
            self.sent_min_w = w;
            self.sent_min_h = h;
            return true;
        }
        false
    }

    fn recompute_dims(&mut self) {
        self.logical_w = clamp_dim(self.logical_w, self.init_w);
        self.logical_h = clamp_dim(self.logical_h, self.init_h);
        if self.parent_vp.is_some() && self.frac_scale.is_some() {
            self.scale_120 = self.scale_120.clamp(60, 1920);
            self.ui_scale = ((self.scale_120 + 60) / 120).clamp(1, 16);
        } else {
            self.int_scale = self.int_scale.clamp(1, 16);
            self.scale_120 = self.int_scale * 120;
            self.ui_scale = self.int_scale;
        }
        let (pw, ph) = self.compute_phys_dims(self.parent_vp.is_some(), self.logical_w, self.logical_h);
        self.phys_w = pw;
        self.phys_h = ph;
        self.update_ptr_phys();
    }

    fn notify_resize_if_changed(&mut self, force: bool) {
        if !self.configured {
            return;
        }
        if !force
            && self.phys_w == self.last_rep_pw
            && self.phys_h == self.last_rep_ph
            && self.scale_120 == self.last_rep_s120
            && self.ui_scale == self.last_rep_ui
        {
            return;
        }
        self.last_rep_pw = self.phys_w;
        self.last_rep_ph = self.phys_h;
        self.last_rep_s120 = self.scale_120;
        self.last_rep_ui = self.ui_scale;
        if let Some(ref mut cb) = self.cbs.on_resize {
            cb(self.phys_w, self.phys_h, self.scale_120, self.ui_scale);
        }
    }

    fn on_scale_changed(&mut self) {
        self.recompute_dims();
        if !self.sub_mode {
            shm_reclaim_mismatched(&mut self.parent_slots, self.phys_w, self.phys_h);
        }
        if self.configured {
            self.configure_pending = true;
            self.notify_resize_if_changed(false);
        }
    }

    fn flush(&mut self) -> bool {
        let Some(ref display) = self.display else {
            return false;
        };
        if display.flush() < 0 {
            if sys::last_errno() == sys::EAGAIN {
                self.needs_flush = true;
                return true;
            }
            return false;
        }
        self.needs_flush = false;
        true
    }

    fn flush_bounded(&mut self, timeout_ms: i32) {
        let Some(ref display) = self.display else {
            return;
        };
        let fd = display.fd();
        let end = sys::now_mono_ms().saturating_add(timeout_ms as i64);
        while display.flush() < 0 {
            if sys::last_errno() != sys::EAGAIN {
                return;
            }
            let rem = end - sys::now_mono_ms();
            if rem <= 0 {
                self.needs_flush = true;
                return;
            }
            let (pr, _) = sys::poll_one(fd, sys::POLLOUT, rem.min(i32::MAX as i64) as i32);
            if pr < 0 && sys::last_errno() != sys::EINTR {
                return;
            }
        }
        self.needs_flush = false;
    }

    fn apply_cursor(&mut self, want: Cursor, force: bool) {
        let Some(pointer) = self.pointer else {
            return;
        };
        if !self.ptr_inside || self.ptr_enter_serial == 0 || (!force && self.active_cursor == want) {
            return;
        }
        if let Some(mgr) = self.cursor_shape_mgr {
            if self.cursor_shape_dev.is_none() {
                self.cursor_shape_dev = mgr.marshal_new(
                    1,
                    unsafe { &wl_ffi::wp_cursor_shape_device_v1_interface },
                    &mut [WlArg::new_id(), WlArg::o(pointer.as_ptr())],
                );
            }
            if let Some(dev) = self.cursor_shape_dev {
                dev.marshal_void(
                    1,
                    &mut [WlArg::u(self.ptr_enter_serial), WlArg::u(cursor_to_shape(want))],
                );
                self.active_cursor = want;
                return;
            }
        }
        let sc = self.ui_scale.max(1);
        if (self.cursor_theme.is_none() || self.cursor_theme_scale != sc)
            && let Some(shm) = self.shm
        {
            self.cursor_theme = WlCursorTheme::load(24 * sc, shm);
            self.cursor_theme_scale = sc;
        }
        if self.cursor_surf.is_none()
            && let Some(comp) = self.compositor
        {
            self.cursor_surf = comp.marshal_new(
                0,
                unsafe { &wl_ffi::wl_surface_interface },
                &mut [WlArg::new_id()],
            );
        }
        let (Some(theme), Some(csurf)) = (&self.cursor_theme, self.cursor_surf) else {
            return;
        };
        let found = fallback_cursor_names(want)
            .iter()
            .find_map(|name| theme.first_image(name))
            .or_else(|| theme.first_image(c"left_ptr"));
        let Some((cbuf, cw, ch, hx, hy)) = found else {
            return;
        };
        let buf_sc = fallback_cursor_scale(sc, cw, ch);
        csurf.marshal_void(8, &mut [WlArg::i(buf_sc)]);
        pointer.marshal_void(
            0,
            &mut [
                WlArg::u(self.ptr_enter_serial),
                WlArg::o(csurf.as_ptr()),
                WlArg::i((hx / buf_sc as u32) as i32),
                WlArg::i((hy / buf_sc as u32) as i32),
            ],
        );
        csurf.marshal_void(1, &mut [WlArg::o(cbuf.as_ptr()), WlArg::i(0), WlArg::i(0)]);
        csurf.marshal_void(
            9,
            &mut [WlArg::i(0), WlArg::i(0), WlArg::i(cw as i32), WlArg::i(ch as i32)],
        );
        csurf.marshal_void(6, &mut []);
        self.active_cursor = want;
    }

    fn dispatch_keycode(&mut self, kc: u32) {
        let Some(ref xkb) = self.xkb_state else {
            return;
        };
        if self.cbs.on_key.is_none() {
            return;
        }
        let sym = xkb.key_one_sym(kc);
        let u32_cp = xkb.key_utf32(kc);
        let mut buf = [0u8; 32];
        let n = xkb.key_utf8(kc, &mut buf);
        let utf8 = std::str::from_utf8(&buf[..n]).unwrap_or("");
        if let Some(ref mut cb) = self.cbs.on_key {
            cb(sym, u32_cp, self.mods, utf8);
        }
    }

    fn flush_scroll(&mut self) {
        if self.scroll_accum_x == 0.0 && self.scroll_accum == 0.0 {
            return;
        }
        let dx = self.scroll_accum_x;
        let dy = self.scroll_accum;
        self.scroll_accum_x = 0.0;
        self.scroll_accum = 0.0;
        let sx = if self.logical_w > 0 {
            self.phys_w as f64 / self.logical_w as f64
        } else {
            1.0
        };
        let sy = if self.logical_h > 0 {
            self.phys_h as f64 / self.logical_h as f64
        } else {
            1.0
        };
        if let Some(ref mut cb) = self.cbs.on_scroll_xy {
            cb(dx, dy, self.ptr_lx * sx, self.ptr_ly * sy);
        } else if dy != 0.0
            && let Some(ref mut cb) = self.cbs.on_scroll
        {
            cb(dy, self.ptr_lx * sx, self.ptr_ly * sy);
        }
    }

    fn destroy_keyboard(&mut self) {
        if let Some(k) = self.keyboard.take() {
            if k.version() >= 3 {
                k.marshal_destroy(0);
            } else {
                k.destroy_client_only();
            }
        }
        self.repeating = false;
        self.mods = 0;
    }

    fn destroy_pointer(&mut self, notify_leave: bool) {
        if let Some(dev) = self.cursor_shape_dev.take() {
            dev.marshal_destroy(0);
        }
        if let Some(p) = self.pointer.take() {
            if p.version() >= 3 {
                p.marshal_destroy(1);
            } else {
                p.destroy_client_only();
            }
        }
        self.ptr_inside = false;
        self.dragging = false;
        self.ptr_down_mask = 0;
        self.ptr_enter_serial = 0;
        self.last_btn_serial = 0;
        self.scroll_accum = 0.0;
        self.scroll_accum_x = 0.0;
        if notify_leave && let Some(ref mut cb) = self.cbs.on_pointer_leave {
            cb();
        }
    }

    fn sel_state(&self, primary: bool) -> &SelState {
        if primary { &self.prim } else { &self.clip }
    }

    fn sel_state_mut(&mut self, primary: bool) -> &mut SelState {
        if primary { &mut self.prim } else { &mut self.clip }
    }

    fn offer_destroy(&mut self, primary: bool, target: WlProxy) {
        if !primary && self.dnd_offer == Some(target) {
            self.dnd_offer = None;
        }
        let st = self.sel_state_mut(primary);
        if st.cur_offer == Some(target) {
            st.cur_offer = None;
        }
        if let Some(pos) = st.offers.iter().position(|n| n.offer == target) {
            let node = st.offers.swap_remove(pos);
            if primary {
                node.offer.marshal_destroy(1);
            } else {
                node.offer.marshal_destroy(2);
            }
        }
    }

    fn sel_clear_source(&mut self, primary: bool) {
        let st = self.sel_state_mut(primary);
        if let Some(src) = st.source.take() {
            src.marshal_destroy(1);
        }
        st.text.clear();
    }

    fn read_offer_common(
        &mut self,
        primary: bool,
        offer: WlProxy,
        mime: &CStr,
        max_bytes: usize,
        timeout_ms: i32,
    ) -> Vec<u8> {
        let Some((rfd, wfd)) = sys::pipe2_cloexec_nonblock() else {
            return Vec::new();
        };
        if primary {
            offer.marshal_void(0, &mut [WlArg::s(mime.as_ptr()), WlArg::h(wfd.raw())]);
        } else {
            offer.marshal_void(1, &mut [WlArg::s(mime.as_ptr()), WlArg::h(wfd.raw())]);
        }
        drop(wfd);
        self.flush_bounded(100);
        read_pipe_bounded(rfd, max_bytes, timeout_ms)
    }

    fn sel_read_common(&mut self, primary: bool, out: &mut String) -> bool {
        out.clear();
        if primary && self.primary_dev.is_none() {
            return false;
        }
        {
            let st = self.sel_state(primary);
            if st.source.is_some() && !st.text.is_empty() {
                let s = String::from_utf8_lossy(&st.text);
                out.push_str(&s);
                return !out.is_empty();
            }
        }
        let found = {
            let st = self.sel_state(primary);
            st.cur_offer.and_then(|cur| {
                st.offers
                    .iter()
                    .find(|n| n.offer == cur)
                    .and_then(|n| n.pick_mime(false).map(|m| (cur, m)))
            })
        };
        let Some((offer, mime)) = found else {
            return false;
        };
        let bytes = self.read_offer_common(primary, offer, mime, WL_DROP_MAX_BYTES, WL_CLIP_TIMEOUT_MS);
        if bytes.is_empty() {
            return false;
        }
        out.push_str(&String::from_utf8_lossy(&bytes));
        !out.is_empty()
    }

    fn sel_write_common(&mut self, primary: bool, utf8: &str) -> bool {
        let (mgr, dev) = if primary {
            (self.primary_mgr, self.primary_dev)
        } else {
            (self.data_dev_mgr, self.data_dev)
        };
        let (Some(mgr), Some(dev)) = (mgr, dev) else {
            return false;
        };
        let serial = if self.last_input_serial != 0 {
            self.last_input_serial
        } else {
            self.ptr_enter_serial
        };
        if serial == 0 {
            return false;
        }
        self.sel_clear_source(primary);
        if utf8.is_empty() {
            if primary {
                dev.marshal_void(0, &mut [WlArg::o(ptr::null_mut()), WlArg::u(serial)]);
            } else {
                dev.marshal_void(1, &mut [WlArg::o(ptr::null_mut()), WlArg::u(serial)]);
            }
            return self.flush();
        }

        let src = if primary {
            mgr.marshal_new(
                0,
                unsafe { &wl_ffi::zwp_primary_selection_source_v1_interface },
                &mut [WlArg::new_id()],
            )
        } else {
            mgr.marshal_new(
                0,
                unsafe { &wl_ffi::wl_data_source_interface },
                &mut [WlArg::new_id()],
            )
        };
        let Some(src) = src else {
            return false;
        };
        const MIMES: [&CStr; 4] = [
            c"text/plain;charset=utf-8",
            c"text/plain",
            c"UTF8_STRING",
            c"STRING",
        ];
        for m in MIMES {
            src.marshal_void(0, &mut [WlArg::s(m.as_ptr())]);
        }
        let self_ptr = (self as *mut WlInner).cast::<c_void>();
        {
            let st = self.sel_state_mut(primary);
            st.source = Some(src);
            st.text = utf8.as_bytes().to_vec();
        }
        if primary {
            unsafe {
                src.add_listener(&PS_LISTENER, self_ptr);
            }
            dev.marshal_void(0, &mut [WlArg::o(src.as_ptr()), WlArg::u(serial)]);
        } else {
            unsafe {
                src.add_listener(&DS_LISTENER, self_ptr);
            }
            dev.marshal_void(1, &mut [WlArg::o(src.as_ptr()), WlArg::u(serial)]);
        }
        self.flush()
    }

    fn ensure_seat_devices(&mut self) {
        let Some(seat) = self.seat else {
            return;
        };
        let self_ptr = (self as *mut WlInner).cast::<c_void>();
        if self.want_data_dev && self.data_dev.is_none()
            && let Some(mgr) = self.data_dev_mgr
            && let Some(dev) = mgr.marshal_new(
                1,
                unsafe { &wl_ffi::wl_data_device_interface },
                &mut [WlArg::new_id(), WlArg::o(seat.as_ptr())],
            )
        {
            unsafe {
                dev.add_listener(&DD_LISTENER, self_ptr);
            }
            self.data_dev = Some(dev);
        }
        if self.want_data_dev && self.primary_dev.is_none()
            && let Some(mgr) = self.primary_mgr
            && let Some(dev) = mgr.marshal_new(
                1,
                unsafe { &wl_ffi::zwp_primary_selection_device_v1_interface },
                &mut [WlArg::new_id(), WlArg::o(seat.as_ptr())],
            )
        {
            unsafe {
                dev.add_listener(&PD_LISTENER, self_ptr);
            }
            self.primary_dev = Some(dev);
        }
    }

    fn ensure_text_input(&mut self) {
        if self.text_input.is_some() {
            return;
        }
        let (Some(mgr), Some(seat)) = (self.ti_mgr, self.seat) else {
            return;
        };
        let self_ptr = (self as *mut WlInner).cast::<c_void>();
        if let Some(ti) = mgr.marshal_new(
            1,
            unsafe { &wl_ffi::zwp_text_input_v3_interface },
            &mut [WlArg::new_id(), WlArg::o(seat.as_ptr())],
        ) {
            unsafe {
                ti.add_listener(&TI_LISTENER, self_ptr);
            }
            self.text_input = Some(ti);
        }
    }

    fn ti_clear_pending(&mut self) {
        self.ti_pending_preedit = None;
        self.ti_pending_commit = None;
        self.ti_pending_c0 = 0;
        self.ti_pending_c1 = 0;
        self.ti_has_preedit = false;
        self.ti_has_commit = false;
    }

    fn ti_send_state(&mut self, enable: bool, x: i32, y: i32, w: i32, h: i32) {
        let Some(ti) = self.text_input else {
            return;
        };
        if self.ti_surface.is_none() {
            return;
        }
        if enable {
            let hr = w > 0 && h > 0;
            if self.ti_sent_enabled
                && self.ti_sent_has_rect == hr
                && (!hr
                    || (self.ti_sent_x == x
                        && self.ti_sent_y == y
                        && self.ti_sent_w == w
                        && self.ti_sent_h == h))
            {
                return;
            }
            if !self.ti_sent_enabled {
                ti.marshal_void(1, &mut []);
            }
            if hr {
                ti.marshal_void(
                    6,
                    &mut [WlArg::i(x), WlArg::i(y), WlArg::i(w), WlArg::i(h)],
                );
            }
            ti.marshal_void(7, &mut []);
            self.ti_commit_serial = self.ti_commit_serial.wrapping_add(1);
            self.ti_sent_enabled = true;
            self.ti_sent_has_rect = hr;
            self.ti_sent_x = x;
            self.ti_sent_y = y;
            self.ti_sent_w = w;
            self.ti_sent_h = h;
            self.flush();
        } else if self.ti_sent_enabled {
            ti.marshal_void(2, &mut []);
            ti.marshal_void(7, &mut []);
            self.ti_commit_serial = self.ti_commit_serial.wrapping_add(1);
            self.ti_sent_enabled = false;
            self.ti_sent_has_rect = false;
            self.ti_clear_pending();
            if self.ti_preedit_active {
                self.ti_preedit_active = false;
                if let Some(ref mut cb) = self.cbs.on_text_preedit {
                    cb("", 0, 0);
                }
            }
            self.flush();
        }
    }

    fn arm_frame(&mut self, target: WlProxy) {
        if let Some(cb) = self.frame_cb.take() {
            cb.destroy_client_only();
        }
        let self_ptr = (self as *mut WlInner).cast::<c_void>();
        if let Some(cb) = target.marshal_new(
            3,
            unsafe { &wl_ffi::wl_callback_interface },
            &mut [WlArg::new_id()],
        ) {
            unsafe {
                cb.add_listener(&FRAME_LISTENER, self_ptr);
            }
            self.frame_cb = Some(cb);
            self.frame_pending = true;
        }
    }

    fn set_opaque_cached(
        compositor: Option<WlProxy>,
        sf: WlProxy,
        w: i32,
        h: i32,
        lw: &mut i32,
        lh: &mut i32,
    ) {
        let (ow, oh) = if w > 0 && h > 0 { (w, h) } else { (0, 0) };
        if ow == *lw && oh == *lh {
            return;
        }
        *lw = ow;
        *lh = oh;
        if ow == 0 {
            sf.marshal_void(4, &mut [WlArg::o(ptr::null_mut())]);
            return;
        }
        let Some(comp) = compositor else {
            return;
        };
        let Some(reg) = comp.marshal_new(
            1,
            unsafe { &wl_ffi::wl_region_interface },
            &mut [WlArg::new_id()],
        ) else {
            return;
        };
        reg.marshal_void(
            1,
            &mut [WlArg::i(0), WlArg::i(0), WlArg::i(ow), WlArg::i(oh)],
        );
        sf.marshal_void(4, &mut [WlArg::o(reg.as_ptr())]);
        reg.marshal_destroy(0);
    }

    #[allow(clippy::too_many_arguments)]
    fn attach_shm_surface(
        compositor: Option<WlProxy>,
        int_scale: i32,
        sf: WlProxy,
        vp: Option<WlProxy>,
        s: &mut ShmSlot,
        lw: i32,
        lh: i32,
        sc: &mut SurfCache,
        dirty: Option<(i32, i32, i32, i32)>,
    ) {
        let Some(buf) = s.buf else {
            return;
        };
        s.busy = true;
        sf.marshal_void(1, &mut [WlArg::o(buf.as_ptr()), WlArg::i(0), WlArg::i(0)]);
        if let Some(vp) = vp {
            if sc.vp_w != lw || sc.vp_h != lh {
                let neg1 = wl_fixed_from_int(-1);
                vp.marshal_void(
                    1,
                    &mut [WlArg::f(neg1), WlArg::f(neg1), WlArg::f(neg1), WlArg::f(neg1)],
                );
                vp.marshal_void(2, &mut [WlArg::i(lw), WlArg::i(lh)]);
                sc.vp_w = lw;
                sc.vp_h = lh;
            }
        } else {
            let bsc = int_scale.max(1);
            if sc.buf_scale != bsc {
                sf.marshal_void(8, &mut [WlArg::i(bsc)]);
                sc.buf_scale = bsc;
            }
        }
        if let Some((dx, dy, dw, dh)) = dirty
            && dw > 0
            && dh > 0
        {
            sf.marshal_void(
                9,
                &mut [WlArg::i(dx), WlArg::i(dy), WlArg::i(dw), WlArg::i(dh)],
            );
        }
        Self::set_opaque_cached(compositor, sf, lw, lh, &mut sc.op_w, &mut sc.op_h);
    }

    fn sub_detach(l: &mut SubLayer, free_slots: bool) {
        let Some(surf) = l.surf else {
            return;
        };
        l.active_slot = None;
        l.state_valid = false;
        l.op_w = -1;
        l.op_h = -1;
        if l.attached {
            surf.marshal_void(1, &mut [WlArg::o(ptr::null_mut()), WlArg::i(0), WlArg::i(0)]);
            surf.marshal_void(6, &mut []);
            l.attached = false;
        }
        if free_slots {
            shm_free_pair(&mut l.slots, false);
        }
    }

    fn unexport_toplevel(&mut self) {
        if let Some(exp) = self.exported.take() {
            exp.marshal_destroy(0);
            self.export_handle.clear();
            self.needs_flush = true;
        }
    }

    fn parent_begin_shm_slot(&mut self, allow_replace: bool) -> Option<(usize, WlFrameMeta)> {
        if !self.configured {
            return None;
        }
        let shm = self.shm?;
        let prefer = self.parent_last_slot.map(|last| last ^ 1);
        let idx = shm_pick(
            shm,
            &mut self.parent_slots,
            Some(&mut self.retired_slots),
            self.phys_w,
            self.phys_h,
            wl_ffi::WL_SHM_FORMAT_XRGB8888,
            allow_replace,
            prefer,
        )?;
        self.parent_active_slot = Some(idx);
        let slot = &self.parent_slots[idx];
        Some((
            idx,
            WlFrameMeta {
                phys_w: slot.w,
                phys_h: slot.h,
                stride_px: slot.w,
                ui_scale: self.ui_scale,
            },
        ))
    }

    fn parent_end_shm(&mut self, detach_subs: bool) -> bool {
        let Some(slot_idx) = self.parent_active_slot.take() else {
            return false;
        };
        if slot_idx >= WL_SHM_SLOTS || self.parent_slots[slot_idx].buf.is_none() {
            return false;
        }
        let Some(sf) = self.surface else {
            return false;
        };
        if detach_subs {
            Self::sub_detach(&mut self.layers[0], false);
            Self::sub_detach(&mut self.layers[1], true);
            Self::sub_detach(&mut self.layers[2], true);
            self.bg_valid = false;
        }
        let use_prev = !self.configure_pending && !detach_subs;
        let prev_idx = if use_prev {
            self.parent_last_slot.filter(|&p| p != slot_idx && p < WL_SHM_SLOTS)
        } else {
            None
        };

        let compositor = self.compositor;
        let int_scale = self.int_scale;
        let parent_vp = self.parent_vp;
        let lw = self.logical_w;
        let lh = self.logical_h;

        let (left, right) = self.parent_slots.split_at_mut(1);
        let (cur, prev_slot) = if slot_idx == 0 {
            (&mut left[0], prev_idx.map(|_| &*right[0]))
        } else {
            (&mut right[0], prev_idx.map(|_| &*left[0]))
        };
        let prev_info = prev_slot.and_then(|p| {
            if p.buf.is_some() {
                p.map.as_ref().map(|m| (m.as_slice(), p.w, p.h, p.fmt))
            } else {
                None
            }
        });
        let dirty = cur
            .map
            .as_ref()
            .and_then(|m| compute_dirty_bbox(m.as_slice(), cur.w, cur.h, cur.fmt, prev_info));
        if use_prev && prev_info.is_some() && dirty.is_none() {
            return if self.needs_flush { self.flush() } else { true };
        }
        self.configure_pending = false;

        Self::attach_shm_surface(
            compositor,
            int_scale,
            sf,
            parent_vp,
            cur,
            lw,
            lh,
            &mut self.parent_cache,
            dirty,
        );
        self.parent_last_slot = Some(slot_idx);
        self.arm_frame(sf);
        sf.marshal_void(6, &mut []);
        self.flush()
    }

    fn destroy_all(&mut self) {
        self.destroying = true;
        if self.read_prepared
            && let Some(ref display) = self.display
        {
            display.cancel_read();
            self.read_prepared = false;
        }
        let mut popups = std::mem::take(&mut self.popups);
        for slot in &mut popups {
            if let Some(ref mut p) = slot.inner {
                p.destroy_proxies();
            }
        }
        if let Some(b) = self.img_buf.take() {
            b.marshal_destroy(0);
        }
        shm_free_pair(&mut self.parent_slots, true);
        for s in &mut self.retired_slots {
            s.destroy();
        }
        self.retired_slots.clear();
        for l in self.layers.iter_mut().rev() {
            shm_free_pair(&mut l.slots, true);
            if let Some(vp) = l.vp.take() {
                vp.marshal_destroy(0);
            }
            if let Some(sub) = l.sub.take() {
                sub.marshal_destroy(0);
            }
            if let Some(sf) = l.surf.take() {
                sf.marshal_destroy(0);
            }
        }
        self.sel_clear_source(false);
        while let Some(o) = self.clip.offers.first().map(|n| n.offer) {
            self.offer_destroy(false, o);
        }
        self.sel_clear_source(true);
        while let Some(o) = self.prim.offers.first().map(|n| n.offer) {
            self.offer_destroy(true, o);
        }
        if let Some(r) = self.empty_reg.take() {
            r.marshal_destroy(0);
        }
        if let Some(cb) = self.frame_cb.take() {
            cb.destroy_client_only();
        }
        self.ti_clear_pending();
        if let Some(ti) = self.text_input.take() {
            ti.marshal_destroy(0);
        }
        if let Some(tm) = self.ti_mgr.take() {
            tm.marshal_destroy(0);
        }
        if let Some(pd) = self.primary_dev.take() {
            pd.marshal_destroy(1);
        }
        if let Some(pm) = self.primary_mgr.take() {
            pm.marshal_destroy(2);
        }
        if let Some(dd) = self.data_dev.take() {
            if dd.version() >= 2 {
                dd.marshal_destroy(2);
            } else {
                dd.destroy_client_only();
            }
        }
        if let Some(dm) = self.data_dev_mgr.take() {
            dm.destroy_client_only();
        }
        self.destroy_pointer(false);
        self.destroy_keyboard();
        if let Some(csm) = self.cursor_shape_mgr.take() {
            csm.marshal_destroy(0);
        }
        if let Some(cs) = self.cursor_surf.take() {
            cs.marshal_destroy(0);
        }
        self.cursor_theme = None;
        if let Some(fs) = self.frac_scale.take() {
            fs.marshal_destroy(0);
        }
        if let Some(vp) = self.parent_vp.take() {
            vp.marshal_destroy(0);
        }
        if let Some(ex) = self.exported.take() {
            ex.marshal_destroy(0);
        }
        if let Some(exm) = self.exporter.take() {
            exm.marshal_destroy(0);
        }
        if let Some(dc) = self.deco.take() {
            dc.marshal_destroy(0);
        }
        if let Some(tl) = self.toplevel.take() {
            tl.marshal_destroy(0);
        }
        if let Some(xs) = self.xdg_surf.take() {
            xs.marshal_destroy(0);
        }
        if let Some(sf) = self.surface.take() {
            sf.marshal_destroy(0);
        }
        if let Some(seat) = self.seat.take() {
            if seat.version() >= 5 {
                seat.marshal_destroy(3);
            } else {
                seat.destroy_client_only();
            }
        }
        if let Some(fm) = self.frac_mgr.take() {
            fm.marshal_destroy(0);
        }
        if let Some(vp) = self.viewporter.take() {
            vp.marshal_destroy(0);
        }
        if let Some(dm) = self.deco_mgr.take() {
            dm.marshal_destroy(0);
        }
        if let Some(wm) = self.wm_base.take() {
            wm.marshal_destroy(0);
        }
        if let Some(shm) = self.shm.take() {
            shm.destroy_client_only();
        }
        if let Some(sc) = self.subcomp.take() {
            sc.marshal_destroy(0);
        }
        if let Some(c) = self.compositor.take() {
            c.destroy_client_only();
        }
        if let Some(reg) = self.registry.take() {
            reg.destroy_client_only();
        }
        self.xkb_state = None;
        self.xkb_keymap = None;
        self.xkb_ctx = None;
        self.display = None;
    }
}


impl PopupInner {
    fn recompute_dims_with(&mut self, wl: &WlInner) {
        self.logical_w = clamp_dim(self.logical_w, 1);
        self.logical_h = clamp_dim(self.logical_h, 1);
        let (pw, ph) = wl.compute_phys_dims(self.vp.is_some(), self.logical_w, self.logical_h);
        self.phys_w = pw;
        self.phys_h = ph;
    }

    fn commit_shm_with(&mut self, wl: &mut WlInner) -> bool {
        if self.dismissed || !self.configured {
            return false;
        }
        let (Some(sf), Some(xs), Some(_pop), Some(slot_idx)) =
            (self.surface, self.xdg_surf, self.popup, self.active_slot)
        else {
            return false;
        };
        if slot_idx >= WL_SHM_SLOTS {
            return false;
        }
        let s = &mut self.slots[slot_idx];
        if s.buf.is_none() || s.w != self.phys_w || s.h != self.phys_h {
            return false;
        }
        self.pending_present = false;
        self.attached = true;
        let dirty = Some((0, 0, s.w, s.h));
        WlInner::attach_shm_surface(
            wl.compositor,
            wl.int_scale,
            sf,
            self.vp,
            s,
            self.logical_w,
            self.logical_h,
            &mut self.scache,
            dirty,
        );
        xs.marshal_void(
            3,
            &mut [
                WlArg::i(0),
                WlArg::i(0),
                WlArg::i(self.logical_w),
                WlArg::i(self.logical_h),
            ],
        );
        sf.marshal_void(6, &mut []);
        wl.flush()
    }

    fn destroy_proxies(&mut self) {
        shm_free_pair(&mut self.slots, true);
        if let Some(vp) = self.vp.take() {
            vp.marshal_destroy(0);
        }
        if let Some(pop) = self.popup.take() {
            pop.marshal_destroy(0);
        }
        if let Some(xs) = self.xdg_surf.take() {
            xs.marshal_destroy(0);
        }
        if let Some(sf) = self.surface.take() {
            sf.marshal_destroy(0);
        }
    }
}


unsafe extern "C" fn cb_buf_release(data: *mut c_void, _buf: *mut WlProxyRaw) {
    let slot = unsafe { &mut *data.cast::<ShmSlot>() };
    slot.busy = false;
    if slot.destroy_on_release {
        slot.destroy();
    }
}

unsafe extern "C" fn cb_surf_preferred_scale(data: *mut c_void, _sf: *mut WlProxyRaw, factor: i32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if (1..=16).contains(&factor) && factor != wl.int_scale {
        wl.int_scale = factor;
        if wl.frac_scale.is_none() {
            wl.on_scale_changed();
        }
    }
}

unsafe extern "C" fn cb_frac_preferred_scale(data: *mut c_void, _fs: *mut WlProxyRaw, sc: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let s120 = (sc as i32).clamp(60, 1920);
    if s120 != wl.scale_120 {
        wl.scale_120 = s120;
        wl.on_scale_changed();
    }
}

unsafe extern "C" fn cb_deco_configure(data: *mut c_void, _deco: *mut WlProxyRaw, mode: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let csd = mode == wl_ffi::ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE;
    if csd != wl.uses_csd {
        wl.uses_csd = csd;
        if wl.configured {
            wl.configure_pending = true;
            wl.notify_resize_if_changed(true);
        }
    }
}

unsafe extern "C" fn cb_wm_ping(_data: *mut c_void, wm: *mut WlProxyRaw, serial: u32) {
    if let Some(p) = WlProxy::from_raw(wm) {
        p.marshal_void(3, &mut [WlArg::u(serial)]);
    }
}

unsafe extern "C" fn cb_xdg_surf_configure(data: *mut c_void, sf: *mut WlProxyRaw, serial: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if let Some(p) = WlProxy::from_raw(sf) {
        p.marshal_void(4, &mut [WlArg::u(serial)]);
    }
    let was_max_or_fs = wl.fullscreen || wl.maximized;
    let now_max_or_fs = wl.pending_fs || wl.pending_max;
    let (nw, nh) = resolve_configure_size(
        wl.pending_w,
        wl.pending_h,
        wl.logical_w,
        wl.logical_h,
        wl.init_w,
        wl.init_h,
        &mut wl.saved_floating_w,
        &mut wl.saved_floating_h,
        was_max_or_fs,
        now_max_or_fs,
        wl.configured,
    );
    let first = !wl.configured;
    let chg = nw != wl.logical_w || nh != wl.logical_h;
    wl.logical_w = nw;
    wl.logical_h = nh;
    wl.fullscreen = wl.pending_fs;
    wl.maximized = wl.pending_max;
    wl.tiled = wl.pending_tiled;
    wl.sync_min_size();
    wl.recompute_dims();
    sweep_retired_slots(&mut wl.retired_slots);
    if !wl.sub_mode {
        shm_reclaim_mismatched(&mut wl.parent_slots, wl.phys_w, wl.phys_h);
    }
    wl.configured = true;
    wl.configure_pending = true;
    wl.notify_resize_if_changed(first || chg);
}

unsafe extern "C" fn cb_tl_configure(
    data: *mut c_void,
    _tl: *mut WlProxyRaw,
    w: i32,
    h: i32,
    states: *mut WlArray,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.pending_w = w;
    wl.pending_h = h;
    wl.pending_fs = false;
    wl.pending_max = false;
    wl.pending_tiled = false;
    if !states.is_null() {
        let arr = unsafe { &*states };
        if !arr.data.is_null() && arr.size >= 4 {
            let count = arr.size / 4;
            let slice = unsafe { std::slice::from_raw_parts(arr.data.cast::<u32>(), count) };
            for &s in slice {
                if s == wl_ffi::XDG_TOPLEVEL_STATE_FULLSCREEN {
                    wl.pending_fs = true;
                } else if s == wl_ffi::XDG_TOPLEVEL_STATE_MAXIMIZED {
                    wl.pending_max = true;
                } else if matches!(
                    s,
                    wl_ffi::XDG_TOPLEVEL_STATE_TILED_LEFT
                        | wl_ffi::XDG_TOPLEVEL_STATE_TILED_RIGHT
                        | wl_ffi::XDG_TOPLEVEL_STATE_TILED_TOP
                        | wl_ffi::XDG_TOPLEVEL_STATE_TILED_BOTTOM
                ) {
                    wl.pending_tiled = true;
                }
            }
        }
    }
}

unsafe extern "C" fn cb_tl_close(data: *mut c_void, _tl: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if let Some(ref mut cb) = wl.cbs.on_close {
        cb();
    }
}

unsafe extern "C" fn cb_popup_xdg_surf_configure(
    data: *mut c_void,
    sf: *mut WlProxyRaw,
    serial: u32,
) {
    let p = unsafe { &mut *data.cast::<PopupInner>() };
    if let Some(proxy) = WlProxy::from_raw(sf) {
        proxy.marshal_void(4, &mut [WlArg::u(serial)]);
    }
    if p.pending_w > 0 && p.pending_h > 0 {
        p.logical_w = clamp_dim(p.pending_w, p.logical_w);
        p.logical_h = clamp_dim(p.pending_h, p.logical_h);
        let wl = unsafe { &*p.wl };
        p.recompute_dims_with(wl);
    }
    p.configured = true;
    if p.pending_present
        && !p.dismissed
        && let Some(idx) = p.active_slot
        && idx < WL_SHM_SLOTS
        && p.slots[idx].buf.is_some()
        && p.slots[idx].w == p.phys_w
        && p.slots[idx].h == p.phys_h
    {
        let wl = unsafe { &mut *p.wl };
        let _ = p.commit_shm_with(wl);
    }
}

unsafe extern "C" fn cb_popup_configure(
    data: *mut c_void,
    _pop: *mut WlProxyRaw,
    _x: i32,
    _y: i32,
    w: i32,
    h: i32,
) {
    let p = unsafe { &mut *data.cast::<PopupInner>() };
    p.pending_w = w;
    p.pending_h = h;
}

unsafe extern "C" fn cb_popup_done(data: *mut c_void, _pop: *mut WlProxyRaw) {
    let p = unsafe { &mut *data.cast::<PopupInner>() };
    p.dismissed = true;
}

unsafe extern "C" fn cb_kbd_keymap(
    data: *mut c_void,
    _k: *mut WlProxyRaw,
    fmt: u32,
    fd: i32,
    sz: u32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let owned = OwnedFd::from_raw(fd);
    if fmt != wl_ffi::WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 || sz == 0 {
        return;
    }
    let Some(fd_guard) = owned else {
        return;
    };
    let Some(map) = ReadOnlyMap::map_private(fd_guard.raw(), sz as usize) else {
        return;
    };
    drop(fd_guard);
    if wl.xkb_ctx.is_none() {
        wl.xkb_ctx = XkbContext::new();
    }
    let Some(ref ctx) = wl.xkb_ctx else {
        return;
    };
    let Some(km) = ctx.keymap_from_bytes(map.as_bytes()) else {
        return;
    };
    drop(map);
    let Some(st) = km.new_state() else {
        return;
    };
    wl.xkb_state = Some(st);
    wl.xkb_keymap = Some(km);
}

unsafe extern "C" fn cb_kbd_leave(
    data: *mut c_void,
    _k: *mut WlProxyRaw,
    _s: u32,
    _sf: *mut WlProxyRaw,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.repeating = false;
    wl.mods = 0;
}

unsafe extern "C" fn cb_kbd_key(
    data: *mut c_void,
    _k: *mut WlProxyRaw,
    serial: u32,
    _t: u32,
    key: u32,
    st: u32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let kc = key.wrapping_add(8);
    if st == wl_ffi::WL_KEYBOARD_KEY_STATE_RELEASED {
        if wl.repeating && wl.repeat_keycode == kc {
            wl.repeating = false;
        }
        return;
    }
    if st != wl_ffi::WL_KEYBOARD_KEY_STATE_PRESSED {
        return;
    }
    wl.last_input_serial = serial;
    wl.dispatch_keycode(kc);
    let repeats = wl
        .xkb_keymap
        .as_ref()
        .is_some_and(|km| km.key_repeats(kc))
        && wl.repeat_rate > 0;
    if repeats {
        wl.repeating = true;
        wl.repeat_keycode = kc;
        let delay = if wl.repeat_delay > 0 {
            wl.repeat_delay as i64
        } else {
            300
        };
        wl.repeat_next_ms = sys::now_mono_ms().saturating_add(delay);
    } else {
        wl.repeating = false;
    }
}

unsafe extern "C" fn cb_kbd_modifiers(
    data: *mut c_void,
    _k: *mut WlProxyRaw,
    _s: u32,
    dep: u32,
    lat: u32,
    loc: u32,
    grp: u32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let Some(ref mut xkb) = wl.xkb_state else {
        return;
    };
    xkb.update_mask(dep, lat, loc, grp);
    const MODS: [(&CStr, u32); 4] = [
        (c"Shift", MOD_SHIFT),
        (c"Control", MOD_CTRL),
        (c"Mod1", MOD_ALT),
        (c"Mod4", MOD_LOGO),
    ];
    let mut m = 0u32;
    for &(name, bit) in &MODS {
        if xkb.mod_name_active(name) {
            m |= bit;
        }
    }
    wl.mods = m;
}

unsafe extern "C" fn cb_kbd_repeat_info(
    data: *mut c_void,
    _k: *mut WlProxyRaw,
    rate: i32,
    delay: i32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.repeat_rate = rate;
    wl.repeat_delay = if delay > 0 { delay } else { 300 };
}

unsafe extern "C" fn cb_ptr_enter(
    data: *mut c_void,
    _p: *mut WlProxyRaw,
    serial: u32,
    _sf: *mut WlProxyRaw,
    sx: WlFixed,
    sy: WlFixed,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.ptr_inside = true;
    wl.ptr_enter_serial = serial;
    wl.ptr_lx = wl_fixed_to_double(sx);
    wl.ptr_ly = wl_fixed_to_double(sy);
    wl.update_ptr_phys();
    let cur = if wl.dragging && wl.cbs.on_pointer_drag.is_some() {
        Cursor::Grabbing
    } else {
        wl.want_cursor
    };
    wl.apply_cursor(cur, true);
    let (px, py) = (wl.ptr_px, wl.ptr_py);
    if let Some(ref mut cb) = wl.cbs.on_pointer_move {
        cb(px, py);
    }
}

unsafe extern "C" fn cb_ptr_leave(
    data: *mut c_void,
    _p: *mut WlProxyRaw,
    _s: u32,
    _sf: *mut WlProxyRaw,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.ptr_inside = false;
    wl.dragging = false;
    wl.ptr_down_mask = 0;
    wl.ptr_enter_serial = 0;
    wl.scroll_accum = 0.0;
    wl.scroll_accum_x = 0.0;
    if let Some(ref mut cb) = wl.cbs.on_pointer_leave {
        cb();
    }
}

unsafe extern "C" fn cb_ptr_motion(
    data: *mut c_void,
    _p: *mut WlProxyRaw,
    _t: u32,
    sx: WlFixed,
    sy: WlFixed,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let nx = wl_fixed_to_double(sx);
    let ny = wl_fixed_to_double(sy);
    if wl.dragging && wl.cbs.on_pointer_drag.is_some() {
        let scx = if wl.logical_w > 0 {
            wl.phys_w as f64 / wl.logical_w as f64
        } else {
            1.0
        };
        let scy = if wl.logical_h > 0 {
            wl.phys_h as f64 / wl.logical_h as f64
        } else {
            1.0
        };
        let dx = (nx - wl.ptr_lx) * scx;
        let dy = (ny - wl.ptr_ly) * scy;
        if let Some(ref mut cb) = wl.cbs.on_pointer_drag {
            cb(dx, dy);
        }
    }
    wl.ptr_lx = nx;
    wl.ptr_ly = ny;
    wl.update_ptr_phys();
    let (px, py) = (wl.ptr_px, wl.ptr_py);
    if let Some(ref mut cb) = wl.cbs.on_pointer_move {
        cb(px, py);
    }
}

unsafe extern "C" fn cb_ptr_button(
    data: *mut c_void,
    _p: *mut WlProxyRaw,
    serial: u32,
    t: u32,
    btn: u32,
    st: u32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let pressed = st == wl_ffi::WL_POINTER_BUTTON_STATE_PRESSED;
    if pressed {
        wl.last_btn_serial = serial;
        wl.last_input_serial = serial;
    }
    if (BTN_LEFT..BTN_LEFT + 32).contains(&btn) {
        let bit = 1u32 << (btn - BTN_LEFT);
        if pressed {
            wl.ptr_down_mask |= bit;
        } else {
            wl.ptr_down_mask &= !bit;
        }
    }
    if wl.cbs.on_pointer_drag.is_some() {
        if btn == BTN_LEFT {
            wl.dragging = pressed;
            let want = if pressed {
                Cursor::Grabbing
            } else {
                wl.want_cursor
            };
            wl.apply_cursor(want, false);
        }
    } else {
        wl.dragging = wl.ptr_down_mask != 0;
    }
    let (px, py) = (wl.ptr_px, wl.ptr_py);
    if let Some(ref mut cb) = wl.cbs.on_pointer_button {
        cb(px, py, btn, pressed);
    }
    if let Some(ref mut cb) = wl.cbs.on_pointer_button_time {
        cb(px, py, btn, pressed, t);
    }
}

unsafe extern "C" fn cb_ptr_axis(
    data: *mut c_void,
    p: *mut WlProxyRaw,
    _t: u32,
    axis: u32,
    v: WlFixed,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if axis == wl_ffi::WL_POINTER_AXIS_VERTICAL_SCROLL {
        wl.scroll_accum += wl_fixed_to_double(v) / 15.0;
    } else if axis == wl_ffi::WL_POINTER_AXIS_HORIZONTAL_SCROLL {
        wl.scroll_accum_x += wl_fixed_to_double(v) / 15.0;
    } else {
        return;
    }
    if let Some(proxy) = WlProxy::from_raw(p)
        && proxy.version() < 5
    {
        wl.flush_scroll();
    }
}

unsafe extern "C" fn cb_ptr_frame(data: *mut c_void, _p: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.flush_scroll();
}

unsafe extern "C" fn cb_seat_capabilities(data: *mut c_void, seat: *mut WlProxyRaw, caps: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let Some(seat_proxy) = WlProxy::from_raw(seat) else {
        return;
    };
    if (caps & wl_ffi::WL_SEAT_CAPABILITY_KEYBOARD) != 0 && wl.keyboard.is_none() {
        if let Some(kbd) = seat_proxy.marshal_new(
            1,
            unsafe { &wl_ffi::wl_keyboard_interface },
            &mut [WlArg::new_id()],
        ) {
            unsafe {
                kbd.add_listener(&KBD_LISTENER, data);
            }
            wl.keyboard = Some(kbd);
        }
    } else if (caps & wl_ffi::WL_SEAT_CAPABILITY_KEYBOARD) == 0 && wl.keyboard.is_some() {
        wl.destroy_keyboard();
    }
    if (caps & wl_ffi::WL_SEAT_CAPABILITY_POINTER) != 0 && wl.pointer.is_none() {
        if let Some(ptr_p) = seat_proxy.marshal_new(
            0,
            unsafe { &wl_ffi::wl_pointer_interface },
            &mut [WlArg::new_id()],
        ) {
            unsafe {
                ptr_p.add_listener(&PTR_LISTENER, data);
            }
            wl.pointer = Some(ptr_p);
        }
    } else if (caps & wl_ffi::WL_SEAT_CAPABILITY_POINTER) == 0 && wl.pointer.is_some() {
        wl.destroy_pointer(true);
    }
}

unsafe extern "C" fn cb_offer_mime(data: *mut c_void, _offer: *mut WlProxyRaw, mime: *const c_char) {
    if mime.is_null() {
        return;
    }
    let node = unsafe { &mut *data.cast::<OfferNode>() };
    if let Ok(s) = unsafe { CStr::from_ptr(mime) }.to_str() {
        node.record_mime(s);
    }
}

fn sel_on_offer(wl: &mut WlInner, primary: bool, id: *mut WlProxyRaw) {
    let Some(proxy) = WlProxy::from_raw(id) else {
        return;
    };
    let mut node = Box::new(OfferNode {
        offer: proxy,
        has_uri_list: false,
        has_utf8: false,
        has_plain: false,
    });
    let node_ptr = (&mut *node as *mut OfferNode).cast::<c_void>();
    if primary {
        unsafe {
            proxy.add_listener(&PD_OFFER_LISTENER, node_ptr);
        }
    } else {
        unsafe {
            proxy.add_listener(&DD_OFFER_LISTENER, node_ptr);
        }
    }
    wl.sel_state_mut(primary).offers.push(node);
}

fn sel_on_selection(wl: &mut WlInner, primary: bool, id: *mut WlProxyRaw) {
    let next = WlProxy::from_raw(id);
    let old = wl.sel_state(primary).cur_offer;
    if let Some(o) = old
        && Some(o) != next
    {
        wl.offer_destroy(primary, o);
    }
    let found = next.filter(|n| wl.sel_state(primary).offers.iter().any(|x| x.offer == *n));
    wl.sel_state_mut(primary).cur_offer = found;
}

fn sel_on_send(wl: &WlInner, primary: bool, mime: *const c_char, fd: i32) {
    let _fd_guard = OwnedFd::from_raw(fd);
    let st = wl.sel_state(primary);
    if !st.text.is_empty()
        && !mime.is_null()
        && let Ok(ms) = unsafe { CStr::from_ptr(mime) }.to_str()
        && is_text_mime(ms)
    {
        write_all_nosigpipe(fd, &st.text);
    }
}

fn sel_on_cancelled(wl: &mut WlInner, primary: bool, src: *mut WlProxyRaw) {
    let Some(proxy) = WlProxy::from_raw(src) else {
        return;
    };
    if wl.sel_state(primary).source == Some(proxy) {
        wl.sel_clear_source(primary);
    } else {
        proxy.marshal_destroy(1);
    }
}

unsafe extern "C" fn cb_dd_offer(data: *mut c_void, _dev: *mut WlProxyRaw, id: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_offer(wl, false, id);
}

unsafe extern "C" fn cb_dd_selection(data: *mut c_void, _dev: *mut WlProxyRaw, id: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_selection(wl, false, id);
}

unsafe extern "C" fn cb_dd_leave(data: *mut c_void, _dev: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if let Some(off) = wl.dnd_offer {
        wl.offer_destroy(false, off);
    }
}

unsafe extern "C" fn cb_dd_enter(
    data: *mut c_void,
    _dev: *mut WlProxyRaw,
    serial: u32,
    _sf: *mut WlProxyRaw,
    x: WlFixed,
    y: WlFixed,
    id: *mut WlProxyRaw,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.ptr_lx = wl_fixed_to_double(x);
    wl.ptr_ly = wl_fixed_to_double(y);
    wl.update_ptr_phys();
    let next = WlProxy::from_raw(id);
    if let Some(old) = wl.dnd_offer
        && Some(old) != next
    {
        wl.offer_destroy(false, old);
    }
    wl.dnd_serial = serial;
    wl.dnd_offer = next.filter(|n| wl.clip.offers.iter().any(|x| x.offer == *n));
    if let Some(off) = wl.dnd_offer {
        let mime = if wl.enable_dnd {
            wl.clip
                .offers
                .iter()
                .find(|x| x.offer == off)
                .and_then(|x| x.pick_mime(true))
        } else {
            None
        };
        let mptr = mime.map_or(ptr::null(), CStr::as_ptr);
        off.marshal_void(0, &mut [WlArg::u(serial), WlArg::s(mptr)]);
        if wl.data_dev_mgr_ver >= 3 {
            let act = if mime.is_some() {
                wl_ffi::WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY
            } else {
                0
            };
            off.marshal_void(4, &mut [WlArg::u(act), WlArg::u(act)]);
        }
    }
    let (px, py) = (wl.ptr_px, wl.ptr_py);
    if let Some(ref mut cb) = wl.cbs.on_pointer_move {
        cb(px, py);
    }
}

unsafe extern "C" fn cb_dd_motion(
    data: *mut c_void,
    _dev: *mut WlProxyRaw,
    _t: u32,
    x: WlFixed,
    y: WlFixed,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.ptr_lx = wl_fixed_to_double(x);
    wl.ptr_ly = wl_fixed_to_double(y);
    wl.update_ptr_phys();
    if let Some(off) = wl.dnd_offer {
        let mime = if wl.enable_dnd {
            wl.clip
                .offers
                .iter()
                .find(|x| x.offer == off)
                .and_then(|x| x.pick_mime(true))
        } else {
            None
        };
        let mptr = mime.map_or(ptr::null(), CStr::as_ptr);
        off.marshal_void(0, &mut [WlArg::u(wl.dnd_serial), WlArg::s(mptr)]);
    }
    let (px, py) = (wl.ptr_px, wl.ptr_py);
    if let Some(ref mut cb) = wl.cbs.on_pointer_move {
        cb(px, py);
    }
}

unsafe extern "C" fn cb_dd_drop(data: *mut c_void, _dev: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let Some(off) = wl.dnd_offer else {
        return;
    };
    let mime = if wl.enable_dnd {
        wl.clip
            .offers
            .iter()
            .find(|x| x.offer == off)
            .and_then(|x| x.pick_mime(true))
    } else {
        None
    };
    if let Some(m) = mime {
        let bytes = wl.read_offer_common(false, off, m, WL_DROP_MAX_BYTES, WL_DROP_TIMEOUT_MS);
        if wl.data_dev_mgr_ver >= 3 {
            off.marshal_void(3, &mut []);
        }
        wl.offer_destroy(false, off);
        if !bytes.is_empty()
            && let Some(ref mut cb) = wl.cbs.on_drop
        {
            cb(&bytes);
        }
        return;
    }
    wl.offer_destroy(false, off);
}

unsafe extern "C" fn cb_ds_send(
    data: *mut c_void,
    _src: *mut WlProxyRaw,
    mime: *const c_char,
    fd: i32,
) {
    let wl = unsafe { &*data.cast::<WlInner>() };
    sel_on_send(wl, false, mime, fd);
}

unsafe extern "C" fn cb_ds_cancelled(data: *mut c_void, src: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_cancelled(wl, false, src);
}

unsafe extern "C" fn cb_pd_offer(data: *mut c_void, _dev: *mut WlProxyRaw, id: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_offer(wl, true, id);
}

unsafe extern "C" fn cb_pd_selection(
    data: *mut c_void,
    _dev: *mut WlProxyRaw,
    id: *mut WlProxyRaw,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_selection(wl, true, id);
}

unsafe extern "C" fn cb_ps_send(
    data: *mut c_void,
    _src: *mut WlProxyRaw,
    mime: *const c_char,
    fd: i32,
) {
    let wl = unsafe { &*data.cast::<WlInner>() };
    sel_on_send(wl, true, mime, fd);
}

unsafe extern "C" fn cb_ps_cancelled(data: *mut c_void, src: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    sel_on_cancelled(wl, true, src);
}

unsafe extern "C" fn cb_ti_enter(data: *mut c_void, _ti: *mut WlProxyRaw, sf: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    wl.ti_surface = WlProxy::from_raw(sf);
    wl.ti_sent_enabled = false;
    wl.ti_sent_has_rect = false;
    wl.ti_preedit_active = false;
    wl.ti_clear_pending();
    if wl.ti_surface.is_some() && wl.ti_surface == wl.surface && wl.ti_want_enabled {
        wl.ti_send_state(true, wl.ti_want_x, wl.ti_want_y, wl.ti_want_w, wl.ti_want_h);
    }
}

unsafe extern "C" fn cb_ti_leave(data: *mut c_void, _ti: *mut WlProxyRaw, sf: *mut WlProxyRaw) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let sf_p = WlProxy::from_raw(sf);
    if wl.ti_surface.is_some() && sf_p.is_some() && wl.ti_surface != sf_p {
        return;
    }
    wl.ti_surface = None;
    wl.ti_sent_enabled = false;
    wl.ti_sent_has_rect = false;
    wl.ti_clear_pending();
    if wl.ti_preedit_active {
        wl.ti_preedit_active = false;
        if let Some(ref mut cb) = wl.cbs.on_text_preedit {
            cb("", 0, 0);
        }
    }
}

unsafe extern "C" fn cb_ti_preedit(
    data: *mut c_void,
    _ti: *mut WlProxyRaw,
    t: *const c_char,
    c0: i32,
    c1: i32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let s = if t.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(t) }.to_string_lossy().into_owned()
    };
    wl.ti_pending_preedit = Some(s);
    wl.ti_pending_c0 = c0;
    wl.ti_pending_c1 = c1;
    wl.ti_has_preedit = true;
}

unsafe extern "C" fn cb_ti_commit(data: *mut c_void, _ti: *mut WlProxyRaw, t: *const c_char) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let s = if t.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(t) }.to_string_lossy().into_owned()
    };
    wl.ti_pending_commit = Some(s);
    wl.ti_has_commit = true;
}

unsafe extern "C" fn cb_ti_done(data: *mut c_void, _ti: *mut WlProxyRaw, _serial: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let hc = wl.ti_has_commit;
    let hp = wl.ti_has_preedit;
    let wp = wl.ti_preedit_active;
    let cs = wl.ti_pending_commit.take();
    let ps = wl.ti_pending_preedit.take();
    let c0 = wl.ti_pending_c0;
    let c1 = wl.ti_pending_c1;
    wl.ti_has_commit = false;
    wl.ti_has_preedit = false;
    wl.ti_pending_c0 = 0;
    wl.ti_pending_c1 = 0;

    if !wl.ti_sent_enabled || wl.ti_surface.is_none() {
        return;
    }
    if hp {
        wl.ti_preedit_active = ps.as_deref().is_some_and(|s| !s.is_empty());
    } else if wp {
        wl.ti_preedit_active = false;
    }
    if hc
        && let Some(ref s) = cs
        && !s.is_empty()
        && let Some(ref mut cb) = wl.cbs.on_text_commit
    {
        cb(s);
    }
    if hp {
        if let Some(ref mut cb) = wl.cbs.on_text_preedit {
            cb(ps.as_deref().unwrap_or(""), c0, c1);
        }
    } else if wp && let Some(ref mut cb) = wl.cbs.on_text_preedit {
        cb("", 0, 0);
    }
}

unsafe extern "C" fn cb_reg_global(
    data: *mut c_void,
    reg: *mut WlProxyRaw,
    id: u32,
    iface: *const c_char,
    ver: u32,
) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let Some(reg_p) = WlProxy::from_raw(reg) else {
        return;
    };
    if iface.is_null() {
        return;
    }
    let name = unsafe { CStr::from_ptr(iface) };

    fn bind_global(
        reg: WlProxy,
        id: u32,
        itf: &'static WlInterface,
        ver: u32,
        max_ver: u32,
    ) -> Option<(WlProxy, u32)> {
        let v = ver.min(max_ver);
        let p = reg.marshal_new_version(
            0,
            itf,
            v,
            &mut [
                WlArg::u(id),
                WlArg::s(itf.name),
                WlArg::u(v),
                WlArg::new_id(),
            ],
        )?;
        Some((p, v))
    }

    if name == wl_ffi::interface_name(unsafe { &wl_ffi::wl_compositor_interface }) {
        if wl.compositor.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::wl_compositor_interface }, ver, 6)
        {
            wl.compositor = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::wl_subcompositor_interface }) {
        if wl.subcomp.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::wl_subcompositor_interface }, ver, 1)
        {
            wl.subcomp = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::wl_shm_interface }) {
        if wl.shm.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::wl_shm_interface }, ver, 1)
        {
            wl.shm = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::wp_viewporter_interface }) {
        if wl.viewporter.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::wp_viewporter_interface }, ver, 1)
        {
            wl.viewporter = Some(p);
        }
    } else if name
        == wl_ffi::interface_name(unsafe { &wl_ffi::wp_fractional_scale_manager_v1_interface })
    {
        if wl.frac_mgr.is_none()
            && let Some((p, _)) = bind_global(
                reg_p,
                id,
                unsafe { &wl_ffi::wp_fractional_scale_manager_v1_interface },
                ver,
                1,
            )
        {
            wl.frac_mgr = Some(p);
        }
    } else if name
        == wl_ffi::interface_name(unsafe { &wl_ffi::zxdg_decoration_manager_v1_interface })
    {
        if wl.deco_mgr.is_none()
            && let Some((p, _)) = bind_global(
                reg_p,
                id,
                unsafe { &wl_ffi::zxdg_decoration_manager_v1_interface },
                ver,
                1,
            )
        {
            wl.deco_mgr = Some(p);
        }
    } else if name
        == wl_ffi::interface_name(unsafe { &wl_ffi::wp_cursor_shape_manager_v1_interface })
    {
        if wl.cursor_shape_mgr.is_none()
            && let Some((p, _)) = bind_global(
                reg_p,
                id,
                unsafe { &wl_ffi::wp_cursor_shape_manager_v1_interface },
                ver,
                1,
            )
        {
            wl.cursor_shape_mgr = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::zxdg_exporter_v2_interface }) {
        if wl.exporter.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::zxdg_exporter_v2_interface }, ver, 1)
        {
            wl.exporter = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::xdg_wm_base_interface }) {
        if wl.wm_base.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::xdg_wm_base_interface }, ver, 2)
        {
            unsafe {
                p.add_listener(&WM_LISTENER, data);
            }
            wl.wm_base = Some(p);
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::wl_seat_interface }) {
        if wl.seat.is_none()
            && let Some((p, _)) =
                bind_global(reg_p, id, unsafe { &wl_ffi::wl_seat_interface }, ver, 5)
        {
            unsafe {
                p.add_listener(&SEAT_LISTENER, data);
            }
            wl.seat = Some(p);
            wl.ensure_seat_devices();
            wl.ensure_text_input();
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::wl_data_device_manager_interface }) {
        if wl.want_data_dev
            && wl.data_dev_mgr.is_none()
            && let Some((p, v)) = bind_global(
                reg_p,
                id,
                unsafe { &wl_ffi::wl_data_device_manager_interface },
                ver,
                3,
            )
        {
            wl.data_dev_mgr = Some(p);
            wl.data_dev_mgr_ver = v;
            wl.ensure_seat_devices();
        }
    } else if name
        == wl_ffi::interface_name(unsafe {
            &wl_ffi::zwp_primary_selection_device_manager_v1_interface
        })
    {
        if wl.want_data_dev
            && wl.primary_mgr.is_none()
            && let Some((p, _)) = bind_global(
                reg_p,
                id,
                unsafe { &wl_ffi::zwp_primary_selection_device_manager_v1_interface },
                ver,
                1,
            )
        {
            wl.primary_mgr = Some(p);
            wl.ensure_seat_devices();
        }
    } else if name == wl_ffi::interface_name(unsafe { &wl_ffi::zwp_text_input_manager_v3_interface })
        && wl.ti_mgr.is_none()
        && let Some((p, _)) = bind_global(
            reg_p,
            id,
            unsafe { &wl_ffi::zwp_text_input_manager_v3_interface },
            ver,
            1,
        )
    {
        wl.ti_mgr = Some(p);
        wl.ensure_text_input();
    }
}

unsafe extern "C" fn cb_frame_done(data: *mut c_void, cb: *mut WlProxyRaw, _t: u32) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    let cb_p = WlProxy::from_raw(cb);
    if wl.frame_cb == cb_p {
        wl.frame_cb = None;
    }
    if let Some(p) = cb_p {
        p.destroy_client_only();
    }
    wl.frame_pending = false;
}

unsafe extern "C" fn cb_exp_handle(data: *mut c_void, _exp: *mut WlProxyRaw, h: *const c_char) {
    let wl = unsafe { &mut *data.cast::<WlInner>() };
    if !h.is_null() {
        let s = unsafe { CStr::from_ptr(h) }.to_string_lossy();
        if !s.is_empty() {
            wl.export_handle = s.into_owned();
        }
    }
}


impl Drop for WlWindow {
    fn drop(&mut self) {
        let mut boxed = unsafe { Box::from_raw(self.inner.as_ptr()) };
        boxed.destroy_all();
    }
}

impl WlWindow {
    #[inline(always)]
    fn inner(&self) -> &WlInner {
        unsafe { self.inner.as_ref() }
    }

    #[inline(always)]
    fn inner_mut(&mut self) -> &mut WlInner {
        unsafe { self.inner.as_mut() }
    }

    pub fn create(cfg: &WlConfig, cbs: WlCallbacks) -> Option<Self> {
        let display = WlDisplay::connect_default()?;
        let init_w = clamp_dim(cfg.init_w, 800);
        let init_h = clamp_dim(cfg.init_h, 600);
        let sub_mode = cfg.subsurface_mode;
        let mut enable_dnd = cfg.enable_dnd;
        let want_data_dev = if sub_mode {
            cfg.enable_dnd || cfg.enable_clipboard
        } else {
            if !enable_dnd && cbs.on_drop.is_some() {
                enable_dnd = true;
            }
            true
        };

        let boxed = Box::new(WlInner {
            display: Some(display),
            registry: None,
            compositor: None,
            subcomp: None,
            shm: None,
            wm_base: None,
            seat: None,
            viewporter: None,
            frac_mgr: None,
            deco_mgr: None,
            cursor_shape_mgr: None,
            data_dev_mgr: None,
            primary_mgr: None,
            ti_mgr: None,
            exporter: None,
            surface: None,
            cursor_surf: None,
            ti_surface: None,
            xdg_surf: None,
            toplevel: None,
            deco: None,
            parent_vp: None,
            frac_scale: None,
            exported: None,
            frame_cb: None,
            empty_reg: None,
            img_buf: None,
            keyboard: None,
            pointer: None,
            cursor_shape_dev: None,
            data_dev: None,
            primary_dev: None,
            text_input: None,
            cursor_theme: None,
            xkb_ctx: XkbContext::new(),
            xkb_keymap: None,
            xkb_state: None,
            export_handle: String::new(),
            layers: [SubLayer::new(), SubLayer::new(), SubLayer::new()],
            parent_slots: [ShmSlot::new(), ShmSlot::new()],
            retired_slots: Vec::new(),
            parent_cache: SurfCache::reset(),
            clip: SelState::default(),
            prim: SelState::default(),
            dnd_offer: None,
            popups: Vec::new(),
            popup_next_gen: 1,
            bound_img_gen: 0,
            last_bg_rgb: 0,
            data_dev_mgr_ver: 0,
            mods: 0,
            repeat_keycode: 0,
            ptr_down_mask: 0,
            ptr_enter_serial: 0,
            last_btn_serial: 0,
            last_input_serial: 0,
            dnd_serial: 0,
            ti_commit_serial: 0,
            repeat_next_ms: 0,
            ptr_lx: 0.0,
            ptr_ly: 0.0,
            scroll_accum: 0.0,
            scroll_accum_x: 0.0,
            want_cursor: Cursor::Default,
            active_cursor: Cursor::Default,
            ti_pending_preedit: None,
            ti_pending_commit: None,
            ti_pending_c0: 0,
            ti_pending_c1: 0,
            anim_cur: 0,
            last_bg_lw: 0,
            last_bg_lh: 0,
            parent_active_slot: None,
            parent_last_slot: None,
            cursor_theme_scale: 0,
            repeat_rate: 25,
            repeat_delay: 300,
            ptr_px: 0,
            ptr_py: 0,
            ti_want_x: 0,
            ti_want_y: 0,
            ti_want_w: 0,
            ti_want_h: 0,
            ti_sent_x: 0,
            ti_sent_y: 0,
            ti_sent_w: 0,
            ti_sent_h: 0,
            init_w,
            init_h,
            min_w: cfg.min_w.max(0),
            min_h: cfg.min_h.max(0),
            sent_min_w: 0,
            sent_min_h: 0,
            max_w: 0,
            max_h: 0,
            logical_w: init_w,
            logical_h: init_h,
            saved_floating_w: init_w,
            saved_floating_h: init_h,
            pending_w: init_w,
            pending_h: init_h,
            phys_w: init_w,
            phys_h: init_h,
            scale_120: 120,
            int_scale: 1,
            ui_scale: 1,
            last_rep_pw: 0,
            last_rep_ph: 0,
            last_rep_s120: 0,
            last_rep_ui: 0,
            sub_mode,
            sub_ready: false,
            bg_valid: false,
            last_bg_checks: false,
            want_data_dev,
            enable_dnd,
            repeating: false,
            ptr_inside: false,
            dragging: false,
            destroying: false,
            ti_want_enabled: false,
            ti_sent_enabled: false,
            ti_sent_has_rect: false,
            ti_preedit_active: false,
            ti_has_preedit: false,
            ti_has_commit: false,
            configured: false,
            configure_pending: false,
            frame_pending: false,
            needs_flush: false,
            read_prepared: false,
            uses_csd: true,
            fullscreen: false,
            pending_fs: false,
            maximized: false,
            pending_max: false,
            tiled: false,
            pending_tiled: false,
            cbs,
        });

        let raw = NonNull::new(Box::into_raw(boxed))?;
        let mut win = Self { inner: raw };

        let wl_ptr = win.inner.as_ptr().cast::<c_void>();
        let raw_disp = {
            let wl = win.inner_mut();
            let disp = wl.display.as_ref()?;
            let raw_disp = disp.as_raw();
            let disp_proxy = disp.as_proxy();
            let reg = disp_proxy.marshal_new(
                1,
                unsafe { &wl_ffi::wl_registry_interface },
                &mut [WlArg::new_id()],
            )?;
            unsafe {
                reg.add_listener(&REG_LISTENER, wl_ptr);
            }
            wl.registry = Some(reg);
            raw_disp
        };
        unsafe {
            wl_ffi::display_roundtrip(raw_disp);
        }

        {
            let wl = win.inner_mut();
            let (Some(comp), Some(_shm), Some(wm)) = (wl.compositor, wl.shm, wl.wm_base) else {
                return None;
            };
            let sf = comp.marshal_new(
                0,
                unsafe { &wl_ffi::wl_surface_interface },
                &mut [WlArg::new_id()],
            )?;
            unsafe {
                sf.add_listener(&SURF_LISTENER, wl_ptr);
            }
            wl.surface = Some(sf);

            let xs = wm.marshal_new(
                2,
                unsafe { &wl_ffi::xdg_surface_interface },
                &mut [WlArg::new_id(), WlArg::o(sf.as_ptr())],
            )?;
            unsafe {
                xs.add_listener(&XDG_SURF_LISTENER, wl_ptr);
            }
            wl.xdg_surf = Some(xs);

            let tl = xs.marshal_new(
                1,
                unsafe { &wl_ffi::xdg_toplevel_interface },
                &mut [WlArg::new_id()],
            )?;
            unsafe {
                tl.add_listener(&TL_LISTENER, wl_ptr);
            }
            wl.toplevel = Some(tl);

            let app_id = if cfg.app_id.is_empty() {
                "kbit"
            } else {
                cfg.app_id.as_str()
            };
            let title = if cfg.title.is_empty() {
                app_id
            } else {
                cfg.title.as_str()
            };
            let c_app_id = CString::new(app_id).unwrap_or_else(|_| CString::new("kbit").unwrap());
            let c_title = CString::new(title).unwrap_or_else(|_| c_app_id.clone());
            tl.marshal_void(3, &mut [WlArg::s(c_app_id.as_ptr())]);
            tl.marshal_void(2, &mut [WlArg::s(c_title.as_ptr())]);

            wl.uses_csd = true;
            if let Some(dm) = wl.deco_mgr
                && let Some(deco) = dm.marshal_new(
                    1,
                    unsafe { &wl_ffi::zxdg_toplevel_decoration_v1_interface },
                    &mut [WlArg::new_id(), WlArg::o(tl.as_ptr())],
                )
            {
                wl.uses_csd = false;
                unsafe {
                    deco.add_listener(&DECO_LISTENER, wl_ptr);
                }
                deco.marshal_void(
                    1,
                    &mut [WlArg::u(wl_ffi::ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE)],
                );
                wl.deco = Some(deco);
            }

            if let Some(vp_mgr) = wl.viewporter {
                wl.parent_vp = vp_mgr.marshal_new(
                    1,
                    unsafe { &wl_ffi::wp_viewport_interface },
                    &mut [WlArg::new_id(), WlArg::o(sf.as_ptr())],
                );
                if wl.parent_vp.is_some()
                    && let Some(fm) = wl.frac_mgr
                    && let Some(fs) = fm.marshal_new(
                        1,
                        unsafe { &wl_ffi::wp_fractional_scale_v1_interface },
                        &mut [WlArg::new_id(), WlArg::o(sf.as_ptr())],
                    )
                {
                    unsafe {
                        fs.add_listener(&FRAC_LISTENER, wl_ptr);
                    }
                    wl.frac_scale = Some(fs);
                }
            }

            if wl.sub_mode
                && let (Some(subcomp), Some(vp_mgr)) = (wl.subcomp, wl.viewporter)
            {
                wl.empty_reg = comp.marshal_new(
                    1,
                    unsafe { &wl_ffi::wl_region_interface },
                    &mut [WlArg::new_id()],
                );
                let mut ok = wl.empty_reg.is_some();
                let mut prev_surf: Option<WlProxy> = None;
                for l in &mut wl.layers {
                    if !ok {
                        break;
                    }
                    let Some(ls) = comp.marshal_new(
                        0,
                        unsafe { &wl_ffi::wl_surface_interface },
                        &mut [WlArg::new_id()],
                    ) else {
                        ok = false;
                        break;
                    };
                    if let Some(er) = wl.empty_reg {
                        ls.marshal_void(5, &mut [WlArg::o(er.as_ptr())]);
                    }
                    let Some(sub) = subcomp.marshal_new(
                        1,
                        unsafe { &wl_ffi::wl_subsurface_interface },
                        &mut [
                            WlArg::new_id(),
                            WlArg::o(ls.as_ptr()),
                            WlArg::o(sf.as_ptr()),
                        ],
                    ) else {
                        l.surf = Some(ls);
                        ok = false;
                        break;
                    };
                    sub.marshal_void(4, &mut []);
                    if let Some(ps) = prev_surf {
                        sub.marshal_void(2, &mut [WlArg::o(ps.as_ptr())]);
                    }
                    let Some(lvp) = vp_mgr.marshal_new(
                        1,
                        unsafe { &wl_ffi::wp_viewport_interface },
                        &mut [WlArg::new_id(), WlArg::o(ls.as_ptr())],
                    ) else {
                        l.surf = Some(ls);
                        l.sub = Some(sub);
                        ok = false;
                        break;
                    };
                    l.surf = Some(ls);
                    l.sub = Some(sub);
                    l.vp = Some(lvp);
                    prev_surf = Some(ls);
                }
                wl.sub_ready = ok;
            }

            if cfg.fullscreen {
                tl.marshal_void(11, &mut [WlArg::o(ptr::null_mut())]);
            } else {
                wl.sync_min_size();
            }
            wl.recompute_dims();
            sf.marshal_void(6, &mut []);
        }

        unsafe {
            wl_ffi::display_roundtrip(raw_disp);
        }
        Some(win)
    }

    pub fn fd(&self) -> RawFd {
        self.inner().display.as_ref().map_or(-1, WlDisplay::fd)
    }

    pub fn is_configured(&self) -> bool {
        self.inner().configured
    }

    pub fn can_draw(&self) -> bool {
        let wl = self.inner();
        if !wl.configured || (wl.frame_pending && !wl.configure_pending) {
            return false;
        }
        let pfree = !wl.parent_slots[0].busy || !wl.parent_slots[1].busy;
        if wl.sub_mode {
            return pfree && (!wl.layers[0].slots[0].busy || !wl.layers[0].slots[1].busy);
        }
        if !pfree {
            return wl.configure_pending
                && (wl.parent_slots[0].w != wl.phys_w
                    || wl.parent_slots[0].h != wl.phys_h
                    || wl.parent_slots[1].w != wl.phys_w
                    || wl.parent_slots[1].h != wl.phys_h);
        }
        true
    }

    pub fn needs_flush(&self) -> bool {
        self.inner().needs_flush
    }

    pub fn flush(&mut self) -> bool {
        self.inner_mut().flush()
    }

    pub fn prepare_read(&mut self) -> bool {
        let Some(raw_disp) = self.inner().display.as_ref().map(WlDisplay::as_raw) else {
            return false;
        };
        unsafe {
            while wl_ffi::display_prepare_read(raw_disp) != 0 {
                if wl_ffi::display_dispatch_pending(raw_disp) < 0 {
                    return false;
                }
            }
        }
        self.inner_mut().read_prepared = true;
        if !self.inner_mut().flush() {
            unsafe {
                wl_ffi::display_cancel_read(raw_disp);
            }
            self.inner_mut().read_prepared = false;
            return false;
        }
        true
    }

    pub fn finish_read(&mut self, readable: bool, writable: bool) -> bool {
        let Some(raw_disp) = self.inner().display.as_ref().map(WlDisplay::as_raw) else {
            return false;
        };
        if self.inner().read_prepared {
            self.inner_mut().read_prepared = false;
            unsafe {
                if readable {
                    if wl_ffi::display_read_events(raw_disp) < 0 {
                        return false;
                    }
                } else {
                    wl_ffi::display_cancel_read(raw_disp);
                }
                if wl_ffi::display_dispatch_pending(raw_disp) < 0 {
                    return false;
                }
            }
        }
        if writable && self.inner().needs_flush {
            return self.inner_mut().flush();
        }
        true
    }

    pub fn repeat_next_ms(&self) -> i64 {
        let wl = self.inner();
        if wl.repeating && wl.repeat_rate > 0 {
            wl.repeat_next_ms
        } else {
            -1
        }
    }

    pub fn repeat_timeout_ms(&self) -> i32 {
        let wl = self.inner();
        if !wl.repeating || wl.repeat_rate <= 0 {
            return -1;
        }
        let diff = wl.repeat_next_ms - sys::now_mono_ms();
        if diff <= 0 {
            0
        } else {
            diff.min(i32::MAX as i64) as i32
        }
    }

    pub fn repeat_tick(&mut self) {
        let wl = self.inner_mut();
        if !wl.repeating || wl.repeat_rate <= 0 {
            return;
        }
        let now_ms = sys::now_mono_ms();
        if now_ms < wl.repeat_next_ms {
            return;
        }
        let step = (1000 / wl.repeat_rate).max(1) as i64;
        wl.repeat_next_ms = now_ms.saturating_add(step);
        let kc = wl.repeat_keycode;
        wl.dispatch_keycode(kc);
    }

    pub fn get_size(&self) -> (i32, i32, i32, i32) {
        let wl = self.inner();
        (wl.phys_w, wl.phys_h, wl.scale_120, wl.ui_scale)
    }

    pub fn logical_size(&self) -> (i32, i32) {
        let wl = self.inner();
        (wl.logical_w, wl.logical_h)
    }

    pub fn uses_csd(&self) -> bool {
        self.inner().uses_csd
    }

    pub fn is_fullscreen(&self) -> bool {
        self.inner().fullscreen
    }

    pub fn is_maximized(&self) -> bool {
        self.inner().maximized
    }

    pub fn set_title(&mut self, title: &str) {
        let wl = self.inner_mut();
        if let Some(tl) = wl.toplevel
            && let Ok(cs) = CString::new(title)
        {
            tl.marshal_void(2, &mut [WlArg::s(cs.as_ptr())]);
            wl.flush();
        }
    }

    pub fn set_min_size(&mut self, w: i32, h: i32) {
        let wl = self.inner_mut();
        wl.min_w = w.max(0);
        wl.min_h = h.max(0);
        if wl.configured && wl.sync_min_size() {
            wl.flush();
        }
    }

    pub fn set_max_size(&mut self, w: i32, h: i32) {
        let wl = self.inner_mut();
        wl.max_w = w.max(0);
        wl.max_h = h.max(0);
        if let Some(tl) = wl.toplevel {
            tl.marshal_void(7, &mut [WlArg::i(wl.max_w), WlArg::i(wl.max_h)]);
            wl.flush();
        }
    }

    pub fn set_fullscreen(&mut self, fs: bool) {
        let wl = self.inner_mut();
        if let Some(tl) = wl.toplevel {
            if fs {
                tl.marshal_void(11, &mut [WlArg::o(ptr::null_mut())]);
            } else {
                tl.marshal_void(12, &mut []);
            }
            wl.flush();
        }
    }

    pub fn toggle_fullscreen(&mut self) {
        let fs = !self.inner().fullscreen;
        self.set_fullscreen(fs);
    }

    pub fn toggle_maximize(&mut self) {
        let wl = self.inner_mut();
        if let Some(tl) = wl.toplevel {
            if wl.maximized {
                tl.marshal_void(10, &mut []);
            } else {
                tl.marshal_void(9, &mut []);
            }
            wl.flush();
        }
    }

    pub fn minimize(&mut self) {
        let wl = self.inner_mut();
        if let Some(tl) = wl.toplevel {
            tl.marshal_void(13, &mut []);
            wl.flush();
        }
    }

    pub fn start_move(&mut self) {
        let wl = self.inner_mut();
        if let (Some(tl), Some(seat)) = (wl.toplevel, wl.seat)
            && wl.last_btn_serial != 0
        {
            tl.marshal_void(
                5,
                &mut [WlArg::o(seat.as_ptr()), WlArg::u(wl.last_btn_serial)],
            );
            wl.flush();
        }
    }

    pub fn start_resize(&mut self, edge: ResizeEdge) {
        let wl = self.inner_mut();
        if let (Some(tl), Some(seat)) = (wl.toplevel, wl.seat)
            && wl.last_btn_serial != 0
            && edge != ResizeEdge::None
        {
            tl.marshal_void(
                6,
                &mut [
                    WlArg::o(seat.as_ptr()),
                    WlArg::u(wl.last_btn_serial),
                    WlArg::u(edge as u32),
                ],
            );
            wl.flush();
        }
    }

    pub fn set_cursor(&mut self, cursor: Cursor) {
        let wl = self.inner_mut();
        wl.want_cursor = cursor;
        if !(wl.dragging && wl.cbs.on_pointer_drag.is_some()) {
            wl.apply_cursor(cursor, false);
        }
    }

    pub fn clipboard_read(&mut self, out: &mut String) -> bool {
        self.inner_mut().sel_read_common(false, out)
    }

    pub fn clipboard_write(&mut self, utf8: &str) -> bool {
        self.inner_mut().sel_write_common(false, utf8)
    }

    pub fn primary_read(&mut self, out: &mut String) -> bool {
        self.inner_mut().sel_read_common(true, out)
    }

    pub fn primary_write(&mut self, utf8: &str) -> bool {
        self.inner_mut().sel_write_common(true, utf8)
    }

    pub fn export_toplevel(&mut self) -> Option<String> {
        let ptr = self.inner.as_ptr();
        let (raw_disp, q) = {
            let wl = self.inner_mut();
            let (Some(exporter), Some(surface)) = (wl.exporter, wl.surface) else {
                return None;
            };
            wl.unexport_toplevel();
            let disp = wl.display.as_ref()?;
            let raw_disp = disp.as_raw();
            let q = disp.create_queue()?;
            let wrap = WlProxyWrapper::create(exporter)?;
            wrap.as_proxy().set_queue(Some(&q));
            let exp = wrap.as_proxy().marshal_new(
                1,
                unsafe { &wl_ffi::zxdg_exported_v2_interface },
                &mut [WlArg::new_id(), WlArg::o(surface.as_ptr())],
            )?;
            drop(wrap);
            unsafe {
                exp.add_listener(&EXP_LISTENER, ptr.cast::<c_void>());
            }
            wl.exported = Some(exp);
            (raw_disp, q)
        };
        unsafe {
            wl_ffi::display_roundtrip_queue(raw_disp, &q);
        }
        let wl = self.inner_mut();
        if let Some(exp) = wl.exported {
            exp.set_queue(None);
        }
        drop(q);
        if wl.export_handle.is_empty() {
            wl.unexport_toplevel();
            return None;
        }
        Some(format!("wayland:{}", wl.export_handle))
    }

    pub fn unexport_toplevel(&mut self) {
        self.inner_mut().unexport_toplevel();
    }

    pub fn text_input_enable(&mut self, enable: bool, x: i32, y: i32, w: i32, h: i32) {
        let wl = self.inner_mut();
        wl.ti_want_enabled = enable;
        wl.ti_want_x = x;
        wl.ti_want_y = y;
        wl.ti_want_w = w;
        wl.ti_want_h = h;
        wl.ti_send_state(enable, x, y, w, h);
    }

    pub fn popup_create(
        &mut self,
        anchor_x: i32,
        anchor_y: i32,
        anchor_w: i32,
        anchor_h: i32,
        w: i32,
        h: i32,
    ) -> Option<WlPopupId> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let wl_ptr = self.inner.as_ptr();
        let wl = self.inner_mut();
        let (Some(comp), Some(wm), Some(_shm), Some(parent_xs)) =
            (wl.compositor, wl.wm_base, wl.shm, wl.xdg_surf)
        else {
            return None;
        };

        let lw = clamp_dim(w, 1);
        let lh = clamp_dim(h, 1);
        let mut p = Box::new(PopupInner {
            wl: wl_ptr,
            surface: None,
            xdg_surf: None,
            popup: None,
            vp: None,
            slots: [ShmSlot::new(), ShmSlot::new()],
            scache: SurfCache::reset(),
            active_slot: None,
            logical_w: lw,
            logical_h: lh,
            phys_w: lw,
            phys_h: lh,
            pending_w: 0,
            pending_h: 0,
            configured: false,
            dismissed: false,
            attached: false,
            pending_present: false,
            pending_resize: false,
        });
        let p_ud = (&mut *p as *mut PopupInner).cast::<c_void>();

        let init_ok = (|| -> Option<()> {
            let sf = comp.marshal_new(
                0,
                unsafe { &wl_ffi::wl_surface_interface },
                &mut [WlArg::new_id()],
            )?;
            p.surface = Some(sf);
            let xs = wm.marshal_new(
                2,
                unsafe { &wl_ffi::xdg_surface_interface },
                &mut [WlArg::new_id(), WlArg::o(sf.as_ptr())],
            )?;
            unsafe {
                xs.add_listener(&POPUP_XDG_SURF_LISTENER, p_ud);
            }
            p.xdg_surf = Some(xs);

            let pos = wm.marshal_new(
                1,
                unsafe { &wl_ffi::xdg_positioner_interface },
                &mut [WlArg::new_id()],
            )?;
            pos.marshal_void(1, &mut [WlArg::i(lw), WlArg::i(lh)]);
            pos.marshal_void(
                2,
                &mut [
                    WlArg::i(anchor_x),
                    WlArg::i(anchor_y),
                    WlArg::i(anchor_w.max(0)),
                    WlArg::i(anchor_h.max(0)),
                ],
            );
            pos.marshal_void(3, &mut [WlArg::u(wl_ffi::XDG_POSITIONER_ANCHOR_BOTTOM_LEFT)]);
            pos.marshal_void(4, &mut [WlArg::u(wl_ffi::XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT)]);
            pos.marshal_void(
                5,
                &mut [WlArg::u(
                    wl_ffi::XDG_POSITIONER_CONSTRAINT_FLIP_X
                        | wl_ffi::XDG_POSITIONER_CONSTRAINT_FLIP_Y
                        | wl_ffi::XDG_POSITIONER_CONSTRAINT_SLIDE_X
                        | wl_ffi::XDG_POSITIONER_CONSTRAINT_SLIDE_Y,
                )],
            );
            let pop = xs.marshal_new(
                2,
                unsafe { &wl_ffi::xdg_popup_interface },
                &mut [
                    WlArg::new_id(),
                    WlArg::o(parent_xs.as_ptr()),
                    WlArg::o(pos.as_ptr()),
                ],
            );
            pos.marshal_destroy(0);
            let pop = pop?;
            unsafe {
                pop.add_listener(&POPUP_LISTENER, p_ud);
            }
            p.popup = Some(pop);

            if let Some(vp_mgr) = wl.viewporter {
                p.vp = vp_mgr.marshal_new(
                    1,
                    unsafe { &wl_ffi::wp_viewport_interface },
                    &mut [WlArg::new_id(), WlArg::o(sf.as_ptr())],
                );
            }
            p.recompute_dims_with(wl);
            xs.marshal_void(
                3,
                &mut [
                    WlArg::i(0),
                    WlArg::i(0),
                    WlArg::i(p.logical_w),
                    WlArg::i(p.logical_h),
                ],
            );
            sf.marshal_void(6, &mut []);
            Some(())
        })();

        if init_ok.is_none() {
            p.destroy_proxies();
            return None;
        }

        let gen_id = wl.popup_next_gen;
        wl.popup_next_gen = wl.popup_next_gen.wrapping_add(1).max(1);
        let slot_idx = if let Some(idx) = wl.popups.iter().position(|s| s.inner.is_none()) {
            wl.popups[idx] = PopupSlot {
                gen_id,
                inner: Some(p),
            };
            idx
        } else {
            let idx = wl.popups.len();
            wl.popups.push(PopupSlot {
                gen_id,
                inner: Some(p),
            });
            idx
        };
        wl.flush();
        Some(WlPopupId {
            slot: slot_idx,
            gen_id,
        })
    }

    pub fn popup_pixels(&mut self, id: WlPopupId) -> Option<(&mut [u32], WlFrameMeta)> {
        let wl = self.inner_mut();
        let shm = wl.shm?;
        let ui_scale = wl.ui_scale.max(1);
        let int_scale = wl.int_scale;
        let scale_120 = wl.scale_120;
        let has_frac = wl.frac_scale.is_some();
        let slot_entry = wl.popups.get_mut(id.slot)?;
        if slot_entry.gen_id != id.gen_id {
            return None;
        }
        let p = slot_entry.inner.as_deref_mut()?;
        if p.dismissed {
            return None;
        }
        p.logical_w = clamp_dim(p.logical_w, 1);
        p.logical_h = clamp_dim(p.logical_h, 1);
        let (pw, ph) = if p.vp.is_some() && has_frac && scale_120 > 0 {
            (
                clamp_dim((((p.logical_w as i64) * (scale_120 as i64) + 60) / 120) as i32, 1),
                clamp_dim((((p.logical_h as i64) * (scale_120 as i64) + 60) / 120) as i32, 1),
            )
        } else {
            let sc = int_scale.max(1);
            (
                clamp_dim(p.logical_w.saturating_mul(sc), 1),
                clamp_dim(p.logical_h.saturating_mul(sc), 1),
            )
        };
        p.phys_w = pw;
        p.phys_h = ph;
        shm_reclaim_mismatched(&mut p.slots, p.phys_w, p.phys_h);
        let idx = shm_pick(
            shm,
            &mut p.slots,
            None,
            p.phys_w,
            p.phys_h,
            wl_ffi::WL_SHM_FORMAT_XRGB8888,
            false,
            None,
        )?;
        p.pending_resize = false;
        p.active_slot = Some(idx);
        let slot = &mut p.slots[idx];
        let meta = WlFrameMeta {
            phys_w: slot.w,
            phys_h: slot.h,
            stride_px: slot.w,
            ui_scale,
        };
        let px = slot.map.as_mut()?.as_mut_slice();
        Some((px, meta))
    }

    pub fn popup_present(&mut self, id: WlPopupId) -> bool {
        let wl = self.inner_mut();
        let Some(slot_entry) = wl.popups.get_mut(id.slot) else {
            return false;
        };
        if slot_entry.gen_id != id.gen_id {
            return false;
        }
        let Some(mut p) = slot_entry.inner.take() else {
            return false;
        };
        let ok = if p.surface.is_none() || p.xdg_surf.is_none() || p.popup.is_none() || p.dismissed
        {
            false
        } else if let Some(idx) = p.active_slot
            && idx < WL_SHM_SLOTS
            && p.slots[idx].buf.is_some()
        {
            if !p.configured {
                p.pending_present = true;
                wl.flush()
            } else {
                p.commit_shm_with(wl)
            }
        } else {
            false
        };
        wl.popups[id.slot].inner = Some(p);
        ok
    }

    pub fn popup_resize(&mut self, id: WlPopupId, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        let wl = self.inner_mut();
        let Some(shm) = wl.shm else {
            return false;
        };
        let Some(slot_entry) = wl.popups.get_mut(id.slot) else {
            return false;
        };
        if slot_entry.gen_id != id.gen_id {
            return false;
        }
        let Some(mut p) = slot_entry.inner.take() else {
            return false;
        };
        let ok = if p.dismissed {
            false
        } else if let Some(xs) = p.xdg_surf {
            p.logical_w = clamp_dim(w, 1);
            p.logical_h = clamp_dim(h, 1);
            p.recompute_dims_with(wl);
            xs.marshal_void(
                3,
                &mut [
                    WlArg::i(0),
                    WlArg::i(0),
                    WlArg::i(p.logical_w),
                    WlArg::i(p.logical_h),
                ],
            );
            shm_reclaim_mismatched(&mut p.slots, p.phys_w, p.phys_h);
            if let Some(idx) = shm_pick(
                shm,
                &mut p.slots,
                None,
                p.phys_w,
                p.phys_h,
                wl_ffi::WL_SHM_FORMAT_XRGB8888,
                false,
                None,
            ) {
                p.active_slot = Some(idx);
                p.pending_resize = false;
            } else {
                p.pending_resize = true;
            }
            true
        } else {
            false
        };
        wl.popups[id.slot].inner = Some(p);
        ok
    }

    pub fn popup_destroy(&mut self, id: WlPopupId) -> bool {
        let wl = self.inner_mut();
        let Some(slot_entry) = wl.popups.get_mut(id.slot) else {
            return false;
        };
        if slot_entry.gen_id != id.gen_id {
            return false;
        }
        let Some(mut p) = slot_entry.inner.take() else {
            return false;
        };
        p.destroy_proxies();
        if !wl.destroying {
            wl.flush();
        }
        true
    }

    pub fn begin_frame(&mut self) -> Option<(&mut [u32], WlFrameMeta)> {
        let wl = self.inner_mut();
        let (idx, meta) = wl.parent_begin_shm_slot(true)?;
        let px = wl.parent_slots[idx].map.as_mut()?.as_mut_slice();
        Some((px, meta))
    }

    pub fn end_frame(&mut self) -> bool {
        self.inner_mut().parent_end_shm(false)
    }

    pub(crate) fn begin_frame_take(&mut self) -> Option<(usize, ShmMap, WlFrameMeta)> {
        let wl = self.inner_mut();
        let (idx, meta) = wl.parent_begin_shm_slot(true)?;
        let map = wl.parent_slots[idx].map.take()?;
        Some((idx, map, meta))
    }

    pub(crate) fn end_frame_restore(&mut self, slot_idx: usize, map: ShmMap) -> bool {
        let wl = self.inner_mut();
        if slot_idx < WL_SHM_SLOTS {
            wl.parent_slots[slot_idx].map = Some(map);
        }
        wl.parent_end_shm(false)
    }

    pub fn has_subsurface(&self) -> bool {
        self.inner().sub_ready
    }

    pub fn sub_begin_cpu(&mut self) -> Option<(&mut [u32], i32, i32, i32)> {
        let wl = self.inner_mut();
        let (idx, meta) = wl.parent_begin_shm_slot(false)?;
        let px = wl.parent_slots[idx].map.as_mut()?.as_mut_slice();
        Some((px, meta.phys_w, meta.phys_h, meta.stride_px))
    }

    pub fn sub_end_cpu(&mut self) -> bool {
        self.inner_mut().parent_end_shm(true)
    }

    pub fn sub_set_bg(&mut self, checks: bool, bg_rgb: u32) -> bool {
        let wl = self.inner_mut();
        if !wl.configured || !wl.sub_ready || wl.logical_w <= 0 || wl.logical_h <= 0 {
            return false;
        }
        if wl.bg_valid
            && wl.last_bg_checks == checks
            && wl.last_bg_lw == wl.logical_w
            && wl.last_bg_lh == wl.logical_h
            && (checks || wl.last_bg_rgb == bg_rgb)
        {
            return true;
        }
        if !wl.bg_valid || wl.last_bg_checks {
            shm_free_pair(&mut wl.parent_slots, false);
        }
        let (Some(shm), Some(sf)) = (wl.shm, wl.surface) else {
            return false;
        };
        let (bw, bh) = if checks {
            (wl.logical_w, wl.logical_h)
        } else {
            (1, 1)
        };
        let Some(idx) = shm_pick(
            shm,
            &mut wl.parent_slots,
            None,
            bw,
            bh,
            wl_ffi::WL_SHM_FORMAT_XRGB8888,
            false,
            None,
        ) else {
            return false;
        };
        let slot = &mut wl.parent_slots[idx];
        let Some(ref mut map) = slot.map else {
            return false;
        };
        let px = map.as_mut_slice();
        if !checks {
            px[0] = 0xFF00_0000 | (bg_rgb & 0x00FF_FFFF);
        } else {
            let w = bw as usize;
            let h = bh as usize;
            for y in 0..h {
                let row = &mut px[y * w..(y + 1) * w];
                for (x, p) in row.iter_mut().enumerate() {
                    *p = if (((x >> 4) ^ (y >> 4)) & 1) != 0 {
                        0xFFC0_C0C0
                    } else {
                        0xFF80_8080
                    };
                }
            }
        }
        wl.parent_last_slot = None;
        let compositor = wl.compositor;
        let int_scale = wl.int_scale;
        let parent_vp = wl.parent_vp;
        let lw = wl.logical_w;
        let lh = wl.logical_h;
        let dirty = Some((0, 0, wl.parent_slots[idx].w, wl.parent_slots[idx].h));
        WlInner::attach_shm_surface(
            compositor,
            int_scale,
            sf,
            parent_vp,
            &mut wl.parent_slots[idx],
            lw,
            lh,
            &mut wl.parent_cache,
            dirty,
        );
        wl.bg_valid = true;
        wl.last_bg_checks = checks;
        wl.last_bg_rgb = bg_rgb;
        wl.last_bg_lw = lw;
        wl.last_bg_lh = lh;
        true
    }

    pub fn sub_overlay_attached(&self, idx: usize) -> bool {
        let wl = self.inner();
        wl.sub_ready && idx < WL_SUB_LAYERS - 1 && wl.layers[idx + 1].attached
    }

    pub fn sub_begin_overlay(
        &mut self,
        idx: usize,
        pw: i32,
        ph: i32,
    ) -> Option<(&mut [u32], i32)> {
        let wl = self.inner_mut();
        if !wl.sub_ready || idx >= WL_SUB_LAYERS - 1 || pw <= 0 || ph <= 0 {
            return None;
        }
        let shm = wl.shm?;
        let l = &mut wl.layers[idx + 1];
        l.surf?;
        shm_reclaim_mismatched(&mut l.slots, pw, ph);
        let sidx = shm_pick(
            shm,
            &mut l.slots,
            None,
            pw,
            ph,
            wl_ffi::WL_SHM_FORMAT_ARGB8888,
            false,
            None,
        )?;
        l.active_slot = Some(sidx);
        let slot = &mut l.slots[sidx];
        let stride = slot.w;
        let px = slot.map.as_mut()?.as_mut_slice();
        px.fill(0);
        Some((px, stride))
    }

    pub fn sub_commit_overlay(
        &mut self,
        idx: usize,
        log_x: i32,
        log_y: i32,
        log_w: i32,
        log_h: i32,
    ) -> bool {
        let wl = self.inner_mut();
        if !wl.sub_ready || idx >= WL_SUB_LAYERS - 1 || log_w <= 0 || log_h <= 0 {
            return false;
        }
        let l = &mut wl.layers[idx + 1];
        let Some(sidx) = l.active_slot.take() else {
            return false;
        };
        if sidx >= WL_SHM_SLOTS {
            return false;
        }
        let (Some(surf), Some(sub), Some(vp)) = (l.surf, l.sub, l.vp) else {
            return false;
        };
        let s = &mut l.slots[sidx];
        let Some(buf) = s.buf else {
            return false;
        };
        s.busy = true;
        l.attached = true;
        surf.marshal_void(1, &mut [WlArg::o(buf.as_ptr()), WlArg::i(0), WlArg::i(0)]);
        if !l.state_valid || l.dst_w != log_w || l.dst_h != log_h {
            vp.marshal_void(2, &mut [WlArg::i(log_w), WlArg::i(log_h)]);
            l.dst_w = log_w;
            l.dst_h = log_h;
        }
        if !l.state_valid || l.pos_x != log_x || l.pos_y != log_y {
            sub.marshal_void(1, &mut [WlArg::i(log_x), WlArg::i(log_y)]);
            l.pos_x = log_x;
            l.pos_y = log_y;
        }
        l.state_valid = true;
        surf.marshal_void(
            9,
            &mut [WlArg::i(0), WlArg::i(0), WlArg::i(s.w), WlArg::i(s.h)],
        );
        surf.marshal_void(6, &mut []);
        true
    }

    pub fn sub_hide_overlay(&mut self, idx: usize) {
        let wl = self.inner_mut();
        if wl.sub_ready && idx < WL_SUB_LAYERS - 1 {
            WlInner::sub_detach(&mut wl.layers[idx + 1], true);
        }
    }

    pub fn sub_present(&mut self, c: &WlContent<'_>) -> bool {
        let wl = self.inner_mut();
        if !wl.configured || !wl.sub_ready {
            return false;
        }
        let Some(parent_sf) = wl.surface else {
            return false;
        };
        wl.configure_pending = false;

        if !c.visible || c.gen_id == 0 {
            let rel = c.gen_id == 0;
            WlInner::sub_detach(&mut wl.layers[0], rel);
            if rel {
                if let Some(b) = wl.img_buf.take() {
                    b.marshal_destroy(0);
                }
                wl.bound_img_gen = 0;
            }
            wl.arm_frame(parent_sf);
            parent_sf.marshal_void(6, &mut []);
            return wl.flush();
        }

        if c.buf_w <= 0
            || c.buf_h <= 0
            || c.buf_w > WL_FIXED_MAX_INT
            || c.buf_h > WL_FIXED_MAX_INT
            || c.dst_w <= 0
            || c.dst_h <= 0
            || !c.src_x.is_finite()
            || !c.src_y.is_finite()
            || !c.src_w.is_finite()
            || !c.src_h.is_finite()
        {
            return false;
        }

        let Some(shm) = wl.shm else {
            return false;
        };
        let fmt = if c.fmt == PixFmt::Argb8888 {
            wl_ffi::WL_SHM_FORMAT_ARGB8888
        } else {
            wl_ffi::WL_SHM_FORMAT_XRGB8888
        };
        let mut old_b: Option<WlProxy> = None;

        let (Some(il_surf), Some(il_sub), Some(il_vp)) =
            (wl.layers[0].surf, wl.layers[0].sub, wl.layers[0].vp)
        else {
            return false;
        };

        if c.gen_id != wl.bound_img_gen {
            let nb: WlProxy;
            if c.shm_fd >= 0 && c.bytes > 0 {
                shm_free_pair(&mut wl.layers[0].slots, false);
                let Some(wrapped) = shm_wrap_fd(shm, c.shm_fd, c.bytes, c.buf_w, c.buf_h, fmt)
                else {
                    return false;
                };
                old_b = wl.img_buf.replace(wrapped);
                nb = wrapped;
            } else if let Some(pixels) = c.pixels {
                let need = (c.buf_w as usize).saturating_mul(c.buf_h as usize);
                if pixels.len() < need {
                    return false;
                }
                let Some(sidx) = shm_pick(
                    shm,
                    &mut wl.layers[0].slots,
                    None,
                    c.buf_w,
                    c.buf_h,
                    fmt,
                    false,
                    None,
                ) else {
                    return false;
                };
                old_b = wl.img_buf.take();
                wl.anim_cur = sidx;
                let s = &mut wl.layers[0].slots[sidx];
                let Some(ref mut map) = s.map else {
                    return false;
                };
                map.as_mut_slice()[..need].copy_from_slice(&pixels[..need]);
                s.busy = true;
                let Some(b) = s.buf else {
                    return false;
                };
                nb = b;
            } else {
                return false;
            }
            wl.bound_img_gen = c.gen_id;
            wl.layers[0].attached = true;
            il_surf.marshal_void(1, &mut [WlArg::o(nb.as_ptr()), WlArg::i(0), WlArg::i(0)]);
            il_surf.marshal_void(
                9,
                &mut [WlArg::i(0), WlArg::i(0), WlArg::i(c.buf_w), WlArg::i(c.buf_h)],
            );
        } else if !wl.layers[0].attached {
            let ab = wl
                .img_buf
                .or_else(|| wl.layers[0].slots[wl.anim_cur].buf);
            let Some(ab) = ab else {
                return false;
            };
            if wl.img_buf.is_none() {
                wl.layers[0].slots[wl.anim_cur].busy = true;
                il_surf.marshal_void(
                    9,
                    &mut [WlArg::i(0), WlArg::i(0), WlArg::i(c.buf_w), WlArg::i(c.buf_h)],
                );
            }
            wl.layers[0].attached = true;
            il_surf.marshal_void(1, &mut [WlArg::o(ab.as_ptr()), WlArg::i(0), WlArg::i(0)]);
        }

        let tr = if (0..=7).contains(&c.wl_transform) {
            c.wl_transform
        } else {
            0
        };
        let mx = wl_fixed_from_int(if (tr & 1) != 0 { c.buf_h } else { c.buf_w });
        let my = wl_fixed_from_int(if (tr & 1) != 0 { c.buf_w } else { c.buf_h });
        let fx0 = clamp_fx(c.src_x, 0, mx - 1);
        let fy0 = clamp_fx(c.src_y, 0, my - 1);
        let fx1 = clamp_fx(c.src_x + c.src_w, fx0 + 1, mx);
        let fy1 = clamp_fx(c.src_y + c.src_h, fy0 + 1, my);
        let sw = fx1 - fx0;
        let sh = fy1 - fy0;

        let il = &mut wl.layers[0];
        if !il.state_valid || il.transform != tr {
            il_surf.marshal_void(7, &mut [WlArg::i(tr)]);
            il.transform = tr;
        }
        if !il.state_valid || il.sx != fx0 || il.sy != fy0 || il.sw != sw || il.sh != sh {
            il_vp.marshal_void(
                1,
                &mut [WlArg::f(fx0), WlArg::f(fy0), WlArg::f(sw), WlArg::f(sh)],
            );
            il.sx = fx0;
            il.sy = fy0;
            il.sw = sw;
            il.sh = sh;
        }
        if !il.state_valid || il.dst_w != c.dst_w || il.dst_h != c.dst_h {
            il_vp.marshal_void(2, &mut [WlArg::i(c.dst_w), WlArg::i(c.dst_h)]);
            il.dst_w = c.dst_w;
            il.dst_h = c.dst_h;
        }
        if !il.state_valid || il.pos_x != c.dst_x || il.pos_y != c.dst_y {
            il_sub.marshal_void(1, &mut [WlArg::i(c.dst_x), WlArg::i(c.dst_y)]);
            il.pos_x = c.dst_x;
            il.pos_y = c.dst_y;
        }
        il.state_valid = true;

        let (op_w, op_h) = if c.fmt == PixFmt::Xrgb8888 {
            (c.dst_w, c.dst_h)
        } else {
            (0, 0)
        };
        let compositor = wl.compositor;
        WlInner::set_opaque_cached(
            compositor,
            il_surf,
            op_w,
            op_h,
            &mut wl.layers[0].op_w,
            &mut wl.layers[0].op_h,
        );
        il_surf.marshal_void(
            2,
            &mut [WlArg::i(0), WlArg::i(0), WlArg::i(c.dst_w), WlArg::i(c.dst_h)],
        );
        wl.arm_frame(il_surf);
        il_surf.marshal_void(6, &mut []);
        parent_sf.marshal_void(6, &mut []);
        if let Some(b) = old_b {
            b.marshal_destroy(0);
        }
        wl.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_and_utf8_trunc_helpers() {
        assert_eq!(clamp_dim(0, 800), 800);
        assert_eq!(clamp_dim(-5, 600), 600);
        assert_eq!(clamp_dim(99999, 600), WL_MAX_DIM);

        let hi = wl_fixed_from_int(100);
        assert_eq!(clamp_fx(f64::NAN, 0, hi), 0);
        assert_eq!(clamp_fx(f64::INFINITY, 0, hi), hi);
        assert_eq!(clamp_fx(f64::NEG_INFINITY, 0, hi), 0);
        assert_eq!(clamp_fx(50.5, 0, hi), wl_fixed_from_double(50.5));

        let s = "café".as_bytes();
        assert_eq!(utf8_trunc_len(s, 4, s.len()), 3);
        assert_eq!(utf8_trunc_len(s, 5, s.len()), 5);
    }

    #[test]
    fn effective_min_size_releases_when_tiled() {
        assert_eq!(effective_min_size(820, 520, false, false, false), (820, 520));
        assert_eq!(effective_min_size(820, 520, true, false, false), (0, 0));
        assert_eq!(effective_min_size(820, 520, false, true, false), (0, 0));
        assert_eq!(effective_min_size(820, 520, false, false, true), (0, 0));
        assert_eq!(effective_min_size(-10, -5, false, false, false), (0, 0));
    }

    #[test]
    fn dirty_bbox_and_shm_map_raii() {
        let a = vec![0xFF00_0000u32; 16 * 16];
        let mut b = a.clone();
        assert_eq!(compute_dirty_bbox(&b, 16, 16, 1, Some((&a, 16, 16, 1))), None);
        b[3 * 16 + 4] = 0xFFFF_FFFF;
        b[7 * 16 + 10] = 0xFFFF_FFFF;
        assert_eq!(
            compute_dirty_bbox(&b, 16, 16, 1, Some((&a, 16, 16, 1))),
            Some((4, 3, 7, 5))
        );

        let fd = sys::memfd_create_sized(c"kbit-test-shm", 16 * 4).expect("memfd");
        let mut map = ShmMap::map_rw(fd.raw(), 16).expect("mmap");
        assert_eq!(map.byte_len(), 64);
        map.as_mut_slice().fill(0x1234_5678);
        assert_eq!(map.as_slice()[15], 0x1234_5678);
    }

    #[test]
    fn dirty_bbox_matches_naive_reference() {
        fn naive(cur: &[u32], prev: &[u32], w: usize, h: usize) -> Option<(i32, i32, i32, i32)> {
            let mut x0 = w;
            let mut y0 = h;
            let mut x1 = 0usize;
            let mut y1 = 0usize;
            let mut any = false;
            for y in 0..h {
                for x in 0..w {
                    if cur[y * w + x] != prev[y * w + x] {
                        x0 = x0.min(x);
                        y0 = y0.min(y);
                        x1 = x1.max(x);
                        y1 = y1.max(y);
                        any = true;
                    }
                }
            }
            if !any {
                None
            } else {
                Some((x0 as i32, y0 as i32, (x1 - x0 + 1) as i32, (y1 - y0 + 1) as i32))
            }
        }

        let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            rng
        };
        for w in [1usize, 2, 7, 8, 9, 15, 16, 17, 31, 32, 33, 64] {
            for h in [1usize, 2, 5, 12] {
                let base = vec![0xFF10_2030u32; w * h];
                assert_eq!(
                    compute_dirty_bbox(&base, w as i32, h as i32, 1, Some((&base, w as i32, h as i32, 1))),
                    None
                );
                for _ in 0..24 {
                    let mut cur = base.clone();
                    let diffs = (next() % 6) as usize;
                    for _ in 0..diffs {
                        let x = (next() as usize) % w;
                        let y = (next() as usize) % h;
                        cur[y * w + x] ^= 0x00FF_00FF;
                    }
                    let got = compute_dirty_bbox(&cur, w as i32, h as i32, 1, Some((&base, w as i32, h as i32, 1)));
                    let exp = naive(&cur, &base, w, h);
                    assert_eq!(got, exp, "mismatch for {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn busy_slot_retirement_preserves_stable_address_and_sweeps() {
        let mut slot = ShmSlot::new();
        slot.busy = true;
        slot.w = 100;
        slot.h = 80;
        let fd = sys::memfd_create_sized(c"kbit-retire-test", 16 * 4).expect("memfd");
        slot.map = ShmMap::map_rw(fd.raw(), 16);
        let stable_ptr = &*slot as *const ShmSlot;

        let mut retired = Vec::new();
        assert!(retire_busy_slot(&mut slot, &mut retired));
        assert!(!slot.busy);
        assert!(slot.map.is_none());
        assert_eq!(retired.len(), 1);
        assert_eq!(&*retired[0] as *const ShmSlot, stable_ptr);
        assert!(retired[0].busy);
        assert!(retired[0].destroy_on_release);
        assert!(retired[0].map.is_some());

        retired[0].busy = false;
        retired[0].destroy();
        sweep_retired_slots(&mut retired);
        assert!(retired.is_empty());
    }

    #[test]
    fn fallback_cursor_scale_requires_exact_divisibility() {
        assert_eq!(fallback_cursor_scale(1, 24, 24), 1);
        assert_eq!(fallback_cursor_scale(2, 48, 48), 2);
        assert_eq!(fallback_cursor_scale(3, 64, 64), 1);
        assert_eq!(fallback_cursor_scale(2, 25, 24), 1);
        assert_eq!(fallback_cursor_scale(3, 72, 72), 3);
    }

    #[test]
    fn ptr_phys_coord_rounds_negatives_symmetrically() {
        assert_eq!(ptr_phys_coord(-0.6, 200, 100), -1);
        assert_eq!(ptr_phys_coord(-1.4, 200, 100), -3);
        assert_eq!(ptr_phys_coord(0.6, 200, 100), 1);
        assert_eq!(ptr_phys_coord(-10.5, 100, 100), -11);
    }

    #[test]
    fn resolve_configure_size_restores_floating_dims_on_zero_configure() {
        let mut sw = 800;
        let mut sh = 600;
        let (w, h) = resolve_configure_size(1024, 720, 800, 600, 800, 600, &mut sw, &mut sh, false, false, true);
        assert_eq!((w, h), (1024, 720));
        assert_eq!((sw, sh), (1024, 720));

        let (w, h) = resolve_configure_size(1920, 1080, 1024, 720, 800, 600, &mut sw, &mut sh, false, true, true);
        assert_eq!((w, h), (1920, 1080));
        assert_eq!((sw, sh), (1024, 720));

        let (w, h) = resolve_configure_size(0, 0, 1920, 1080, 800, 600, &mut sw, &mut sh, true, false, true);
        assert_eq!((w, h), (1024, 720));
        assert_eq!((sw, sh), (1024, 720));

        let mut sw2 = 800;
        let mut sh2 = 600;
        let (w, h) = resolve_configure_size(1920, 1080, 800, 600, 800, 600, &mut sw2, &mut sh2, false, true, false);
        assert_eq!((w, h), (1920, 1080));
        let (w, h) = resolve_configure_size(0, 0, 1920, 1080, 800, 600, &mut sw2, &mut sh2, true, false, true);
        assert_eq!((w, h), (800, 600));
    }

    #[test]
    fn csd_resize_edge_and_cursor_cover_all_zones() {
        assert_eq!(csd_resize_edge(2, 2, 800, 600, 6), ResizeEdge::TopLeft);
        assert_eq!(csd_resize_edge(798, 2, 800, 600, 6), ResizeEdge::TopRight);
        assert_eq!(csd_resize_edge(2, 598, 800, 600, 6), ResizeEdge::BottomLeft);
        assert_eq!(csd_resize_edge(798, 598, 800, 600, 6), ResizeEdge::BottomRight);
        assert_eq!(csd_resize_edge(400, 2, 800, 600, 6), ResizeEdge::Top);
        assert_eq!(csd_resize_edge(400, 598, 800, 600, 6), ResizeEdge::Bottom);
        assert_eq!(csd_resize_edge(2, 300, 800, 600, 6), ResizeEdge::Left);
        assert_eq!(csd_resize_edge(798, 300, 800, 600, 6), ResizeEdge::Right);
        assert_eq!(csd_resize_edge(400, 300, 800, 600, 6), ResizeEdge::None);
        assert_eq!(csd_resize_edge(-1, 10, 800, 600, 6), ResizeEdge::None);

        assert_eq!(csd_resize_cursor(ResizeEdge::Left), Cursor::EwResize);
        assert_eq!(csd_resize_cursor(ResizeEdge::Top), Cursor::NsResize);
        assert_eq!(csd_resize_cursor(ResizeEdge::TopLeft), Cursor::NwseResize);
        assert_eq!(csd_resize_cursor(ResizeEdge::TopRight), Cursor::NeswResize);
        assert_eq!(csd_resize_cursor(ResizeEdge::None), Cursor::Default);
    }
}
