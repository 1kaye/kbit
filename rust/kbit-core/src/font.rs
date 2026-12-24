use crate::color::{div255, rgb_to_xrgb};
use crate::types::{FONT_H, FONT_W, FontBackend, TextStyle, clamp_font_scale};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const FONT8X16: [[u8; 16]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x66, 0x66, 0x66, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x24, 0x24, 0x7E, 0x24, 0x24, 0x24, 0x7E, 0x24, 0x24, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x3C, 0x5A, 0x58, 0x38, 0x1C, 0x1A, 0x5A, 0x3C, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x62, 0x64, 0x08, 0x08, 0x10, 0x10, 0x20, 0x26, 0x46, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x38, 0x44, 0x44, 0x38, 0x38, 0x4C, 0x44, 0x48, 0x36, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x0C, 0x18, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x5A, 0x3C, 0x5A, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x30, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x02, 0x04, 0x04, 0x08, 0x08, 0x10, 0x10, 0x20, 0x20, 0x40, 0x40, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x46, 0x4A, 0x52, 0x62, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x38, 0x58, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x02, 0x02, 0x1C, 0x02, 0x02, 0x02, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x04, 0x0C, 0x14, 0x24, 0x44, 0x44, 0x7E, 0x04, 0x04, 0x04, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x02, 0x02, 0x02, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x1C, 0x20, 0x40, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x42, 0x02, 0x04, 0x04, 0x08, 0x08, 0x10, 0x10, 0x10, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x3E, 0x02, 0x02, 0x04, 0x08, 0x30, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00, 0x18, 0x18, 0x18, 0x30, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x04, 0x08, 0x10, 0x20, 0x40, 0x20, 0x10, 0x08, 0x04, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x40, 0x20, 0x10, 0x08, 0x04, 0x08, 0x10, 0x20, 0x40, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x04, 0x08, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x4E, 0x52, 0x52, 0x52, 0x4E, 0x40, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x7C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x78, 0x44, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x44, 0x78, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x40, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x40, 0x40, 0x4E, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x1E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x44, 0x44, 0x38, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x44, 0x48, 0x50, 0x60, 0x50, 0x48, 0x44, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x66, 0x5A, 0x5A, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x62, 0x62, 0x52, 0x52, 0x4A, 0x4A, 0x46, 0x46, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x4A, 0x44, 0x3A, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x7C, 0x48, 0x44, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x40, 0x3C, 0x02, 0x02, 0x02, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x24, 0x24, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x5A, 0x5A, 0x66, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x24, 0x24, 0x18, 0x18, 0x24, 0x24, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x24, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x7E, 0x02, 0x04, 0x04, 0x08, 0x10, 0x20, 0x20, 0x40, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x3C, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x30, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x40, 0x20, 0x20, 0x10, 0x10, 0x08, 0x08, 0x04, 0x04, 0x02, 0x02, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x3C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x24, 0x42, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x00, 0x00],
    [0x00, 0x00, 0x30, 0x18, 0x0C, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x40, 0x40, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x7C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x42, 0x40, 0x40, 0x40, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x02, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x7E, 0x40, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x0E, 0x10, 0x10, 0x7C, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x42, 0x42, 0x42, 0x42, 0x3E, 0x02, 0x42, 0x3C, 0x00],
    [0x00, 0x00, 0x00, 0x40, 0x40, 0x40, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x06, 0x06, 0x00, 0x0E, 0x06, 0x06, 0x06, 0x06, 0x06, 0x46, 0x46, 0x3C, 0x00],
    [0x00, 0x00, 0x00, 0x40, 0x40, 0x40, 0x44, 0x48, 0x50, 0x70, 0x48, 0x44, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0x52, 0x52, 0x52, 0x52, 0x52, 0x52, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x7C, 0x40, 0x40, 0x40, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x42, 0x42, 0x42, 0x42, 0x3E, 0x02, 0x02, 0x02, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x5C, 0x62, 0x40, 0x40, 0x40, 0x40, 0x40, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3E, 0x40, 0x40, 0x3C, 0x02, 0x02, 0x7C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x10, 0x10, 0x10, 0x7C, 0x10, 0x10, 0x10, 0x10, 0x10, 0x0E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x24, 0x24, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x52, 0x52, 0x52, 0x2C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x24, 0x18, 0x18, 0x24, 0x42, 0x42, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0x02, 0x42, 0x3C, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E, 0x04, 0x08, 0x10, 0x20, 0x40, 0x7E, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x0C, 0x18, 0x18, 0x18, 0x18, 0x70, 0x18, 0x18, 0x18, 0x18, 0x0C, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x60, 0x30, 0x30, 0x30, 0x30, 0x1C, 0x30, 0x30, 0x30, 0x30, 0x60, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x32, 0x4C, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
];

const fn transpose_font8x16(bold: bool) -> [[u8; 128]; 16] {
    let mut out = [[0u8; 128]; 16];
    let mut row = 0;
    while row < 16 {
        let mut ch = 0;
        while ch < 95 {
            let b = FONT8X16[ch][row];
            out[row][ch] = if bold { b | (b >> 1) } else { b };
            ch += 1;
        }
        row += 1;
    }
    out
}

const fn ascii_invariants_ok() -> bool {
    let mut ch = 0;
    while ch < 95 {
        if FONT8X16[ch][0] != 0 || FONT8X16[ch][1] != 0 || FONT8X16[ch][15] != 0 {
            return false;
        }
        let mut r = 0;
        while r < 16 {
            if (FONT8X16[ch][r] & 1) != 0 {
                return false;
            }
            r += 1;
        }
        ch += 1;
    }
    true
}

const _: () = assert!(ascii_invariants_ok());

const FONT8X16_BY_ROW: [[u8; 128]; 16] = transpose_font8x16(false);
const FONT8X16_BOLD_BY_ROW: [[u8; 128]; 16] = transpose_font8x16(true);

const EXTRA_GLYPHS: [(u32, [u8; 16]); 92] = [
    (0x00A2, [0, 0, 0, 0x10, 0x10, 0x3C, 0x52, 0x50, 0x50, 0x50, 0x52, 0x3C, 0x10, 0x10, 0, 0]),
    (0x00A3, [0, 0, 0, 0x1C, 0x22, 0x20, 0x20, 0x20, 0x78, 0x20, 0x20, 0x20, 0x7E, 0, 0, 0]),
    (0x00A5, [0, 0, 0, 0x42, 0x42, 0x24, 0x18, 0x7E, 0x18, 0x7E, 0x18, 0x18, 0x18, 0, 0, 0]),
    (0x00A7, [0, 0, 0, 0x1C, 0x22, 0x20, 0x1C, 0x22, 0x22, 0x1C, 0x02, 0x22, 0x1C, 0, 0, 0]),
    (0x00AB, [0, 0, 0, 0, 0, 0, 0x12, 0x24, 0x48, 0x24, 0x12, 0, 0, 0, 0, 0]),
    (0x00B0, [0, 0, 0, 0x18, 0x24, 0x24, 0x18, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x00B1, [0, 0, 0, 0, 0x18, 0x18, 0x7E, 0x18, 0x18, 0, 0x7E, 0, 0, 0, 0, 0]),
    (0x00B7, [0, 0, 0, 0, 0, 0, 0, 0x18, 0x18, 0, 0, 0, 0, 0, 0, 0]),
    (0x00BB, [0, 0, 0, 0, 0, 0, 0x48, 0x24, 0x12, 0x24, 0x48, 0, 0, 0, 0, 0]),
    (0x00C0, [0x20, 0x10, 0, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C1, [0x08, 0x10, 0, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C2, [0x18, 0x24, 0, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C3, [0x24, 0x58, 0, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C4, [0x24, 0x24, 0, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C5, [0x18, 0x24, 0x18, 0x18, 0x24, 0x24, 0x42, 0x42, 0x7E, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00C7, [0, 0, 0, 0x3C, 0x42, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40, 0x42, 0x3C, 0x10, 0x08, 0x18]),
    (0x00C8, [0x20, 0x10, 0, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x7E, 0, 0, 0]),
    (0x00C9, [0x08, 0x10, 0, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x7E, 0, 0, 0]),
    (0x00CA, [0x18, 0x24, 0, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x7E, 0, 0, 0]),
    (0x00CB, [0x24, 0x24, 0, 0x7E, 0x40, 0x40, 0x40, 0x7C, 0x40, 0x40, 0x40, 0x40, 0x7E, 0, 0, 0]),
    (0x00CC, [0x20, 0x10, 0, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00CD, [0x08, 0x10, 0, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00CE, [0x18, 0x24, 0, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00CF, [0x24, 0x24, 0, 0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00D1, [0x24, 0x58, 0, 0x42, 0x62, 0x62, 0x52, 0x52, 0x4A, 0x4A, 0x46, 0x46, 0x42, 0, 0, 0]),
    (0x00D2, [0x20, 0x10, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00D3, [0x08, 0x10, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00D4, [0x18, 0x24, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00D5, [0x24, 0x58, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00D6, [0x24, 0x24, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00D7, [0, 0, 0, 0, 0x42, 0x24, 0x18, 0x18, 0x24, 0x42, 0, 0, 0, 0, 0, 0]),
    (0x00D8, [0, 0, 0x02, 0x3C, 0x46, 0x4A, 0x4A, 0x52, 0x52, 0x62, 0x62, 0x42, 0x3C, 0x40, 0, 0]),
    (0x00D9, [0x20, 0x10, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00DA, [0x08, 0x10, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00DB, [0x18, 0x24, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00DC, [0x24, 0x24, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00DF, [0, 0, 0, 0x38, 0x44, 0x44, 0x44, 0x58, 0x44, 0x42, 0x42, 0x42, 0x4C, 0x40, 0, 0]),
    (0x00E0, [0, 0, 0x20, 0x10, 0x08, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E1, [0, 0, 0x08, 0x10, 0x20, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E2, [0, 0, 0x18, 0x24, 0x42, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E3, [0, 0, 0, 0x24, 0x58, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E4, [0, 0, 0, 0x24, 0x24, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E5, [0, 0, 0x18, 0x24, 0x18, 0, 0x3C, 0x02, 0x02, 0x3E, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00E7, [0, 0, 0, 0, 0, 0, 0x3C, 0x42, 0x40, 0x40, 0x40, 0x42, 0x3C, 0x10, 0x08, 0x18]),
    (0x00E8, [0, 0, 0x20, 0x10, 0x08, 0, 0x3C, 0x42, 0x42, 0x7E, 0x40, 0x42, 0x3C, 0, 0, 0]),
    (0x00E9, [0, 0, 0x08, 0x10, 0x20, 0, 0x3C, 0x42, 0x42, 0x7E, 0x40, 0x42, 0x3C, 0, 0, 0]),
    (0x00EA, [0, 0, 0x18, 0x24, 0x42, 0, 0x3C, 0x42, 0x42, 0x7E, 0x40, 0x42, 0x3C, 0, 0, 0]),
    (0x00EB, [0, 0, 0, 0x24, 0x24, 0, 0x3C, 0x42, 0x42, 0x7E, 0x40, 0x42, 0x3C, 0, 0, 0]),
    (0x00EC, [0, 0, 0x20, 0x10, 0x08, 0, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00ED, [0, 0, 0x08, 0x10, 0x20, 0, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00EE, [0, 0, 0x18, 0x24, 0x42, 0, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00EF, [0, 0, 0, 0x24, 0x24, 0, 0x38, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0, 0, 0]),
    (0x00F1, [0, 0, 0, 0x24, 0x58, 0, 0x7C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0, 0, 0]),
    (0x00F2, [0, 0, 0x20, 0x10, 0x08, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00F3, [0, 0, 0x08, 0x10, 0x20, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00F4, [0, 0, 0x18, 0x24, 0x42, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00F5, [0, 0, 0, 0x24, 0x58, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00F6, [0, 0, 0, 0x24, 0x24, 0, 0x3C, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3C, 0, 0, 0]),
    (0x00F7, [0, 0, 0, 0, 0x18, 0x18, 0, 0x7E, 0, 0x18, 0x18, 0, 0, 0, 0, 0]),
    (0x00F8, [0, 0, 0, 0, 0, 0x02, 0x3C, 0x46, 0x4A, 0x52, 0x62, 0x42, 0x3C, 0x40, 0, 0]),
    (0x00F9, [0, 0, 0x20, 0x10, 0x08, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00FA, [0, 0, 0x08, 0x10, 0x20, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00FB, [0, 0, 0x18, 0x24, 0x42, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x00FC, [0, 0, 0, 0x24, 0x24, 0, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x3E, 0, 0, 0]),
    (0x2013, [0, 0, 0, 0, 0, 0, 0, 0x7E, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x2014, [0, 0, 0, 0, 0, 0, 0, 0xFE, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x2018, [0, 0, 0, 0x0C, 0x18, 0x18, 0x1C, 0x1C, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x2019, [0, 0, 0, 0x18, 0x18, 0x08, 0x08, 0x10, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x201C, [0, 0, 0, 0x24, 0x48, 0x48, 0x6C, 0x6C, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x201D, [0, 0, 0, 0x6C, 0x6C, 0x24, 0x24, 0x48, 0, 0, 0, 0, 0, 0, 0, 0]),
    (0x2022, [0, 0, 0, 0, 0, 0, 0x18, 0x3C, 0x3C, 0x18, 0, 0, 0, 0, 0, 0]),
    (0x2026, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x54, 0x54, 0, 0, 0]),
    (0x20AC, [0, 0, 0, 0x1E, 0x20, 0x20, 0x7C, 0x20, 0x20, 0x7C, 0x20, 0x20, 0x1E, 0, 0, 0]),
    (0x2190, [0, 0, 0, 0, 0, 0x10, 0x20, 0x7E, 0x20, 0x10, 0, 0, 0, 0, 0, 0]),
    (0x2191, [0, 0, 0, 0, 0x18, 0x3C, 0x5A, 0x18, 0x18, 0x18, 0x18, 0, 0, 0, 0, 0]),
    (0x2192, [0, 0, 0, 0, 0, 0x08, 0x04, 0x7E, 0x04, 0x08, 0, 0, 0, 0, 0, 0]),
    (0x2193, [0, 0, 0, 0, 0x18, 0x18, 0x18, 0x18, 0x5A, 0x3C, 0x18, 0, 0, 0, 0, 0]),
    (0x2194, [0, 0, 0, 0, 0, 0x28, 0x44, 0xFE, 0x44, 0x28, 0, 0, 0, 0, 0, 0]),
    (0x221E, [0, 0, 0, 0, 0, 0, 0x6C, 0x92, 0x92, 0x6C, 0, 0, 0, 0, 0, 0]),
    (0x2248, [0, 0, 0, 0, 0, 0x32, 0x4C, 0, 0, 0x32, 0x4C, 0, 0, 0, 0, 0]),
    (0x2260, [0, 0, 0, 0, 0x04, 0x08, 0x7E, 0x10, 0x20, 0x7E, 0x40, 0, 0, 0, 0, 0]),
    (0x2264, [0, 0, 0, 0, 0x04, 0x08, 0x10, 0x20, 0x10, 0x08, 0x04, 0, 0x7E, 0, 0, 0]),
    (0x2265, [0, 0, 0, 0, 0x40, 0x20, 0x10, 0x08, 0x10, 0x20, 0x40, 0, 0x7E, 0, 0, 0]),
    (0x25A0, [0, 0, 0, 0x7E, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x42, 0x7E, 0, 0, 0]),
    (0x25B2, [0, 0, 0, 0, 0, 0, 0x18, 0x3C, 0x7E, 0, 0, 0, 0, 0, 0, 0]),
    (0x25B6, [0, 0, 0, 0, 0x20, 0x30, 0x38, 0x3C, 0x38, 0x30, 0x20, 0, 0, 0, 0, 0]),
    (0x25BC, [0, 0, 0, 0, 0, 0, 0x7E, 0x3C, 0x18, 0, 0, 0, 0, 0, 0, 0]),
    (0x25C0, [0, 0, 0, 0, 0x08, 0x18, 0x38, 0x78, 0x38, 0x18, 0x08, 0, 0, 0, 0, 0]),
    (0x2605, [0, 0, 0, 0x18, 0x18, 0x7E, 0x3C, 0x3C, 0x3C, 0x66, 0x42, 0, 0, 0, 0, 0]),
    (0x2606, [0, 0, 0, 0x18, 0x24, 0x66, 0x42, 0x24, 0x24, 0x5A, 0x42, 0, 0, 0, 0, 0]),
    (0x2713, [0, 0, 0, 0, 0x02, 0x04, 0x08, 0x50, 0x20, 0, 0, 0, 0, 0, 0, 0]),
    (0x2717, [0, 0, 0, 0, 0x66, 0x3C, 0x18, 0x18, 0x3C, 0x66, 0, 0, 0, 0, 0, 0]),
];

#[repr(C, align(32))]
struct Mask8Table([[u32; 8]; 256]);

const fn build_mask8() -> Mask8Table {
    let mut out = [[0u32; 8]; 256];
    let mut i = 0;
    while i < 256 {
        out[i] = [
            if (i & 0x80) != 0 { !0u32 } else { 0u32 },
            if (i & 0x40) != 0 { !0u32 } else { 0u32 },
            if (i & 0x20) != 0 { !0u32 } else { 0u32 },
            if (i & 0x10) != 0 { !0u32 } else { 0u32 },
            if (i & 0x08) != 0 { !0u32 } else { 0u32 },
            if (i & 0x04) != 0 { !0u32 } else { 0u32 },
            if (i & 0x02) != 0 { !0u32 } else { 0u32 },
            if (i & 0x01) != 0 { !0u32 } else { 0u32 },
        ];
        i += 1;
    }
    Mask8Table(out)
}

static MASK8: Mask8Table = build_mask8();

const fn build_mask4_2x() -> [[u32; 8]; 16] {
    let mut out = [[0u32; 8]; 16];
    let mut i = 0;
    while i < 16 {
        let m0 = if (i & 8) != 0 { !0u32 } else { 0u32 };
        let m1 = if (i & 4) != 0 { !0u32 } else { 0u32 };
        let m2 = if (i & 2) != 0 { !0u32 } else { 0u32 };
        let m3 = if (i & 1) != 0 { !0u32 } else { 0u32 };
        out[i] = [m0, m0, m1, m1, m2, m2, m3, m3];
        i += 1;
    }
    out
}

const MASK4_2X: [[u32; 8]; 16] = build_mask4_2x();

const EXP2: [u8; 16] = [
    0x00, 0x03, 0x0C, 0x0F, 0x30, 0x33, 0x3C, 0x3F,
    0xC0, 0xC3, 0xCC, 0xCF, 0xF0, 0xF3, 0xFC, 0xFF,
];

thread_local! {
    static HAS_BACKEND: Cell<bool> = const { Cell::new(false) };
    static BACKEND: RefCell<Option<Rc<dyn FontBackend>>> = const { RefCell::new(None) };
}

pub fn set_backend(backend: Option<Rc<dyn FontBackend>>) {
    let present = backend.is_some();
    BACKEND.with(|cell| {
        *cell.borrow_mut() = backend;
    });
    HAS_BACKEND.with(|flag| flag.set(present));
}

#[inline(always)]
pub fn has_backend() -> bool {
    HAS_BACKEND.with(|flag| flag.get())
}

pub fn with_backend<R>(f: impl FnOnce(&dyn FontBackend) -> R) -> Option<R> {
    if !has_backend() {
        return None;
    }
    BACKEND.with(|cell| cell.borrow().as_deref().map(f))
}

#[inline(always)]
pub const fn clamp_scale(scale: i32) -> i32 {
    clamp_font_scale(scale)
}

#[inline]
pub fn line_height(scale: i32) -> i32 {
    let sc = clamp_scale(scale);
    if let Some(h) = with_backend(|b| b.line_h(sc)) {
        return if h > 0 { h } else { FONT_H * sc };
    }
    FONT_H * sc
}

#[inline]
pub fn glyph_width(cp: u32, scale: i32) -> i32 {
    let sc = clamp_scale(scale);
    if let Some(w) = with_backend(|b| b.glyph_w(cp, sc)) {
        return w.max(0);
    }
    FONT_W * sc
}

#[cold]
#[inline(never)]
fn glyph_bitmap_extra(mut cp: u32) -> &'static [u8; 16] {
    cp = match cp {
        0x25A1 => 0x25A0,
        0x25B8 => 0x25B6,
        0x25BE => 0x25BC,
        0x25C2 => 0x25C0,
        0x25CF => 0x2022,
        0x2714 => 0x2713,
        0x2715 => 0x00D7,
        0x2718 => 0x2717,
        _ => cp,
    };
    match EXTRA_GLYPHS.binary_search_by_key(&cp, |&(c, _)| c) {
        Ok(idx) => &EXTRA_GLYPHS[idx].1,
        Err(_) => &FONT8X16[(b'?' - 0x20) as usize],
    }
}

#[inline(always)]
pub fn glyph_bitmap(cp: u32) -> &'static [u8; 16] {
    let idx = cp.wrapping_sub(0x20);
    if idx < 95 {
        return &FONT8X16[idx as usize];
    }
    glyph_bitmap_extra(cp)
}

#[inline(always)]
fn utf8_step_n(bytes: &[u8]) -> usize {
    let c0 = bytes[0];
    if c0 < 0x80 {
        return 1;
    }
    if (c0 & 0xE0) == 0xC0 {
        return if bytes.len() >= 2 && (bytes[1] & 0xC0) == 0x80 {
            2
        } else {
            1
        };
    }
    if (c0 & 0xF0) == 0xE0 {
        return if bytes.len() >= 3 && (bytes[1] & 0xC0) == 0x80 && (bytes[2] & 0xC0) == 0x80 {
            3
        } else {
            1
        };
    }
    if (c0 & 0xF8) == 0xF0 {
        return if bytes.len() >= 4
            && (bytes[1] & 0xC0) == 0x80
            && (bytes[2] & 0xC0) == 0x80
            && (bytes[3] & 0xC0) == 0x80
        {
            4
        } else {
            1
        };
    }
    1
}

#[inline(always)]
pub fn utf8_next(bytes: &[u8]) -> Option<(u32, usize)> {
    if bytes.is_empty() {
        return None;
    }
    let c0 = bytes[0];
    if c0 < 0x80 {
        return Some((c0 as u32, 1));
    }
    let n = utf8_step_n(bytes);
    let cp = match n {
        1 => 0xFFFD,
        2 => {
            let v = (((c0 & 0x1F) as u32) << 6) | ((bytes[1] & 0x3F) as u32);
            if v >= 0x80 { v } else { 0xFFFD }
        }
        3 => {
            let v = (((c0 & 0x0F) as u32) << 12)
                | (((bytes[1] & 0x3F) as u32) << 6)
                | ((bytes[2] & 0x3F) as u32);
            if v >= 0x800 && !(0xD800..=0xDFFF).contains(&v) {
                v
            } else {
                0xFFFD
            }
        }
        _ => {
            let v = (((c0 & 0x07) as u32) << 18)
                | (((bytes[1] & 0x3F) as u32) << 12)
                | (((bytes[2] & 0x3F) as u32) << 6)
                | ((bytes[3] & 0x3F) as u32);
            if (0x10000..=0x10FFFF).contains(&v) {
                v
            } else {
                0xFFFD
            }
        }
    };
    Some((cp, n))
}

#[inline(always)]
fn cont_bytes_u64(w: u64) -> usize {
    ((w & 0x8080_8080_8080_8080) & !(w << 1)).count_ones() as usize
}

#[inline]
fn count_valid_utf8_chars(bytes: &[u8]) -> usize {
    let mut count = 0usize;
    let (chunks32, rem32) = bytes.as_chunks::<32>();
    let mut idx = 0usize;
    while idx < chunks32.len() {
        let c = &chunks32[idx];
        let w0 = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let w1 = u64::from_ne_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
        let w2 = u64::from_ne_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]);
        let w3 = u64::from_ne_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]);
        if ((w0 | w1 | w2 | w3) & 0x8080_8080_8080_8080) != 0 {
            break;
        }
        count += 32;
        idx += 1;
    }
    for c in &chunks32[idx..] {
        let w0 = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let w1 = u64::from_ne_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
        let w2 = u64::from_ne_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]);
        let w3 = u64::from_ne_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]);
        if ((w0 | w1 | w2 | w3) & 0x8080_8080_8080_8080) == 0 {
            count += 32;
        } else {
            count += 32
                - cont_bytes_u64(w0)
                - cont_bytes_u64(w1)
                - cont_bytes_u64(w2)
                - cont_bytes_u64(w3);
        }
    }
    let (chunks8, rem8) = rem32.as_chunks::<8>();
    for c in chunks8 {
        let w = u64::from_ne_bytes(*c);
        count += 8 - cont_bytes_u64(w);
    }
    for &b in rem8 {
        count += usize::from((b & 0xC0) != 0x80);
    }
    count
}

#[inline]
fn count_arbitrary_chars(bytes: &[u8], limit: usize) -> usize {
    let lim = limit.min(bytes.len());
    let mut pos = 0usize;
    let mut count = 0usize;
    while pos + 8 <= lim {
        let w = u64::from_ne_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]);
        if (w & 0x8080_8080_8080_8080) == 0 {
            pos += 8;
            count += 8;
        } else {
            break;
        }
    }
    while pos < lim {
        let c0 = bytes[pos];
        if c0 < 0x80 {
            pos += 1;
            count += 1;
        } else {
            let step = utf8_step_n(&bytes[pos..]);
            if pos + step > lim {
                break;
            }
            pos += step;
            count += 1;
        }
    }
    count
}

#[inline]
fn find_newline(bytes: &[u8]) -> Option<usize> {
    const NL_MASK: u64 = 0x0A0A_0A0A_0A0A_0A0A;
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    let len = bytes.len();
    let mut pos = 0usize;
    while pos + 32 <= len {
        let c = &bytes[pos..pos + 32];
        let v0 = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) ^ NL_MASK;
        let v1 = u64::from_le_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]) ^ NL_MASK;
        let v2 = u64::from_le_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]) ^ NL_MASK;
        let v3 = u64::from_le_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]) ^ NL_MASK;
        let h0 = v0.wrapping_sub(LO) & !v0 & HI;
        let h1 = v1.wrapping_sub(LO) & !v1 & HI;
        let h2 = v2.wrapping_sub(LO) & !v2 & HI;
        let h3 = v3.wrapping_sub(LO) & !v3 & HI;
        if (h0 | h1 | h2 | h3) != 0 {
            if h0 != 0 {
                return Some(pos + (h0.trailing_zeros() as usize >> 3));
            }
            if h1 != 0 {
                return Some(pos + 8 + (h1.trailing_zeros() as usize >> 3));
            }
            if h2 != 0 {
                return Some(pos + 16 + (h2.trailing_zeros() as usize >> 3));
            }
            return Some(pos + 24 + (h3.trailing_zeros() as usize >> 3));
        }
        pos += 32;
    }
    while pos + 8 <= len {
        let c = &bytes[pos..pos + 8];
        let v = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]) ^ NL_MASK;
        let hit = v.wrapping_sub(LO) & !v & HI;
        if hit != 0 {
            return Some(pos + (hit.trailing_zeros() as usize >> 3));
        }
        pos += 8;
    }
    while pos < len {
        if bytes[pos] == b'\n' {
            return Some(pos);
        }
        pos += 1;
    }
    None
}

#[inline(always)]
fn scale_count_to_i32(n: usize, sc: i32) -> i32 {
    let adv = FONT_W * sc;
    if n > (i32::MAX / adv) as usize {
        i32::MAX
    } else {
        (n as i32) * adv
    }
}

#[inline]
pub fn char_count(s: &str) -> i32 {
    count_valid_utf8_chars(s.as_bytes()).min(i32::MAX as usize) as i32
}

#[inline]
pub fn text_width(s: &str, scale: i32) -> i32 {
    if s.is_empty() {
        return 0;
    }
    let sc = clamp_scale(scale);
    if !has_backend() {
        return scale_count_to_i32(count_valid_utf8_chars(s.as_bytes()), sc);
    }
    with_backend(|b| {
        let mut total = 0i64;
        for ch in s.chars() {
            total += b.glyph_w(ch as u32, sc).max(0) as i64;
            if total >= i32::MAX as i64 {
                return i32::MAX;
            }
        }
        total as i32
    })
    .unwrap_or_else(|| scale_count_to_i32(count_valid_utf8_chars(s.as_bytes()), sc))
}

pub fn text_width_bytes(bytes: &[u8], scale: i32) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    let sc = clamp_scale(scale);
    if !has_backend() {
        return scale_count_to_i32(count_arbitrary_chars(bytes, bytes.len()), sc);
    }
    measure_bytes_backend(bytes, bytes.len(), sc)
}

fn measure_bytes_backend(bytes: &[u8], limit: usize, sc: i32) -> i32 {
    let lim = limit.min(bytes.len());
    with_backend(|b| {
        let mut total = 0i64;
        let mut pos = 0usize;
        while pos < lim {
            let Some((cp, adv)) = utf8_next(&bytes[pos..]) else {
                break;
            };
            if pos + adv > lim {
                break;
            }
            pos += adv;
            total += b.glyph_w(cp, sc).max(0) as i64;
            if total >= i32::MAX as i64 {
                return i32::MAX;
            }
        }
        total as i32
    })
    .unwrap_or_else(|| scale_count_to_i32(count_arbitrary_chars(bytes, lim), sc))
}

#[inline]
pub fn x_for_byte(s: &str, byte_pos: i32, scale: i32) -> i32 {
    if byte_pos <= 0 || s.is_empty() {
        return 0;
    }
    let mut lim = (byte_pos as usize).min(s.len());
    while lim > 0 && !s.is_char_boundary(lim) {
        lim -= 1;
    }
    text_width(&s[..lim], scale)
}

pub fn x_for_byte_n(bytes: &[u8], byte_pos: i32, scale: i32) -> i32 {
    if byte_pos <= 0 || bytes.is_empty() {
        return 0;
    }
    let lim = (byte_pos as usize).min(bytes.len());
    let sc = clamp_scale(scale);
    if !has_backend() {
        return scale_count_to_i32(count_arbitrary_chars(bytes, lim), sc);
    }
    measure_bytes_backend(bytes, lim, sc)
}

#[inline]
fn byte_for_x_valid_utf8_mono(bytes: &[u8], target_x: i32, sc: i32) -> i32 {
    let adv = (FONT_W * sc) as i64;
    let mut need = ((target_x as i64) + adv / 2) / adv;
    if need <= 0 {
        return 0;
    }
    let len = bytes.len();
    let mut pos = 0usize;
    while need >= 32 && pos + 32 <= len {
        let c = &bytes[pos..pos + 32];
        let w0 = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let w1 = u64::from_ne_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
        let w2 = u64::from_ne_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]);
        let w3 = u64::from_ne_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]);
        let chars = if ((w0 | w1 | w2 | w3) & 0x8080_8080_8080_8080) == 0 {
            32
        } else {
            32 - cont_bytes_u64(w0) - cont_bytes_u64(w1) - cont_bytes_u64(w2) - cont_bytes_u64(w3)
        };
        pos += 32;
        need -= chars as i64;
    }
    while need >= 8 && pos + 8 <= len {
        let c = &bytes[pos..pos + 8];
        let w = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        let chars = if (w & 0x8080_8080_8080_8080) == 0 {
            8
        } else {
            8 - cont_bytes_u64(w)
        };
        pos += 8;
        need -= chars as i64;
    }
    while pos < len && (bytes[pos] & 0xC0) == 0x80 {
        pos += 1;
    }
    while need > 0 && pos < len {
        pos += 1;
        while pos < len && (bytes[pos] & 0xC0) == 0x80 {
            pos += 1;
        }
        need -= 1;
    }
    pos.min(i32::MAX as usize) as i32
}

pub fn byte_for_x(s: &str, target_x: i32, scale: i32) -> i32 {
    if s.is_empty() || target_x <= 0 {
        return 0;
    }
    let sc = clamp_scale(scale);
    if !has_backend() {
        return byte_for_x_valid_utf8_mono(s.as_bytes(), target_x, sc);
    }
    with_backend(|b| {
        let mut x = 0i64;
        for (idx, ch) in s.char_indices() {
            let w = b.glyph_w(ch as u32, sc).max(0) as i64;
            if (target_x as i64) < x + w / 2 {
                return idx.min(i32::MAX as usize) as i32;
            }
            if x > i64::MAX - w {
                return (idx + ch.len_utf8()).min(i32::MAX as usize) as i32;
            }
            x += w;
        }
        s.len().min(i32::MAX as usize) as i32
    })
    .unwrap_or_else(|| byte_for_x_valid_utf8_mono(s.as_bytes(), target_x, sc))
}

pub fn byte_for_x_n(bytes: &[u8], target_x: i32, scale: i32) -> i32 {
    if bytes.is_empty() || target_x <= 0 {
        return 0;
    }
    let sc = clamp_scale(scale);
    if !has_backend() {
        let adv = (FONT_W * sc) as i64;
        let mut need = ((target_x as i64) + adv / 2) / adv;
        if need <= 0 {
            return 0;
        }
        let len = bytes.len();
        let mut pos = 0usize;
        while need >= 8 && pos + 8 <= len {
            let w = u64::from_ne_bytes([
                bytes[pos],
                bytes[pos + 1],
                bytes[pos + 2],
                bytes[pos + 3],
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]);
            if (w & 0x8080_8080_8080_8080) == 0 {
                pos += 8;
                need -= 8;
            } else {
                break;
            }
        }
        while need > 0 && pos < len {
            let c0 = bytes[pos];
            pos += if c0 < 0x80 {
                1
            } else {
                utf8_step_n(&bytes[pos..])
            };
            need -= 1;
        }
        return pos.min(i32::MAX as usize) as i32;
    }
    with_backend(|b| {
        let mut x = 0i64;
        let mut pos = 0usize;
        while pos < bytes.len() {
            let Some((cp, step)) = utf8_next(&bytes[pos..]) else {
                break;
            };
            let w = b.glyph_w(cp, sc).max(0) as i64;
            if (target_x as i64) < x + w / 2 {
                return pos.min(i32::MAX as usize) as i32;
            }
            pos += step;
            if x > i64::MAX - w {
                break;
            }
            x += w;
        }
        pos.min(i32::MAX as usize) as i32
    })
    .unwrap_or(0)
}

#[inline(always)]
fn wrap_emit(bytes: &[u8], start: usize, mut end: usize, next: usize, offset: &mut usize) -> Option<usize> {
    if end > start && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    *offset = next;
    Some(end - start)
}

#[inline(always)]
fn wrap_break(
    bytes: &[u8],
    start: usize,
    cur: usize,
    next: usize,
    cp: u32,
    offset: &mut usize,
) -> Option<usize> {
    let len = bytes.len();
    if cp == b' ' as u32 || cp == b'\t' as u32 {
        let mut skip = next;
        while skip < len && (bytes[skip] == b' ' || bytes[skip] == b'\t') {
            skip += 1;
        }
        if skip < len && bytes[skip] == b'\n' {
            skip += 1;
        }
        *offset = skip;
        return Some(cur - start);
    }
    let mut p = cur;
    while p > start && bytes[p - 1] != b' ' && bytes[p - 1] != b'\t' {
        p -= 1;
    }
    if p > start {
        let mut sp = p;
        while sp > start && (bytes[sp - 1] == b' ' || bytes[sp - 1] == b'\t') {
            sp -= 1;
        }
        if sp > start {
            *offset = p;
            return Some(sp - start);
        }
    }
    *offset = cur;
    Some(cur - start)
}

pub fn wrap_next(s: &str, max_w: i32, scale: i32, offset: &mut usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let start = *offset;
    if start >= len {
        return None;
    }

    let sc = clamp_scale(scale);
    if max_w <= 0 {
        let nl = find_newline(&bytes[start..]).map(|i| start + i);
        let end = nl.unwrap_or(len);
        let next = nl.map_or(len, |i| i + 1);
        return wrap_emit(bytes, start, end, next, offset);
    }

    if !has_backend() {
        let max_chars = max_w / (FONT_W * sc);
        if max_chars <= 0 {
            let step = utf8_step_n(&bytes[start..]);
            let line_len = if bytes[start] == b'\n' { 0 } else { step };
            *offset = start + step;
            return Some(line_len);
        }
        let max_c = max_chars as usize;
        let rem = len - start;
        let probe = max_c.saturating_mul(4).saturating_add(1).min(rem);
        let nl = find_newline(&bytes[start..start + probe]).map(|i| start + i);
        let lim_nl = nl.unwrap_or(len);
        if lim_nl - start <= max_c {
            let next = nl.map_or(len, |i| i + 1);
            return wrap_emit(bytes, start, lim_nl, next, offset);
        }

        let mut pos = start;
        if s.is_char_boundary(start) {
            let mut need = max_c;
            while need >= 32 && pos + 32 <= lim_nl {
                let c = &bytes[pos..pos + 32];
                let w0 = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
                let w1 = u64::from_ne_bytes([c[8], c[9], c[10], c[11], c[12], c[13], c[14], c[15]]);
                let w2 = u64::from_ne_bytes([c[16], c[17], c[18], c[19], c[20], c[21], c[22], c[23]]);
                let w3 = u64::from_ne_bytes([c[24], c[25], c[26], c[27], c[28], c[29], c[30], c[31]]);
                let chars = if ((w0 | w1 | w2 | w3) & 0x8080_8080_8080_8080) == 0 {
                    32
                } else {
                    32 - cont_bytes_u64(w0)
                        - cont_bytes_u64(w1)
                        - cont_bytes_u64(w2)
                        - cont_bytes_u64(w3)
                };
                pos += 32;
                need -= chars;
            }
            while need >= 8 && pos + 8 <= lim_nl {
                let c = &bytes[pos..pos + 8];
                let w = u64::from_ne_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
                let chars = if (w & 0x8080_8080_8080_8080) == 0 {
                    8
                } else {
                    8 - cont_bytes_u64(w)
                };
                pos += 8;
                need -= chars;
            }
            while pos < lim_nl && (bytes[pos] & 0xC0) == 0x80 {
                pos += 1;
            }
            while need > 0 && pos < lim_nl {
                pos += 1;
                while pos < lim_nl && (bytes[pos] & 0xC0) == 0x80 {
                    pos += 1;
                }
                need -= 1;
            }
        } else {
            let mut col = 0usize;
            while pos < lim_nl && col < max_c {
                let c0 = bytes[pos];
                pos += if c0 < 0x80 {
                    1
                } else {
                    utf8_step_n(&bytes[pos..])
                };
                col += 1;
            }
        }
        if pos >= lim_nl {
            let next = if nl.is_some() && pos == lim_nl {
                lim_nl + 1
            } else {
                len
            };
            return wrap_emit(bytes, start, lim_nl, next, offset);
        }
        return wrap_break(bytes, start, pos, pos + 1, bytes[pos] as u32, offset);
    }

    with_backend(|b| {
        let mut pos = start;
        let mut col = 0usize;
        let mut line_w = 0i32;
        while pos < len {
            let Some((cp, step)) = utf8_next(&bytes[pos..]) else {
                break;
            };
            if cp == b'\n' as u32 {
                return wrap_emit(bytes, start, pos, pos + step, offset);
            }
            let gw = b.glyph_w(cp, sc).max(0);
            if gw > max_w - line_w {
                if col == 0 {
                    *offset = pos + step;
                    return Some(step);
                }
                return wrap_break(bytes, start, pos, pos + step, cp, offset);
            }
            line_w = line_w.saturating_add(gw);
            pos += step;
            col += 1;
        }
        wrap_emit(bytes, start, pos, len, offset)
    })
    .flatten()
}

#[inline(always)]
fn buf_ok(buf: &[u32], bw: i32, bh: i32, stride: i32) -> bool {
    if bw <= 0 || bh <= 0 || stride < bw {
        return false;
    }
    match (bh as usize - 1)
        .checked_mul(stride as usize)
        .and_then(|v| v.checked_add(bw as usize))
    {
        Some(needed) => buf.len() >= needed,
        None => false,
    }
}

#[inline(always)]
fn blit_row8_mask(dst: &mut [u32; 8], bits: u8, px: u32) {
    let mk = &MASK8.0[bits as usize];
    dst[0] = (dst[0] & !mk[0]) | (px & mk[0]);
    dst[1] = (dst[1] & !mk[1]) | (px & mk[1]);
    dst[2] = (dst[2] & !mk[2]) | (px & mk[2]);
    dst[3] = (dst[3] & !mk[3]) | (px & mk[3]);
    dst[4] = (dst[4] & !mk[4]) | (px & mk[4]);
    dst[5] = (dst[5] & !mk[5]) | (px & mk[5]);
    dst[6] = (dst[6] & !mk[6]) | (px & mk[6]);
    dst[7] = (dst[7] & !mk[7]) | (px & mk[7]);
}

#[inline(always)]
fn blit_row8_array(dst: &mut [u32; 8], mk: &[u32; 8], px: u32) {
    dst[0] = (dst[0] & !mk[0]) | (px & mk[0]);
    dst[1] = (dst[1] & !mk[1]) | (px & mk[1]);
    dst[2] = (dst[2] & !mk[2]) | (px & mk[2]);
    dst[3] = (dst[3] & !mk[3]) | (px & mk[3]);
    dst[4] = (dst[4] & !mk[4]) | (px & mk[4]);
    dst[5] = (dst[5] & !mk[5]) | (px & mk[5]);
    dst[6] = (dst[6] & !mk[6]) | (px & mk[6]);
    dst[7] = (dst[7] & !mk[7]) | (px & mk[7]);
}

#[inline(always)]
fn blit_row16_2x_pair(d0: &mut [u32; 16], d1: &mut [u32; 16], bits: u8, px: u32) {
    let mk0 = &MASK4_2X[(bits >> 4) as usize];
    let mk1 = &MASK4_2X[(bits & 15) as usize];
    let (d0_a, d0_b) = d0.split_at_mut(8);
    let (d1_a, d1_b) = d1.split_at_mut(8);
    blit_row8_array(d0_a.try_into().unwrap(), mk0, px);
    blit_row8_array(d0_b.try_into().unwrap(), mk1, px);
    blit_row8_array(d1_a.try_into().unwrap(), mk0, px);
    blit_row8_array(d1_b.try_into().unwrap(), mk1, px);
}

#[inline(always)]
fn blit_row16_mask(row: &mut [u32; 16], m16: u16, px: u32) {
    let mk0 = &MASK8.0[(m16 >> 8) as usize];
    let mk1 = &MASK8.0[(m16 & 0xFF) as usize];
    let (a, b) = row.split_at_mut(8);
    blit_row8_array(a.try_into().unwrap(), mk0, px);
    blit_row8_array(b.try_into().unwrap(), mk1, px);
}

#[inline(always)]
fn blit_glyph_1x_rows(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y_start: usize,
    rows: &[u8],
    px: u32,
    bold: bool,
) {
    let n = rows.len();
    let width = if bold { 9 } else { 8 };
    if n == 0 || stride < width {
        return;
    }
    let start = y_start * stride + x;
    let end = start + (n - 1) * stride + width;
    let mut rem = &mut buf[start..end];
    if !bold {
        for (i, &bits) in rows.iter().enumerate() {
            if bits != 0 {
                let dst: &mut [u32; 8] = (&mut rem[..8]).try_into().unwrap();
                blit_row8_mask(dst, bits, px);
            }
            if i + 1 < n {
                rem = &mut rem[stride..];
            }
        }
    } else {
        for (i, &bits) in rows.iter().enumerate() {
            if bits != 0 {
                let m = bits | (bits >> 1);
                let dst: &mut [u32; 8] = (&mut rem[..8]).try_into().unwrap();
                blit_row8_mask(dst, m, px);
                if (bits & 0x01) != 0 {
                    rem[8] = px;
                }
            }
            if i + 1 < n {
                rem = &mut rem[stride..];
            }
        }
    }
}

#[inline(always)]
fn blit_glyph_1x_fast(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y: usize,
    g: &[u8; 16],
    px: u32,
    bold: bool,
) {
    blit_glyph_1x_rows(buf, stride, x, y, g, px, bold);
}

#[inline(always)]
fn blit_glyph_2x_rows(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y_start: usize,
    rows: &[u8],
    px: u32,
    bold: bool,
) {
    let n = rows.len();
    let width = if bold { 17 } else { 16 };
    if n == 0 || stride < width {
        return;
    }
    let start = y_start * stride + x;
    let end = start + (2 * n - 1) * stride + width;
    let mut rem = &mut buf[start..end];
    let stride2 = stride * 2;
    if !bold {
        for (i, &bits) in rows.iter().enumerate() {
            if bits != 0 {
                let (r0, r1) = rem.split_at_mut(stride);
                let d0: &mut [u32; 16] = (&mut r0[..16]).try_into().unwrap();
                let d1: &mut [u32; 16] = (&mut r1[..16]).try_into().unwrap();
                blit_row16_2x_pair(d0, d1, bits, px);
            }
            if i + 1 < n {
                rem = &mut rem[stride2..];
            }
        }
    } else {
        for (i, &bits) in rows.iter().enumerate() {
            if bits != 0 {
                let raw = ((EXP2[(bits >> 4) as usize] as u16) << 8)
                    | (EXP2[(bits & 15) as usize] as u16);
                let m16 = raw | (raw >> 1);
                let (r0, r1) = rem.split_at_mut(stride);
                let d0: &mut [u32; 16] = (&mut r0[..16]).try_into().unwrap();
                let d1: &mut [u32; 16] = (&mut r1[..16]).try_into().unwrap();
                blit_row16_mask(d0, m16, px);
                blit_row16_mask(d1, m16, px);
                if (bits & 0x01) != 0 {
                    r0[16] = px;
                    r1[16] = px;
                }
            }
            if i + 1 < n {
                rem = &mut rem[stride2..];
            }
        }
    }
}

#[inline(always)]
fn blit_glyph_2x_fast(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y: usize,
    g: &[u8; 16],
    px: u32,
    bold: bool,
) {
    blit_glyph_2x_rows(buf, stride, x, y, g, px, bold);
}

#[inline]
fn blit_ascii_run_1x(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y: usize,
    glyph_idx: &[u8],
    px: u32,
    bold: bool,
) {
    let count = glyph_idx.len();
    if count == 0 {
        return;
    }
    let width = count * 8;
    if stride < width {
        return;
    }
    let start = (y + 2) * stride + x;
    let end = start + 12 * stride + width;
    let mut rem = &mut buf[start..end];
    let rows = if bold {
        &FONT8X16_BOLD_BY_ROW[2..15]
    } else {
        &FONT8X16_BY_ROW[2..15]
    };
    for (r, row_table) in rows.iter().enumerate() {
        let (chunks, _) = rem[..width].as_chunks_mut::<8>();
        for (dst_chunk, &gi) in chunks.iter_mut().zip(glyph_idx.iter()) {
            let bits = row_table[(gi & 127) as usize];
            if bits != 0 {
                blit_row8_mask(dst_chunk, bits, px);
            }
        }
        if r < 12 {
            rem = &mut rem[stride..];
        }
    }
}

#[inline]
fn blit_ascii_run_2x(
    buf: &mut [u32],
    stride: usize,
    x: usize,
    y: usize,
    glyph_idx: &[u8],
    px: u32,
    bold: bool,
) {
    let count = glyph_idx.len();
    if count == 0 {
        return;
    }
    let width = count * 16;
    if stride < width {
        return;
    }
    let start = (y + 4) * stride + x;
    let end = start + 25 * stride + width;
    let mut rem = &mut buf[start..end];
    let stride2 = stride * 2;
    if !bold {
        for (r, row_table) in FONT8X16_BY_ROW[2..15].iter().enumerate() {
            let (r0, r1) = rem.split_at_mut(stride);
            let (s0, _) = r0[..width].as_chunks_mut::<16>();
            let (s1, _) = r1[..width].as_chunks_mut::<16>();
            for ((c0, c1), &gi) in s0.iter_mut().zip(s1.iter_mut()).zip(glyph_idx.iter()) {
                let bits = row_table[(gi & 127) as usize];
                if bits != 0 {
                    blit_row16_2x_pair(c0, c1, bits, px);
                }
            }
            if r < 12 {
                rem = &mut rem[stride2..];
            }
        }
    } else {
        for (r, row_table) in FONT8X16_BY_ROW[2..15].iter().enumerate() {
            let (r0, r1) = rem.split_at_mut(stride);
            let (s0, _) = r0[..width].as_chunks_mut::<16>();
            let (s1, _) = r1[..width].as_chunks_mut::<16>();
            for ((c0, c1), &gi) in s0.iter_mut().zip(s1.iter_mut()).zip(glyph_idx.iter()) {
                let bits = row_table[(gi & 127) as usize];
                if bits != 0 {
                    let raw = ((EXP2[(bits >> 4) as usize] as u16) << 8)
                        | (EXP2[(bits & 15) as usize] as u16);
                    let m16 = raw | (raw >> 1);
                    blit_row16_mask(c0, m16, px);
                    blit_row16_mask(c1, m16, px);
                }
            }
            if r < 12 {
                rem = &mut rem[stride2..];
            }
        }
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn draw_builtin_glyph_slow(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    g: &[u8; 16],
    px: u32,
    sc: i32,
    bold_dx: i32,
    italic: bool,
) {
    let stride_u = stride as usize;
    let sc64 = sc as i64;
    let bw64 = bw as i64;
    let bh64 = bh as i64;
    let bdx64 = bold_dx as i64;

    for (row, &bits) in g.iter().enumerate() {
        if bits == 0 {
            continue;
        }
        let py0 = (y as i64) + (row as i64) * sc64;
        if py0 + sc64 <= 0 || py0 >= bh64 {
            continue;
        }
        let py_s = py0.max(0) as usize;
        let py_e = (py0 + sc64).min(bh64) as usize;
        let shear = if italic {
            (if row < 5 { 2 } else if row < 10 { 1 } else { 0 }) * sc64
        } else {
            0
        };
        for col in 0..FONT_W as usize {
            if (bits & (0x80 >> col)) == 0 {
                continue;
            }
            let px0 = (x as i64) + (col as i64) * sc64 + shear;
            let px1 = px0 + sc64 + bdx64;
            if px1 <= 0 || px0 >= bw64 {
                continue;
            }
            let px_s = px0.max(0) as usize;
            let px_e = px1.min(bw64) as usize;
            let w = px_e - px_s;
            let h = py_e - py_s;
            let start = py_s * stride_u + px_s;
            let end = start + (h - 1) * stride_u + w;
            for dst_row in buf[start..end].chunks_mut(stride_u) {
                dst_row[..w].fill(px);
            }
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn draw_builtin_glyph_styled(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    cp: u32,
    fg: u32,
    sc: i32,
    style: TextStyle,
) {
    if !buf_ok(buf, bw, bh, stride) {
        return;
    }
    let idx = cp.wrapping_sub(0x20);
    let is_ascii = idx < 95;
    let g = if is_ascii {
        &FONT8X16[idx as usize]
    } else {
        glyph_bitmap_extra(cp)
    };
    let px = rgb_to_xrgb(fg);
    let bold = style.contains(TextStyle::BOLD);
    let italic = style.contains(TextStyle::ITALIC);
    let bold_dx = if bold { if sc > 1 { sc / 2 } else { 1 } } else { 0 };

    if !italic
        && sc <= 2
        && x >= 0
        && y >= 0
        && (x as i64) + (FONT_W as i64) * (sc as i64) + (bold_dx as i64) <= (bw as i64)
        && (y as i64) + (FONT_H as i64) * (sc as i64) <= (bh as i64)
    {
        if sc == 1 {
            if is_ascii {
                blit_glyph_1x_rows(
                    buf,
                    stride as usize,
                    x as usize,
                    (y as usize) + 2,
                    &g[2..15],
                    px,
                    bold,
                );
            } else {
                blit_glyph_1x_fast(buf, stride as usize, x as usize, y as usize, g, px, bold);
            }
        } else if is_ascii {
            blit_glyph_2x_rows(
                buf,
                stride as usize,
                x as usize,
                (y as usize) + 4,
                &g[2..15],
                px,
                bold,
            );
        } else {
            blit_glyph_2x_fast(buf, stride as usize, x as usize, y as usize, g, px, bold);
        }
        return;
    }

    draw_builtin_glyph_slow(buf, bw, bh, stride, x, y, g, px, sc, bold_dx, italic);
}

#[allow(clippy::too_many_arguments)]
fn fill_solid_clipped(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    fg: u32,
) {
    if !buf_ok(buf, bw, bh, stride) {
        return;
    }
    let rx0 = x0.max(0);
    let ry0 = y0.max(0);
    let rx1 = x1.min(bw as i64);
    let ry1 = y1.min(bh as i64);
    if rx1 <= rx0 || ry1 <= ry0 {
        return;
    }
    let px = rgb_to_xrgb(fg);
    let w = (rx1 - rx0) as usize;
    let h = (ry1 - ry0) as usize;
    let stride_u = stride as usize;
    let start = (ry0 as usize) * stride_u + (rx0 as usize);
    let end = start + (h - 1) * stride_u + w;
    for row in buf[start..end].chunks_mut(stride_u) {
        row[..w].fill(px);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glyph(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    cp: u32,
    fg: u32,
    scale: i32,
) {
    draw_glyph_styled(buf, bw, bh, stride, x, y, cp, fg, scale, TextStyle::NORMAL);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_glyph_styled(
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
) {
    let sc = clamp_scale(scale);
    if has_backend() {
        if buf_ok(buf, bw, bh, stride) {
            let _ = with_backend(|b| {
                b.draw_glyph(buf, bw, bh, stride, x, y, cp, fg, sc, style);
            });
        }
        return;
    }
    draw_builtin_glyph_styled(buf, bw, bh, stride, x, y, cp, fg, sc, style);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    s: &str,
    fg: u32,
    scale: i32,
) -> i32 {
    draw_text_styled(buf, bw, bh, stride, x, y, s, fg, scale, TextStyle::NORMAL)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_styled(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    s: &str,
    fg: u32,
    scale: i32,
    style: TextStyle,
) -> i32 {
    if s.is_empty() {
        return x;
    }
    let sc = clamp_scale(scale);
    let can_draw = buf_ok(buf, bw, bh, stride);
    let custom = has_backend();
    let bold = style.contains(TextStyle::BOLD);
    let italic = style.contains(TextStyle::ITALIC);
    let bold_dx = if bold { if sc > 1 { sc / 2 } else { 1 } } else { 0 };
    let mut cx = x;

    if !custom {
        let adv = FONT_W * sc;
        if !can_draw {
            let mut n = 0usize;
            for ch in s.chars() {
                if ch != '\n' && ch != '\r' {
                    n += 1;
                }
            }
            let max_steps = ((i32::MAX as i64 - x as i64) / (adv as i64)).max(0) as usize;
            let steps = n.min(max_steps);
            return x + (steps as i32) * adv;
        }

        let cell_w = adv + bold_dx;
        let y_vis = (y as i64) < (bh as i64) && (y as i64) + (FONT_H as i64) * (sc as i64) > 0;
        let y_in = !italic
            && y_vis
            && sc <= 2
            && y >= 0
            && (y as i64) + (FONT_H as i64) * (sc as i64) <= (bh as i64);
        let px = rgb_to_xrgb(fg);

        if y_in {
            let stride_u = stride as usize;
            let y_u = y as usize;
            let bytes = s.as_bytes();
            let mut pos = 0usize;
            let mut batch = [0u8; 128];
            let mut batch_len = 0usize;
            let mut batch_x = 0usize;

            while pos < bytes.len() {
                let b0 = bytes[pos];
                if b0 == b'\n' || b0 == b'\r' {
                    pos += 1;
                    continue;
                }
                if b0 < 0x80 {
                    pos += 1;
                    let ch = if b0 == b'\t' { b' ' } else { b0 };
                    let ascii_idx = ch.wrapping_sub(0x20);
                    if ascii_idx < 95 && cx >= 0 && (cx as i64) + (cell_w as i64) <= (bw as i64) {
                        if batch_len == 0 {
                            batch_x = cx as usize;
                        }
                        batch[batch_len] = ascii_idx;
                        batch_len += 1;
                        if batch_len == 128 {
                            if sc == 1 {
                                blit_ascii_run_1x(buf, stride_u, batch_x, y_u, &batch, px, bold);
                            } else {
                                blit_ascii_run_2x(buf, stride_u, batch_x, y_u, &batch, px, bold);
                            }
                            batch_len = 0;
                        }
                    } else {
                        if batch_len > 0 {
                            if sc == 1 {
                                blit_ascii_run_1x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                            } else {
                                blit_ascii_run_2x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                            }
                            batch_len = 0;
                        }
                        if cx < bw && (cx as i64) + (cell_w as i64) > 0 {
                            draw_builtin_glyph_styled(buf, bw, bh, stride, cx, y, ch as u32, fg, sc, style);
                        }
                    }
                    if cx > i32::MAX - adv {
                        break;
                    }
                    cx += adv;
                } else {
                    if batch_len > 0 {
                        if sc == 1 {
                            blit_ascii_run_1x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                        } else {
                            blit_ascii_run_2x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                        }
                        batch_len = 0;
                    }
                    let Some((cp, step)) = utf8_next(&bytes[pos..]) else {
                        break;
                    };
                    pos += step;
                    if cx < bw && (cx as i64) + (cell_w as i64) > 0 {
                        if cx >= 0 && (cx as i64) + (cell_w as i64) <= (bw as i64) {
                            let g = glyph_bitmap(cp);
                            if sc == 1 {
                                blit_glyph_1x_fast(buf, stride_u, cx as usize, y_u, g, px, bold);
                            } else {
                                blit_glyph_2x_fast(buf, stride_u, cx as usize, y_u, g, px, bold);
                            }
                        } else {
                            draw_builtin_glyph_styled(buf, bw, bh, stride, cx, y, cp, fg, sc, style);
                        }
                    }
                    if cx > i32::MAX - adv {
                        break;
                    }
                    cx += adv;
                }
            }
            if batch_len > 0 {
                if sc == 1 {
                    blit_ascii_run_1x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                } else {
                    blit_ascii_run_2x(buf, stride_u, batch_x, y_u, &batch[..batch_len], px, bold);
                }
            }
        } else {
            let pad = bold_dx + if italic { 2 * sc } else { 0 };
            for ch in s.chars() {
                if ch == '\n' || ch == '\r' {
                    continue;
                }
                let cp = if ch == '\t' { b' ' as u32 } else { ch as u32 };
                if y_vis && cx < bw && (cx as i64) + (adv as i64) + (pad as i64) > 0 {
                    draw_builtin_glyph_styled(buf, bw, bh, stride, cx, y, cp, fg, sc, style);
                }
                if cx > i32::MAX - adv {
                    break;
                }
                cx += adv;
            }
        }

        if cx > x && (style.contains(TextStyle::UNDERLINE) || style.contains(TextStyle::STRIKE)) {
            let line_h = FONT_H * sc;
            if style.contains(TextStyle::UNDERLINE) {
                let uy = if line_h >= 2 * sc {
                    (y as i64) + (line_h as i64) - 2 * (sc as i64)
                } else {
                    (y as i64) + (line_h as i64) - 1
                };
                fill_solid_clipped(buf, bw, bh, stride, x as i64, uy, cx as i64, uy + (sc as i64), fg);
            }
            if style.contains(TextStyle::STRIKE) {
                let sy = (y as i64) + (line_h / 2) as i64;
                fill_solid_clipped(buf, bw, bh, stride, x as i64, sy, cx as i64, sy + (sc as i64), fg);
            }
        }
        return cx;
    }

    with_backend(|b| {
        for ch in s.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let cp = if ch == '\t' { b' ' as u32 } else { ch as u32 };
            let adv = b.glyph_w(cp, sc).max(0);
            if can_draw && cx < bw && (cx as i64) + (adv as i64) > 0 {
                b.draw_glyph(buf, bw, bh, stride, cx, y, cp, fg, sc, style);
            }
            if cx > i32::MAX - adv {
                break;
            }
            cx += adv;
        }
        cx
    })
    .unwrap_or(x)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text_clipped(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    stride: i32,
    x: i32,
    y: i32,
    max_w: i32,
    s: &str,
    fg: u32,
    scale: i32,
) -> i32 {
    if s.is_empty() || max_w <= 0 {
        return x;
    }
    let sc = clamp_scale(scale);
    if text_width(s, sc) <= max_w {
        return draw_text(buf, bw, bh, stride, x, y, s, fg, sc);
    }

    if !has_backend() {
        let dot_w = FONT_W * sc;
        let ell_w = dot_w.saturating_mul(3);
        let mut cx = x;
        let dots = if ell_w > max_w {
            (max_w / dot_w).min(3)
        } else {
            let limit = max_w - ell_w;
            let max_chars = (limit / dot_w) as usize;
            let mut end_byte = 0usize;
            let mut has_ctrl = false;
            for (count, (idx, ch)) in s.char_indices().enumerate() {
                if count >= max_chars {
                    break;
                }
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    has_ctrl = true;
                }
                end_byte = idx + ch.len_utf8();
            }
            if !has_ctrl {
                cx = draw_text(buf, bw, bh, stride, cx, y, &s[..end_byte], fg, sc);
            } else {
                for ch in s[..end_byte].chars() {
                    let cp = if ch == '\n' || ch == '\r' || ch == '\t' {
                        b' ' as u32
                    } else {
                        ch as u32
                    };
                    if cx < bw && (cx as i64) + (dot_w as i64) > 0 {
                        draw_builtin_glyph_styled(buf, bw, bh, stride, cx, y, cp, fg, sc, TextStyle::NORMAL);
                    }
                    if cx > i32::MAX - dot_w {
                        return cx;
                    }
                    cx += dot_w;
                }
            }
            3
        };
        let ell = match dots {
            0 => "",
            1 => ".",
            2 => "..",
            _ => "...",
        };
        return draw_text(buf, bw, bh, stride, cx, y, ell, fg, sc);
    }

    let can_draw = buf_ok(buf, bw, bh, stride);
    with_backend(|b| {
        let dot_w = b.glyph_w(b'.' as u32, sc).max(0);
        let ell_w = dot_w.saturating_mul(3);
        let mut cx = x;
        let mut used = 0i32;
        let dots = if ell_w > max_w {
            if dot_w > 0 {
                (max_w / dot_w).min(3)
            } else {
                3
            }
        } else {
            let limit = max_w - ell_w;
            for ch in s.chars() {
                let cp = if ch == '\n' || ch == '\r' || ch == '\t' {
                    b' ' as u32
                } else {
                    ch as u32
                };
                let gw = b.glyph_w(cp, sc).max(0);
                if gw > limit - used {
                    break;
                }
                if can_draw && cx < bw && (cx as i64) + (gw as i64) > 0 {
                    b.draw_glyph(buf, bw, bh, stride, cx, y, cp, fg, sc, TextStyle::NORMAL);
                }
                used += gw;
                if cx > i32::MAX - gw {
                    return cx;
                }
                cx += gw;
            }
            3
        };
        for _ in 0..dots {
            if can_draw && cx < bw && (cx as i64) + (dot_w as i64) > 0 {
                b.draw_glyph(buf, bw, bh, stride, cx, y, b'.' as u32, fg, sc, TextStyle::NORMAL);
            }
            if cx > i32::MAX - dot_w {
                break;
            }
            cx += dot_w;
        }
        cx
    })
    .unwrap_or(x)
}

#[allow(clippy::too_many_arguments)]
fn fill_box_premul(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    x0: i64,
    y0: i64,
    w: i64,
    h: i64,
    rgb: u32,
    a: u8,
) {
    if a == 0 || w <= 0 || h <= 0 {
        return;
    }
    let rx0 = x0.max(0);
    let ry0 = y0.max(0);
    let rx1 = (x0 + w).min(bw as i64);
    let ry1 = (y0 + h).min(bh as i64);
    if rx1 <= rx0 || ry1 <= ry0 {
        return;
    }
    let rw = (rx1 - rx0) as usize;
    let rh = (ry1 - ry0) as usize;
    let stride = bw as usize;
    let start = (ry0 as usize) * stride + (rx0 as usize);
    let end = start + (rh - 1) * stride + rw;

    if a == 255 {
        let col = rgb_to_xrgb(rgb);
        if rw == stride {
            buf[start..start + rw * rh].fill(col);
        } else {
            for row in buf[start..end].chunks_mut(stride) {
                row[..rw].fill(col);
            }
        }
        return;
    }

    let a32 = a as u32;
    let inv = 255 - a32;
    let s_rb = (rgb & 0x00FF_00FF) * a32;
    let s_g = ((rgb >> 8) & 0xFF) * a32;
    for row in buf[start..end].chunks_mut(stride) {
        for px in &mut row[..rw] {
            let d = *px;
            let oa = a32 + div255((d >> 24) * inv);
            let rb = s_rb + (d & 0x00FF_00FF) * inv;
            let rb = ((rb + 0x0001_0001 + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
            let g = s_g + ((d >> 8) & 0xFF) * inv;
            let g = (g + 1 + (g >> 8)) & 0xFF00;
            *px = (oa << 24) | rb | g;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_bar(
    buf: &mut [u32],
    bw: i32,
    bh: i32,
    y_top: i32,
    scale: i32,
    text: &str,
    cursor_pos: i32,
    fg_rgb: u32,
    fg_alpha: u8,
    bg_rgb: u32,
    bg_alpha: u8,
) {
    if !buf_ok(buf, bw, bh, bw) {
        return;
    }
    let sc = clamp_scale(scale);
    let sc64 = sc as i64;
    let pad_x = 8 * sc64;
    let pad_y = 4 * sc64;
    fill_box_premul(
        buf,
        bw,
        bh,
        0,
        y_top as i64,
        bw as i64,
        (FONT_H as i64) * sc64 + pad_y * 2,
        bg_rgb,
        bg_alpha,
    );
    if fg_alpha == 0 {
        return;
    }

    let mut cx = pad_x;
    let cy = (y_top as i64) + pad_y;
    let cw = (FONT_W as i64) * sc64;
    let max_cx = (bw as i64) - pad_x;
    let bytes = text.as_bytes();
    let len = bytes.len();

    for (i, &ch) in bytes.iter().enumerate() {
        if cx + cw > max_cx {
            return;
        }
        if (i as i64) == (cursor_pos as i64) {
            fill_box_premul(buf, bw, bh, cx, cy, 2 * sc64, (FONT_H as i64) * sc64, fg_rgb, fg_alpha);
        }
        let g = &FONT8X16[if (0x20..=0x7E).contains(&ch) {
            (ch - 0x20) as usize
        } else {
            (b'?' - 0x20) as usize
        }];
        for (gy, &row_bits) in g.iter().enumerate() {
            let mut bits = row_bits;
            let mut gx = 0i64;
            while bits != 0 {
                if (bits & 0x80) != 0 {
                    fill_box_premul(
                        buf,
                        bw,
                        bh,
                        cx + gx * sc64,
                        cy + (gy as i64) * sc64,
                        sc64,
                        sc64,
                        fg_rgb,
                        fg_alpha,
                    );
                }
                bits <<= 1;
                gx += 1;
            }
        }
        cx += cw;
    }
    if cx + cw <= max_cx && (len as i64) == (cursor_pos as i64) {
        fill_box_premul(buf, bw, bh, cx, cy, 2 * sc64, (FONT_H as i64) * sc64, fg_rgb, fg_alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct CustomFont {
        calls: Cell<usize>,
        last_style: Cell<TextStyle>,
    }

    impl FontBackend for CustomFont {
        fn line_h(&self, scale: i32) -> i32 {
            18 * scale
        }

        fn glyph_w(&self, cp: u32, scale: i32) -> i32 {
            let base = if cp == b'i' as u32 {
                4
            } else if cp == b'W' as u32 {
                12
            } else {
                8
            };
            base * scale
        }

        fn draw_glyph(
            &self,
            buf: &mut [u32],
            bw: i32,
            bh: i32,
            stride: i32,
            x: i32,
            y: i32,
            _cp: u32,
            fg: u32,
            _scale: i32,
            style: TextStyle,
        ) {
            self.calls.set(self.calls.get() + 1);
            self.last_style.set(style);
            if x >= 0 && y >= 0 && x < bw && y < bh {
                buf[(y as usize) * (stride as usize) + (x as usize)] = rgb_to_xrgb(fg);
            }
        }
    }

    #[test]
    fn extra_glyphs_sorted_and_non_fallback() {
        for w in EXTRA_GLYPHS.windows(2) {
            assert!(w[0].0 < w[1].0);
        }
        let qmark = glyph_bitmap(b'?' as u32);
        let new_cps = [
            0x2190, 0x2191, 0x2192, 0x2193, 0x2194, 0x221E, 0x2248, 0x2260, 0x2264, 0x2265,
            0x25B2, 0x25BC, 0x25C0, 0x25B6, 0x2605, 0x2606, 0x00E9, 0x00F6, 0x00FC, 0x00F1,
            0x00F8, 0x25A1, 0x25B8, 0x25BE, 0x25C2, 0x25CF, 0x2714, 0x2715, 0x2718,
        ];
        for cp in new_cps {
            assert_ne!(glyph_bitmap(cp), qmark);
        }
        assert_eq!(glyph_bitmap(0x2714), glyph_bitmap(0x2713));
        assert_eq!(glyph_bitmap(0x2715), glyph_bitmap(0x00D7));
        assert_eq!(glyph_bitmap(0x1F600), qmark);
    }

    #[test]
    fn scale_and_utf8_metrics() {
        assert_eq!(clamp_scale(-5), 1);
        assert_eq!(clamp_scale(0), 1);
        assert_eq!(clamp_scale(999), 16);
        assert_eq!(clamp_scale(2), 2);

        let s = "A\u{00B7}\u{2713}Z";
        assert_eq!(char_count(s), 4);
        assert_eq!(text_width(s, 1), 4 * FONT_W);
        assert_eq!(text_width(s, 2), 4 * FONT_W * 2);

        let mut p = s.as_bytes();
        let expected = [b'A' as u32, 0x00B7, 0x2713, b'Z' as u32];
        for exp in expected {
            let (cp, step) = utf8_next(p).unwrap();
            assert_eq!(cp, exp);
            p = &p[step..];
        }
        assert!(utf8_next(p).is_none());

        assert_eq!(x_for_byte(s, 0, 1), 0);
        assert_eq!(x_for_byte(s, 1, 1), FONT_W);
        assert_eq!(x_for_byte(s, 2, 1), FONT_W);
        assert_eq!(x_for_byte(s, 3, 1), 2 * FONT_W);
        assert_eq!(x_for_byte(s, 6, 1), 3 * FONT_W);
        assert_eq!(x_for_byte(s, 7, 1), 4 * FONT_W);
        assert_eq!(x_for_byte(s, 99, 2), 4 * FONT_W * 2);
        assert_eq!(x_for_byte(s, -5, 1), 0);

        assert_eq!(byte_for_x(s, -10, 2), 0);
        assert_eq!(byte_for_x(s, 7, 2), 0);
        assert_eq!(byte_for_x(s, 9, 2), 1);
        assert_eq!(byte_for_x(s, 25, 2), 3);
        assert_eq!(byte_for_x(s, 41, 2), 6);
        assert_eq!(byte_for_x(s, 200, 2), 7);
    }

    #[test]
    fn utf8_next_fuzz_and_invalid_sequences() {
        let mut rng = 0x5EED_1234_CAFE_BABEu64;
        let mut next_u64 = || {
            rng ^= rng >> 12;
            rng ^= rng << 25;
            rng ^= rng >> 27;
            rng.wrapping_mul(2685821657736338717)
        };
        let mut buf = [0u8; 64];
        for _ in 0..1000 {
            let len = (next_u64() % 65) as usize;
            for b in &mut buf[..len] {
                *b = 1 + (next_u64() % 255) as u8;
            }
            let mut pos = 0;
            let mut steps = 0;
            while pos < len {
                let (cp, adv) = utf8_next(&buf[pos..len]).unwrap();
                assert!((1..=4).contains(&adv));
                assert!(pos + adv <= len);
                assert_ne!(cp, 0);
                pos += adv;
                steps += 1;
            }
            assert!(steps <= len);
        }
        assert_eq!(utf8_next(&[0xC0, 0x80]), Some((0xFFFD, 2)));
        assert_eq!(utf8_next(&[0xED, 0xA0, 0x80]), Some((0xFFFD, 3)));
        assert_eq!(utf8_next(&[0xF4, 0x90, 0x80, 0x80]), Some((0xFFFD, 4)));
    }

    #[test]
    fn wrap_next_hard_word_and_utf8() {
        let hard = "hi\r\n\nthere";
        let mut off = 0;
        let l0 = wrap_next(hard, 200, 1, &mut off).unwrap();
        assert_eq!(&hard[0..l0], "hi");
        let start1 = off;
        let l1 = wrap_next(hard, 200, 1, &mut off).unwrap();
        assert_eq!(l1, 0);
        assert_eq!(start1, 4);
        let start2 = off;
        let l2 = wrap_next(hard, 200, 1, &mut off).unwrap();
        assert_eq!(&hard[start2..start2 + l2], "there");
        assert!(wrap_next(hard, 200, 1, &mut off).is_none());

        let url = "go https://example.com/averylongpath";
        off = 0;
        let mut lines = 0;
        while off < url.len() {
            let before = off;
            let ll = wrap_next(url, 10 * FONT_W, 1, &mut off).unwrap();
            assert!(off > before);
            assert!(ll <= 10);
            lines += 1;
            assert!(lines < 16);
        }
        assert!(lines >= 4);

        let u = "\u{2713}\u{00B7}!";
        off = 0;
        let mut steps = 0;
        while let Some(ll) = wrap_next(u, 1, 1, &mut off) {
            assert!(ll >= 1);
            steps += 1;
        }
        assert_eq!(steps, 3);
    }

    #[test]
    fn long_utf8_byte_for_x_matches_scalar() {
        let mut s = String::new();
        for _ in 0..40 {
            s.push_str("caf\u{00E9} alpha\u{2192}beta 100\u{20AC} star\u{2605} ");
        }
        let total = text_width(&s, 1);
        for tx in (0..=total + 20).step_by(3) {
            let got = byte_for_x(&s, tx, 1);
            let want = byte_for_x_n(s.as_bytes(), tx, 1);
            assert_eq!(got, want, "tx={tx}");
            assert!(s.is_char_boundary(got as usize));
        }
    }

    #[test]
    fn styled_and_batch_parity_1x_2x() {
        let text = "Hello, World! 0123456789 _~#";
        for sc in [1, 2] {
            for bold in [false, true] {
                let style = if bold { TextStyle::BOLD } else { TextStyle::NORMAL };
                let bw = 512;
                let bh = 64;
                let mut buf_batch = vec![0xFF11_2233u32; (bw * bh) as usize];
                let mut buf_single = vec![0xFF11_2233u32; (bw * bh) as usize];

                let end_batch = draw_text_styled(&mut buf_batch, bw, bh, bw, 12, 8, text, 0x00AA_BBCC, sc, style);
                let mut cx = 12;
                for ch in text.chars() {
                    draw_glyph_styled(&mut buf_single, bw, bh, bw, cx, 8, ch as u32, 0x00AA_BBCC, sc, style);
                    cx += FONT_W * sc;
                }
                assert_eq!(end_batch, cx);
                assert_eq!(buf_batch, buf_single, "mismatch sc={sc} bold={bold}");
            }
        }
    }

    #[test]
    fn draw_bar_bounds_and_alpha_noop() {
        let bw = 128;
        let bh = 64;
        let mut buf = vec![0x1122_3344u32; (bw * bh) as usize];
        draw_bar(&mut buf, bw, bh, 10, 1, "hello", 2, 0xFFFFFF, 0, 0x000000, 0);
        assert!(buf.iter().all(|&p| p == 0x1122_3344));

        draw_bar(&mut buf, bw, bh, 10, 1, "hello", 2, 0xFFFFFF, 255, 0x000000, 200);
        for y in 0..10 {
            for x in 0..bw {
                assert_eq!(buf[(y * bw + x) as usize], 0x1122_3344);
            }
        }
        for y in 34..bh {
            for x in 0..bw {
                assert_eq!(buf[(y * bw + x) as usize], 0x1122_3344);
            }
        }
    }

    #[test]
    fn custom_font_backend_dispatch() {
        let fb = Rc::new(CustomFont {
            calls: Cell::new(0),
            last_style: Cell::new(TextStyle::NORMAL),
        });
        set_backend(Some(fb.clone()));
        assert!(has_backend());
        assert_eq!(line_height(1), 18);
        assert_eq!(text_width("iWa", 1), 24);
        assert_eq!(x_for_byte("iWa", 1, 1), 4);
        assert_eq!(x_for_byte("iWa", 2, 1), 16);
        assert_eq!(byte_for_x("iWa", 5, 1), 1);
        assert_eq!(byte_for_x("iWa", 17, 1), 2);

        let mut off = 0;
        let ll = wrap_next("iWi Wa", 22, 1, &mut off).unwrap();
        assert_eq!(ll, 3);

        let mut px = vec![0u32; 128 * 40];
        let end_x = draw_text_styled(
            &mut px,
            128,
            40,
            128,
            2,
            2,
            "iWa",
            0x00FF00,
            1,
            TextStyle::BOLD | TextStyle::UNDERLINE,
        );
        assert_eq!(end_x, 26);
        assert_eq!(fb.calls.get(), 3);
        assert_eq!(fb.last_style.get(), TextStyle::BOLD | TextStyle::UNDERLINE);

        set_backend(None);
        assert!(!has_backend());
    }
}
