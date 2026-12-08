use super::{canvas::{Canvas, Rect}, palette::*};
use crate::{
    app::state::{menu_dividers, menu_items, menu_title, Action, App, Edit, Flow, Screen},
    model::{image::Compression, options::{OTHER, TABS}},
    sim::engine,
};

pub const ROWS: usize = 8;
const BROWSER: Rect = Rect(55, 86, 530, 308);
const MAIN_FRAME: Rect = Rect(16, 20, 608, 434);
const HEADER: &str = "Symantec Ghost 11.0.2   Copyright (C) 1998-2007 Symantec Corporation. All rights reserved.";
const MENU_ROW: i32 = 21;
const MENU_GAP: i32 = 8;

#[derive(Clone, Copy)]
pub struct Control {
    pub rect: Rect,
    pub action: Action,
}

#[derive(Default)]
pub struct View { pub controls: Vec<Control> }

struct Layout<'a, 'c> {
    app: &'a App,
    canvas: Option<&'c mut Canvas>,
    view: View,
    focus: bool,
}

pub fn view(app: &App, canvas: Option<&mut Canvas>) -> View {
    let mut layout = Layout { app, canvas, view: View::default(), focus: app.alert.is_none() && app.folder.is_none() };
    layout.draw();
    layout.view
}

impl Layout<'_, '_> {
    fn fill(&mut self, r: Rect, c: u32) { if let Some(cv) = &mut self.canvas { cv.fill(r, c); } }
    fn bevel(&mut self, r: Rect, c: u32, raised: bool) { if let Some(cv) = &mut self.canvas { cv.bevel(r, c, raised); } }
    fn text(&mut self, r: Rect, s: &str, c: u32) {
        if let Some(cv) = &mut self.canvas { cv.text(r.0, r.1 + (r.3 - 16) / 2, s, c, r.2, false); }
    }
    fn center(&mut self, r: Rect, s: &str, c: u32, hot: bool) {
        if let Some(cv) = &mut self.canvas { cv.centered(r, s, c, hot); }
    }

    fn panel(&mut self, r: Rect, title: &str) {
        if let Some(cv) = &mut self.canvas {
            cv.shadow(r, 6);
            cv.frame(r, DIALOG);
            cv.groove(r.0 + 3, r.1 + 24, r.2 - 6);
        }
        let titlebar = Rect(r.0 + 4, r.1 + 4, r.2 - 8, 20);
        self.fill(titlebar, FACE);
        self.text(Rect(titlebar.0 + 4, titlebar.1, titlebar.2 - 8, 20), title, BLACK);
    }

    fn control(&mut self, r: Rect, action: Action) -> bool {
        self.view.controls.push(Control { rect: r, action });
        self.focus && self.app.focus == Some(action)
    }

    fn dots(&mut self, r: Rect, color: u32) {
        if let Some(cv) = &mut self.canvas { cv.dots(r, color); }
    }

    fn button(&mut self, r: Rect, action: Action, label: &str) {
        let focused = self.control(r, action);
        self.bevel(r, FACE, true);
        self.center(r.inset(3), label, BLACK, true);
        if focused { self.dots(r.inset(4), BLACK); }
    }

    fn buttons(&mut self, r: Rect, buttons: &[(Action, &str)]) {
        let width = if buttons.iter().any(|(_, s)| s.len() > 12) { 144 } else { 92 };
        let space = 12;
        let total = (width + space) * buttons.len() as i32 - space;
        for (i, &(action, label)) in buttons.iter().enumerate() {
            let x = r.0 + (r.2 - total) / 2 + i as i32 * (width + space);
            self.button(Rect(x, r.1 + r.3 - 36, width, 24), action, label);
        }
    }

    fn edit(&mut self, r: Rect, action: Action, value: &Edit) {
        let focused = self.control(r, action);
        self.bevel(r, WHITE, false);
        let cells = ((r.2 - 10) / 8).max(1) as usize;
        let start = if focused { value.cursor.saturating_sub(cells - 1) } else { 0 };
        self.text(Rect(r.0 + 4, r.1, r.2 - 8, r.3), &value.text[start..], BLACK);
        if focused {
            self.dots(r.inset(3), BLACK);
            self.fill(Rect(r.0 + 4 + 8 * (value.cursor - start) as i32, r.1 + 4, 1, r.3 - 8), BLACK);
        }
    }

    fn check(&mut self, r: Rect, action: Action, label: &str, value: bool) {
        let focused = self.control(r, action);
        self.bevel(Rect(r.0 + 2, r.1 + 4, 14, 14), WHITE, false);
        if value { self.center(Rect(r.0 + 2, r.1 + 3, 14, 16), "✓", BLACK, false); }
        self.text(Rect(r.0 + 21, r.1, r.2 - 21, r.3), label, BLACK);
        if focused { self.dots(r, BLACK); }
    }

    fn row(&mut self, r: Rect, action: Action, selected: bool) -> u32 {
        let focused = self.control(r, action);
        if selected || focused { self.fill(r, NAVY); }
        if focused { self.dots(r, WHITE); }
        if selected || focused { WHITE } else { BLACK }
    }

    fn radio(&mut self, x: i32, y: i32, selected: bool, color: u32) {
        for (dy, left, right) in [(0, 3, 7), (1, 2, 8), (2, 1, 9), (8, 1, 9), (9, 2, 8), (10, 3, 7)] {
            self.fill(Rect(x + left, y + dy, right - left + 1, 1), color);
        }
        self.fill(Rect(x, y + 3, 1, 5), color);
        self.fill(Rect(x + 10, y + 3, 1, 5), color);
        if selected { self.fill(Rect(x + 3, y + 3, 5, 5), color); }
    }

    fn columns(&mut self, r: Rect, col: &[i32], cells: &[&str], color: u32) {
        let mut x = r.0;
        for (&w, cell) in col.iter().zip(cells) {
            self.text(Rect(x + 3, r.1, w - 4, r.3), cell, color);
            x += w;
        }
    }

    fn menus(&mut self) {
        let a = self.app;
        let menu = &a.menu;
        let mut x = 26;
        let mut y = 0;
        for level in 0..a.depth {
            let items = menu_items(menu, level);
            let dividers = menu_dividers(menu, level);
            let title = menu_title(menu, level);
            let label_width = items.iter().map(|(label, child)| {
                label.chars().filter(|&c| c != '&').count() as i32 * 8 + if *child { 12 } else { 0 }
            }).max().unwrap_or(0);
            let width = (label_width + 35).max(100);
            let h = (items.len() as i32 * MENU_ROW + dividers.len() as i32 * MENU_GAP + 8)
                .max(title.len() as i32 * 8 + 8);
            y = if level == 0 { 406 - h } else { y.min(445 - h) };
            let panel = Rect(x, y, width, h);
            if let Some(cv) = &mut self.canvas {
                cv.shadow(panel, 6);
                cv.frame(panel, MENU_FACE);
                cv.fill(Rect(x + 2, y + 2, 18, h - 4), FRAME);
                cv.text_vertical_ccw(x + 3, y + h - 5, title, BLACK);
            }
            let mut row_y = y + 4;
            let mut cascade_y = row_y;
            for (i, &(label, child)) in items.iter().enumerate() {
                if dividers.contains(&i) {
                    if let Some(cv) = &mut self.canvas { cv.groove(x + 24, row_y + 3, width - 29); }
                    row_y += MENU_GAP;
                }
                let r = Rect(x + 22, row_y, width - 26, MENU_ROW);
                self.control(r, Action::Menu(level, i));
                let selected = i == menu[level];
                let color = if selected { WHITE } else { BLACK };
                if selected { cascade_y = row_y + 2; }
                if let Some(cv) = &mut self.canvas {
                    if selected { cv.frame(r, MENU_SELECTED); }
                    cv.text(r.0 + 4, r.1 + 2, label, color, r.2 - if child { 15 } else { 8 }, true);
                    if child {
                        for column in 0i32..5 {
                            cv.fill(Rect(r.0 + r.2 - 9 + column, r.1 + 6 + column, 1, 9 - 2 * column), BLACK);
                        }
                    }
                }
                row_y += MENU_ROW;
            }
            x += width - 16;
            y = cascade_y;
        }
    }

    fn tables(&mut self) {
        let a = self.app;
        let r = Rect(24, 115, 586, 250);
        let title = match a.screen {
            Screen::SourceDrive if a.flow == Flow::CheckDisk => "Select local drive by clicking on the drive number".into(),
            Screen::SourceDrive => "Select local source drive by clicking on the drive number".into(),
            Screen::TargetDrive => "Select local destination drive by clicking on the drive number".into(),
            Screen::SourcePart if a.flow.save() => format!("Select source partition(s) from Basic drive: {}", a.source_drive + 1),
            Screen::SourcePart => format!("Select source partition from Basic drive: {}", a.source_drive + 1),
            Screen::ImagePart => "Select source partition from image file".into(),
            Screen::TargetPart => format!("Select destination partition from Basic drive: {}", a.target_drive + 1),
            _ => "Destination Drive Details".into(),
        };
        self.panel(r, &title);
        self.bevel(Rect(33, 147, 568, 163), WHITE, false);
        self.fill(Rect(35, 149, 564, 20), FACE);
        let head = Rect(35, 149, 564, 20);
        if matches!(a.screen, Screen::SourceDrive | Screen::TargetDrive) {
            let col = [52, 80, 51, 80, 52, 64, 185];
            self.columns(head, &col, &["Drive", "Size (MB)", "Type", "Cylinders", "Heads", "Sectors", "Description"], BLACK);
            for (i, d) in a.drives.iter().enumerate() {
                let row = Rect(35, 170 + 22 * i as i32, 564, 22);
                let c = self.row(row, Action::Row(i), i == a.selection);
                self.columns(row, &col, &[&(i+1).to_string(), &d.size.to_string(), "Basic",
                    &d.cylinders.to_string(), "255", "63", d.description], c);
            }
        } else if a.screen == Screen::Sizes {
            let col = [56, 94, 136, 139, 139];
            self.columns(head, &col, &["Part", "Type", "New Size", "Old Size", "Data Size"], BLACK);
            for (i, p) in a.disk_parts().iter().enumerate() {
                let row = Rect(35, 170 + 24 * i as i32, 564, 24);
                self.columns(row, &col, &[&(i+1).to_string(), p.kind, "", &p.size.to_string(), &p.used().to_string()], BLACK);
                self.edit(Rect(188, row.1 + 1, 124, 22), Action::Size(i), &a.sizes[i]);
            }
        } else {
            let parts = match a.screen {
                Screen::SourcePart => a.drives[a.source_drive].parts.as_slice(),
                Screen::TargetPart => a.drives[a.target_drive].parts.as_slice(),
                _ => a.image.as_ref().map_or(&[][..], |image| image.parts.as_slice()),
            };
            let col = [53, 68, 30, 96, 104, 100, 113];
            self.columns(head, &col, &["Part", "Type", "ID", "Description", "Volume Label", "Size in MB", "Data in MB"], BLACK);
            for (i, p) in parts.iter().enumerate() {
                let row = Rect(35, 170 + 22 * i as i32, 564, 22);
                let number = (i + 1).to_string();
                let c = self.row(row, Action::Row(i), i == a.selection);
                self.columns(row, &col, &[&number, p.kind, p.id, p.fs, p.label, &p.size.to_string(), &p.used().to_string()], c);
                if a.screen == Screen::SourcePart && a.flow.save() {
                    self.check(Rect(row.0 + 27, row.1, 22, 22), Action::MarkPart(i), "", a.source_parts.contains(&i));
                } else {
                    self.radio(row.0 + 29, row.1 + 5, i == a.selection, c);
                }
            }
        }
        self.buttons(r, &[(Action::Yes, "&OK"), (Action::Cancel, "&Cancel")]);
    }

    fn browser(&mut self) {
        let a = self.app;
        let b = &a.browser;
        let r = BROWSER;
        let title = if a.flow.save() { "File name to copy image to" }
            else if a.flow == Flow::CheckImage { "Image file name to check" }
            else { "Image file name to restore from" };
        self.panel(r, title);
        self.text(Rect(69, 116, 76, 23), "Look in:", BLACK);
        let label = |v| {
            let p = engine::volume(&a.drives, v);
            format!("{v} [{}] {} drive", p.label, p.fs)
        };
        let volume = b.volume.map(label).unwrap_or_default();
        let look = Rect(150, 116, 415, 23);
        let focus = self.control(look, Action::Look);
        self.bevel(look, WHITE, false);
        self.text(Rect(154, 116, 382, 23), &format!("{volume}  \\{}", b.directory), BLACK);
        self.bevel(Rect(544, 118, 19, 19), FACE, true);
        self.center(Rect(544, 118, 19, 19), "▼", BLACK, false);
        if focus { self.dots(Rect(153, 119, 386, 17), BLACK); }
        self.bevel(Rect(69, 147, 496, 155), WHITE, false);
        let rows = a.browser_rows();
        for (i, (name, directory)) in rows.iter().enumerate().skip(b.offset).take(ROWS) {
            let row = Rect(72, 150 + (i - b.offset) as i32 * 18, 470, 18);
            let color = self.row(row, Action::Row(i), a.focus == Some(Action::Row(i)));
            let label = if *directory { format!("[{name}]") } else { name.clone() };
            self.text(Rect(row.0 + 4, row.1, row.2 - 8, row.3), &label, color);
        }
        self.button(Rect(544, 149, 19, 20), Action::Scroll(false), "▲");
        self.button(Rect(544, 280, 19, 20), Action::Scroll(true), "▼");
        self.bevel(Rect(544, 169, 19, 111), LIGHT, false);
        self.text(Rect(69, 309, 83, 22), "File name:", BLACK);
        self.edit(Rect(150, 309, 415, 22), Action::FileName, &b.filename);
        self.text(Rect(69, 333, 493, 22), "Files of type: Ghost Image Files (*.GHO)", BLACK);
        let btn = if a.flow.save() { "&Save" } else { "&Open" };
        if a.flow.save() {
            self.buttons(r, &[(Action::Yes, btn), (Action::Cancel, "&Cancel"), (Action::NewFolder, "&New Folder")]);
        } else {
            self.buttons(r, &[(Action::Yes, btn), (Action::Cancel, "&Cancel")]);
        }
        if b.dropdown {
            self.view.controls.clear();
            self.control(look, Action::Look);
            let volumes = a.volumes();
            self.bevel(Rect(150, 139, 415, 6 + volumes.len() as i32 * 20), WHITE, false);
            for (i, v) in volumes.into_iter().enumerate() {
                let row = Rect(153, 142 + i as i32 * 20, 409, 20);
                let color = self.row(row, Action::Volume(v), a.focus == Some(Action::Volume(v)));
                self.text(Rect(157, row.1, 396, 20), &label(v), color);
            }
        }
    }

    fn options(&mut self) {
        let a = self.app;
        let r = Rect(19, 113, 598, 250);
        self.panel(r, "Options");
        let mut x = 27;
        self.bevel(Rect(27, 168, 586, 144), FACE, true);
        for (i, name) in TABS.iter().enumerate() {
            let width = name.len() as i32 * 8 + 12;
            let tab = Rect(x, if i == a.tab { 142 } else { 145 }, width, if i == a.tab { 30 } else { 24 });
            self.button(tab, Action::Tab(i), name);
            if i == a.tab { self.fill(Rect(x + 2, 168, width - 4, 4), FACE); }
            x += width + 2;
        }
        if a.tab == 0 {
            for (i, (name, value)) in [
                ("Span", a.draft.span), ("Auto Name", a.draft.auto_name),
                ("Ignore CRC errors", a.draft.ignore_crc), ("Verify", a.draft.verify),
            ].into_iter().enumerate() {
                self.check(Rect(44, 184 + 25 * i as i32, 202, 22), Action::Toggle(i), name, value);
            }
            self.text(Rect(275, 184, 184, 22), "Span size (MB):", if a.draft.span { BLACK } else { GRAY });
            let size = Rect(420, 184, 92, 22);
            if a.draft.span {
                self.edit(size, Action::SpanSize, &a.span_size);
            } else {
                self.bevel(size, FACE, false);
                self.text(Rect(424, 184, 84, 22), &a.span_size.text, GRAY);
            }
        } else {
            for (i, name) in OTHER[a.tab - 1].iter().enumerate() {
                self.check(Rect(44, 184 + 25 * i as i32, 270, 22), Action::Toggle(i), name, a.draft.other[a.tab - 1][i]);
            }
        }
        self.buttons(r, &[(Action::Yes, "&OK"), (Action::Cancel, "&Cancel")]);
    }

    fn message(&mut self, title: &str, message: &str, icon: Option<bool>, buttons: &[(Action, &str)]) {
        let r = Rect(65, 167, 510, 146);
        self.panel(r, title);
        let start = if let Some(error) = icon {
            let area = Rect(83, 212, 24, 24);
            self.bevel(area, if error { RED } else { YELLOW }, true);
            self.center(area, if error { "X" } else { "!" }, if error { WHITE } else { BLACK }, false);
            119
        } else { 77 };
        for (i, line) in message.lines().enumerate() {
            self.center(Rect(start, 206 + 18 * i as i32, 563 - start, 21), line, BLACK, false);
        }
        self.buttons(r, buttons);
    }

    fn progress(&mut self) {
        let a = self.app;
        let r = Rect(70, 85, 500, 310);
        self.panel(r, "Symantec Ghost Progress");
        let ratio = (a.elapsed / a.duration).clamp(0.0, 1.0);
        let copied = (f64::from(a.amount) * ratio) as u32;
        let progress = Rect(91, 127, 458, 25);
        self.bevel(progress, NAVY, false);
        self.fill(Rect(93, 129, (454.0 * ratio) as i32, 21), 0x00ffff);
        let caption = format!("{}%", (ratio * 100.0) as u32);
        self.center(progress, &caption, if ratio >= 0.53 { BLACK } else { WHITE }, false);
        let clock = |s: f64| format!("{:02}:{:02}", s as u64 / 60, s as u64 % 60);
        let current = if a.progress_files.is_empty() { "" } else {
            let index = (a.elapsed * 3.0) as usize % a.progress_files.len();
            &a.progress_files[index]
        };
        let details = [
            ("Percent complete", caption),
            ("Speed (MB/min)", format!("{:.0}", f64::from(a.amount) * 60.0 / a.duration)),
            ("MB copied", copied.to_string()),
            ("MB remaining", (a.amount - copied).to_string()),
            ("Time elapsed", clock(a.elapsed)),
            ("Time remaining", clock((a.duration - a.elapsed).max(0.0))),
            ("Current file", current.into()),
            ("Source", a.source_text.clone()),
            ("Destination", a.destination_text.clone()),
            ("Compression", a.compression.label().into()),
        ];
        for (i, (label, value)) in details.iter().enumerate() {
            let y = 164 + 20 * i as i32;
            self.text(Rect(92, y, 151, 18), label, BLACK);
            self.text(Rect(243, y, 305, 18), value, BLACK);
        }
    }

    fn draw(&mut self) {
        let a = self.app;
        if a.screen == Screen::Reset {
            self.fill(Rect(0, 0, 640, 480), BLACK);
            return;
        }
        if let Some(cv) = &mut self.canvas {
            cv.wallpaper(MAIN_FRAME);
            cv.shadow(MAIN_FRAME, 8);
            cv.frame(MAIN_FRAME, FRAME);
            cv.groove(17, 40, 606);
            cv.embossed_header(21, 23, HEADER);
            cv.symantec_emblem(320, 408);
        }
        match a.screen {
            Screen::About => {
                let r = Rect(88, 147, 464, 184);
                self.panel(r, "About Symantec Ghost");
                self.center(Rect(95, 182, 450, 26), "Symantec Ghost", BLACK, false);
                for (i, s) in ["Version 11.0.2.1573", "Copyright (c) 1998-2007 Symantec Corporation.", "All rights reserved."].into_iter().enumerate() {
                    self.center(Rect(95, 215 + 18 * i as i32, 450, 18), s, BLACK, false);
                }
                self.buttons(r, &[(Action::Yes, "&OK")]);
            }
            Screen::Menu => self.menus(),
            Screen::SourceDrive | Screen::SourcePart | Screen::ImagePart | Screen::TargetDrive |
            Screen::TargetPart | Screen::Sizes => self.tables(),
            Screen::Browser => self.browser(),
            Screen::Compress => self.message("Compress Image", "Compress Image file?", None, &[
                (Action::Compression(Compression::None), "&No"), (Action::Compression(Compression::Fast), "&Fast"),
                (Action::Compression(Compression::High), "&High"),
            ]),
            Screen::Confirm => self.message("Question", a.flow.question(), Some(false), &[(Action::Yes, "&Yes"), (Action::No, "&No")]),
            Screen::Progress => self.progress(),
            Screen::Complete if a.result == "Clone Completed Successfully" => self.message(
                "Symantec Ghost", a.result, None, &[(Action::Reset, "&Reset Computer"), (Action::Yes, "&Continue")],
            ),
            Screen::Complete => self.message("Symantec Ghost", a.result, None, &[(Action::Yes, "&Continue")]),
            Screen::Options => self.options(),
            Screen::Session => {
                let r = Rect(124, 167, 392, 142);
                self.panel(r, &format!("GhostCast {}", a.connection));
                self.text(Rect(141, 215, 113, 22), "Session Name:", BLACK);
                self.edit(Rect(255, 215, 245, 22), Action::SessionName, &a.session);
                self.buttons(r, &[(Action::Yes, "&OK"), (Action::Cancel, "&Cancel")]);
            }
            Screen::Connection => {
                let method = if a.session.text.is_empty() { a.connection.clone() }
                    else { format!("{} - {}", a.connection, a.session.text.trim()) };
                self.message("Symantec Ghost", &format!("{method}\nWaiting for connection..."), None, &[(Action::Cancel, "&Cancel")]);
            }
            Screen::Quit => self.message("Question", "Are you sure you want to quit?", Some(false), &[(Action::Yes, "&Yes"), (Action::No, "&No")]),
            Screen::Reset => {}
        }
        if let Some(folder) = &a.folder {
            self.view.controls.clear();
            self.focus = a.alert.is_none();
            let r = Rect(128, 166, 384, 148);
            self.panel(r, "Create Directory");
            self.text(Rect(145, 213, 138, 22), "Directory name:", BLACK);
            self.edit(Rect(276, 213, 218, 22), Action::FolderName, folder);
            self.buttons(r, &[(Action::Yes, "&OK"), (Action::Cancel, "&Cancel")]);
        }
        if let Some(alert) = &a.alert {
            self.view.controls.clear();
            self.focus = true;
            if alert.confirm {
                self.message(alert.title, alert.message, Some(false), &[(Action::Yes, "&Yes"), (Action::No, "&No")]);
            } else {
                self.message(alert.title, alert.message, Some(true), &[(Action::Yes, "&OK")]);
            }
        }
    }
}
