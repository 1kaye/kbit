use core::fmt;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Deref};

pub const KEY_SPACE: u32 = 0x0020;
pub const KEY_BACKSPACE: u32 = 0xFF08;
pub const KEY_TAB: u32 = 0xFF09;
pub const KEY_RETURN: u32 = 0xFF0D;
pub const KEY_ESCAPE: u32 = 0xFF1B;
pub const KEY_HOME: u32 = 0xFF50;
pub const KEY_LEFT: u32 = 0xFF51;
pub const KEY_UP: u32 = 0xFF52;
pub const KEY_RIGHT: u32 = 0xFF53;
pub const KEY_DOWN: u32 = 0xFF54;
pub const KEY_PAGE_UP: u32 = 0xFF55;
pub const KEY_PAGE_DOWN: u32 = 0xFF56;
pub const KEY_END: u32 = 0xFF57;
pub const KEY_KP_ENTER: u32 = 0xFF8D;
pub const KEY_ISO_LEFT_TAB: u32 = 0xFE20;
pub const KEY_DELETE: u32 = 0xFFFF;

pub const BTN_LEFT: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;
pub const BTN_MIDDLE: u32 = 0x112;

pub const MOD_SHIFT: u32 = 1 << 0;
pub const MOD_CTRL: u32 = 1 << 1;
pub const MOD_ALT: u32 = 1 << 2;
pub const MOD_LOGO: u32 = 1 << 3;

pub const FONT_W: i32 = 8;
pub const FONT_H: i32 = 16;
pub const FONT_SCALE_MIN: i32 = 1;
pub const FONT_SCALE_MAX: i32 = 16;

pub const UI_MAX_NODES: usize = 384;
pub const UI_MAX_STACK: usize = 24;
pub const UI_OVERLAY_STACK_MAX: usize = 4;
pub const UI_ID_MAX: usize = 64;
pub const UI_LABEL_MAX: usize = 96;
pub const TABLE_MAX_COLS: usize = 16;
pub const IPC_MAX_CLIENTS: usize = 4;
pub const IPC_BUF_SIZE: usize = 16384;
pub const LOOP_MAX_FDS: usize = 192;
pub const LOOP_MAX_TIMERS: usize = 32;

#[inline(always)]
pub const fn clamp_font_scale(scale: i32) -> i32 {
    if scale < FONT_SCALE_MIN {
        FONT_SCALE_MIN
    } else if scale > FONT_SCALE_MAX {
        FONT_SCALE_MAX
    } else {
        scale
    }
}

#[inline(always)]
pub const fn is_enter_key(sym: u32) -> bool {
    sym == KEY_RETURN || sym == KEY_KP_ENTER
}

#[inline(always)]
pub const fn btn_bit(btn: u32) -> u32 {
    match btn {
        BTN_LEFT => 1 << 0,
        BTN_RIGHT => 1 << 1,
        BTN_MIDDLE => 1 << 2,
        _ => 0,
    }
}

#[inline(always)]
pub fn fnv1a(bytes: &[u8]) -> u32 {
    let mut h = 2166136261u32;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

#[derive(Clone, Copy)]
pub struct SmallStr<const N: usize> {
    buf: [u8; N],
    len: u16,
}

impl<const N: usize> SmallStr<N> {
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            buf: [0u8; N],
            len: 0,
        }
    }

    #[inline]
    pub fn from_str_trunc(s: &str) -> Self {
        let mut out = Self::new();
        out.set(s);
        out
    }

    #[inline]
    pub fn set(&mut self, s: &str) {
        let bytes = s.as_bytes();
        let mut n = bytes.len().min(N);
        while n > 0 && !s.is_char_boundary(n) {
            n -= 1;
        }
        self.buf[..n].copy_from_slice(&bytes[..n]);
        self.len = n as u16;
    }

    #[inline]
    pub fn push_str(&mut self, s: &str) {
        let cur = self.len as usize;
        let rem = N.saturating_sub(cur);
        if rem == 0 {
            return;
        }
        let bytes = s.as_bytes();
        let mut take = bytes.len().min(rem);
        while take > 0 && !s.is_char_boundary(take) {
            take -= 1;
        }
        self.buf[cur..cur + take].copy_from_slice(&bytes[..take]);
        self.len = (cur + take) as u16;
    }

    #[inline(always)]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline(always)]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    #[inline(always)]
    pub fn capacity(&self) -> usize {
        N
    }

    #[inline(always)]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    #[inline(always)]
    pub fn first_byte(&self) -> Option<u8> {
        if self.len == 0 {
            None
        } else {
            Some(self.buf[0])
        }
    }

    #[inline(always)]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or("")
    }

    #[inline(always)]
    pub fn eq_str(&self, other: &str) -> bool {
        self.as_bytes() == other.as_bytes()
    }

    #[inline(always)]
    pub fn fnv1a(&self) -> u32 {
        fnv1a(self.as_bytes())
    }
}

impl<const N: usize> Default for SmallStr<N> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Deref for SmallStr<N> {
    type Target = str;

    #[inline(always)]
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl<const N: usize> AsRef<str> for SmallStr<N> {
    #[inline(always)]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl<const N: usize> PartialEq for SmallStr<N> {
    #[inline(always)]
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl<const N: usize> Eq for SmallStr<N> {}

impl<const N: usize> PartialEq<str> for SmallStr<N> {
    #[inline(always)]
    fn eq(&self, other: &str) -> bool {
        self.eq_str(other)
    }
}

impl<const N: usize> PartialEq<&str> for SmallStr<N> {
    #[inline(always)]
    fn eq(&self, other: &&str) -> bool {
        self.eq_str(other)
    }
}

impl<const N: usize> fmt::Debug for SmallStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> fmt::Display for SmallStr<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const N: usize> fmt::Write for SmallStr<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.push_str(s);
        Ok(())
    }
}

#[macro_export]
macro_rules! kfmt {
    (&mut $buf:expr, $($arg:tt)*) => {{
        let __kfmt_buf = &mut ($buf);
        __kfmt_buf.clear();
        let _ = ::core::fmt::Write::write_fmt(__kfmt_buf, ::core::format_args!($($arg)*));
        __kfmt_buf.as_str()
    }};
    ($($arg:tt)*) => {{
        let mut __kfmt_buf = $crate::LabelStr::new();
        let _ = ::core::fmt::Write::write_fmt(&mut __kfmt_buf, ::core::format_args!($($arg)*));
        __kfmt_buf
    }};
}

pub type IdStr = SmallStr<UI_ID_MAX>;
pub type LabelStr = SmallStr<UI_LABEL_MAX>;
pub type ValueStr = SmallStr<64>;
pub type KeyUtf8Str = SmallStr<32>;
pub type ToastStr = SmallStr<160>;
pub type ImeStr = SmallStr<128>;
pub type DropFilesStr = SmallStr<1024>;
pub type DetailStr = SmallStr<128>;
pub type DndTypeStr = SmallStr<32>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextStyle(pub u32);

impl TextStyle {
    pub const NORMAL: Self = Self(0);
    pub const BOLD: Self = Self(1 << 0);
    pub const ITALIC: Self = Self(1 << 1);
    pub const UNDERLINE: Self = Self(1 << 2);
    pub const STRIKE: Self = Self(1 << 3);

    #[inline(always)]
    pub const fn bits(self) -> u32 {
        self.0
    }

    #[inline(always)]
    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for TextStyle {
    type Output = Self;
    #[inline(always)]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for TextStyle {
    #[inline(always)]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for TextStyle {
    type Output = Self;
    #[inline(always)]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for TextStyle {
    #[inline(always)]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Cursor {
    #[default]
    Default = 0,
    Pointer = 1,
    Text = 2,
    Grabbing = 3,
    EwResize = 4,
    NsResize = 5,
    NwseResize = 6,
    NeswResize = 7,
    Grab = 8,
    ColResize = 9,
    RowResize = 10,
    Crosshair = 11,
    NotAllowed = 12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ResizeEdge {
    #[default]
    None = 0,
    Top = 1,
    Bottom = 2,
    Left = 4,
    TopLeft = 5,
    BottomLeft = 6,
    Right = 8,
    TopRight = 9,
    BottomRight = 10,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum PixFmt {
    #[default]
    Xrgb8888 = 0,
    Argb8888 = 1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ImgFmt {
    #[default]
    Xrgb8888 = 0,
    Argb8888 = 1,
    Rgba8888 = 2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Ease {
    #[default]
    Linear = 0,
    OutQuad = 1,
    InOutQuad = 2,
    OutCubic = 3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WidgetKind {
    #[default]
    Container = 0,
    Label = 1,
    Badge = 2,
    Button = 3,
    Toggle = 4,
    Checkbox = 5,
    Radio = 6,
    Tab = 7,
    Pill = 8,
    Slider = 9,
    Progress = 10,
    TextInput = 11,
    ScrollList = 12,
    ListItem = 13,
    Divider = 14,
    Toast = 15,
    Custom = 16,
    KvRow = 17,
    Select = 18,
    Modal = 19,
    Popover = 20,
    Menu = 21,
    Dropdown = 22,
    Tooltip = 23,
    TextView = 24,
    Table = 25,
    Canvas = 26,
    Stepper = 27,
    Chip = 28,
    Accordion = 29,
    SplitHandle = 30,
    ScrollArea = 31,
    TextArea = 32,
    DndTarget = 33,
}

pub const WIDGET_KIND_COUNT: usize = 34;

pub const WIDGET_KIND_NAMES: [&str; WIDGET_KIND_COUNT] = [
    "container",
    "label",
    "badge",
    "button",
    "toggle",
    "checkbox",
    "radio",
    "tab",
    "pill",
    "slider",
    "progress",
    "text_input",
    "scroll_list",
    "list_item",
    "divider",
    "toast",
    "custom",
    "kv_row",
    "select",
    "modal",
    "popover",
    "menu",
    "dropdown",
    "tooltip",
    "text_view",
    "table",
    "canvas",
    "stepper",
    "chip",
    "accordion",
    "split_handle",
    "scroll_area",
    "text_area",
    "dnd_target",
];

impl WidgetKind {
    #[inline(always)]
    pub const fn as_str(self) -> &'static str {
        WIDGET_KIND_NAMES[self as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BtnStyle {
    #[default]
    Normal = 0,
    Primary = 1,
    Active = 2,
    Danger = 3,
    Disabled = 4,
    Ghost = 5,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CsdAction {
    #[default]
    None = 0,
    Move = 1,
    Maximize = 2,
    Minimize = 3,
    Close = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LintKind {
    Oob = 1,
    Overlap = 2,
    ZeroSize = 3,
    DupId = 4,
    ClippedLabel = 5,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const ZERO: Self = Self {
        x: 0,
        y: 0,
        w: 0,
        h: 0,
    };

    #[inline(always)]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline(always)]
    pub const fn right_i64(self) -> i64 {
        (self.x as i64) + (self.w as i64)
    }

    #[inline(always)]
    pub const fn bottom_i64(self) -> i64 {
        (self.y as i64) + (self.h as i64)
    }

    #[inline(always)]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        self.w > 0
            && self.h > 0
            && (x as i64) >= (self.x as i64)
            && (x as i64) < (self.x as i64) + (self.w as i64)
            && (y as i64) >= (self.y as i64)
            && (y as i64) < (self.y as i64) + (self.h as i64)
    }

    #[inline(always)]
    pub const fn intersect(self, other: Self) -> Self {
        let x0 = if self.x > other.x { self.x } else { other.x };
        let y0 = if self.y > other.y { self.y } else { other.y };
        if self.w <= 0 || self.h <= 0 || other.w <= 0 || other.h <= 0 {
            return Self::new(x0, y0, 0, 0);
        }
        let mut ax1 = (self.x as i64) + (self.w as i64);
        let mut ay1 = (self.y as i64) + (self.h as i64);
        let mut bx1 = (other.x as i64) + (other.w as i64);
        let mut by1 = (other.y as i64) + (other.h as i64);
        if ax1 > i32::MAX as i64 {
            ax1 = i32::MAX as i64;
        }
        if ay1 > i32::MAX as i64 {
            ay1 = i32::MAX as i64;
        }
        if bx1 > i32::MAX as i64 {
            bx1 = i32::MAX as i64;
        }
        if by1 > i32::MAX as i64 {
            by1 = i32::MAX as i64;
        }
        let x1 = if ax1 < bx1 { ax1 } else { bx1 };
        let y1 = if ay1 < by1 { ay1 } else { by1 };
        if x1 <= x0 as i64 || y1 <= y0 as i64 {
            return Self::new(x0, y0, 0, 0);
        }
        let rw = x1 - (x0 as i64);
        let rh = y1 - (y0 as i64);
        Self::new(
            x0,
            y0,
            if rw > i32::MAX as i64 {
                i32::MAX
            } else {
                rw as i32
            },
            if rh > i32::MAX as i64 {
                i32::MAX
            } else {
                rh as i32
            },
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanvasMeta {
    pub w: i32,
    pub h: i32,
    pub stride: i32,
    pub scale: i32,
    pub clip: Rect,
}

pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub stride: i32,
    pub scale: i32,
    pub clip: Rect,
}

impl<'a> Canvas<'a> {
    #[inline]
    pub fn new(px: &'a mut [u32], w: i32, h: i32, stride: i32, scale: i32) -> Self {
        let cw = w.max(0);
        let ch = h.max(0);
        let st = if stride > 0 { stride } else { cw };
        Self {
            px,
            w: cw,
            h: ch,
            stride: st,
            scale: clamp_font_scale(scale),
            clip: Rect::new(0, 0, cw, ch),
        }
    }

    #[inline(always)]
    pub fn is_valid(&self) -> bool {
        if self.w <= 0 || self.h <= 0 || self.stride < self.w {
            return false;
        }
        let needed = (self.h as usize - 1)
            .checked_mul(self.stride as usize)
            .and_then(|v| v.checked_add(self.w as usize));
        match needed {
            Some(n) => self.px.len() >= n,
            None => false,
        }
    }

    #[inline(always)]
    pub fn meta(&self) -> CanvasMeta {
        CanvasMeta {
            w: self.w,
            h: self.h,
            stride: self.stride,
            scale: self.scale,
            clip: self.clip,
        }
    }

    #[inline(always)]
    pub fn effective_clip(&self) -> Rect {
        self.clip.intersect(Rect::new(0, 0, self.w, self.h))
    }

    #[inline(always)]
    pub fn clip(&mut self, r: Rect) -> Rect {
        let prev = self.clip;
        self.clip = prev.intersect(r);
        prev
    }

    #[inline(always)]
    pub fn unclip(&mut self, prev: Rect) {
        self.clip = Rect::new(0, 0, self.w, self.h).intersect(prev);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub px: &'a [u32],
    pub w: i32,
    pub h: i32,
    pub stride: i32,
    pub fmt: ImgFmt,
}

impl<'a> Image<'a> {
    #[inline]
    pub const fn new(px: &'a [u32], w: i32, h: i32, stride: i32, fmt: ImgFmt) -> Self {
        Self {
            px,
            w,
            h,
            stride,
            fmt,
        }
    }

    #[inline(always)]
    pub fn is_valid(&self) -> bool {
        if self.w <= 0 || self.h <= 0 || self.stride < self.w {
            return false;
        }
        let needed = (self.h as usize - 1)
            .checked_mul(self.stride as usize)
            .and_then(|v| v.checked_add(self.w as usize));
        match needed {
            Some(n) => self.px.len() >= n,
            None => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub bg: u32,
    pub bar_bg: u32,
    pub sub_bg: u32,
    pub panel_bg: u32,
    pub hairline: u32,
    pub row_sep: u32,
    pub row_sel: u32,
    pub row_hover: u32,
    pub hover_bg: u32,
    pub accent: u32,
    pub pill_bg: u32,
    pub pill_hover: u32,
    pub pill_bdr: u32,
    pub pill_act_bg: u32,
    pub pill_act_fg: u32,
    pub btn_dis_bg: u32,
    pub btn_dis_fg: u32,
    pub text_pri: u32,
    pub text_sec: u32,
    pub text_dim: u32,
    pub track_bg: u32,
    pub prog_run: u32,
    pub prog_done: u32,
    pub prog_err: u32,
    pub prog_queue: u32,
    pub scroll_trk: u32,
    pub scroll_thm: u32,
    pub input_bg: u32,
    pub input_bdr: u32,
    pub input_focus: u32,
    pub green: u32,
    pub green_bg: u32,
    pub green_bdr: u32,
    pub amber: u32,
    pub amber_bg: u32,
    pub amber_bdr: u32,
    pub red: u32,
    pub red_bg: u32,
    pub red_bdr: u32,
}

impl Theme {
    pub const fn default_dark() -> Self {
        Self {
            bg: 0x000000,
            bar_bg: 0x0A0A0A,
            sub_bg: 0x050505,
            panel_bg: 0x080808,
            hairline: 0x1F1F1F,
            row_sep: 0x121212,
            row_sel: 0x161616,
            row_hover: 0x0F0F0F,
            hover_bg: 0x181818,
            accent: 0xFFFFFF,
            pill_bg: 0x111111,
            pill_hover: 0x1C1C1C,
            pill_bdr: 0x282828,
            pill_act_bg: 0xE6E6E6,
            pill_act_fg: 0x000000,
            btn_dis_bg: 0x161616,
            btn_dis_fg: 0x555555,
            text_pri: 0xE6E6E6,
            text_sec: 0x787878,
            text_dim: 0x565656,
            track_bg: 0x1C1C1C,
            prog_run: 0xDCDCDC,
            prog_done: 0x6EC87A,
            prog_err: 0xE06C6C,
            prog_queue: 0x4A4A4A,
            scroll_trk: 0x0E0E0E,
            scroll_thm: 0x2E2E2E,
            input_bg: 0x141414,
            input_bdr: 0x383838,
            input_focus: 0xCCCCCC,
            green: 0x6EC87A,
            green_bg: 0x0B1A0D,
            green_bdr: 0x234A28,
            amber: 0xE0B054,
            amber_bg: 0x1C1508,
            amber_bdr: 0x4F3B16,
            red: 0xE06C6C,
            red_bg: 0x1D0C0C,
            red_bdr: 0x542222,
        }
    }
}

impl Default for Theme {
    #[inline(always)]
    fn default() -> Self {
        Self::default_dark()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anim {
    pub val: f32,
    pub from: f32,
    pub to: f32,
    pub start_ms: i64,
    pub duration_ms: i32,
    pub active: bool,
}

impl Anim {
    #[inline(always)]
    pub const fn new(val: f32) -> Self {
        Self {
            val,
            from: val,
            to: val,
            start_ms: 0,
            duration_ms: 0,
            active: false,
        }
    }

    #[inline(always)]
    pub fn set(&mut self, val: f32) {
        self.val = val;
        self.from = val;
        self.to = val;
        self.active = false;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub id: IdStr,
    pub label: LabelStr,
    pub value: ValueStr,
    pub kind: WidgetKind,
    pub rect: Rect,
    pub clip: Rect,
    pub parent_idx: i32,
    pub interactive: bool,
    pub hovered: bool,
    pub focused: bool,
    pub active: bool,
    pub disabled: bool,
    pub clipped_label: bool,
    pub layer: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum LayoutDir {
    #[default]
    VBox = 0,
    HBox = 1,
    Wrap = 2,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    pub bounds: Rect,
    pub clip: Rect,
    pub prev_clip: Rect,
    pub cur_x: i32,
    pub cur_y: i32,
    pub row_h: i32,
    pub gap: i32,
    pub pad: i32,
    pub dir: LayoutDir,
    pub node_idx: i32,
    pub is_split: bool,
    pub split_second: Rect,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollState {
    pub scroll_px: i32,
    pub selected_idx: usize,
    pub item_count: usize,
    pub item_h: i32,
    pub view_h: i32,
    pub visible_first: usize,
    pub visible_last: usize,
    pub list_rect: Rect,
    pub prev_clip: Rect,
    pub list_node_idx: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChipOutcome {
    pub clicked: bool,
    pub removed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputOutcome {
    pub changed: bool,
    pub submitted: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableNavOutcome {
    pub changed: bool,
    pub activated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DndTargetOutcome {
    pub dropped: bool,
    pub hovered: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SplitOutcome {
    pub ratio: f32,
    pub dragged: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PopoverOutcome {
    pub open: bool,
    pub dismissed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModalOutcome {
    pub open: bool,
    pub dismissed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuState {
    pub open: bool,
    pub ax: i32,
    pub ay: i32,
}

impl MenuState {
    #[inline]
    pub fn open_at(&mut self, x: i32, y: i32) {
        self.open = true;
        self.ax = x;
        self.ay = y;
    }

    #[inline]
    pub fn close(&mut self) {
        self.open = false;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListItem {
    pub idx: usize,
    pub rect: Rect,
    pub clicked: bool,
    pub hovered: bool,
    pub selected: bool,
    pub(crate) node_idx: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TableRow {
    pub idx: usize,
    pub rect: Rect,
    pub clicked: bool,
    pub hovered: bool,
    pub selected: bool,
    pub(crate) ncols: usize,
    pub(crate) col_x: [i32; TABLE_MAX_COLS],
    pub(crate) col_w: [i32; TABLE_MAX_COLS],
    pub(crate) scroll_x: i32,
    pub(crate) pad_x: i32,
}

impl TableRow {
    #[inline]
    pub fn cell(&self, col: usize) -> Rect {
        if col >= self.ncols || col >= TABLE_MAX_COLS {
            return Rect::ZERO;
        }
        let w = self.col_w[col].saturating_sub(self.pad_x.saturating_mul(2));
        let x = ((self.col_x[col] as i64) - (self.scroll_x as i64) + (self.pad_x as i64))
            .clamp((i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32;
        Rect::new(x, self.rect.y, w.max(0), self.rect.h)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollAreaState {
    pub scroll_x: i32,
    pub scroll_y: i32,
    pub content_w: i32,
    pub content_h: i32,
    pub max_y: i32,
    pub rect: Rect,
    pub view_rect: Rect,
    pub prev_clip: Rect,
    pub show_vbar: bool,
    pub show_hbar: bool,
    pub start_node: i32,
    pub saved_cx: i32,
    pub saved_cy: i32,
    pub pushed: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CanvasState {
    pub rect: Rect,
    pub local_mx: i32,
    pub local_my: i32,
    pub delta_x: i32,
    pub delta_y: i32,
    pub drag_dx: i32,
    pub drag_dy: i32,
    pub hovered: bool,
    pub pressed: bool,
    pub dragging: bool,
    pub clicked: bool,
    pub right_clicked: bool,
    pub double_clicked: bool,
    pub scroll_x: f64,
    pub scroll_y: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Grid {
    pub bounds: Rect,
    pub prev_clip: Rect,
    pub cols: i32,
    pub gap: i32,
    pub row_h: i32,
    pub cur_col: i32,
    pub cur_row: i32,
}

impl Grid {
    #[inline]
    pub fn cell(&mut self, mut colspan: i32) -> Rect {
        if self.cols <= 0 {
            return Rect::ZERO;
        }
        if colspan < 1 {
            colspan = 1;
        }
        if colspan > self.cols {
            colspan = self.cols;
        }
        if self.cur_col + colspan > self.cols {
            self.cur_col = 0;
            self.cur_row += 1;
        }
        let uw = ((self.bounds.w as i64) - (self.gap as i64) * ((self.cols - 1) as i64)).max(0);
        let ec = self.cur_col + colspan;
        let x0 = (self.bounds.x as i64)
            + (uw * (self.cur_col as i64)) / (self.cols as i64)
            + (self.gap as i64) * (self.cur_col as i64);
        let x1 = (self.bounds.x as i64)
            + (uw * (ec as i64)) / (self.cols as i64)
            + (self.gap as i64) * ((ec - 1) as i64);
        let y =
            (self.bounds.y as i64) + (self.cur_row as i64) * ((self.row_h as i64) + (self.gap as i64));
        let cell = Rect::new(
            x0.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            (x1 - x0).clamp(0, i32::MAX as i64) as i32,
            self.row_h,
        );
        self.cur_col = ec;
        if self.cur_col >= self.cols {
            self.cur_col = 0;
            self.cur_row += 1;
        }
        cell
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextInputOpts<'a> {
    pub placeholder: Option<&'a str>,
    pub prefix: Option<&'a str>,
    pub locked_suffix: Option<&'a str>,
    pub select_all_on_focus: bool,
    pub password: bool,
    pub read_only: bool,
    pub auto_focus: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextAreaOpts<'a> {
    pub placeholder: Option<&'a str>,
    pub read_only: bool,
    pub auto_focus: bool,
    pub word_wrap: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TableCol<'a> {
    pub label: &'a str,
    pub width: f32,
    pub min_width: f32,
    pub resizable: bool,
    pub sortable: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableSort {
    pub sort_col: i32,
    pub sort_desc: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TableState {
    pub rect: Rect,
    pub prev_clip: Rect,
    pub row_rect: Rect,
    pub ncols: usize,
    pub col_x: [i32; TABLE_MAX_COLS],
    pub col_w: [i32; TABLE_MAX_COLS],
    pub header_h: i32,
    pub row_y: i32,
    pub cur_row: i32,
    pub scroll_px: i32,
    pub content_h: i32,
    pub scroll_x: i32,
    pub node_idx: i32,
    pub resizing: bool,
    pub sort_changed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct LintIssue {
    pub kind: LintKind,
    pub id_a: IdStr,
    pub id_b: IdStr,
    pub detail: DetailStr,
}

pub trait Clipboard {
    fn read(&mut self, out: &mut String) -> bool;
    fn write(&mut self, utf8: &str) -> bool;
}

#[derive(Clone, Debug, Default)]
pub struct MemoryClipboard {
    pub text: String,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self {
            text: String::new(),
        }
    }
}

impl Clipboard for MemoryClipboard {
    fn read(&mut self, out: &mut String) -> bool {
        out.clear();
        out.push_str(&self.text);
        !self.text.is_empty()
    }

    fn write(&mut self, utf8: &str) -> bool {
        self.text.clear();
        self.text.push_str(utf8);
        true
    }
}

pub trait FontBackend {
    fn line_h(&self, scale: i32) -> i32;
    fn glyph_w(&self, cp: u32, scale: i32) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn draw_glyph(
        &self,
        buf: &mut [u32],
        bw: i32,
        bh: i32,
        stride: i32,
        x: i32,
        y: i32,
        cp: u32,
        fg: u32,
        scale: i32,
        style: TextStyle,
    );
    fn is_mono(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_str_utf8_truncation() {
        let s = SmallStr::<5>::from_str_trunc("aéé");
        assert_eq!(s.as_str(), "aéé");
        let t = SmallStr::<4>::from_str_trunc("aéé");
        assert_eq!(t.as_str(), "aé");
    }

    #[test]
    fn rect_overflow_safe() {
        let a = Rect::new(i32::MAX - 10, 0, 100, 50);
        let b = Rect::new(i32::MAX - 5, 10, 20, 20);
        let r = a.intersect(b);
        assert_eq!(r, Rect::new(i32::MAX - 5, 10, 5, 20));
        assert!(a.contains(i32::MAX - 1, 10));
    }

    #[test]
    fn widget_kind_count_matches_names() {
        assert_eq!(WidgetKind::DndTarget as usize + 1, WIDGET_KIND_COUNT);
        assert_eq!(WidgetKind::DndTarget.as_str(), "dnd_target");
    }

    #[test]
    fn kfmt_formats_into_small_str_and_label_str() {
        let mut buf = SmallStr::<16>::new();
        buf.set("stale");
        let s = kfmt!(&mut buf, "n={} ok", 42);
        assert_eq!(s, "n=42 ok");
        assert_eq!(buf.as_str(), "n=42 ok");

        let mut tiny = SmallStr::<5>::new();
        let t = kfmt!(&mut tiny, "aéé{}", 1);
        assert_eq!(t, "aéé");

        let lbl = kfmt!("Count: {}", -7);
        assert_eq!(lbl.as_str(), "Count: -7");
        assert_eq!(lbl.capacity(), UI_LABEL_MAX);
        assert_eq!(kfmt!("plain").as_str(), "plain");
    }
}
