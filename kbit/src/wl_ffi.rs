use std::ffi::{CStr, c_char, c_int, c_void};
use std::os::fd::RawFd;
use std::ptr::{self, NonNull};

pub type WlFixed = i32;

pub const WL_MARSHAL_FLAG_DESTROY: u32 = 1;
pub const WL_SHM_FORMAT_ARGB8888: u32 = 0;
pub const WL_SHM_FORMAT_XRGB8888: u32 = 1;
pub const WL_SEAT_CAPABILITY_POINTER: u32 = 1;
pub const WL_SEAT_CAPABILITY_KEYBOARD: u32 = 2;
pub const WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1: u32 = 1;
pub const WL_KEYBOARD_KEY_STATE_RELEASED: u32 = 0;
pub const WL_KEYBOARD_KEY_STATE_PRESSED: u32 = 1;
pub const WL_POINTER_BUTTON_STATE_PRESSED: u32 = 1;
pub const WL_POINTER_AXIS_VERTICAL_SCROLL: u32 = 0;
pub const WL_POINTER_AXIS_HORIZONTAL_SCROLL: u32 = 1;
pub const WL_DATA_DEVICE_MANAGER_DND_ACTION_COPY: u32 = 1;

pub const XDG_TOPLEVEL_STATE_MAXIMIZED: u32 = 1;
pub const XDG_TOPLEVEL_STATE_FULLSCREEN: u32 = 2;
pub const XDG_TOPLEVEL_STATE_TILED_LEFT: u32 = 5;
pub const XDG_TOPLEVEL_STATE_TILED_RIGHT: u32 = 6;
pub const XDG_TOPLEVEL_STATE_TILED_TOP: u32 = 7;
pub const XDG_TOPLEVEL_STATE_TILED_BOTTOM: u32 = 8;
pub const ZXDG_TOPLEVEL_DECORATION_V1_MODE_CLIENT_SIDE: u32 = 1;
pub const ZXDG_TOPLEVEL_DECORATION_V1_MODE_SERVER_SIDE: u32 = 2;

pub const XDG_POSITIONER_ANCHOR_BOTTOM_LEFT: u32 = 6;
pub const XDG_POSITIONER_GRAVITY_BOTTOM_RIGHT: u32 = 8;
pub const XDG_POSITIONER_CONSTRAINT_SLIDE_X: u32 = 1;
pub const XDG_POSITIONER_CONSTRAINT_SLIDE_Y: u32 = 2;
pub const XDG_POSITIONER_CONSTRAINT_FLIP_X: u32 = 4;
pub const XDG_POSITIONER_CONSTRAINT_FLIP_Y: u32 = 8;

pub const WP_CURSOR_SHAPE_DEFAULT: u32 = 1;
pub const WP_CURSOR_SHAPE_POINTER: u32 = 4;
pub const WP_CURSOR_SHAPE_CROSSHAIR: u32 = 8;
pub const WP_CURSOR_SHAPE_TEXT: u32 = 9;
pub const WP_CURSOR_SHAPE_NOT_ALLOWED: u32 = 15;
pub const WP_CURSOR_SHAPE_GRAB: u32 = 16;
pub const WP_CURSOR_SHAPE_GRABBING: u32 = 17;
pub const WP_CURSOR_SHAPE_EW_RESIZE: u32 = 26;
pub const WP_CURSOR_SHAPE_NS_RESIZE: u32 = 27;
pub const WP_CURSOR_SHAPE_NESW_RESIZE: u32 = 28;
pub const WP_CURSOR_SHAPE_NWSE_RESIZE: u32 = 29;
pub const WP_CURSOR_SHAPE_COL_RESIZE: u32 = 30;
pub const WP_CURSOR_SHAPE_ROW_RESIZE: u32 = 31;

pub const XKB_CONTEXT_NO_FLAGS: u32 = 0;
pub const XKB_KEYMAP_FORMAT_TEXT_V1: u32 = 1;
pub const XKB_KEYMAP_COMPILE_NO_FLAGS: u32 = 0;
pub const XKB_STATE_MODS_EFFECTIVE: u32 = 8;

#[inline(always)]
pub const fn wl_fixed_from_int(v: i32) -> WlFixed {
    v.wrapping_mul(256)
}

#[inline(always)]
pub fn wl_fixed_to_double(f: WlFixed) -> f64 {
    (f as f64) / 256.0
}

#[inline(always)]
pub fn wl_fixed_from_double(d: f64) -> WlFixed {
    (d * 256.0).round() as i32
}

#[repr(C)]
pub struct WlDisplayRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct WlProxyRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct WlEventQueueRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct WlCursorThemeRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct XkbContextRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct XkbKeymapRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct XkbStateRaw {
    _opaque: [u8; 0],
}

#[repr(C)]
pub struct WlInterface {
    pub name: *const c_char,
    pub version: c_int,
    pub method_count: c_int,
    pub methods: *const c_void,
    pub event_count: c_int,
    pub events: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union WlArg {
    pub i: i32,
    pub u: u32,
    pub f: WlFixed,
    pub s: *const c_char,
    pub o: *mut WlProxyRaw,
    pub n: u32,
    pub a: *mut WlArray,
    pub h: i32,
}

impl WlArg {
    #[inline(always)]
    pub const fn i(v: i32) -> Self {
        Self { i: v }
    }
    #[inline(always)]
    pub const fn u(v: u32) -> Self {
        Self { u: v }
    }
    #[inline(always)]
    pub const fn f(v: WlFixed) -> Self {
        Self { f: v }
    }
    #[inline(always)]
    pub const fn s(v: *const c_char) -> Self {
        Self { s: v }
    }
    #[inline(always)]
    pub const fn o(v: *mut WlProxyRaw) -> Self {
        Self { o: v }
    }
    #[inline(always)]
    pub const fn new_id() -> Self {
        Self { n: 0 }
    }
    #[inline(always)]
    pub const fn h(v: RawFd) -> Self {
        Self { h: v }
    }
}

#[repr(C)]
pub struct WlArray {
    pub size: usize,
    pub alloc: usize,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct WlCursorImage {
    pub width: u32,
    pub height: u32,
    pub hotspot_x: u32,
    pub hotspot_y: u32,
    pub delay: u32,
}

#[repr(C)]
pub struct WlCursor {
    pub image_count: u32,
    pub images: *mut *mut WlCursorImage,
    pub name: *mut c_char,
}

unsafe extern "C" {
    pub static wl_registry_interface: WlInterface;
    pub static wl_callback_interface: WlInterface;
    pub static wl_compositor_interface: WlInterface;
    pub static wl_shm_pool_interface: WlInterface;
    pub static wl_shm_interface: WlInterface;
    pub static wl_buffer_interface: WlInterface;
    pub static wl_data_source_interface: WlInterface;
    pub static wl_data_device_interface: WlInterface;
    pub static wl_data_device_manager_interface: WlInterface;
    pub static wl_surface_interface: WlInterface;
    pub static wl_seat_interface: WlInterface;
    pub static wl_pointer_interface: WlInterface;
    pub static wl_keyboard_interface: WlInterface;
    pub static wl_region_interface: WlInterface;
    pub static wl_subcompositor_interface: WlInterface;
    pub static wl_subsurface_interface: WlInterface;

    pub static xdg_wm_base_interface: WlInterface;
    pub static xdg_positioner_interface: WlInterface;
    pub static xdg_surface_interface: WlInterface;
    pub static xdg_toplevel_interface: WlInterface;
    pub static xdg_popup_interface: WlInterface;
    pub static zxdg_decoration_manager_v1_interface: WlInterface;
    pub static zxdg_toplevel_decoration_v1_interface: WlInterface;
    pub static wp_viewporter_interface: WlInterface;
    pub static wp_viewport_interface: WlInterface;
    pub static wp_fractional_scale_manager_v1_interface: WlInterface;
    pub static wp_fractional_scale_v1_interface: WlInterface;
    pub static wp_cursor_shape_manager_v1_interface: WlInterface;
    pub static wp_cursor_shape_device_v1_interface: WlInterface;
    pub static zxdg_exporter_v2_interface: WlInterface;
    pub static zxdg_exported_v2_interface: WlInterface;
    pub static zwp_primary_selection_device_manager_v1_interface: WlInterface;
    pub static zwp_primary_selection_device_v1_interface: WlInterface;
    pub static zwp_primary_selection_source_v1_interface: WlInterface;
    pub static zwp_text_input_manager_v3_interface: WlInterface;
    pub static zwp_text_input_v3_interface: WlInterface;

    fn wl_display_connect(name: *const c_char) -> *mut WlDisplayRaw;
    fn wl_display_disconnect(display: *mut WlDisplayRaw);
    fn wl_display_get_fd(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_roundtrip(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_roundtrip_queue(display: *mut WlDisplayRaw, queue: *mut WlEventQueueRaw) -> c_int;
    fn wl_display_dispatch_pending(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_flush(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_prepare_read(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_cancel_read(display: *mut WlDisplayRaw);
    fn wl_display_read_events(display: *mut WlDisplayRaw) -> c_int;
    fn wl_display_create_queue(display: *mut WlDisplayRaw) -> *mut WlEventQueueRaw;
    fn wl_event_queue_destroy(queue: *mut WlEventQueueRaw);

    fn wl_proxy_marshal_array_flags(
        proxy: *mut WlProxyRaw,
        opcode: u32,
        interface: *const WlInterface,
        version: u32,
        flags: u32,
        args: *mut WlArg,
    ) -> *mut WlProxyRaw;
    fn wl_proxy_destroy(proxy: *mut WlProxyRaw);
    fn wl_proxy_add_listener(
        proxy: *mut WlProxyRaw,
        implementation: *const Option<unsafe extern "C" fn()>,
        data: *mut c_void,
    ) -> c_int;
    fn wl_proxy_get_version(proxy: *mut WlProxyRaw) -> u32;
    fn wl_proxy_create_wrapper(proxy: *mut c_void) -> *mut c_void;
    fn wl_proxy_wrapper_destroy(wrapper: *mut c_void);
    fn wl_proxy_set_queue(proxy: *mut WlProxyRaw, queue: *mut WlEventQueueRaw);

    fn wl_cursor_theme_load(
        name: *const c_char,
        size: c_int,
        shm: *mut WlProxyRaw,
    ) -> *mut WlCursorThemeRaw;
    fn wl_cursor_theme_destroy(theme: *mut WlCursorThemeRaw);
    fn wl_cursor_theme_get_cursor(
        theme: *mut WlCursorThemeRaw,
        name: *const c_char,
    ) -> *mut WlCursor;
    fn wl_cursor_image_get_buffer(image: *mut WlCursorImage) -> *mut WlProxyRaw;

    fn xkb_context_new(flags: u32) -> *mut XkbContextRaw;
    fn xkb_context_unref(ctx: *mut XkbContextRaw);
    fn xkb_keymap_new_from_buffer(
        ctx: *mut XkbContextRaw,
        buffer: *const c_char,
        length: usize,
        format: u32,
        flags: u32,
    ) -> *mut XkbKeymapRaw;
    fn xkb_keymap_unref(keymap: *mut XkbKeymapRaw);
    fn xkb_keymap_key_repeats(keymap: *mut XkbKeymapRaw, key: u32) -> c_int;
    fn xkb_state_new(keymap: *mut XkbKeymapRaw) -> *mut XkbStateRaw;
    fn xkb_state_unref(state: *mut XkbStateRaw);
    fn xkb_state_update_mask(
        state: *mut XkbStateRaw,
        depressed_mods: u32,
        latched_mods: u32,
        locked_mods: u32,
        depressed_layout: u32,
        latched_layout: u32,
        locked_layout: u32,
    ) -> u32;
    fn xkb_state_key_get_one_sym(state: *mut XkbStateRaw, key: u32) -> u32;
    fn xkb_state_key_get_utf32(state: *mut XkbStateRaw, key: u32) -> u32;
    fn xkb_state_key_get_utf8(
        state: *mut XkbStateRaw,
        key: u32,
        buf: *mut c_char,
        size: usize,
    ) -> c_int;
    fn xkb_state_mod_name_is_active(
        state: *mut XkbStateRaw,
        name: *const c_char,
        ty: u32,
    ) -> c_int;
    fn xkb_keysym_get_name(keysym: u32, buffer: *mut c_char, size: usize) -> c_int;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct WlProxy(NonNull<WlProxyRaw>);

impl WlProxy {
    #[inline(always)]
    pub fn from_raw(ptr: *mut WlProxyRaw) -> Option<Self> {
        NonNull::new(ptr).map(Self)
    }

    #[inline(always)]
    pub fn as_ptr(self) -> *mut WlProxyRaw {
        self.0.as_ptr()
    }

    #[inline(always)]
    pub fn version(self) -> u32 {
        unsafe { wl_proxy_get_version(self.0.as_ptr()) }
    }

    pub fn marshal_void(self, opcode: u32, args: &mut [WlArg]) {
        let arg_ptr = if args.is_empty() {
            ptr::null_mut()
        } else {
            args.as_mut_ptr()
        };
        unsafe {
            wl_proxy_marshal_array_flags(
                self.0.as_ptr(),
                opcode,
                ptr::null(),
                wl_proxy_get_version(self.0.as_ptr()),
                0,
                arg_ptr,
            );
        }
    }

    pub fn marshal_new(
        self,
        opcode: u32,
        interface: &'static WlInterface,
        args: &mut [WlArg],
    ) -> Option<WlProxy> {
        let ver = self.version();
        self.marshal_new_version(opcode, interface, ver, args)
    }

    pub fn marshal_new_version(
        self,
        opcode: u32,
        interface: &'static WlInterface,
        version: u32,
        args: &mut [WlArg],
    ) -> Option<WlProxy> {
        let arg_ptr = if args.is_empty() {
            ptr::null_mut()
        } else {
            args.as_mut_ptr()
        };
        let p = unsafe {
            wl_proxy_marshal_array_flags(
                self.0.as_ptr(),
                opcode,
                interface as *const WlInterface,
                version,
                0,
                arg_ptr,
            )
        };
        WlProxy::from_raw(p)
    }

    pub fn marshal_destroy(self, opcode: u32) {
        unsafe {
            wl_proxy_marshal_array_flags(
                self.0.as_ptr(),
                opcode,
                ptr::null(),
                wl_proxy_get_version(self.0.as_ptr()),
                WL_MARSHAL_FLAG_DESTROY,
                ptr::null_mut(),
            );
        }
    }

    pub fn destroy_client_only(self) {
        unsafe {
            wl_proxy_destroy(self.0.as_ptr());
        }
    }

    pub unsafe fn add_listener<T>(self, listener: &'static T, data: *mut c_void) -> bool {
        unsafe {
            wl_proxy_add_listener(
                self.0.as_ptr(),
                (listener as *const T).cast::<Option<unsafe extern "C" fn()>>(),
                data,
            ) == 0
        }
    }

    pub fn set_queue(self, queue: Option<&WlEventQueue>) {
        let q = queue.map_or(ptr::null_mut(), |q| q.0.as_ptr());
        unsafe {
            wl_proxy_set_queue(self.0.as_ptr(), q);
        }
    }
}

pub struct WlDisplay(NonNull<WlDisplayRaw>);

impl WlDisplay {
    pub fn connect_default() -> Option<Self> {
        NonNull::new(unsafe { wl_display_connect(ptr::null()) }).map(Self)
    }

    pub fn as_raw(&self) -> *mut WlDisplayRaw {
        self.0.as_ptr()
    }

    pub fn fd(&self) -> RawFd {
        unsafe { wl_display_get_fd(self.0.as_ptr()) }
    }

    pub fn as_proxy(&self) -> WlProxy {
        WlProxy(self.0.cast::<WlProxyRaw>())
    }

    pub fn flush(&self) -> i32 {
        unsafe { wl_display_flush(self.0.as_ptr()) }
    }

    pub fn cancel_read(&self) {
        unsafe { wl_display_cancel_read(self.0.as_ptr()) }
    }

    pub fn create_queue(&self) -> Option<WlEventQueue> {
        NonNull::new(unsafe { wl_display_create_queue(self.0.as_ptr()) }).map(WlEventQueue)
    }
}

pub unsafe fn display_roundtrip(display: *mut WlDisplayRaw) -> i32 {
    unsafe { wl_display_roundtrip(display) }
}

pub unsafe fn display_roundtrip_queue(display: *mut WlDisplayRaw, queue: &WlEventQueue) -> i32 {
    unsafe { wl_display_roundtrip_queue(display, queue.0.as_ptr()) }
}

pub unsafe fn display_dispatch_pending(display: *mut WlDisplayRaw) -> i32 {
    unsafe { wl_display_dispatch_pending(display) }
}

pub unsafe fn display_prepare_read(display: *mut WlDisplayRaw) -> i32 {
    unsafe { wl_display_prepare_read(display) }
}

pub unsafe fn display_cancel_read(display: *mut WlDisplayRaw) {
    unsafe { wl_display_cancel_read(display) }
}

pub unsafe fn display_read_events(display: *mut WlDisplayRaw) -> i32 {
    unsafe { wl_display_read_events(display) }
}

impl Drop for WlDisplay {
    fn drop(&mut self) {
        unsafe { wl_display_disconnect(self.0.as_ptr()) }
    }
}

pub struct WlEventQueue(NonNull<WlEventQueueRaw>);

impl Drop for WlEventQueue {
    fn drop(&mut self) {
        unsafe { wl_event_queue_destroy(self.0.as_ptr()) }
    }
}

pub struct WlProxyWrapper(NonNull<WlProxyRaw>);

impl WlProxyWrapper {
    pub fn create(proxy: WlProxy) -> Option<Self> {
        let p = unsafe { wl_proxy_create_wrapper(proxy.as_ptr().cast::<c_void>()) };
        NonNull::new(p.cast::<WlProxyRaw>()).map(Self)
    }

    pub fn as_proxy(&self) -> WlProxy {
        WlProxy(self.0)
    }
}

impl Drop for WlProxyWrapper {
    fn drop(&mut self) {
        unsafe { wl_proxy_wrapper_destroy(self.0.as_ptr().cast::<c_void>()) }
    }
}

pub struct WlCursorTheme(NonNull<WlCursorThemeRaw>);

impl WlCursorTheme {
    pub fn load(size: i32, shm: WlProxy) -> Option<Self> {
        let p = unsafe { wl_cursor_theme_load(ptr::null(), size, shm.as_ptr()) };
        NonNull::new(p).map(Self)
    }

    pub fn first_image(&self, name: &CStr) -> Option<(WlProxy, u32, u32, u32, u32)> {
        unsafe {
            let cur = wl_cursor_theme_get_cursor(self.0.as_ptr(), name.as_ptr());
            if cur.is_null() || (*cur).image_count == 0 || (*cur).images.is_null() {
                return None;
            }
            let img = *(*cur).images;
            if img.is_null() {
                return None;
            }
            let buf = WlProxy::from_raw(wl_cursor_image_get_buffer(img))?;
            Some((
                buf,
                (*img).width,
                (*img).height,
                (*img).hotspot_x,
                (*img).hotspot_y,
            ))
        }
    }
}

impl Drop for WlCursorTheme {
    fn drop(&mut self) {
        unsafe { wl_cursor_theme_destroy(self.0.as_ptr()) }
    }
}

pub struct XkbContext(NonNull<XkbContextRaw>);

impl XkbContext {
    pub fn new() -> Option<Self> {
        NonNull::new(unsafe { xkb_context_new(XKB_CONTEXT_NO_FLAGS) }).map(Self)
    }

    pub fn keymap_from_bytes(&self, bytes: &[u8]) -> Option<XkbKeymap> {
        let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        if len == 0 {
            return None;
        }
        let km = unsafe {
            xkb_keymap_new_from_buffer(
                self.0.as_ptr(),
                bytes.as_ptr().cast::<c_char>(),
                len,
                XKB_KEYMAP_FORMAT_TEXT_V1,
                XKB_KEYMAP_COMPILE_NO_FLAGS,
            )
        };
        NonNull::new(km).map(XkbKeymap)
    }
}

impl Drop for XkbContext {
    fn drop(&mut self) {
        unsafe { xkb_context_unref(self.0.as_ptr()) }
    }
}

pub struct XkbKeymap(NonNull<XkbKeymapRaw>);

impl XkbKeymap {
    pub fn new_state(&self) -> Option<XkbState> {
        NonNull::new(unsafe { xkb_state_new(self.0.as_ptr()) }).map(XkbState)
    }

    pub fn key_repeats(&self, kc: u32) -> bool {
        unsafe { xkb_keymap_key_repeats(self.0.as_ptr(), kc) != 0 }
    }
}

impl Drop for XkbKeymap {
    fn drop(&mut self) {
        unsafe { xkb_keymap_unref(self.0.as_ptr()) }
    }
}

pub struct XkbState(NonNull<XkbStateRaw>);

impl XkbState {
    pub fn update_mask(&mut self, dep: u32, lat: u32, loc: u32, grp: u32) {
        unsafe {
            xkb_state_update_mask(self.0.as_ptr(), dep, lat, loc, 0, 0, grp);
        }
    }

    pub fn key_one_sym(&self, kc: u32) -> u32 {
        unsafe { xkb_state_key_get_one_sym(self.0.as_ptr(), kc) }
    }

    pub fn key_utf32(&self, kc: u32) -> u32 {
        unsafe { xkb_state_key_get_utf32(self.0.as_ptr(), kc) }
    }

    pub fn key_utf8(&self, kc: u32, buf: &mut [u8; 32]) -> usize {
        let n = unsafe {
            xkb_state_key_get_utf8(
                self.0.as_ptr(),
                kc,
                buf.as_mut_ptr().cast::<c_char>(),
                buf.len(),
            )
        };
        if n <= 0 || (n as usize) >= buf.len() {
            0
        } else {
            n as usize
        }
    }

    pub fn mod_name_active(&self, name: &CStr) -> bool {
        unsafe { xkb_state_mod_name_is_active(self.0.as_ptr(), name.as_ptr(), XKB_STATE_MODS_EFFECTIVE) > 0 }
    }
}

impl Drop for XkbState {
    fn drop(&mut self) {
        unsafe { xkb_state_unref(self.0.as_ptr()) }
    }
}

pub fn xkb_keysym_name(sym: u32) -> Option<String> {
    let mut buf = [0u8; 64];
    let n = unsafe { xkb_keysym_get_name(sym, buf.as_mut_ptr().cast::<c_char>(), buf.len()) };
    if n <= 0 {
        return None;
    }
    let len = (n as usize).min(buf.len() - 1);
    std::str::from_utf8(&buf[..len]).ok().map(str::to_owned)
}

pub fn interface_name(iface: &'static WlInterface) -> &'static CStr {
    unsafe { CStr::from_ptr(iface.name) }
}
