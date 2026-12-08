use super::state::{menu_items, Action, Alert, App, Browser, Edit, Flow, Screen};
use crate::{
    model::{disk::{child, valid_name, Entry, Partition, Volume}, image::Compression},
    sim::engine::{self, Job, Location},
};

impl App {
    pub fn push(&mut self, screen: Screen, focus: Option<Action>) {
        self.history.push((self.screen, self.focus));
        self.screen = screen;
        self.focus = focus;
        self.selection = match focus { Some(Action::Row(i)) => i, _ => 0 };
        self.last_click = None;
    }

    pub fn menu(&mut self) {
        self.screen = Screen::Menu;
        self.history.clear();
        self.focus = None;
        self.depth = 1;
        self.alert = None;
        self.folder = None;
        self.last_click = None;
    }

    pub fn back(&mut self) {
        if let Some(alert) = self.alert.take() {
            self.focus = alert.return_focus;
            return;
        }
        if self.folder.take().is_some() {
            self.focus = Some(Action::NewFolder);
            return;
        }
        if self.screen == Screen::Browser && self.browser.dropdown {
            self.browser.dropdown = false;
            self.focus = Some(Action::Look);
            return;
        }
        match self.screen {
            Screen::Menu => self.depth = self.depth.saturating_sub(1).max(1),
            Screen::About | Screen::Complete => self.menu(),
            Screen::Progress | Screen::Reset => {}
            _ => match self.history.pop() {
                Some((screen, focus)) => {
                    self.screen = screen;
                    self.focus = focus;
                    if let Some(Action::Row(i)) = focus { self.selection = i; }
                    self.last_click = None;
                }
                None => self.menu(),
            },
        }
    }

    pub fn error(&mut self, message: &'static str) {
        self.show_alert("Error", message, false);
    }

    fn show_alert(&mut self, title: &'static str, message: &'static str, confirm: bool) {
        self.alert = Some(Alert { title, message, confirm, return_focus: self.focus });
        self.focus = Some(if confirm { Action::No } else { Action::Yes });
    }

    pub fn begin(&mut self, flow: Flow) {
        self.flow = flow;
        self.image = None;
        self.file = None;
        self.job = None;
        self.source_parts.clear();
        self.compression = Compression::None;
        match flow {
            Flow::DiskLoad | Flow::PartLoad | Flow::CheckImage => self.open_browser(),
            _ => self.push(Screen::SourceDrive, Some(Action::Row(0))),
        }
    }

    pub fn open_menu(&mut self, level: usize, index: usize, activate: bool) {
        if level >= 3 { return; }
        let Some(&(label, children)) = menu_items(&self.menu, level).get(index) else { return; };
        self.menu[level] = index;
        self.depth = level + 1;
        if children {
            self.depth += 1;
            self.menu[level + 1] = 0;
            return;
        }
        if !activate { return; }
        match (level, self.menu[0], self.menu[1], index) {
            (0, 3, _, _) => {
                self.draft = self.options.clone();
                self.tab = 0;
                self.span_size.set(self.options.span_mb.to_string());
                self.push(Screen::Options, Some(Action::Tab(0)));
            }
            (0, 4, _, _) => self.push(Screen::About, Some(Action::Yes)),
            (0, 5, _, _) => self.push(Screen::Quit, Some(Action::No)),
            (1, 2, _, _) => {
                self.connection = label.replace('&', "");
                self.session = Edit::default();
                self.push(Screen::Session, Some(Action::SessionName));
            }
            (2, 1, transport, role) => {
                self.connection = format!("{} {}", ["LPT", "USB", "TCP/IP"][transport], ["Master", "Slave"][role]);
                self.session = Edit::default();
                self.push(Screen::Connection, Some(Action::Cancel));
            }
            (2, 0, group, operation) => self.begin([
                [Flow::DiskClone, Flow::DiskSave, Flow::DiskLoad],
                [Flow::PartClone, Flow::PartSave, Flow::PartLoad],
                [Flow::CheckImage, Flow::CheckDisk, Flow::CheckDisk],
            ][group][operation]),
            _ => {}
        }
    }

    fn open_browser(&mut self) {
        let preferred = if self.flow.save() {
            self.volumes().into_iter().find(|&v| !self.source_conflicts(v))
        } else {
            Some(Volume(0, 0))
        };
        self.browser = Browser { volume: preferred, ..Browser::default() };
        self.push(Screen::Browser, Some(Action::FileName));
    }

    pub fn volumes(&self) -> Vec<Volume> {
        self.drives.iter().enumerate().flat_map(|(d, drive)| {
            (0..drive.parts.len()).map(move |p| Volume(d, p))
        }).collect()
    }

    fn source_conflicts(&self, v: Volume) -> bool {
        v.0 == self.source_drive && (self.flow == Flow::DiskSave || self.source_parts.contains(&v.1))
    }

    pub fn browse_volume(&mut self, volume: Volume) {
        if self.flow.save() && self.source_conflicts(volume) {
            self.error("Cannot save the image to the source drive or partition.");
            return;
        }
        self.browser.volume = Some(volume);
        self.browser.directory.clear();
        self.browser.offset = 0;
        self.browser.dropdown = false;
        self.focus = Some(Action::FileName);
    }

    pub fn browser_rows(&self) -> Vec<(String, bool)> {
        let mut rows = vec![];
        let Some(v) = self.browser.volume else { return rows; };
        let partition = engine::volume(&self.drives, v);
        let dir = &self.browser.directory;
        if !dir.is_empty() { rows.push(("..".into(), true)); }
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}\\") };
        for (path, entry) in &partition.entries {
            if let Some(name) = path.strip_prefix(&prefix) {
                if name.contains('\\') { continue; }
                match entry {
                    Entry::Directory => rows.push((name.to_owned(), true)),
                    Entry::Image(_, _) => rows.push((name.to_owned(), false)),
                    _ => {}
                }
            }
        }
        rows.sort_by(|(an, ad), (bn, bd)| bd.cmp(ad).then_with(|| an.cmp(bn)));
        rows
    }

    pub fn file_row(&mut self, index: usize, open: bool) {
        let Some((name, directory)) = self.browser_rows().get(index).cloned() else { return; };
        if directory {
            if open {
                self.browser.directory = if name == ".." {
                    self.browser.directory.rsplit_once('\\').map_or(String::new(), |(dir, _)| dir.into())
                } else {
                    child(&self.browser.directory, &name)
                };
                self.browser.offset = 0;
                self.focus = Some(Action::FileName);
                self.browser.filename = Edit::default();
                self.last_click = None;
            }
        } else {
            self.browser.filename.set(name);
            if open { self.submit_file(); }
        }
    }

    pub fn make_folder(&mut self) {
        let (Some(v), Some(name)) = (self.browser.volume, self.folder.as_ref()) else { return; };
        match engine::volume_mut(&mut self.drives, v).mkdir(&self.browser.directory, name.text.trim()) {
            Ok(()) => {
                self.folder = None;
                self.focus = Some(Action::NewFolder);
            }
            Err(message) => self.error(message),
        }
    }

    pub fn submit_file(&mut self) {
        let Some(volume) = self.browser.volume else {
            self.error("Select a destination partition.");
            return;
        };
        let mut name = self.browser.filename.text.trim().to_ascii_uppercase();
        if name.is_empty() && !self.flow.save() {
            let index = match self.focus {
                Some(Action::Row(i)) => i,
                _ => self.selection,
            };
            if index < self.browser_rows().len() {
                self.file_row(index, true);
                return;
            }
        }
        if !valid_name(&name) {
            self.error("Invalid image file name.");
            return;
        }
        if !name.contains('.') { name.push_str(".GHO"); }
        if !name.ends_with(".GHO") {
            self.error("Select a Ghost image file (*.GHO).");
            return;
        }
        let at = Location { volume, path: child(&self.browser.directory, &name) };
        if self.flow.save() {
            if self.source_conflicts(volume) {
                self.error("Cannot save the image to the source drive or partition.");
                return;
            }
            self.file = Some(at.clone());
            match engine::volume(&self.drives, volume).entries.get(&at.path) {
                Some(Entry::Directory | Entry::Span { .. }) => self.error("Invalid image file name."),
                Some(_) => self.show_alert("Question", "File already exists. Overwrite?", true),
                None => self.push(Screen::Compress, Some(Action::Compression(Compression::None))),
            }
        } else {
            match engine::image(&self.drives, &at) {
                Ok(image) => {
                    if self.flow == Flow::DiskLoad && !image.disk {
                        self.error("This is a partition image. Select a disk image.");
                        return;
                    }
                    if self.flow != Flow::CheckImage {
                        if let Err(message) = engine::check_image(&self.drives, &at, &self.options) {
                            self.error(message);
                            return;
                        }
                    }
                    self.file = Some(at.clone());
                    self.image = Some(image);
                    match self.flow {
                        Flow::DiskLoad => self.push(Screen::TargetDrive, Some(Action::Row(0))),
                        Flow::PartLoad => self.push(Screen::ImagePart, Some(Action::Row(0))),
                        Flow::CheckImage => self.confirm(Job::CheckImage(at)),
                        _ => {}
                    }
                }
                Err(message) => self.error(message),
            }
        }
    }

    pub fn disk_parts(&self) -> &[Partition] {
        if self.flow == Flow::DiskLoad {
            &self.image.as_ref().expect("disk restore has an image").parts
        } else {
            &self.drives[self.source_drive].parts
        }
    }

    pub fn choose_row(&mut self, i: usize) {
        match self.screen {
            Screen::SourceDrive if i < self.drives.len() => {
                self.source_drive = i;
                self.source_parts.clear();
                match self.flow {
                    Flow::DiskClone => self.push(Screen::TargetDrive, Some(Action::Row(0))),
                    Flow::DiskSave => self.open_browser(),
                    Flow::CheckDisk => self.confirm(Job::CheckDisk(i)),
                    _ => self.push(Screen::SourcePart, Some(Action::Row(0))),
                }
            }
            Screen::SourcePart if i < self.drives[self.source_drive].parts.len() => {
                self.source_part = i;
                if self.flow.save() {
                    if self.source_parts.is_empty() { self.source_parts.push(i); }
                    self.open_browser();
                } else {
                    self.push(Screen::TargetDrive, Some(Action::Row(0)));
                }
            }
            Screen::ImagePart if self.image.as_ref().is_some_and(|image| i < image.parts.len()) => {
                self.source_part = i;
                self.push(Screen::TargetDrive, Some(Action::Row(0)));
            }
            Screen::TargetDrive if i < self.drives.len() => {
                if self.flow == Flow::DiskClone && i == self.source_drive {
                    self.error("Source and destination drives must be different.");
                    return;
                }
                if self.flow == Flow::DiskLoad && self.file.as_ref().is_some_and(|at| at.volume.0 == i) {
                    self.error("Cannot restore to the drive containing the image file.");
                    return;
                }
                self.target_drive = i;
                if matches!(self.flow, Flow::DiskLoad | Flow::DiskClone) {
                    let values = engine::default_sizes(self.disk_parts(), self.drives[i].size);
                    self.sizes = values.into_iter().map(|size| {
                        let text = size.to_string();
                        Edit { cursor: text.len(), text }
                    }).collect();
                    self.push(Screen::Sizes, Some(Action::Size(0)));
                } else {
                    self.push(Screen::TargetPart, Some(Action::Row(0)));
                }
            }
            Screen::TargetPart if i < self.drives[self.target_drive].parts.len() => {
                let target = Volume(self.target_drive, i);
                if self.flow == Flow::PartClone && target == Volume(self.source_drive, self.source_part) {
                    self.error("Source and destination partitions must be different.");
                    return;
                }
                if self.flow == Flow::PartLoad && self.file.as_ref().is_some_and(|at| at.volume == target) {
                    self.error("Cannot restore to the partition containing the image file.");
                    return;
                }
                self.target_part = i;
                let part = if self.flow == Flow::PartLoad {
                    self.image.as_ref().unwrap().parts[self.source_part].clone()
                } else {
                    self.drives[self.source_drive].parts[self.source_part].clone()
                };
                self.confirm(Job::Part { target, part });
            }
            _ => {}
        }
    }

    pub fn submit_sizes(&mut self) {
        let sizes: Result<Vec<u32>, _> = self.sizes.iter().map(|size| size.text.parse()).collect();
        match sizes {
            Ok(sizes) => self.confirm(Job::Disk { target: self.target_drive, parts: self.disk_parts().to_vec(), sizes }),
            Err(_) => self.error("Invalid partition size."),
        }
    }

    pub fn compress(&mut self, compression: Compression) {
        let Some(at) = self.file.clone() else { return; };
        let disk = self.flow == Flow::DiskSave;
        let parts = if disk { self.drives[self.source_drive].parts.clone() } else {
            self.source_parts.iter().map(|&i| self.drives[self.source_drive].parts[i].clone()).collect()
        };
        self.compression = compression;
        self.confirm(Job::Write { at, parts, disk, compression });
    }

    fn confirm(&mut self, job: Job) {
        match job.validate(&self.drives, &self.options) {
            Err(message) => self.error(message),
            Ok(()) => {
                self.job = Some(job);
                self.push(Screen::Confirm, Some(Action::No));
            }
        }
    }

    pub fn start_job(&mut self) {
        let Some(job) = &self.job else { return; };
        self.amount = job.amount(&self.drives);
        self.compression = match job {
            Job::Write { .. } => job.compression(),
            _ => self.image.as_ref().map_or(Compression::None, |image| image.compression),
        };
        self.elapsed = 0.0;
        self.duration = match self.compression { Compression::None => 3.0, Compression::Fast => 4.0, Compression::High => 5.5 };
        if self.flow.save() && self.options.verify { self.duration += 0.8; }
        let file = self.file.as_ref().map(|at| format!("{}:\\{}", at.volume, at.path)).unwrap_or_default();
        self.source_text = match self.flow {
            Flow::PartSave | Flow::PartClone => format!("Partition {}", Volume(self.source_drive, self.source_part)),
            Flow::DiskLoad | Flow::PartLoad | Flow::CheckImage => file.clone(),
            _ => format!("Drive {}", self.source_drive + 1),
        };
        self.destination_text = match self.flow {
            Flow::DiskClone | Flow::DiskLoad => format!("Drive {}", self.target_drive + 1),
            Flow::PartClone | Flow::PartLoad => format!("Partition {}", Volume(self.target_drive, self.target_part)),
            Flow::DiskSave | Flow::PartSave => file,
            _ => String::new(),
        };
        let parts: &[Partition] = match job {
            Job::Write { parts, .. } | Job::Disk { parts, .. } => parts,
            Job::Part { part, .. } => std::slice::from_ref(part),
            Job::CheckImage(_) => self.image.as_ref().map_or(&[][..], |image| image.parts.as_slice()),
            Job::CheckDisk(i) => &self.drives[*i].parts,
        };
        self.progress_files = parts.iter().flat_map(|p| {
            p.entries.iter().filter(|(_, e)| !matches!(e, Entry::Directory)).map(|(path, _)| path.clone())
        }).collect();
        self.push(Screen::Progress, None);
    }

    pub fn advance(&mut self, seconds: f64) {
        self.elapsed += seconds;
        if self.screen == Screen::Reset && self.elapsed >= 0.65 {
            self.screen = Screen::About;
            self.focus = Some(Action::Yes);
        }
        if self.screen == Screen::Progress && self.elapsed >= self.duration + 0.2 {
            if let Some(job) = self.job.take() {
                match job.run(&mut self.drives, &self.options) {
                    Ok(message) => {
                        self.result = message;
                        self.push(Screen::Complete, Some(Action::Yes));
                    }
                    Err(message) => {
                        self.menu();
                        self.error(message);
                    }
                }
            }
        }
    }
}
