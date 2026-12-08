use super::{font, palette::*};

pub const WIDTH: usize = 640;
pub const HEIGHT: usize = 480;

#[derive(Clone, Copy, Debug)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }

    pub fn inset(self, by: i32) -> Self {
        Self(self.0 + by, self.1 + by, self.2 - by * 2, self.3 - by * 2)
    }
}

pub struct Canvas(pub Vec<u32>);

impl Default for Canvas {
    fn default() -> Self { Self(vec![0; WIDTH * HEIGHT]) }
}

impl Canvas {
    pub fn fill(&mut self, Rect(x, y, w, h): Rect, color: u32) {
        let left = x.clamp(0, WIDTH as i32) as usize;
        let right = (x + w).clamp(0, WIDTH as i32) as usize;
        if left >= right { return; }
        for row in y.max(0)..(y + h).min(HEIGHT as i32) {
            let start = row as usize * WIDTH;
            self.0[start + left..start + right].fill(color);
        }
    }

    pub fn pixel(&mut self, x: i32, y: i32, color: u32) {
        if (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y) {
            self.0[y as usize * WIDTH + x as usize] = color;
        }
    }

    pub fn bevel(&mut self, r: Rect, color: u32, raised: bool) {
        self.fill(r, color);
        let accents = if raised { [(WHITE, BLACK), (LIGHT, GRAY)] } else { [(GRAY, WHITE), (BLACK, LIGHT)] };
        for (offset, (tl, br)) in accents.into_iter().enumerate() {
            let Rect(x, y, w, h) = r.inset(offset as i32);
            self.fill(Rect(x, y, w, 1), tl);
            self.fill(Rect(x, y, 1, h), tl);
            self.fill(Rect(x, y + h - 1, w, 1), br);
            self.fill(Rect(x + w - 1, y + 1, 1, h - 1), br);
        }
    }

    pub fn frame(&mut self, r: Rect, face: u32) {
        let Rect(x, y, w, h) = r;
        self.fill(r, face);
        self.fill(Rect(x, y, w, 1), WHITE);
        self.fill(Rect(x, y + 1, 1, h - 1), WHITE);
        self.fill(Rect(x + 1, y + h - 1, w - 1, 1), ETCH_DARK);
        self.fill(Rect(x + w - 1, y + 1, 1, h - 1), ETCH_DARK);
    }

    pub fn groove(&mut self, x: i32, y: i32, width: i32) {
        self.fill(Rect(x, y, width, 1), ETCH_DARK);
        self.fill(Rect(x, y + 1, width, 1), ETCH_LIGHT);
    }

    pub fn shadow(&mut self, Rect(x, y, w, h): Rect, offset: i32) {
        for row in (y + offset).max(0)..(y + offset + h).min(HEIGHT as i32) {
            let left = if row < y + h { x + w } else { x + offset };
            for col in left.max(0)..(x + offset + w).min(WIDTH as i32) {
                let pixel = &mut self.0[row as usize * WIDTH + col as usize];
                // Darken each channel independently while preserving the wallpaper beneath.
                *pixel = (*pixel & 0x00fefefe) >> 1;
            }
        }
    }

    pub fn wallpaper(&mut self, covered: Rect) {
        for (y, row) in self.0.chunks_exact_mut(WIDTH).enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                if covered.has(x as i32, y as i32) { continue; }
                let (x, y) = (x as u32, y as u32);
                let grain = noise(x, y);
                let marble = (u16::from(interpolated_noise(x + y / 2, y, 16))
                    + u16::from(interpolated_noise(x, y, 6))
                    + 2 * u16::from(grain)) / 4;
                let band = match marble {
                    0..=63 => 0,
                    64..=104 => 1,
                    105..=151 => 2,
                    152..=191 => 3,
                    _ => 4,
                };
                *pixel = WALLPAPER[band];
            }
        }
    }

    pub fn dots(&mut self, Rect(x, y, w, h): Rect, color: u32) {
        for i in (0..w).step_by(2) {
            self.pixel(x + i, y, color);
            self.pixel(x + i, y + h - 1, color);
        }
        for i in (0..h).step_by(2) {
            self.pixel(x, y + i, color);
            self.pixel(x + w - 1, y + i, color);
        }
    }

    pub fn text(&mut self, mut x: i32, y: i32, text: &str, color: u32, limit: i32, hotkeys: bool) {
        let mut underline = false;
        let end = x + limit;
        for c in text.chars() {
            if c == '&' && hotkeys {
                underline = true;
                continue;
            }
            if x + 8 > end { break; }
            for (row, &bits) in font::glyph(c).iter().enumerate() {
                for col in 0..8 {
                    if bits & (0x80 >> col) != 0 {
                        self.pixel(x + col, y + row as i32, color);
                    }
                }
            }
            if underline {
                self.fill(Rect(x, y + 14, 8, 1), color);
                underline = false;
            }
            x += 8;
        }
    }

    pub fn centered(&mut self, r: Rect, text: &str, color: u32, hotkeys: bool) {
        let width = text.chars().filter(|&c| !(hotkeys && c == '&')).count() as i32 * 8;
        let x = r.0 + (r.2 - width).max(0) / 2;
        self.text(x, r.1 + (r.3 - 16) / 2, text, color, r.0 + r.2 - x, hotkeys);
    }

    pub fn text_vertical_ccw(&mut self, x: i32, bottom: i32, text: &str, color: u32) {
        for (index, c) in text.chars().enumerate() {
            for (row, &bits) in font::glyph(c).iter().enumerate() {
                for col in 0..8 {
                    if bits & (0x80 >> col) != 0 {
                        self.pixel(x + row as i32, bottom - index as i32 * 8 - col, color);
                    }
                }
            }
        }
    }

    pub fn embossed_header(&mut self, x: i32, y: i32, text: &str) {
        for (offset, color) in [(1, BLACK), (0, WHITE)] {
            for (index, c) in text.chars().enumerate() {
                for (row, &bits) in font::glyph(c).iter().enumerate() {
                    for col in 0..8 {
                        if bits & (0x80 >> col) != 0 {
                            self.pixel(x + index as i32 * 20 / 3 + col * 6 / 8 + offset,
                                y + row as i32 + offset, color);
                        }
                    }
                }
            }
        }
    }

    pub fn symantec_emblem(&mut self, center: i32, top: i32) {
        let x = center - 55;
        let y = top + 16;
        for dy in -16i32..=16 {
            // Two opposing half-circles form the S-shaped boundary.
            let half_y = dy.abs() - 8;
            let arc = (64.0 - f64::from(half_y * half_y)).sqrt() as i32;
            let split = if dy < 0 { -arc } else { arc };
            for dx in -16..=16 {
                let radius_sq = dx * dx + dy * dy;
                if radius_sq <= 256 {
                    let color = if dx < split && radius_sq < 245 { WHITE } else { BLACK };
                    self.pixel(x + 16 + dx, y + dy, color);
                }
            }
        }
        self.text(x + 38, top + 8, "symantec.", BLACK, 74, false);
        self.text(x + 39, top + 8, "symantec.", BLACK, 74, false);
    }
}

fn noise(x: u32, y: u32) -> u8 {
    let n = x.wrapping_mul(0x9e3779b1) ^ y.wrapping_mul(0x85ebca77) ^ 0xc2b2ae3d;
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    let n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as u8
}

fn interpolated_noise(x: u32, y: u32, cell: u32) -> u8 {
    let (gx, gy) = (x / cell, y / cell);
    let (dx, dy) = (x % cell, y % cell);
    let blend = |a, b, t| (a * (cell - t) + b * t) / cell;
    let top = blend(u32::from(noise(gx, gy)), u32::from(noise(gx + 1, gy)), dx);
    let bottom = blend(u32::from(noise(gx, gy + 1)), u32::from(noise(gx + 1, gy + 1)), dx);
    blend(top, bottom, dy) as u8
}
