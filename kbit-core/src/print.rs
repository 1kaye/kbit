use crate::types::{Image, ImgFmt, Rect};
use core::fmt::Write as _;

pub const MM_PER_INCH: f32 = 25.4;
pub const PT_PER_INCH: f32 = 72.0;
pub const PT_PER_MM: f32 = PT_PER_INCH / MM_PER_INCH;

#[inline(always)]
pub fn mm_to_pt(mm: f32) -> f32 {
    mm * PT_PER_MM
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PaperSize {
    #[default]
    A4,
    A5,
    A6,
    A3,
    B5,
    Letter,
    Legal,
    Tabloid,
    Photo4x6,
    Photo5x7,
    F4,
    Custom(f32, f32),
}

impl PaperSize {
    pub const ALL_PRESETS: [Self; 11] = [
        Self::A4,
        Self::A5,
        Self::A6,
        Self::A3,
        Self::B5,
        Self::Letter,
        Self::Legal,
        Self::Tabloid,
        Self::Photo4x6,
        Self::Photo5x7,
        Self::F4,
    ];

    pub const LABELS: [&'static str; 11] = [
        "A4",
        "A5",
        "A6",
        "A3",
        "B5",
        "Letter",
        "Legal",
        "Tabloid",
        "4x6 Photo",
        "5x7 Photo",
        "F4",
    ];

    pub const fn index(self) -> Option<usize> {
        match self {
            Self::A4 => Some(0),
            Self::A5 => Some(1),
            Self::A6 => Some(2),
            Self::A3 => Some(3),
            Self::B5 => Some(4),
            Self::Letter => Some(5),
            Self::Legal => Some(6),
            Self::Tabloid => Some(7),
            Self::Photo4x6 => Some(8),
            Self::Photo5x7 => Some(9),
            Self::F4 => Some(10),
            Self::Custom(_, _) => None,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL_PRESETS.len() {
            Some(Self::ALL_PRESETS[idx])
        } else {
            None
        }
    }

    pub const fn width_mm(self) -> f32 {
        match self {
            Self::A4 => 210.0,
            Self::A5 => 148.0,
            Self::A6 => 105.0,
            Self::A3 => 297.0,
            Self::B5 => 176.0,
            Self::Letter => 215.9,
            Self::Legal => 215.9,
            Self::Tabloid => 279.4,
            Self::Photo4x6 => 101.6,
            Self::Photo5x7 => 127.0,
            Self::F4 => 210.0,
            Self::Custom(w, _) => w,
        }
    }

    pub const fn height_mm(self) -> f32 {
        match self {
            Self::A4 => 297.0,
            Self::A5 => 210.0,
            Self::A6 => 148.0,
            Self::A3 => 420.0,
            Self::B5 => 250.0,
            Self::Letter => 279.4,
            Self::Legal => 355.6,
            Self::Tabloid => 431.8,
            Self::Photo4x6 => 152.4,
            Self::Photo5x7 => 177.8,
            Self::F4 => 330.0,
            Self::Custom(_, h) => h,
        }
    }

    pub const fn dimensions_mm(self, orientation: Orientation) -> (f32, f32) {
        let (w, h) = (self.width_mm(), self.height_mm());
        match orientation {
            Orientation::Portrait | Orientation::Auto => (w, h),
            Orientation::Landscape => (h, w),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::A6 => "A6",
            Self::A3 => "A3",
            Self::B5 => "B5",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
            Self::Tabloid => "Tabloid",
            Self::Photo4x6 => "4x6 Photo",
            Self::Photo5x7 => "5x7 Photo",
            Self::F4 => "F4",
            Self::Custom(_, _) => "Custom",
        }
    }

    pub const fn cups_media_name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::A6 => "A6",
            Self::A3 => "A3",
            Self::B5 => "ISOB5",
            Self::Letter => "Letter",
            Self::Legal => "Legal",
            Self::Tabloid => "Tabloid",
            Self::Photo4x6 => "4x6",
            Self::Photo5x7 => "5x7",
            Self::F4 => "Folio",
            Self::Custom(_, _) => "Custom",
        }
    }

    pub const fn pwg_media_name(self) -> Option<&'static str> {
        match self {
            Self::A4 => Some("iso_a4_210x297mm"),
            Self::A5 => Some("iso_a5_148x210mm"),
            Self::A6 => Some("iso_a6_105x148mm"),
            Self::A3 => Some("iso_a3_297x420mm"),
            Self::B5 => Some("iso_b5_176x250mm"),
            Self::Letter => Some("na_letter_8.5x11in"),
            Self::Legal => Some("na_legal_8.5x14in"),
            Self::Tabloid => Some("na_ledger_11x17in"),
            Self::Photo4x6 => Some("na_index-4x6_4x6in"),
            Self::Photo5x7 => Some("na_5x7_5x7in"),
            Self::F4 => Some("om_folio_210x330mm"),
            Self::Custom(_, _) => None,
        }
    }

    pub fn cups_media(self) -> String {
        match self {
            Self::Custom(w, h) => {
                let mut s = String::from("Custom.");
                push_compact_f32(&mut s, w);
                s.push('x');
                push_compact_f32(&mut s, h);
                s.push_str("mm");
                s
            }
            _ => self.cups_media_name().to_string(),
        }
    }

    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        let base = lower
            .strip_suffix(".borderless")
            .or_else(|| lower.strip_suffix(".fullbleed"))
            .unwrap_or(&lower);
        match base {
            "a4" | "iso_a4" | "iso_a4_210x297mm" | "iso-a4" => return Some(Self::A4),
            "a5" | "iso_a5" | "iso_a5_148x210mm" | "iso-a5" => return Some(Self::A5),
            "a6" | "iso_a6" | "iso_a6_105x148mm" | "iso-a6" => return Some(Self::A6),
            "a3" | "iso_a3" | "iso_a3_297x420mm" | "iso-a3" => return Some(Self::A3),
            "b5" | "iso_b5" | "iso_b5_176x250mm" | "iso-b5" | "isob5" => return Some(Self::B5),
            "letter" | "na_letter" | "na_letter_8.5x11in" | "us-letter" | "us_letter" => {
                return Some(Self::Letter);
            }
            "legal" | "na_legal" | "na_legal_8.5x14in" | "us-legal" | "us_legal" => {
                return Some(Self::Legal);
            }
            "tabloid" | "ledger" | "11x17" | "na_ledger" | "na_ledger_11x17in" => {
                return Some(Self::Tabloid);
            }
            "4x6" | "photo4x6" | "4x6in" | "na_index-4x6_4x6in" | "na_4x6_4x6in" | "4x6 photo" => {
                return Some(Self::Photo4x6);
            }
            "5x7" | "photo5x7" | "5x7in" | "na_5x7_5x7in" | "5x7 photo" => {
                return Some(Self::Photo5x7);
            }
            "f4" | "folio" | "om_folio_210x330mm" | "foolscap" => return Some(Self::F4),
            _ => {}
        }

        let body = base
            .strip_prefix("custom.")
            .or_else(|| base.strip_prefix("custom_"))
            .or_else(|| base.strip_prefix("custom:"))
            .unwrap_or(base);
        let (dim_str, scale) = if let Some(v) = body.strip_suffix("mm") {
            (v, 1.0f32)
        } else if let Some(v) = body.strip_suffix("cm") {
            (v, 10.0f32)
        } else if let Some(v) = body.strip_suffix("in") {
            (v, MM_PER_INCH)
        } else if let Some(v) = body.strip_suffix("pt") {
            (v, 1.0 / PT_PER_MM)
        } else {
            (body, 1.0f32)
        };
        let (ws, hs) = dim_str.split_once('x')?;
        let w = ws.trim().parse::<f32>().ok()? * scale;
        let h = hs.trim().parse::<f32>().ok()? * scale;
        if !w.is_finite() || !h.is_finite() || !(1.0..=10000.0).contains(&w) || !(1.0..=10000.0).contains(&h) {
            return None;
        }
        Some(Self::Custom(w, h))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PrintQuality {
    Draft = 3,
    #[default]
    Normal = 4,
    High = 5,
}

impl PrintQuality {
    pub const ALL: [Self; 3] = [Self::Draft, Self::Normal, Self::High];
    pub const LABELS: [&'static str; 3] = ["Draft", "Normal", "High"];

    pub const fn index(self) -> usize {
        match self {
            Self::Draft => 0,
            Self::Normal => 1,
            Self::High => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    pub const fn cups_value(self) -> &'static str {
        match self {
            Self::Draft => "3",
            Self::Normal => "4",
            Self::High => "5",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Normal => "Normal",
            Self::High => "High",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "3" | "draft" | "fast" => Some(Self::Draft),
            "4" | "normal" | "standard" => Some(Self::Normal),
            "5" | "high" | "best" | "photo" => Some(Self::High),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorMode {
    #[default]
    Auto,
    Color,
    Monochrome,
}

impl ColorMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Color, Self::Monochrome];
    pub const LABELS: [&'static str; 3] = ["Auto", "Color", "Monochrome"];

    pub const fn index(self) -> usize {
        match self {
            Self::Auto => 0,
            Self::Color => 1,
            Self::Monochrome => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    pub const fn cups_value(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Color => Some("color"),
            Self::Monochrome => Some("monochrome"),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Color => "Color",
            Self::Monochrome => "Monochrome",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "color" | "colour" | "rgb" | "cmyk" => Some(Self::Color),
            "monochrome" | "mono" | "gray" | "grayscale" | "grey" | "kgray" => {
                Some(Self::Monochrome)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DuplexMode {
    #[default]
    OneSided,
    TwoSidedLongEdge,
    TwoSidedShortEdge,
}

impl DuplexMode {
    pub const ALL: [Self; 3] = [
        Self::OneSided,
        Self::TwoSidedLongEdge,
        Self::TwoSidedShortEdge,
    ];
    pub const LABELS: [&'static str; 3] = [
        "One-Sided",
        "Two-Sided (Long)",
        "Two-Sided (Short)",
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::OneSided => 0,
            Self::TwoSidedLongEdge => 1,
            Self::TwoSidedShortEdge => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    pub const fn cups_value(self) -> &'static str {
        match self {
            Self::OneSided => "one-sided",
            Self::TwoSidedLongEdge => "two-sided-long-edge",
            Self::TwoSidedShortEdge => "two-sided-short-edge",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::OneSided => "One-Sided",
            Self::TwoSidedLongEdge => "Two-Sided (Long)",
            Self::TwoSidedShortEdge => "Two-Sided (Short)",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "one-sided" | "onesided" | "none" | "simplex" | "off" => Some(Self::OneSided),
            "two-sided-long-edge" | "duplexnotumble" | "long" | "long-edge" => {
                Some(Self::TwoSidedLongEdge)
            }
            "two-sided-short-edge" | "duplextumble" | "short" | "short-edge" => {
                Some(Self::TwoSidedShortEdge)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
    Auto,
}

impl Orientation {
    pub const ALL: [Self; 3] = [Self::Portrait, Self::Landscape, Self::Auto];
    pub const LABELS: [&'static str; 3] = ["Portrait", "Landscape", "Auto"];

    pub const fn index(self) -> usize {
        match self {
            Self::Portrait => 0,
            Self::Landscape => 1,
            Self::Auto => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    pub const fn cups_value(self) -> Option<&'static str> {
        match self {
            Self::Portrait => Some("3"),
            Self::Landscape => Some("4"),
            Self::Auto => None,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Portrait => "Portrait",
            Self::Landscape => "Landscape",
            Self::Auto => "Auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "3" | "portrait" => Some(Self::Portrait),
            "4" | "5" | "landscape" => Some(Self::Landscape),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlignPreset {
    #[default]
    Center,
    Fit,
    Fill,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl AlignPreset {
    pub const ALL: [Self; 7] = [
        Self::Center,
        Self::Fit,
        Self::Fill,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];
    pub const LABELS: [&'static str; 7] = [
        "Center",
        "Fit",
        "Fill",
        "Top Left",
        "Top Right",
        "Bottom Left",
        "Bottom Right",
    ];

    pub const fn index(self) -> usize {
        match self {
            Self::Center => 0,
            Self::Fit => 1,
            Self::Fill => 2,
            Self::TopLeft => 3,
            Self::TopRight => 4,
            Self::BottomLeft => 5,
            Self::BottomRight => 6,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        if idx < Self::ALL.len() {
            Some(Self::ALL[idx])
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Center => "Center",
            Self::Fit => "Fit",
            Self::Fill => "Fill",
            Self::TopLeft => "Top Left",
            Self::TopRight => "Top Right",
            Self::BottomLeft => "Bottom Left",
            Self::BottomRight => "Bottom Right",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintOptions {
    pub printer: String,
    pub copies: u32,
    pub quality: PrintQuality,
    pub color_mode: ColorMode,
    pub sides: DuplexMode,
    pub orientation: Orientation,
    pub paper: PaperSize,
    pub media_raw: Option<String>,
    pub media_type: Option<String>,
    pub page_ranges: String,
    pub fit_to_page: bool,
    pub borderless: bool,
    pub collate: bool,
    pub scale_pct: u32,
    pub page_margins_pt: Option<u32>,
    pub extra_opts: Vec<(String, String)>,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            printer: String::new(),
            copies: 1,
            quality: PrintQuality::Normal,
            color_mode: ColorMode::Auto,
            sides: DuplexMode::OneSided,
            orientation: Orientation::Portrait,
            paper: PaperSize::A4,
            media_raw: None,
            media_type: None,
            page_ranges: String::new(),
            fit_to_page: false,
            borderless: false,
            collate: true,
            scale_pct: 100,
            page_margins_pt: None,
            extra_opts: Vec::new(),
        }
    }
}

fn has_control_char(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 || b == 0x7F)
}

pub fn validate_cups_token(s: &str) -> Result<(), String> {
    if s.is_empty() {
        return Err("empty CUPS token".to_string());
    }
    if s.len() > 255 {
        return Err("CUPS token exceeds 255 bytes".to_string());
    }
    if s.starts_with('-') {
        return Err("CUPS token cannot start with '-'".to_string());
    }
    if has_control_char(s) || s.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err("CUPS token contains control characters or whitespace".to_string());
    }
    Ok(())
}

pub fn validate_printer_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("printer name is empty".to_string());
    }
    if name.len() > 127 {
        return Err("printer name exceeds 127 bytes".to_string());
    }
    if name.starts_with('-') {
        return Err("printer name cannot start with '-'".to_string());
    }
    if has_control_char(name)
        || name
            .bytes()
            .any(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'#' | b'?' | b'='))
    {
        return Err("printer name contains forbidden characters".to_string());
    }
    Ok(())
}

pub fn validate_job_id(job_id: &str) -> Result<(), String> {
    if job_id.is_empty() {
        return Err("job id is empty".to_string());
    }
    if job_id.len() > 128 {
        return Err("job id exceeds 128 bytes".to_string());
    }
    if job_id.starts_with('-') {
        return Err("job id cannot start with '-'".to_string());
    }
    if has_control_char(job_id)
        || job_id
            .bytes()
            .any(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'#' | b'?' | b'='))
    {
        return Err("job id contains forbidden characters".to_string());
    }
    if !job_id.bytes().any(|b| b.is_ascii_digit()) {
        return Err("job id must contain a numeric job number".to_string());
    }
    Ok(())
}

pub fn validate_title(title: &str) -> Result<(), String> {
    if title.len() > 255 {
        return Err("job title exceeds 255 bytes".to_string());
    }
    if has_control_char(title) {
        return Err("job title contains control characters".to_string());
    }
    Ok(())
}

pub fn sanitize_title(title: &str) -> String {
    let mut out = String::new();
    for ch in title.chars() {
        if !ch.is_control() {
            if out.len() + ch.len_utf8() > 128 {
                break;
            }
            out.push(ch);
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        "kbit-print".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn validate_page_ranges(ranges: &str) -> Result<(), String> {
    if has_control_char(ranges) {
        return Err("page ranges contain control characters".to_string());
    }
    let trimmed = ranges.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.len() > 255 {
        return Err("page ranges exceed 255 bytes".to_string());
    }
    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            return Err("empty entry in page ranges".to_string());
        }
        if let Some((a, b)) = p.split_once('-') {
            let start = parse_positive_u32(a.trim())
                .ok_or_else(|| format!("invalid page range start '{a}'"))?;
            let end = parse_positive_u32(b.trim())
                .ok_or_else(|| format!("invalid page range end '{b}'"))?;
            if end < start {
                return Err(format!("page range end {end} < start {start}"));
            }
        } else {
            let _ = parse_positive_u32(p)
                .ok_or_else(|| format!("invalid page number '{p}'"))?;
        }
    }
    Ok(())
}

fn parse_positive_u32(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v = s.parse::<u32>().ok()?;
    if v >= 1 { Some(v) } else { None }
}

pub fn validate_option_pair(key: &str, val: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("option key is empty".to_string());
    }
    if key.len() > 128 {
        return Err("option key exceeds 128 bytes".to_string());
    }
    if key.starts_with('-') {
        return Err("option key cannot start with '-'".to_string());
    }
    if !key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!("option key '{key}' contains invalid characters"));
    }
    if val.len() > 255 {
        return Err("option value exceeds 255 bytes".to_string());
    }
    if has_control_char(val) || val.bytes().any(|b| b.is_ascii_whitespace()) {
        return Err(format!("option value for '{key}' contains forbidden characters"));
    }
    Ok(())
}

impl PrintOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !self.printer.is_empty() {
            validate_printer_name(&self.printer)?;
        }
        if !(1..=999).contains(&self.copies) {
            return Err(format!("copies {} out of range 1..=999", self.copies));
        }
        if !(1..=1000).contains(&self.scale_pct) {
            return Err(format!("scale_pct {} out of range 1..=1000", self.scale_pct));
        }
        if let PaperSize::Custom(w, h) = self.paper
            && (!w.is_finite() || !h.is_finite() || !(10.0..=5000.0).contains(&w) || !(10.0..=5000.0).contains(&h))
        {
            return Err("custom paper dimensions must be finite and within 10..=5000 mm".to_string());
        }
        if let Some(ref raw) = self.media_raw {
            validate_cups_token(raw)?;
        }
        if let Some(ref mt) = self.media_type {
            validate_cups_token(mt)?;
        }
        validate_page_ranges(&self.page_ranges)?;
        for (k, v) in &self.extra_opts {
            validate_option_pair(k, v)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PrinterState {
    #[default]
    Idle,
    Printing,
    Disabled,
    Unknown,
}

impl PrinterState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Printing => "Printing",
            Self::Disabled => "Disabled",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterInfo {
    pub name: String,
    pub state: PrinterState,
    pub is_default: bool,
    pub info: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrinterOption {
    pub key: String,
    pub label: String,
    pub default_val: String,
    pub choices: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrintJob {
    pub id: String,
    pub printer: String,
    pub title: String,
    pub state: String,
    pub size_bytes: u64,
}

pub fn parse_lpstat_p(output: &str) -> Vec<PrinterInfo> {
    let mut printers: Vec<PrinterInfo> = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("printer ") {
            let mut parts = rest.split_whitespace();
            let Some(name) = parts.next() else {
                continue;
            };
            let after_name = rest[name.len()..].trim();
            let lower = after_name.to_ascii_lowercase();
            let state = if lower.starts_with("is idle") {
                PrinterState::Idle
            } else if lower.starts_with("now printing") {
                PrinterState::Printing
            } else if lower.starts_with("disabled") {
                PrinterState::Disabled
            } else {
                PrinterState::Unknown
            };
            printers.push(PrinterInfo {
                name: name.to_string(),
                state,
                is_default: false,
                info: after_name.to_string(),
            });
        } else if (line.starts_with('\t') || line.starts_with(' '))
            && let Some(last) = printers.last_mut()
        {
            let detail = line.trim();
            if !detail.is_empty() {
                if !last.info.is_empty() {
                    last.info.push_str(" | ");
                }
                last.info.push_str(detail);
            }
        }
    }
    printers
}

pub fn parse_lpstat_d(output: &str) -> Option<String> {
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("system default destination:") {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

pub fn apply_default_printer(printers: &mut [PrinterInfo], default_name: Option<&str>) {
    for p in printers.iter_mut() {
        p.is_default = default_name.is_some_and(|d| p.name == d);
    }
}

pub fn parse_lpoptions_l(output: &str) -> Vec<PrinterOption> {
    let mut opts = Vec::new();
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        let lhs = lhs.trim();
        if lhs.is_empty() {
            continue;
        }
        let (key, label) = match lhs.split_once('/') {
            Some((k, l)) => (k.trim(), l.trim()),
            None => (lhs, lhs),
        };
        if key.is_empty() {
            continue;
        }
        let mut default_val = String::new();
        let mut choices = Vec::new();
        for tok in rhs.split_whitespace() {
            if let Some(clean) = tok.strip_prefix('*') {
                if !clean.is_empty() {
                    default_val = clean.to_string();
                    choices.push(clean.to_string());
                }
            } else {
                choices.push(tok.to_string());
            }
        }
        opts.push(PrinterOption {
            key: key.to_string(),
            label: if label.is_empty() {
                key.to_string()
            } else {
                label.to_string()
            },
            default_val,
            choices,
        });
    }
    opts
}

pub fn parse_lpq_output(output: &str, printer: Option<&str>) -> Vec<PrintJob> {
    let mut jobs = Vec::new();
    let mut cur_printer = printer.unwrap_or("").to_string();
    let mut in_table = false;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower == "no entries" {
            in_table = false;
            continue;
        }
        if lower.starts_with("rank") && lower.contains("owner") && lower.contains("job") {
            in_table = true;
            continue;
        }
        if let Some(idx) = lower.find(" is ready") {
            let p = line[..idx].trim();
            if !p.is_empty() && printer.is_none() {
                cur_printer = p.to_string();
            }
            in_table = false;
            continue;
        }
        if let Some(idx) = lower.find(" is not ready") {
            let p = line[..idx].trim();
            if !p.is_empty() && printer.is_none() {
                cur_printer = p.to_string();
            }
            in_table = false;
            continue;
        }
        if !in_table {
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 5 {
            continue;
        }
        let rank = tokens[0];
        let job_id = tokens[2];
        if !job_id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let (size_bytes, title_end) = if tokens[tokens.len() - 1].eq_ignore_ascii_case("bytes") {
            let sz = tokens[tokens.len() - 2].parse::<u64>().unwrap_or(0);
            (sz, tokens.len() - 2)
        } else if let Ok(sz) = tokens[tokens.len() - 1].parse::<u64>() {
            (sz, tokens.len() - 1)
        } else {
            continue;
        };
        let title = if title_end > 3 {
            tokens[3..title_end].join(" ")
        } else {
            String::new()
        };
        jobs.push(PrintJob {
            id: job_id.to_string(),
            printer: cur_printer.clone(),
            title,
            state: rank.to_string(),
            size_bytes,
        });
    }
    jobs
}

pub fn parse_lpstat_o(output: &str) -> Vec<PrintJob> {
    let mut jobs = Vec::new();
    for raw_line in output.lines() {
        if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
            continue;
        }
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(job_tok) = parts.next() else {
            continue;
        };
        let Some((printer, num)) = job_tok.rsplit_once('-') else {
            continue;
        };
        if printer.is_empty() || num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some(owner) = parts.next() else {
            continue;
        };
        let Some(size_tok) = parts.next() else {
            continue;
        };
        let Ok(size_bytes) = size_tok.parse::<u64>() else {
            continue;
        };
        jobs.push(PrintJob {
            id: job_tok.to_string(),
            printer: printer.to_string(),
            title: owner.to_string(),
            state: "queued".to_string(),
            size_bytes,
        });
    }
    jobs
}

pub fn parse_lp_job_id(output: &str) -> Option<String> {
    for raw_line in output.lines() {
        let line = raw_line.trim();
        if let Some(idx) = line.find("request id is ") {
            let rest = &line[idx + "request id is ".len()..];
            if let Some(id) = rest.split_whitespace().next()
                && !id.is_empty()
            {
                return Some(id.to_string());
            }
        }
    }
    None
}

pub fn build_lp_args(
    opts: &PrintOptions,
    title: &str,
    file_path: Option<&str>,
) -> Result<Vec<String>, String> {
    opts.validate()?;
    if !title.is_empty() {
        validate_title(title)?;
    }
    if let Some(path) = file_path {
        if path.is_empty() {
            return Err("file path is empty".to_string());
        }
        if path.bytes().any(|b| b == 0) {
            return Err("file path contains NUL byte".to_string());
        }
    }

    let mut args = Vec::new();
    if !opts.printer.is_empty() {
        args.push("-d".to_string());
        args.push(opts.printer.clone());
    }
    if !title.is_empty() {
        args.push("-t".to_string());
        args.push(title.to_string());
    }
    args.push("-n".to_string());
    args.push(opts.copies.to_string());

    args.push("-o".to_string());
    args.push(format!("print-quality={}", opts.quality.cups_value()));

    if let Some(cm) = opts.color_mode.cups_value() {
        args.push("-o".to_string());
        args.push(format!("print-color-mode={cm}"));
    }

    args.push("-o".to_string());
    args.push(format!("sides={}", opts.sides.cups_value()));

    if let Some(ori) = opts.orientation.cups_value() {
        args.push("-o".to_string());
        args.push(format!("orientation-requested={ori}"));
    }

    let media = match &opts.media_raw {
        Some(raw) => raw.clone(),
        None => opts.paper.cups_media(),
    };
    args.push("-o".to_string());
    args.push(format!("media={media}"));

    if let Some(ref mt) = opts.media_type {
        args.push("-o".to_string());
        args.push(format!("media-type={mt}"));
    }

    let pr = opts.page_ranges.trim();
    if !pr.is_empty() {
        let compact: String = pr.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        args.push("-o".to_string());
        args.push(format!("page-ranges={compact}"));
    }

    if opts.fit_to_page {
        args.push("-o".to_string());
        args.push("fit-to-page".to_string());
    }

    if opts.borderless {
        for margin_key in [
            "media-left-margin=0",
            "media-right-margin=0",
            "media-top-margin=0",
            "media-bottom-margin=0",
        ] {
            args.push("-o".to_string());
            args.push(margin_key.to_string());
        }
    } else if let Some(pt) = opts.page_margins_pt {
        let pt_c = pt.min(500);
        for key in ["page-left", "page-right", "page-top", "page-bottom"] {
            args.push("-o".to_string());
            args.push(format!("{key}={pt_c}"));
        }
    }

    args.push("-o".to_string());
    args.push(if opts.collate {
        "collate=true".to_string()
    } else {
        "collate=false".to_string()
    });

    if opts.scale_pct != 100 {
        args.push("-o".to_string());
        args.push(format!("scaling={}", opts.scale_pct));
    }

    for (k, v) in &opts.extra_opts {
        args.push("-o".to_string());
        args.push(format!("{k}={v}"));
    }

    if let Some(path) = file_path {
        args.push("--".to_string());
        args.push(path.to_string());
    }

    Ok(args)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PagePlacement {
    pub x_mm: f32,
    pub y_mm: f32,
    pub w_mm: f32,
    pub h_mm: f32,
    pub rotation_deg: u16,
    pub margin_mm: f32,
}

impl Default for PagePlacement {
    fn default() -> Self {
        Self {
            x_mm: 10.0,
            y_mm: 10.0,
            w_mm: 190.0,
            h_mm: 277.0,
            rotation_deg: 0,
            margin_mm: 10.0,
        }
    }
}

impl PagePlacement {
    pub fn from_fit(paper_w: f32, paper_h: f32, img_w: u32, img_h: u32, margin_mm: f32) -> Self {
        let mut p = Self {
            x_mm: 0.0,
            y_mm: 0.0,
            w_mm: 0.0,
            h_mm: 0.0,
            rotation_deg: 0,
            margin_mm: if margin_mm.is_finite() {
                margin_mm.max(0.0)
            } else {
                0.0
            },
        };
        p.apply_preset(AlignPreset::Fit, paper_w, paper_h, img_w, img_h);
        p
    }

    #[inline(always)]
    pub const fn normalized_rotation(self) -> u16 {
        ((self.rotation_deg / 90) % 4) * 90
    }

    pub fn apply_preset(
        &mut self,
        preset: AlignPreset,
        paper_w: f32,
        paper_h: f32,
        img_w: u32,
        img_h: u32,
    ) {
        if !paper_w.is_finite()
            || !paper_h.is_finite()
            || paper_w <= 0.0
            || paper_h <= 0.0
            || img_w == 0
            || img_h == 0
        {
            return;
        }
        let rot = self.normalized_rotation();
        self.rotation_deg = rot;
        let (eff_w, eff_h) = if rot == 90 || rot == 270 {
            (img_h as f32, img_w as f32)
        } else {
            (img_w as f32, img_h as f32)
        };

        let margin = if self.margin_mm.is_finite() {
            self.margin_mm
                .max(0.0)
                .min((paper_w.min(paper_h) * 0.45).max(0.0))
        } else {
            0.0
        };
        let avail_w = (paper_w - 2.0 * margin).max(1.0);
        let avail_h = (paper_h - 2.0 * margin).max(1.0);

        let compute_fit = || {
            let s = (avail_w / eff_w).min(avail_h / eff_h);
            (eff_w * s, eff_h * s)
        };

        match preset {
            AlignPreset::Fit => {
                let (w, h) = compute_fit();
                self.w_mm = w;
                self.h_mm = h;
                self.x_mm = (paper_w - w) * 0.5;
                self.y_mm = (paper_h - h) * 0.5;
            }
            AlignPreset::Fill => {
                let s = (avail_w / eff_w).max(avail_h / eff_h);
                self.w_mm = eff_w * s;
                self.h_mm = eff_h * s;
                self.x_mm = (paper_w - self.w_mm) * 0.5;
                self.y_mm = (paper_h - self.h_mm) * 0.5;
            }
            AlignPreset::Center
            | AlignPreset::TopLeft
            | AlignPreset::TopRight
            | AlignPreset::BottomLeft
            | AlignPreset::BottomRight => {
                if !self.w_mm.is_finite()
                    || !self.h_mm.is_finite()
                    || self.w_mm <= 0.0
                    || self.h_mm <= 0.0
                {
                    let (w, h) = compute_fit();
                    self.w_mm = w;
                    self.h_mm = h;
                }
                match preset {
                    AlignPreset::Center => {
                        self.x_mm = (paper_w - self.w_mm) * 0.5;
                        self.y_mm = (paper_h - self.h_mm) * 0.5;
                    }
                    AlignPreset::TopLeft => {
                        self.x_mm = margin;
                        self.y_mm = margin;
                    }
                    AlignPreset::TopRight => {
                        self.x_mm = paper_w - margin - self.w_mm;
                        self.y_mm = margin;
                    }
                    AlignPreset::BottomLeft => {
                        self.x_mm = margin;
                        self.y_mm = paper_h - margin - self.h_mm;
                    }
                    AlignPreset::BottomRight => {
                        self.x_mm = paper_w - margin - self.w_mm;
                        self.y_mm = paper_h - margin - self.h_mm;
                    }
                    AlignPreset::Fit | AlignPreset::Fill => {}
                }
            }
        }
    }

    pub fn page_rect_in_canvas(
        canvas_rect: Rect,
        paper_w: f32,
        paper_h: f32,
        pad_px: i32,
    ) -> Rect {
        if canvas_rect.is_empty()
            || !paper_w.is_finite()
            || !paper_h.is_finite()
            || paper_w <= 0.0
            || paper_h <= 0.0
        {
            return Rect::ZERO;
        }
        let pad = pad_px.max(0);
        let avail_w = canvas_rect.w.saturating_sub(pad.saturating_mul(2));
        let avail_h = canvas_rect.h.saturating_sub(pad.saturating_mul(2));
        if avail_w <= 0 || avail_h <= 0 {
            return Rect::ZERO;
        }
        let scale = (avail_w as f32 / paper_w).min(avail_h as f32 / paper_h);
        let pw = (paper_w * scale).round().max(1.0) as i32;
        let ph = (paper_h * scale).round().max(1.0) as i32;
        let pw = pw.min(avail_w);
        let ph = ph.min(avail_h);
        let x = canvas_rect.x + (canvas_rect.w - pw) / 2;
        let y = canvas_rect.y + (canvas_rect.h - ph) / 2;
        Rect::new(x, y, pw, ph)
    }

    pub fn placement_to_screen(&self, page_rect: Rect, paper_w: f32, paper_h: f32) -> Rect {
        if page_rect.is_empty()
            || !paper_w.is_finite()
            || !paper_h.is_finite()
            || paper_w <= 0.0
            || paper_h <= 0.0
            || !self.x_mm.is_finite()
            || !self.y_mm.is_finite()
            || !self.w_mm.is_finite()
            || !self.h_mm.is_finite()
        {
            return Rect::ZERO;
        }
        let sx = page_rect.w as f32 / paper_w;
        let sy = page_rect.h as f32 / paper_h;
        let x = page_rect.x + (self.x_mm * sx).round() as i32;
        let y = page_rect.y + (self.y_mm * sy).round() as i32;
        let w = (self.w_mm * sx).round().max(1.0) as i32;
        let h = (self.h_mm * sy).round().max(1.0) as i32;
        Rect::new(x, y, w, h)
    }

    pub fn drag_by_screen_px(
        &mut self,
        dx: i32,
        dy: i32,
        page_rect: Rect,
        paper_w: f32,
        paper_h: f32,
        snap_center: bool,
    ) {
        if page_rect.is_empty()
            || !paper_w.is_finite()
            || !paper_h.is_finite()
            || paper_w <= 0.0
            || paper_h <= 0.0
        {
            return;
        }
        let mm_per_px_x = paper_w / page_rect.w as f32;
        let mm_per_px_y = paper_h / page_rect.h as f32;
        self.x_mm += dx as f32 * mm_per_px_x;
        self.y_mm += dy as f32 * mm_per_px_y;

        if snap_center {
            let snap_x = (4.0 * mm_per_px_x).max(2.0);
            let snap_y = (4.0 * mm_per_px_y).max(2.0);
            let center_x = (paper_w - self.w_mm) * 0.5;
            let center_y = (paper_h - self.h_mm) * 0.5;
            if (self.x_mm - center_x).abs() <= snap_x {
                self.x_mm = center_x;
            }
            if (self.y_mm - center_y).abs() <= snap_y {
                self.y_mm = center_y;
            }
        }
    }

    pub fn zoom_around_center(&mut self, factor: f32, paper_w: f32, paper_h: f32) {
        if !factor.is_finite()
            || factor <= 0.0
            || !paper_w.is_finite()
            || !paper_h.is_finite()
            || paper_w <= 0.0
            || paper_h <= 0.0
            || self.w_mm <= 0.0
            || self.h_mm <= 0.0
        {
            return;
        }
        let cx = self.x_mm + self.w_mm * 0.5;
        let cy = self.y_mm + self.h_mm * 0.5;
        let min_side = 5.0f32;
        let max_side = paper_w.max(paper_h) * 4.0;
        let cur_min = self.w_mm.min(self.h_mm);
        let cur_max = self.w_mm.max(self.h_mm);
        let f_min = min_side / cur_min;
        let f_max = max_side / cur_max;
        let clamped_factor = if f_min <= f_max {
            factor.clamp(f_min, f_max)
        } else {
            1.0
        };
        self.w_mm *= clamped_factor;
        self.h_mm *= clamped_factor;
        self.x_mm = cx - self.w_mm * 0.5;
        self.y_mm = cy - self.h_mm * 0.5;
    }

    pub fn rotate_cw(&mut self) {
        let cx = self.x_mm + self.w_mm * 0.5;
        let cy = self.y_mm + self.h_mm * 0.5;
        self.rotation_deg = (self.normalized_rotation() + 90) % 360;
        core::mem::swap(&mut self.w_mm, &mut self.h_mm);
        self.x_mm = cx - self.w_mm * 0.5;
        self.y_mm = cy - self.h_mm * 0.5;
    }

    pub fn clamp_to_page(&mut self, paper_w: f32, paper_h: f32) {
        if !paper_w.is_finite() || !paper_h.is_finite() || paper_w <= 0.0 || paper_h <= 0.0 {
            return;
        }
        if self.w_mm <= paper_w {
            self.x_mm = self.x_mm.clamp(0.0, paper_w - self.w_mm);
        } else {
            self.x_mm = self.x_mm.clamp(paper_w - self.w_mm, 0.0);
        }
        if self.h_mm <= paper_h {
            self.y_mm = self.y_mm.clamp(0.0, paper_h - self.h_mm);
        } else {
            self.y_mm = self.y_mm.clamp(paper_h - self.h_mm, 0.0);
        }
    }
}

fn push_compact_f32(out: &mut String, v: f32) {
    let val = if !v.is_finite() || v.abs() < 1e-6 {
        0.0
    } else {
        v
    };
    let start = out.len();
    let _ = write!(out, "{val:.4}");
    if out[start..].contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
    if &out[start..] == "-0" {
        out.truncate(start);
        out.push('0');
    }
}

fn detect_jpeg_colorspace(jpeg: &[u8]) -> &'static str {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return "/DeviceRGB";
    }
    let mut i = 2usize;
    while i + 3 < jpeg.len() {
        while i < jpeg.len() && jpeg[i] != 0xFF {
            i += 1;
        }
        while i < jpeg.len() && jpeg[i] == 0xFF {
            i += 1;
        }
        if i >= jpeg.len() {
            break;
        }
        let marker = jpeg[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 1 >= jpeg.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([jpeg[i], jpeg[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > jpeg.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof && seg_len >= 8 {
            let components = jpeg[i + 7];
            return match components {
                1 => "/DeviceGray",
                4 => "/DeviceCMYK",
                _ => "/DeviceRGB",
            };
        }
        i += seg_len;
    }
    "/DeviceRGB"
}

fn pdf_cm_matrix(paper_h_mm: f32, placement: PagePlacement) -> [f32; 6] {
    let page_h_pt = mm_to_pt(paper_h_mm);
    let px = mm_to_pt(placement.x_mm);
    let pw = mm_to_pt(placement.w_mm);
    let ph = mm_to_pt(placement.h_mm);
    let py = page_h_pt - mm_to_pt(placement.y_mm + placement.h_mm);
    match placement.normalized_rotation() {
        90 => [0.0, -ph, pw, 0.0, px, py + ph],
        180 => [-pw, 0.0, 0.0, -ph, px + pw, py + ph],
        270 => [0.0, ph, -pw, 0.0, px + pw, py],
        _ => [pw, 0.0, 0.0, ph, px, py],
    }
}

struct PdfImageHeader<'a> {
    paper_w_mm: f32,
    paper_h_mm: f32,
    placement: PagePlacement,
    img_w: u32,
    img_h: u32,
    color_space: &'a str,
    filter: Option<&'a str>,
    stream_len: usize,
}

fn compose_single_image_pdf_with(
    hdr: &PdfImageHeader<'_>,
    write_stream: impl FnOnce(&mut [u8]),
) -> Vec<u8> {
    if !hdr.paper_w_mm.is_finite()
        || !hdr.paper_h_mm.is_finite()
        || hdr.paper_w_mm <= 0.0
        || hdr.paper_h_mm <= 0.0
        || hdr.img_w == 0
        || hdr.img_h == 0
        || hdr.stream_len == 0
    {
        return Vec::new();
    }

    let page_w_pt = mm_to_pt(hdr.paper_w_mm);
    let page_h_pt = mm_to_pt(hdr.paper_h_mm);
    let cm = pdf_cm_matrix(hdr.paper_h_mm, hdr.placement);

    let mut content = String::with_capacity(96);
    content.push_str("q\n");
    for (idx, val) in cm.iter().enumerate() {
        if idx > 0 {
            content.push(' ');
        }
        push_compact_f32(&mut content, *val);
    }
    content.push_str(" cm\n/Im0 Do\nQ\n");

    let mut page_dict = String::with_capacity(140);
    page_dict.push_str("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ");
    push_compact_f32(&mut page_dict, page_w_pt);
    page_dict.push(' ');
    push_compact_f32(&mut page_dict, page_h_pt);
    page_dict.push_str("] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>");

    let mut img_dict = String::with_capacity(160);
    let _ = write!(
        img_dict,
        "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} /BitsPerComponent 8",
        hdr.img_w, hdr.img_h, hdr.color_space
    );
    if let Some(f) = hdr.filter {
        let _ = write!(img_dict, " /Filter {f}");
    }
    let _ = write!(img_dict, " /Length {} >>", hdr.stream_len);

    let mut prefix = Vec::with_capacity(512);
    prefix.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = [0usize; 6];

    offsets[1] = prefix.len();
    prefix.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = prefix.len();
    prefix.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets[3] = prefix.len();
    prefix.extend_from_slice(b"3 0 obj\n");
    prefix.extend_from_slice(page_dict.as_bytes());
    prefix.extend_from_slice(b"\nendobj\n");

    offsets[4] = prefix.len();
    prefix.extend_from_slice(b"4 0 obj\n");
    prefix.extend_from_slice(img_dict.as_bytes());
    prefix.extend_from_slice(b"\nstream\n");

    let stream_start = prefix.len();
    let Some(stream_end) = stream_start.checked_add(hdr.stream_len) else {
        return Vec::new();
    };
    let Some(alloc_len) = stream_end.checked_add(512) else {
        return Vec::new();
    };

    let mut out = vec![0u8; alloc_len];
    out[..stream_start].copy_from_slice(&prefix);
    write_stream(&mut out[stream_start..stream_end]);
    out.truncate(stream_end);

    out.extend_from_slice(b"\nendstream\nendobj\n");

    offsets[5] = out.len();
    let mut obj5_hdr = String::with_capacity(48);
    let _ = write!(obj5_hdr, "5 0 obj\n<< /Length {} >>\nstream\n", content.len());
    out.extend_from_slice(obj5_hdr.as_bytes());
    out.extend_from_slice(content.as_bytes());
    out.extend_from_slice(b"endstream\nendobj\n");

    let xref_offset = out.len();
    let mut xref = String::with_capacity(256);
    xref.push_str("xref\n0 6\n0000000000 65535 f \n");
    for off in &offsets[1..] {
        let _ = writeln!(xref, "{off:010} 00000 n ");
    }
    let _ = write!(
        xref,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    out.extend_from_slice(xref.as_bytes());
    out
}

pub fn compose_jpeg_pdf(
    paper_w_mm: f32,
    paper_h_mm: f32,
    placement: PagePlacement,
    jpeg_bytes: &[u8],
    img_w: u32,
    img_h: u32,
) -> Vec<u8> {
    let cs = detect_jpeg_colorspace(jpeg_bytes);
    compose_single_image_pdf_with(
        &PdfImageHeader {
            paper_w_mm,
            paper_h_mm,
            placement,
            img_w,
            img_h,
            color_space: cs,
            filter: Some("/DCTDecode"),
            stream_len: jpeg_bytes.len(),
        },
        |dst| dst.copy_from_slice(jpeg_bytes),
    )
}

#[inline(always)]
fn composite_over_white(c: u8, a: u8) -> u8 {
    let a16 = a as u16;
    let w = (c as u16) * a16 + 255 * (255 - a16);
    ((w + 1 + (w >> 8)) >> 8) as u8
}

#[inline(always)]
fn pack_xrgb_chunk8(sc: &[u32; 8], dc: &mut [u8; 24]) {
    let q0 = (sc[0].swap_bytes() >> 8) as u64;
    let q1 = (sc[1].swap_bytes() >> 8) as u64;
    let q2 = (sc[2].swap_bytes() >> 8) as u64;
    let q3 = (sc[3].swap_bytes() >> 8) as u64;
    let q4 = (sc[4].swap_bytes() >> 8) as u64;
    let q5 = (sc[5].swap_bytes() >> 8) as u64;
    let q6 = (sc[6].swap_bytes() >> 8) as u64;
    let q7 = (sc[7].swap_bytes() >> 8) as u64;
    let u0 = q0 | (q1 << 24) | (q2 << 48);
    let u1 = (q2 >> 16) | (q3 << 8) | (q4 << 32) | (q5 << 56);
    let u2 = (q5 >> 8) | (q6 << 16) | (q7 << 40);
    dc[0..8].copy_from_slice(&u0.to_le_bytes());
    dc[8..16].copy_from_slice(&u1.to_le_bytes());
    dc[16..24].copy_from_slice(&u2.to_le_bytes());
}

#[inline(always)]
fn pack_rgba_opaque_chunk8(sc: &[u32; 8], dc: &mut [u8; 24]) {
    let q0 = (sc[0] & 0x00FF_FFFF) as u64;
    let q1 = (sc[1] & 0x00FF_FFFF) as u64;
    let q2 = (sc[2] & 0x00FF_FFFF) as u64;
    let q3 = (sc[3] & 0x00FF_FFFF) as u64;
    let q4 = (sc[4] & 0x00FF_FFFF) as u64;
    let q5 = (sc[5] & 0x00FF_FFFF) as u64;
    let q6 = (sc[6] & 0x00FF_FFFF) as u64;
    let q7 = (sc[7] & 0x00FF_FFFF) as u64;
    let u0 = q0 | (q1 << 24) | (q2 << 48);
    let u1 = (q2 >> 16) | (q3 << 8) | (q4 << 32) | (q5 << 56);
    let u2 = (q5 >> 8) | (q6 << 16) | (q7 << 40);
    dc[0..8].copy_from_slice(&u0.to_le_bytes());
    dc[8..16].copy_from_slice(&u1.to_le_bytes());
    dc[16..24].copy_from_slice(&u2.to_le_bytes());
}

#[inline]
fn pack_image_scanline_rgb(src: &[u32], dst: &mut [u8], fmt: ImgFmt) {
    let (src_chunks, src_rem) = src.as_chunks::<8>();
    let (dst_chunks, dst_rem) = dst.as_chunks_mut::<24>();
    let (rem_dst, _) = dst_rem.as_chunks_mut::<3>();
    match fmt {
        ImgFmt::Xrgb8888 => {
            for (sc, dc) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
                pack_xrgb_chunk8(sc, dc);
            }
            for (&p, dc) in src_rem.iter().zip(rem_dst.iter_mut()) {
                dc[0] = (p >> 16) as u8;
                dc[1] = (p >> 8) as u8;
                dc[2] = p as u8;
            }
        }
        ImgFmt::Argb8888 => {
            for (sc, dc) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
                let all_opaque =
                    (sc[0] & sc[1] & sc[2] & sc[3] & sc[4] & sc[5] & sc[6] & sc[7]) >= 0xFF00_0000;
                if all_opaque {
                    pack_xrgb_chunk8(sc, dc);
                } else {
                    let (px_dst, _) = dc.as_chunks_mut::<3>();
                    for (&p, out) in sc.iter().zip(px_dst.iter_mut()) {
                        let a = (p >> 24) as u8;
                        out[0] = composite_over_white((p >> 16) as u8, a);
                        out[1] = composite_over_white((p >> 8) as u8, a);
                        out[2] = composite_over_white(p as u8, a);
                    }
                }
            }
            for (&p, out) in src_rem.iter().zip(rem_dst.iter_mut()) {
                let a = (p >> 24) as u8;
                out[0] = composite_over_white((p >> 16) as u8, a);
                out[1] = composite_over_white((p >> 8) as u8, a);
                out[2] = composite_over_white(p as u8, a);
            }
        }
        ImgFmt::Rgba8888 => {
            for (sc, dc) in src_chunks.iter().zip(dst_chunks.iter_mut()) {
                let all_opaque =
                    (sc[0] & sc[1] & sc[2] & sc[3] & sc[4] & sc[5] & sc[6] & sc[7]) >= 0xFF00_0000;
                if all_opaque {
                    pack_rgba_opaque_chunk8(sc, dc);
                } else {
                    let (px_dst, _) = dc.as_chunks_mut::<3>();
                    for (&p, out) in sc.iter().zip(px_dst.iter_mut()) {
                        let a = (p >> 24) as u8;
                        out[0] = composite_over_white(p as u8, a);
                        out[1] = composite_over_white((p >> 8) as u8, a);
                        out[2] = composite_over_white((p >> 16) as u8, a);
                    }
                }
            }
            for (&p, out) in src_rem.iter().zip(rem_dst.iter_mut()) {
                let a = (p >> 24) as u8;
                out[0] = composite_over_white(p as u8, a);
                out[1] = composite_over_white((p >> 8) as u8, a);
                out[2] = composite_over_white((p >> 16) as u8, a);
            }
        }
    }
}

pub fn compose_image_pdf(
    paper_w_mm: f32,
    paper_h_mm: f32,
    placement: PagePlacement,
    img: &Image<'_>,
) -> Vec<u8> {
    if !img.is_valid() {
        return Vec::new();
    }
    let w = img.w as usize;
    let h = img.h as usize;
    let stride = img.stride as usize;
    let Some(row_bytes) = w.checked_mul(3) else {
        return Vec::new();
    };
    let Some(byte_len) = row_bytes.checked_mul(h) else {
        return Vec::new();
    };
    compose_single_image_pdf_with(
        &PdfImageHeader {
            paper_w_mm,
            paper_h_mm,
            placement,
            img_w: img.w as u32,
            img_h: img.h as u32,
            color_space: "/DeviceRGB",
            filter: None,
            stream_len: byte_len,
        },
        |dst| {
            for y in 0..h {
                let src_row = &img.px[y * stride..y * stride + w];
                let dst_row = &mut dst[y * row_bytes..(y + 1) * row_bytes];
                pack_image_scanline_rgb(src_row, dst_row, img.fmt);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct XorShift64(u64);
    impl XorShift64 {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        fn f32_range(&mut self, lo: f32, hi: f32) -> f32 {
            let u = ((self.next() >> 40) as f32) / ((1u32 << 24) as f32);
            lo + (hi - lo) * u
        }
    }

    fn verify_pdf_structure(pdf: &[u8]) {
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));

        let text = String::from_utf8_lossy(pdf);
        let sx_pos = text.rfind("startxref\n").expect("startxref missing");
        let after_sx = &text[sx_pos + "startxref\n".len()..];
        let xref_off: usize = after_sx
            .lines()
            .next()
            .expect("xref offset line")
            .trim()
            .parse()
            .expect("xref offset integer");

        assert!(pdf[xref_off..].starts_with(b"xref\n0 6\n"));
        let mut cursor = xref_off + b"xref\n0 6\n".len();
        let free_entry = &pdf[cursor..cursor + 20];
        assert_eq!(free_entry, b"0000000000 65535 f \n");
        cursor += 20;

        for obj_id in 1..=5 {
            let entry = &pdf[cursor..cursor + 20];
            assert_eq!(entry[10], b' ');
            assert_eq!(&entry[11..19], b"00000 n ");
            assert_eq!(entry[19], b'\n');
            let off_str = core::str::from_utf8(&entry[..10]).unwrap();
            let off: usize = off_str.parse().unwrap();
            let expected_hdr = format!("{obj_id} 0 obj\n");
            assert!(
                pdf[off..].starts_with(expected_hdr.as_bytes()),
                "object {obj_id} not found at xref offset {off}"
            );
            cursor += 20;
        }
        assert!(pdf[cursor..].starts_with(b"trailer\n<< /Size 6 /Root 1 0 R >>\n"));
    }

    #[test]
    fn paper_size_parsing_and_dimensions() {
        assert_eq!(PaperSize::parse("A4"), Some(PaperSize::A4));
        assert_eq!(PaperSize::parse("iso_a4_210x297mm"), Some(PaperSize::A4));
        assert_eq!(PaperSize::parse("A4.Borderless"), Some(PaperSize::A4));
        assert_eq!(PaperSize::parse("na_letter_8.5x11in"), Some(PaperSize::Letter));
        assert_eq!(PaperSize::parse("4x6"), Some(PaperSize::Photo4x6));
        assert_eq!(PaperSize::parse("5x7in"), Some(PaperSize::Photo5x7));
        assert_eq!(PaperSize::parse("F4"), Some(PaperSize::F4));
        assert_eq!(PaperSize::parse("om_folio_210x330mm"), Some(PaperSize::F4));
        assert_eq!(
            PaperSize::parse("Custom.120x180mm"),
            Some(PaperSize::Custom(120.0, 180.0))
        );
        assert_eq!(PaperSize::parse("Custom.0x100mm"), None);
        assert_eq!(PaperSize::parse("Custom.-10x100mm"), None);
        assert_eq!(PaperSize::parse(""), None);

        assert_eq!(
            PaperSize::A4.dimensions_mm(Orientation::Portrait),
            (210.0, 297.0)
        );
        assert_eq!(
            PaperSize::A4.dimensions_mm(Orientation::Landscape),
            (297.0, 210.0)
        );
        assert_eq!(PaperSize::Custom(100.0, 150.5).cups_media(), "Custom.100x150.5mm");
    }

    #[test]
    fn parse_lpstat_p_and_d() {
        let out = "\
printer HP_LaserJet is idle.  enabled since Tue 24 Dec 2026 10:00:00 AM UTC
\tReady to print
printer Epson_L3110 now printing Epson_L3110-42.  enabled since Tue 24 Dec 2026 10:01:00 AM UTC
printer PDF_Virtual disabled since Tue 24 Dec 2026 09:00:00 AM UTC -
\tPaused
system default destination: Epson_L3110
";
        let mut printers = parse_lpstat_p(out);
        assert_eq!(printers.len(), 3);
        assert_eq!(printers[0].name, "HP_LaserJet");
        assert_eq!(printers[0].state, PrinterState::Idle);
        assert!(printers[0].info.contains("Ready to print"));
        assert_eq!(printers[1].name, "Epson_L3110");
        assert_eq!(printers[1].state, PrinterState::Printing);
        assert_eq!(printers[2].name, "PDF_Virtual");
        assert_eq!(printers[2].state, PrinterState::Disabled);
        assert!(printers[2].info.contains("Paused"));

        let def = parse_lpstat_d(out);
        assert_eq!(def.as_deref(), Some("Epson_L3110"));
        apply_default_printer(&mut printers, def.as_deref());
        assert!(!printers[0].is_default);
        assert!(printers[1].is_default);
        assert!(!printers[2].is_default);

        assert_eq!(parse_lpstat_d("no system default destination\n"), None);
    }

    #[test]
    fn parse_lpoptions_l_standard() {
        let out = "\
PageSize/Media Size: Letter Legal *A4 A5 Custom.WIDTHxHEIGHT
Duplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble
ColorModel/Color Mode: Gray *RGB
SimpleOpt: *On Off
malformed line without colon
";
        let opts = parse_lpoptions_l(out);
        assert_eq!(opts.len(), 4);
        assert_eq!(opts[0].key, "PageSize");
        assert_eq!(opts[0].label, "Media Size");
        assert_eq!(opts[0].default_val, "A4");
        assert_eq!(opts[0].choices.len(), 5);
        assert_eq!(opts[1].key, "Duplex");
        assert_eq!(opts[1].default_val, "None");
        assert_eq!(opts[2].default_val, "RGB");
        assert_eq!(opts[3].key, "SimpleOpt");
        assert_eq!(opts[3].label, "SimpleOpt");
    }

    #[test]
    fn parse_lpq_output_with_spaces_and_multi_printer() {
        let out = "\
HP_LaserJet is ready and printing
Rank    Owner   Job     File(s)                         Total Size
active  ikaye   42      holiday photo 2026.jpg          102400 bytes
1st     ikaye   43      (standard input)                2048 bytes

Epson_L3110 is ready
no entries
";
        let jobs = parse_lpq_output(out, None);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].id, "42");
        assert_eq!(jobs[0].printer, "HP_LaserJet");
        assert_eq!(jobs[0].title, "holiday photo 2026.jpg");
        assert_eq!(jobs[0].state, "active");
        assert_eq!(jobs[0].size_bytes, 102400);
        assert_eq!(jobs[1].id, "43");
        assert_eq!(jobs[1].title, "(standard input)");
        assert_eq!(jobs[1].size_bytes, 2048);

        assert_eq!(
            parse_lp_job_id("request id is HP_LaserJet-42 (1 file(s))\n"),
            Some("HP_LaserJet-42".to_string())
        );
    }

    #[test]
    fn validation_rejects_injection_and_control_chars() {
        assert!(validate_printer_name("-evil").is_err());
        assert!(validate_printer_name("hp\nlaser").is_err());
        assert!(validate_printer_name("hp\0laser").is_err());
        assert!(validate_printer_name("hp laser").is_err());
        assert!(validate_printer_name("hp/laser").is_err());
        assert!(validate_printer_name("HP_LaserJet-2026").is_ok());

        assert!(validate_job_id("-a").is_err());
        assert!(validate_job_id("no-digits").is_err());
        assert!(validate_job_id("HP_LaserJet-42").is_ok());
        assert!(validate_job_id("42").is_ok());

        assert!(validate_page_ranges("").is_ok());
        assert!(validate_page_ranges("1, 3-5, 10").is_ok());
        assert!(validate_page_ranges("0").is_err());
        assert!(validate_page_ranges("5-3").is_err());
        assert!(validate_page_ranges("1,,2").is_err());
        assert!(validate_page_ranges("1-a").is_err());
        assert!(validate_page_ranges("1\n2").is_err());

        assert!(validate_option_pair("-o", "val").is_err());
        assert!(validate_option_pair("key=bad", "val").is_err());
        assert!(validate_option_pair("media", "A4\0").is_err());
        assert!(validate_option_pair("InputSlot", "Tray1").is_ok());

        let mut opts = PrintOptions {
            printer: "HP_LaserJet".to_string(),
            copies: 2,
            quality: PrintQuality::High,
            color_mode: ColorMode::Monochrome,
            sides: DuplexMode::TwoSidedLongEdge,
            orientation: Orientation::Landscape,
            paper: PaperSize::A4,
            media_raw: None,
            media_type: Some("photographic-glossy".to_string()),
            page_ranges: "1, 3-5".to_string(),
            fit_to_page: true,
            borderless: true,
            collate: true,
            scale_pct: 95,
            page_margins_pt: None,
            extra_opts: vec![("InputSlot".to_string(), "Tray2".to_string())],
        };
        let args = build_lp_args(&opts, "My Doc", Some("-leading-dash.pdf")).unwrap();
        let dd_idx = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[dd_idx + 1], "-leading-dash.pdf");
        assert!(args.contains(&"page-ranges=1,3-5".to_string()));
        assert!(args.contains(&"media-type=photographic-glossy".to_string()));
        assert!(args.contains(&"fit-to-page".to_string()));
        assert!(args.contains(&"media-left-margin=0".to_string()));
        assert!(args.contains(&"InputSlot=Tray2".to_string()));
        opts.borderless = false;
        opts.page_margins_pt = Some(28);
        let args_m = build_lp_args(&opts, "My Doc", None).unwrap();
        assert!(args_m.contains(&"page-left=28".to_string()));
        assert!(args_m.contains(&"page-bottom=28".to_string()));

        opts.copies = 0;
        assert!(build_lp_args(&opts, "Doc", None).is_err());
        opts.copies = 1000;
        assert!(build_lp_args(&opts, "Doc", None).is_err());
        opts.copies = 1;
        assert!(build_lp_args(&opts, "bad\ntitle", None).is_err());
        assert!(build_lp_args(&opts, "ok", Some("a\0b")).is_err());
    }

    #[test]
    fn placement_layout_presets_drag_zoom_rotate_clamp() {
        let canvas = Rect::new(20, 40, 600, 500);
        let page = PagePlacement::page_rect_in_canvas(canvas, 210.0, 297.0, 16);
        assert!(page.w > 0 && page.h > 0);
        assert!(page.x >= canvas.x + 16);
        assert!(page.y >= canvas.y + 16);
        assert!(page.x + page.w <= canvas.x + canvas.w - 16);
        assert!(page.y + page.h <= canvas.y + canvas.h - 16);

        let mut p = PagePlacement::from_fit(210.0, 297.0, 2000, 1000, 10.0);
        assert!((p.w_mm - 190.0).abs() < 1e-3);
        assert!((p.h_mm - 95.0).abs() < 1e-3);
        assert!((p.x_mm - 10.0).abs() < 1e-3);
        assert!((p.y_mm - 101.0).abs() < 1e-3);

        let sr = p.placement_to_screen(page, 210.0, 297.0);
        assert!(sr.x >= page.x && sr.y >= page.y);

        p.apply_preset(AlignPreset::TopLeft, 210.0, 297.0, 2000, 1000);
        assert!((p.x_mm - 10.0).abs() < 1e-3);
        assert!((p.y_mm - 10.0).abs() < 1e-3);

        p.apply_preset(AlignPreset::BottomRight, 210.0, 297.0, 2000, 1000);
        assert!((p.x_mm - 10.0).abs() < 1e-3);
        assert!((p.y_mm - (297.0 - 10.0 - 95.0)).abs() < 1e-3);

        let cx_before = p.x_mm + p.w_mm * 0.5;
        let cy_before = p.y_mm + p.h_mm * 0.5;
        p.zoom_around_center(0.5, 210.0, 297.0);
        assert!((p.x_mm + p.w_mm * 0.5 - cx_before).abs() < 1e-3);
        assert!((p.y_mm + p.h_mm * 0.5 - cy_before).abs() < 1e-3);

        p.rotate_cw();
        assert_eq!(p.rotation_deg, 90);
        assert!((p.x_mm + p.w_mm * 0.5 - cx_before).abs() < 1e-3);
        assert!((p.y_mm + p.h_mm * 0.5 - cy_before).abs() < 1e-3);

        p.apply_preset(AlignPreset::Center, 210.0, 297.0, 2000, 1000);
        let center_x = p.x_mm;
        p.drag_by_screen_px(1, 0, page, 210.0, 297.0, true);
        assert!((p.x_mm - center_x).abs() < 1e-3);

        p.x_mm = -500.0;
        p.y_mm = 900.0;
        p.clamp_to_page(210.0, 297.0);
        assert!(p.x_mm >= 0.0 && p.x_mm + p.w_mm <= 210.0 + 1e-3);
        assert!(p.y_mm >= 0.0 && p.y_mm + p.h_mm <= 297.0 + 1e-3);
    }

    #[test]
    fn compose_jpeg_and_image_pdf_valid_xref_and_rotations() {
        let mut fake_jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x10, 0x00, 0x20, 0x03];
        fake_jpeg.extend_from_slice(&[0u8; 9]);
        fake_jpeg.extend_from_slice(&[0xFF, 0xD9]);

        for rot in [0u16, 90, 180, 270] {
            let placement = PagePlacement {
                x_mm: 20.0,
                y_mm: 30.0,
                w_mm: 100.0,
                h_mm: 80.0,
                rotation_deg: rot,
                margin_mm: 10.0,
            };
            let pdf = compose_jpeg_pdf(210.0, 297.0, placement, &fake_jpeg, 32, 16);
            verify_pdf_structure(&pdf);
            let txt = String::from_utf8_lossy(&pdf);
            assert!(txt.contains("/Filter /DCTDecode"));
            assert!(txt.contains("/ColorSpace /DeviceRGB"));
            assert!(pdf.windows(fake_jpeg.len()).any(|w| w == fake_jpeg.as_slice()));

            let m = pdf_cm_matrix(297.0, placement);
            let det = m[0] * m[3] - m[1] * m[2];
            assert!(det > 0.0, "rotation {rot} must preserve orientation");
            let px = mm_to_pt(placement.x_mm);
            let py = mm_to_pt(297.0) - mm_to_pt(placement.y_mm + placement.h_mm);
            let pw = mm_to_pt(placement.w_mm);
            let ph = mm_to_pt(placement.h_mm);
            for (u, v) in [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let x = m[0] * u + m[2] * v + m[4];
                let y = m[1] * u + m[3] * v + m[5];
                assert!(x >= px - 1e-3 && x <= px + pw + 1e-3);
                assert!(y >= py - 1e-3 && y <= py + ph + 1e-3);
            }
        }

        let mut gray_jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x04, 0x00, 0x04, 0x01];
        gray_jpeg.extend_from_slice(&[0u8; 3]);
        gray_jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let gpdf = compose_jpeg_pdf(210.0, 297.0, PagePlacement::default(), &gray_jpeg, 4, 4);
        verify_pdf_structure(&gpdf);
        assert!(String::from_utf8_lossy(&gpdf).contains("/ColorSpace /DeviceGray"));

        let px = [
            0x80FF_0000u32, 0x0000_FF00, 0xDEAD_BEEF,
            0xFF00_00FF, 0xFFFF_FFFF, 0xDEAD_BEEF,
        ];
        let img = Image::new(&px, 2, 2, 3, ImgFmt::Argb8888);
        let pdf = compose_image_pdf(210.0, 297.0, PagePlacement::default(), &img);
        verify_pdf_structure(&pdf);
        let expected_rgb = [
            255u8, 127, 127,
            255, 255, 255,
            0, 0, 255,
            255, 255, 255,
        ];
        assert!(pdf.windows(expected_rgb.len()).any(|w| w == expected_rgb));

        let rgba_px = [0xFF33_2211u32];
        let rgba_img = Image::new(&rgba_px, 1, 1, 1, ImgFmt::Rgba8888);
        let rpdf = compose_image_pdf(100.0, 100.0, PagePlacement::default(), &rgba_img);
        verify_pdf_structure(&rpdf);
        assert!(rpdf.windows(3).any(|w| w == [0x11, 0x22, 0x33]));

        let xrgb_px = [0x0011_2233u32];
        let xrgb_img = Image::new(&xrgb_px, 1, 1, 1, ImgFmt::Xrgb8888);
        let xpdf = compose_image_pdf(100.0, 100.0, PagePlacement::default(), &xrgb_img);
        verify_pdf_structure(&xpdf);
        assert!(xpdf.windows(3).any(|w| w == [0x11, 0x22, 0x33]));
    }

    #[test]
    fn deterministic_fuzz_parsers_and_layout() {
        let mut rng = XorShift64(0x9E37_79B9_7F4A_7C15);
        for _ in 0..256 {
            let len = (rng.next() % 96) as usize;
            let mut s = String::with_capacity(len);
            for _ in 0..len {
                let b = (rng.next() % 96) as u8;
                let ch = if b < 6 { '\n' } else if b < 10 { '\t' } else { (b + 26) as char };
                s.push(ch);
            }
            let _ = parse_lpstat_p(&s);
            let _ = parse_lpstat_d(&s);
            let _ = parse_lpstat_o(&s);
            let _ = parse_lpoptions_l(&s);
            let _ = parse_lpq_output(&s, None);
            let _ = PaperSize::parse(&s);
            let _ = validate_page_ranges(&s);
            let _ = validate_printer_name(&s);
            let _ = validate_job_id(&s);
        }

        for _ in 0..128 {
            let pw = rng.f32_range(50.0, 500.0);
            let ph = rng.f32_range(50.0, 500.0);
            let iw = (rng.next() % 4000 + 1) as u32;
            let ih = (rng.next() % 4000 + 1) as u32;
            let margin = rng.f32_range(0.0, 30.0);
            let mut p = PagePlacement::from_fit(pw, ph, iw, ih, margin);
            for preset in AlignPreset::ALL {
                p.apply_preset(preset, pw, ph, iw, ih);
                assert!(p.x_mm.is_finite() && p.y_mm.is_finite());
                assert!(p.w_mm.is_finite() && p.h_mm.is_finite() && p.w_mm > 0.0 && p.h_mm > 0.0);
            }
            p.rotate_cw();
            p.zoom_around_center(rng.f32_range(0.2, 3.0), pw, ph);
            p.clamp_to_page(pw, ph);
            let pdf = compose_jpeg_pdf(pw, ph, p, &[0xFF, 0xD8, 0xFF, 0xD9], iw, ih);
            verify_pdf_structure(&pdf);
        }
    }

    #[test]
    fn paper_size_new_presets_and_enum_indices() {
        assert_eq!(PaperSize::parse("A6"), Some(PaperSize::A6));
        assert_eq!(PaperSize::parse("iso_a6_105x148mm"), Some(PaperSize::A6));
        assert_eq!(PaperSize::A6.dimensions_mm(Orientation::Portrait), (105.0, 148.0));
        assert_eq!(PaperSize::A6.pwg_media_name(), Some("iso_a6_105x148mm"));

        assert_eq!(PaperSize::parse("B5"), Some(PaperSize::B5));
        assert_eq!(PaperSize::parse("iso_b5_176x250mm"), Some(PaperSize::B5));
        assert_eq!(PaperSize::B5.dimensions_mm(Orientation::Portrait), (176.0, 250.0));
        assert_eq!(PaperSize::B5.pwg_media_name(), Some("iso_b5_176x250mm"));

        assert_eq!(PaperSize::parse("Tabloid"), Some(PaperSize::Tabloid));
        assert_eq!(PaperSize::parse("na_ledger_11x17in"), Some(PaperSize::Tabloid));
        assert_eq!(PaperSize::Tabloid.dimensions_mm(Orientation::Portrait), (279.4, 431.8));
        assert_eq!(PaperSize::Tabloid.pwg_media_name(), Some("na_ledger_11x17in"));

        for (i, &p) in PaperSize::ALL_PRESETS.iter().enumerate() {
            assert_eq!(p.index(), Some(i));
            assert_eq!(PaperSize::from_index(i), Some(p));
            assert_eq!(PaperSize::LABELS[i], p.label());
        }
        assert_eq!(PaperSize::Custom(100.0, 100.0).index(), None);
        assert_eq!(PaperSize::from_index(PaperSize::ALL_PRESETS.len()), None);

        for (i, &q) in PrintQuality::ALL.iter().enumerate() {
            assert_eq!(q.index(), i);
            assert_eq!(PrintQuality::from_index(i), Some(q));
            assert_eq!(PrintQuality::LABELS[i], q.label());
        }
        for (i, &c) in ColorMode::ALL.iter().enumerate() {
            assert_eq!(c.index(), i);
            assert_eq!(ColorMode::from_index(i), Some(c));
            assert_eq!(ColorMode::LABELS[i], c.label());
        }
        for (i, &d) in DuplexMode::ALL.iter().enumerate() {
            assert_eq!(d.index(), i);
            assert_eq!(DuplexMode::from_index(i), Some(d));
            assert_eq!(DuplexMode::LABELS[i], d.label());
        }
        for (i, &o) in Orientation::ALL.iter().enumerate() {
            assert_eq!(o.index(), i);
            assert_eq!(Orientation::from_index(i), Some(o));
            assert_eq!(Orientation::LABELS[i], o.label());
        }
        for (i, &a) in AlignPreset::ALL.iter().enumerate() {
            assert_eq!(a.index(), i);
            assert_eq!(AlignPreset::from_index(i), Some(a));
            assert_eq!(AlignPreset::LABELS[i], a.label());
        }

        assert_eq!(Orientation::parse("auto"), Some(Orientation::Auto));
        assert_eq!(Orientation::Auto.cups_value(), None);
        let opts = PrintOptions {
            orientation: Orientation::Auto,
            ..PrintOptions::default()
        };
        let args = build_lp_args(&opts, "AutoDoc", None).unwrap();
        assert!(!args.iter().any(|a| a.starts_with("orientation-requested=")));
    }

    #[test]
    fn parse_lpstat_o_handles_hyphenated_printers() {
        let out = "\
HP_LaserJet-42          ikaye             1024   Tue 24 Dec 2026 10:00:00 AM UTC
My-Office-Printer-109   alice            24576   Tue 24 Dec 2026 10:01:00 AM UTC
\tstatus continuation line
badline without dash
bad-notnum              bob               1024   Tue 24 Dec 2026
";
        let jobs = parse_lpstat_o(out);
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].id, "HP_LaserJet-42");
        assert_eq!(jobs[0].printer, "HP_LaserJet");
        assert_eq!(jobs[0].title, "ikaye");
        assert_eq!(jobs[0].size_bytes, 1024);
        assert_eq!(jobs[1].id, "My-Office-Printer-109");
        assert_eq!(jobs[1].printer, "My-Office-Printer");
        assert_eq!(jobs[1].title, "alice");
        assert_eq!(jobs[1].size_bytes, 24576);
    }

    #[test]
    fn compose_image_pdf_pack_matches_scalar_all_formats_and_widths() {
        for fmt in [ImgFmt::Xrgb8888, ImgFmt::Argb8888, ImgFmt::Rgba8888] {
            for w in [1usize, 7, 8, 9, 17] {
                let h = 3usize;
                let stride = w + 2;
                let mut px = vec![0xDEAD_BEEFu32; h * stride];
                let mut expected = Vec::with_capacity(w * h * 3);
                for y in 0..h {
                    for x in 0..w {
                        let a = if y == 0 { 0xFF } else { ((x * 37 + y * 53) & 0xFF) as u8 };
                        let r = ((x * 19 + 11) & 0xFF) as u8;
                        let g = ((y * 71 + x * 7) & 0xFF) as u8;
                        let b = ((x * 29 + y * 13 + 3) & 0xFF) as u8;
                        let word = match fmt {
                            ImgFmt::Xrgb8888 => ((r as u32) << 16) | ((g as u32) << 8) | (b as u32),
                            ImgFmt::Argb8888 => {
                                ((a as u32) << 24)
                                    | ((r as u32) << 16)
                                    | ((g as u32) << 8)
                                    | (b as u32)
                            }
                            ImgFmt::Rgba8888 => {
                                ((a as u32) << 24)
                                    | ((b as u32) << 16)
                                    | ((g as u32) << 8)
                                    | (r as u32)
                            }
                        };
                        px[y * stride + x] = word;
                        if fmt == ImgFmt::Xrgb8888 {
                            expected.push(r);
                            expected.push(g);
                            expected.push(b);
                        } else {
                            expected.push(composite_over_white(r, a));
                            expected.push(composite_over_white(g, a));
                            expected.push(composite_over_white(b, a));
                        }
                    }
                }
                let img = Image::new(&px, w as i32, h as i32, stride as i32, fmt);
                let pdf = compose_image_pdf(210.0, 297.0, PagePlacement::default(), &img);
                verify_pdf_structure(&pdf);
                let marker = b"\nstream\n";
                let pos = pdf
                    .windows(marker.len())
                    .position(|win| win == marker)
                    .unwrap()
                    + marker.len();
                assert_eq!(&pdf[pos..pos + expected.len()], expected.as_slice());
            }
        }
    }
}
