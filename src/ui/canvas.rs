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

    pub fn logo(&mut self, x: i32, y: i32, color: u32) {
        for dy in -13i32..=13 {
            for dx in -13..=13 {
                let dist = dx * dx + dy * dy;
                if (82..=169).contains(&dist) || (dx >= 0 && dy.abs() <= 2 && dx <= 10) {
                    self.pixel(x + dx + 13, y + dy + 13, if dy < -5 { YELLOW } else { GOLD });
                }
            }
        }
        self.text(x + 35, y + 5, "Symantec Ghost", color, 120, false);
        self.text(x + 36, y + 5, "Symantec Ghost", color, 120, false);
    }
}
