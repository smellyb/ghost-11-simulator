const FONT: &[u8; 4096] = include_bytes!("vga8.f16");

pub fn glyph(c: char) -> &'static [u8] {
    let code = match c {
        '►' => 16, '▲' => 30, '▼' => 31, '✓' => 251,
        c if c.is_ascii() => c as usize,
        _ => b'?' as usize,
    };
    &FONT[code * 16..(code + 1) * 16]
}
