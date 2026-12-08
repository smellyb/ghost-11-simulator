#[derive(Clone, Debug)]
pub struct Options {
    pub span: bool,
    pub span_mb: u32,
    pub auto_name: bool,
    pub ignore_crc: bool,
    pub verify: bool,
    pub other: [Vec<bool>; 6],
}

pub const TABS: [&str; 7] = [
    "Span/CRC", "Misc", "Tape/SCSI", "Image/Tape", "External", "NetBIOS", "Multicast",
];

pub const OTHER: [&[&str]; 6] = [
    &["Force cloning", "Reboot after operation", "Do not extend partitions"],
    &["Use ASPI driver", "Use SCSI tape"],
    &["Image all sectors", "Preserve boot track"],
    &["Enable USB support", "Enable FireWire support"],
    &["Use NetBIOS"],
    &["Use multicast"],
];

impl Default for Options {
    fn default() -> Self {
        Self {
            span: false, span_mb: 2048, auto_name: true, ignore_crc: false, verify: true,
            other: std::array::from_fn(|i| vec![false; OTHER[i].len()]),
        }
    }
}
