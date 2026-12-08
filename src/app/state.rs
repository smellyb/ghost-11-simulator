use crate::{
    model::{disk::{Drive, Volume}, image::{Compression, Image}, options::Options},
    sim::{engine::{Job, Location}, preset},
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Flow { DiskClone, DiskSave, DiskLoad, PartClone, PartSave, PartLoad, CheckImage, CheckDisk }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    About, Menu, SourceDrive, SourcePart, Browser, ImagePart, TargetDrive, TargetPart, Sizes,
    Compress, Confirm, Progress, Complete, Options, Session, Connection, Quit, Reset,
}

#[derive(Clone, Debug, Default)]
pub struct Browser {
    pub volume: Option<Volume>,
    pub directory: String,
    pub filename: Edit,
    pub dropdown: bool,
    pub offset: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Edit { pub text: String, pub cursor: usize }

impl Edit {
    pub fn set(&mut self, text: String) { self.cursor = text.len(); self.text = text; }
}

#[derive(Clone, Debug)]
pub struct Alert {
    pub title: &'static str,
    pub message: &'static str,
    pub confirm: bool,
    pub return_focus: Option<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Menu(usize, usize), Row(usize), MarkPart(usize), Look, Volume(Volume), FileName, NewFolder, FolderName,
    Size(usize), SessionName, Tab(usize), Toggle(usize), SpanSize, Yes, No, Cancel, Reset,
    Compression(Compression), Scroll(bool),
}

pub struct App {
    pub screen: Screen,
    pub history: Vec<(Screen, Option<Action>)>,
    pub flow: Flow,
    pub drives: Vec<Drive>,
    pub options: Options,
    pub draft: Options,
    pub tab: usize,
    pub span_size: Edit,
    pub menu: [usize; 3],
    pub depth: usize,
    pub focus: Option<Action>,
    pub selection: usize,
    pub source_drive: usize,
    pub source_part: usize,
    pub source_parts: Vec<usize>,
    pub target_drive: usize,
    pub target_part: usize,
    pub file: Option<Location>,
    pub image: Option<Arc<Image>>,
    pub browser: Browser,
    pub sizes: Vec<Edit>,
    pub alert: Option<Alert>,
    pub folder: Option<Edit>,
    pub session: Edit,
    pub connection: String,
    pub compression: Compression,
    pub job: Option<Job>,
    pub elapsed: f64,
    pub duration: f64,
    pub amount: u32,
    pub progress_files: Vec<String>,
    pub source_text: String,
    pub destination_text: String,
    pub result: &'static str,
    pub exit: bool,
    pub last_click: Option<(Action, f64, bool)>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            screen: Screen::About, history: vec![], flow: Flow::DiskClone, drives: preset::drives(),
            options: Options::default(), draft: Options::default(), tab: 0, span_size: Edit::default(),
            menu: [0; 3], depth: 1, focus: Some(Action::Yes), selection: 0, source_drive: 0,
            source_part: 0, source_parts: vec![], target_drive: 0, target_part: 0,
            file: None, image: None, browser: Browser::default(), sizes: vec![], alert: None,
            folder: None, session: Edit::default(), connection: String::new(),
            compression: Compression::None, job: None, elapsed: 0.0, duration: 0.0, amount: 0,
            progress_files: vec![], source_text: String::new(), destination_text: String::new(),
            result: "", exit: false, last_click: None,
        }
    }
}

impl Flow {
    pub fn save(self) -> bool { matches!(self, Self::DiskSave | Self::PartSave) }

    pub fn question(self) -> &'static str {
        match self {
            Self::DiskClone => "Proceed with disk clone?\nDestination drive will be permanently overwritten.",
            Self::DiskLoad => "Proceed with disk restore?\nDestination drive will be permanently overwritten.",
            Self::PartClone => "Proceed with partition clone?\nDestination partition will be permanently overwritten.",
            Self::PartLoad => "Proceed with partition restore?\nDestination partition will be permanently overwritten.",
            Self::DiskSave | Self::PartSave => "Proceed with image file creation?",
            Self::CheckImage => "Proceed with Image File Integrity Check?",
            Self::CheckDisk => "Proceed with Disk Integrity Check?",
        }
    }
}

pub const MENU: &[(&str, bool)] = &[("&Local", true), ("&Peer to peer", true),
    ("&GhostCast", true), ("&Options", false), ("&Help", false), ("&Quit", false)];

pub fn menu_items(menu: &[usize; 3], level: usize) -> &'static [(&'static str, bool)] {
    match (level, menu[0], menu[1]) {
        (0, _, _) => MENU,
        (1, 0, _) => &[("&Disk", true), ("&Partition", true), ("&Check", true)],
        (1, 1, _) => &[("&LPT", true), ("&USB", true), ("&TCP/IP", true)],
        (1, 2, _) => &[("&Unicast", false), ("&Multicast", false), ("&Directed Broadcast", false)],
        (2, 0, 0) => &[("To &Disk", false), ("To &Image", false), ("&From Image", false)],
        (2, 0, 1) => &[("To &Partition", false), ("To &Image", false), ("&From Image", false)],
        (2, 0, 2) => &[("&Image File", false), ("&Disk", false)],
        (2, 1, _) => &[("&Master", false), ("&Slave", false)],
        _ => &[],
    }
}

pub fn menu_title(menu: &[usize; 3], level: usize) -> &'static str {
    match (level, menu[0]) {
        (0, _) => "Symantec",
        (1, 0) => "Action",
        (1, 1) => "Peer to peer",
        (1, 2) => "GhostCast",
        (2, 0) => ["Disk", "Partition", "Check"][menu[1]],
        (2, 1) => ["LPT", "USB", "TCP/IP"][menu[1]],
        _ => "",
    }
}

pub fn menu_dividers(menu: &[usize; 3], level: usize) -> &'static [usize] {
    match (level, menu[0], menu[1]) {
        (0, _, _) => &[1, 3],
        (1, 0, _) | (2, 0, 0 | 1) => &[2],
        _ => &[],
    }
}
