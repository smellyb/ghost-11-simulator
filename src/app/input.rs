use super::state::{menu_items, Action, App, Edit, Screen};
use crate::ui::render::{view, ROWS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up, Down, Left, Right, Tab(bool), Enter, Space, Escape, Home, End, Backspace, Delete,
    Char(char, bool),
}

impl App {
    pub fn is_editing(&self) -> bool {
        self.alert.is_none() && match self.focus {
            Some(Action::FileName | Action::SessionName | Action::SpanSize) => true,
            Some(Action::FolderName) => self.folder.is_some(),
            Some(Action::Size(index)) => index < self.sizes.len(),
            _ => false,
        }
    }

    pub fn commit_text(&mut self, text: &str) {
        if !self.is_editing() { return; }
        for c in text.chars() {
            let key = if c == ' ' { Key::Space } else { Key::Char(c, false) };
            self.edit_key(key);
        }
    }

    fn edit_at(&mut self, action: Action) -> Option<(&mut Edit, usize, bool)> {
        match action {
            Action::FileName => Some((&mut self.browser.filename, 52, false)),
            Action::Size(i) => Some((self.sizes.get_mut(i)?, 9, true)),
            Action::SessionName => Some((&mut self.session, 32, false)),
            Action::FolderName => Some((self.folder.as_mut()?, 48, false)),
            Action::SpanSize => Some((&mut self.span_size, 6, true)),
            _ => None,
        }
    }

    fn edit_key(&mut self, key: Key) -> bool {
        if self.alert.is_some() { return false; }
        let Some(focus) = self.focus else { return false; };
        let Some((edit, limit, numeric)) = self.edit_at(focus) else { return false; };
        match key {
            Key::Left => edit.cursor = edit.cursor.saturating_sub(1),
            Key::Right => edit.cursor = (edit.cursor + 1).min(edit.text.len()),
            Key::Home => edit.cursor = 0,
            Key::End => edit.cursor = edit.text.len(),
            Key::Backspace if edit.cursor > 0 => {
                edit.cursor -= 1;
                edit.text.remove(edit.cursor);
            }
            Key::Delete if edit.cursor < edit.text.len() => { edit.text.remove(edit.cursor); }
            Key::Backspace | Key::Delete => {}
            Key::Char(c, false) if c.is_ascii_alphanumeric() || " _.-".contains(c) => {
                if edit.text.len() < limit && (!numeric || c.is_ascii_digit()) {
                    edit.text.insert(edit.cursor, c);
                    edit.cursor += 1;
                }
            }
            Key::Space => {
                if !numeric && edit.text.len() < limit {
                    edit.text.insert(edit.cursor, ' ');
                    edit.cursor += 1;
                }
            }
            _ => return false,
        }
        true
    }

    fn cycle(&mut self, keys: &[Action], backwards: bool) {
        if keys.is_empty() { return; }
        let i = self.focus.and_then(|focus| keys.iter().position(|&a| a == focus));
        let next = match i {
            Some(i) if backwards => (i + keys.len() - 1) % keys.len(),
            Some(i) => (i + 1) % keys.len(),
            None if backwards => keys.len() - 1,
            None => 0,
        };
        self.focus = Some(keys[next]);
        if let Action::Row(i) = keys[next] {
            self.selection = i;
        }
        if let Action::Tab(i) = keys[next] { self.tab = i; }
    }

    pub fn key(&mut self, key: Key) {
        if key == Key::Escape { self.back(); return; }
        if self.screen == Screen::Menu && self.alert.is_none() {
            let level = self.depth - 1;
            let selection = self.menu[level];
            let items = menu_items(&self.menu, level);
            match key {
                Key::Up => self.menu[level] = (selection + items.len() - 1) % items.len(),
                Key::Down => self.menu[level] = (selection + 1) % items.len(),
                Key::Left => self.back(),
                Key::Right => self.open_menu(level, selection, false),
                Key::Enter | Key::Space => self.open_menu(level, selection, true),
                Key::Char(ch, alt) => {
                    let matches = |s: &str| s.split_once('&').and_then(|(_, s)| s.chars().next())
                        .is_some_and(|c| c.eq_ignore_ascii_case(&ch));
                    if let Some(i) = items.iter().position(|(s, _)| matches(s)) {
                        self.open_menu(level, i, true);
                    } else if alt {
                        if let Some(i) = menu_items(&self.menu, 0).iter().position(|(s, _)| matches(s)) {
                            self.open_menu(0, i, true);
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        if self.edit_key(key) { return; }
        let controls = view(self, None).controls;
        if controls.is_empty() { return; }
        let keys: Vec<_> = controls.iter().map(|c| c.action).collect();
        match key {
            Key::Char(c, true) => {
                let action = match c.to_ascii_lowercase() {
                    'o' | 'y' | 's' => Action::Yes,
                    'n' => Action::No,
                    'c' => if keys.contains(&Action::Cancel) { Action::Cancel } else { Action::Yes },
                    'r' => Action::Reset,
                    'f' => Action::Compression(crate::model::image::Compression::Fast),
                    'h' => Action::Compression(crate::model::image::Compression::High),
                    _ => return,
                };
                if keys.contains(&action) { self.activate(action); }
                else if c.eq_ignore_ascii_case(&'n') {
                    let none = Action::Compression(crate::model::image::Compression::None);
                    if keys.contains(&none) { self.activate(none); }
                }
            }
            Key::Tab(backwards) => {
                let tab_keys: Vec<_> = keys.into_iter().filter(|action| match action {
                    Action::Row(i) => self.screen != Screen::Browser && *i == self.selection
                        || self.screen == Screen::Browser && *i == self.browser.offset,
                    Action::Tab(i) => *i == self.tab,
                    Action::Scroll(_) | Action::MarkPart(_) => false,
                    _ => true,
                }).collect();
                if matches!(self.focus, Some(Action::Row(_))) && self.screen == Screen::Browser {
                    self.focus = Some(Action::Row(self.browser.offset));
                }
                self.cycle(&tab_keys, backwards);
            }
            Key::Down | Key::Up if self.alert.is_none() && self.folder.is_none()
                && self.screen == Screen::Browser && !self.browser.dropdown
                && matches!(self.focus, Some(Action::Row(_))) => {
                let count = self.browser_rows().len();
                if count == 0 { return; }
                let i = match self.focus { Some(Action::Row(i)) => i, _ => 0 };
                let next = if key == Key::Up { i.saturating_sub(1) } else { (i + 1).min(count - 1) };
                if next < self.browser.offset { self.browser.offset = next; }
                if next >= self.browser.offset + ROWS { self.browser.offset = next + 1 - ROWS; }
                self.focus = Some(Action::Row(next));
                self.file_row(next, false);
            }
            Key::Down | Key::Up if self.focus == Some(Action::Look) && self.screen == Screen::Browser => {
                self.activate(Action::Look);
            }
            Key::Down | Key::Up if matches!(self.focus, Some(Action::Row(_) | Action::Volume(_))) => {
                let peers: Vec<_> = keys.into_iter().filter(|a| matches!(a, Action::Row(_) | Action::Volume(_))).collect();
                self.cycle(&peers, key == Key::Up);
            }
            Key::Left | Key::Right if matches!(self.focus, Some(Action::Tab(_))) => {
                let peers: Vec<_> = keys.into_iter().filter(|a| matches!(a, Action::Tab(_))).collect();
                self.cycle(&peers, key == Key::Left);
            }
            Key::Left | Key::Right | Key::Down | Key::Up => self.cycle(&keys, matches!(key, Key::Left | Key::Up)),
            Key::Space if self.alert.is_none() && self.screen == Screen::SourcePart && self.flow.save()
                && matches!(self.focus, Some(Action::Row(_))) => {
                self.activate(Action::MarkPart(self.selection));
            }
            Key::Enter | Key::Space => {
                let editing = matches!(self.focus,
                    Some(Action::FileName | Action::SessionName | Action::Size(_) | Action::FolderName | Action::SpanSize));
                let action = if editing && keys.contains(&Action::Yes) { Action::Yes }
                    else { self.focus.filter(|action| keys.contains(action)).unwrap_or(keys[0]) };
                self.activate(action);
            }
            _ => {}
        }
    }

    pub fn pointer(&mut self, x: i32, y: i32) {
        if self.screen != Screen::Menu || self.alert.is_some() { return; }
        if let Some(Action::Menu(level, index)) = self.hit(x, y) {
            if self.menu[level] != index || self.depth == level + 1 {
                self.open_menu(level, index, false);
            }
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Action> {
        view(self, None).controls.iter().rev().find(|c| c.rect.has(x, y)).map(|c| c.action)
    }

    pub fn click(&mut self, x: i32, y: i32, now: f64) {
        self.click_at(x, y, now, false);
    }

    pub fn touch_click(&mut self, x: i32, y: i32, now: f64) {
        self.click_at(x, y, now, true);
    }

    fn click_at(&mut self, x: i32, y: i32, now: f64, touch: bool) {
        let Some(action) = self.hit(x, y) else {
            if self.browser.dropdown { self.back(); }
            return;
        };
        let threshold = if touch { 0.55 } else { 0.45 };
        let double = self.last_click.is_some_and(|(old, time, was_touch)| {
            old == action && was_touch == touch && now - time <= threshold
        });
        self.last_click = Some((action, now, touch));
        if let Action::Row(index) = action {
            self.focus = Some(action);
            self.selection = index;
            if self.screen == Screen::Browser {
                self.file_row(index, double);
            } else if double {
                self.choose_row(index);
            }
        } else {
            self.activate(action);
            if let Some(c) = view(self, None).controls.into_iter().find(|c| c.action == action) {
                if let Some((edit, _, _)) = self.edit_at(action) {
                    let cells = ((c.rect.2 - 10) / 8).max(1) as usize;
                    let start = edit.cursor.saturating_sub(cells - 1);
                    edit.cursor = (start + ((x - c.rect.0).max(0) as usize / 8)).min(edit.text.len());
                }
            }
        }
    }

    pub fn scroll(&mut self, down: bool) {
        if self.screen != Screen::Browser || self.alert.is_some() || self.folder.is_some() || self.browser.dropdown { return; }
        let max = self.browser_rows().len().saturating_sub(ROWS);
        self.browser.offset = if down { (self.browser.offset + 1).min(max) }
            else { self.browser.offset.saturating_sub(1) };
        if let Some(Action::Row(i)) = self.focus {
            self.focus = Some(Action::Row(i.clamp(self.browser.offset, self.browser.offset + ROWS - 1)));
        }
    }

    pub fn activate(&mut self, action: Action) {
        if let Some(alert) = self.alert.as_ref() {
            if matches!(action, Action::Yes | Action::No) {
                let overwrite = alert.confirm && action == Action::Yes;
                self.focus = alert.return_focus;
                self.alert = None;
                if overwrite {
                    self.push(Screen::Compress, Some(Action::Compression(crate::model::image::Compression::None)));
                }
            }
            return;
        }
        if self.folder.is_some() {
            match action {
                Action::Yes => self.make_folder(),
                Action::Cancel => { self.folder = None; self.focus = Some(Action::NewFolder); }
                Action::FolderName => self.focus = Some(action),
                _ => {}
            }
            return;
        }
        match action {
            Action::Menu(level, i) => self.open_menu(level, i, true),
            Action::Row(i) if self.screen == Screen::Browser => self.file_row(i, true),
            Action::Row(i) => self.choose_row(i),
            Action::MarkPart(i) => {
                self.selection = i;
                self.focus = Some(Action::Row(i));
                if self.source_parts.contains(&i) {
                    self.source_parts.retain(|&part| part != i);
                } else {
                    self.source_parts.push(i);
                    self.source_parts.sort_unstable();
                }
            }
            Action::Look => {
                self.browser.dropdown = !self.browser.dropdown;
                self.focus = if self.browser.dropdown {
                    self.browser.volume.or_else(|| self.volumes().first().copied()).map(Action::Volume)
                } else {
                    Some(Action::Look)
                };
            }
            Action::Volume(volume) => self.browse_volume(volume),
            Action::FileName | Action::FolderName | Action::SessionName | Action::Size(_) | Action::SpanSize => {
                self.focus = Some(action);
            }
            Action::NewFolder if self.browser.volume.is_some() => {
                self.folder = Some(Edit::default());
                self.focus = Some(Action::FolderName);
            }
            Action::NewFolder => {}
            Action::Tab(i) => { self.tab = i; self.focus = Some(action); }
            Action::Toggle(i) => {
                self.focus = Some(action);
                if self.tab == 0 {
                    let option = match i {
                        0 => &mut self.draft.span,
                        1 => &mut self.draft.auto_name,
                        2 => &mut self.draft.ignore_crc,
                        _ => &mut self.draft.verify,
                    };
                    *option = !*option;
                } else {
                    let option = &mut self.draft.other[self.tab - 1][i];
                    *option = !*option;
                }
            }
            Action::Scroll(down) => self.scroll(down),
            Action::Cancel | Action::No => self.back(),
            Action::Compression(compression) => self.compress(compression),
            Action::Reset => {
                self.history.clear();
                self.screen = Screen::Reset;
                self.focus = None;
                self.elapsed = 0.0;
            }
            Action::Yes => match self.screen {
                Screen::About | Screen::Complete => self.menu(),
                Screen::SourceDrive | Screen::SourcePart | Screen::ImagePart | Screen::TargetDrive |
                Screen::TargetPart => self.choose_row(self.selection),
                Screen::Browser => self.submit_file(),
                Screen::Sizes => self.submit_sizes(),
                Screen::Confirm => self.start_job(),
                Screen::Options => {
                    if self.draft.span {
                        match self.span_size.text.parse::<u32>() {
                            Ok(size) if size > 0 => self.draft.span_mb = size,
                            _ => { self.error("Invalid span size."); return; }
                        }
                    }
                    self.options = self.draft.clone();
                    self.back();
                }
                Screen::Session => {
                    if self.session.text.trim().is_empty() { self.error("Enter a session name."); }
                    else { self.push(Screen::Connection, Some(Action::Cancel)); }
                }
                Screen::Quit => self.exit = true,
                _ => {}
            },
        }
    }
}
