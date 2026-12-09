use super::{input::Key, state::*};
use crate::{
    model::{disk::{Entry, Volume}, image::Compression},
    sim::{engine::{self, Location}, preset},
    ui::{canvas::Canvas, render::view},
};

fn press(a: &mut App, keys: &[Key]) {
    for &key in keys { a.key(key); }
}

fn type_text(a: &mut App, text: &str) {
    for c in text.chars() { a.key(Key::Char(c, false)); }
}

fn start(group: char, operation: char) -> App {
    let mut a = App::default();
    press(&mut a, &[Key::Enter, Key::Char('l', false), Key::Char(group, false), Key::Char(operation, false)]);
    a
}

fn click(a: &mut App, action: Action, time: f64) {
    let c = view(a, None).controls.into_iter().find(|c| c.action == action).unwrap();
    a.click(c.rect.0 + c.rect.2 / 2, c.rect.1 + c.rect.3 / 2, time);
}

fn finish(a: &mut App, result: &str) {
    assert_eq!(a.screen, Screen::Confirm);
    a.key(Key::Left);
    a.key(Key::Enter);
    assert_eq!(a.screen, Screen::Progress);
    a.advance(1.0);
    assert_eq!(a.screen, Screen::Progress);
    a.advance(20.0);
    assert_eq!(a.screen, Screen::Complete, "{:?}", a.alert);
    assert_eq!(a.result, result);
}

fn file(a: &mut App, volume: Volume, name: &str) {
    click(a, Action::Look, 0.1);
    click(a, Action::Volume(volume), 0.2);
    type_text(a, name);
    a.key(Key::Enter);
}

#[test]
fn disk_clone_checks_identity_and_edited_sizes_and_resets() {
    let mut a = start('d', 'd');
    press(&mut a, &[Key::Enter, Key::Enter]);
    assert_eq!(a.screen, Screen::TargetDrive);
    assert!(a.alert.as_ref().unwrap().message.contains("different"));
    a.key(Key::Escape);
    press(&mut a, &[Key::Down, Key::Enter]);
    assert_eq!(a.screen, Screen::Sizes);
    a.sizes[0].set("50000".into());
    a.key(Key::Enter);
    assert!(a.alert.as_ref().unwrap().message.contains("space"));
    a.key(Key::Escape);
    a.sizes[0].set("15000".into());
    finish_sizes(&mut a);
    assert_eq!(a.drives[1].parts[0].size, 15000);
    assert_eq!(a.drives[1].parts[1].label, "DATA");
    click(&mut a, Action::Reset, 1.0);
    assert_eq!(a.screen, Screen::Reset);
    a.advance(1.0);
    assert_eq!(a.screen, Screen::About);
    assert_eq!(a.drives[1].parts[0].label, "SYSTEM");
    assert_eq!(App::default().drives[1].parts[0].label, "NEWVOL");
}

fn finish_sizes(a: &mut App) {
    a.key(Key::Enter);
    finish(a, "Clone Completed Successfully");
}

#[test]
fn disk_to_image_rejects_source_drive_and_creates_virtual_image() {
    let mut a = start('d', 'i');
    a.key(Key::Enter);
    click(&mut a, Action::Look, 0.0);
    click(&mut a, Action::Volume(Volume(0, 1)), 0.1);
    assert!(a.alert.as_ref().unwrap().message.contains("source"));
    a.key(Key::Escape);
    click(&mut a, Action::Volume(Volume(1, 0)), 0.2);
    type_text(&mut a, "DISK");
    press(&mut a, &[Key::Enter, Key::Right, Key::Enter]);
    let at = a.file.clone().unwrap();
    assert!(engine::image(&a.drives, &at).is_err());
    finish(&mut a, "Image Creation Completed Successfully");
    let image = engine::image(&a.drives, &at).unwrap();
    assert!(image.disk);
    assert_eq!(image.parts.len(), 3);
    assert_eq!(image.compression, Compression::Fast);
}

#[test]
fn committed_text_inserts_at_filename_cursor() {
    let mut app = start('d', 'i');
    app.key(Key::Enter);
    assert_eq!(app.screen, Screen::Browser);
    assert_eq!(app.focus, Some(Action::FileName));
    app.commit_text("WIN11_BAK.GHO");
    assert_eq!(app.browser.filename.text, "WIN11_BAK.GHO");
    app.key(Key::Home);
    app.commit_text("LAB ");
    assert_eq!(app.browser.filename.text, "LAB WIN11_BAK.GHO");
}

#[test]
fn editing_requires_an_available_field_and_no_alert() {
    let mut app = App::default();
    for action in [Action::Cancel, Action::FolderName, Action::Size(0)] {
        app.focus = Some(action);
        assert!(!app.is_editing());
    }

    app.folder = Some(Edit::default());
    app.sizes.push(Edit::default());
    for action in [Action::FileName, Action::FolderName, Action::SessionName, Action::Size(0), Action::SpanSize] {
        app.focus = Some(action);
        assert!(app.is_editing(), "{action:?}");
    }

    app.error("Test alert.");
    app.focus = Some(Action::FileName);
    assert!(!app.is_editing());
    app.commit_text("IGNORED");
    assert!(app.browser.filename.text.is_empty());
}

#[test]
fn browser_double_tap_allows_more_time_than_double_click() {
    let mut app = start('d', 'f');
    let volume = Volume(0, 1);
    for (action, time) in [(Action::Look, 0.0), (Action::Volume(volume), 0.1)] {
        let rect = view(&app, None).controls.into_iter()
            .find(|control| control.action == action).unwrap().rect;
        app.touch_click(rect.0 + rect.2 / 2, rect.1 + rect.3 / 2, time);
    }
    assert_eq!(app.browser.volume, Some(volume));
    assert!(!app.browser.dropdown);
    let (folder, _) = app.browser_rows().into_iter().next().unwrap();
    let rect = view(&app, None).controls.into_iter()
        .find(|control| control.action == Action::Row(0)).unwrap().rect;
    let (x, y) = (rect.0 + rect.2 / 2, rect.1 + rect.3 / 2);
    app.click(x, y, 1.0);
    app.click(x, y, 1.5);
    assert!(app.browser.directory.is_empty());
    app.touch_click(x, y, 1.75);
    assert!(app.browser.directory.is_empty());
    app.touch_click(x, y, 2.25);
    assert_eq!(app.browser.directory, folder);
}

#[test]
fn disk_restore_rejects_partition_image_and_host_drive_then_restores() {
    let mut a = start('d', 'f');
    click(&mut a, Action::Look, 0.0);
    click(&mut a, Action::Volume(Volume(0, 1)), 0.1);
    click(&mut a, Action::Row(1), 0.2);
    click(&mut a, Action::Row(1), 0.3);
    type_text(&mut a, "WINXP_C");
    a.key(Key::Enter);
    assert!(a.alert.as_ref().unwrap().message.contains("partition image"));
    a.key(Key::Escape);
    click(&mut a, Action::Look, 0.5);
    click(&mut a, Action::Volume(Volume(0, 2)), 0.6);
    a.browser.filename.set("DISK1_BAK.GHO".into());
    press(&mut a, &[Key::Enter, Key::Enter]);
    assert!(a.alert.as_ref().unwrap().message.contains("containing"));
    press(&mut a, &[Key::Escape, Key::Down, Key::Enter]);
    finish_sizes(&mut a);
    assert_eq!(a.drives[1].parts[0].label, "SYSTEM");
}

#[test]
fn partition_clone_validates_identity_capacity_and_copies_contents() {
    let mut a = start('p', 'p');
    press(&mut a, &[Key::Enter, Key::Enter, Key::Enter, Key::Enter]);
    assert!(a.alert.as_ref().unwrap().message.contains("different"));
    a.key(Key::Escape);
    a.drives[0].parts[1].size = 5000;
    press(&mut a, &[Key::Down, Key::Enter]);
    assert!(a.alert.as_ref().unwrap().message.contains("Insufficient"));
    press(&mut a, &[Key::Escape, Key::Escape, Key::Down, Key::Enter, Key::Enter]);
    finish(&mut a, "Clone Completed Successfully");
    let p = &a.drives[1].parts[0];
    assert_eq!((p.label, p.fs, p.size, p.used()), ("SYSTEM", "NTFS", 40952, 12480));
    assert!(p.entries.contains_key("WINDOWS\\EXPLORER.EXE"));
}

#[test]
fn partition_save_creates_directory_and_requires_overwrite_confirmation() {
    let mut a = start('p', 'i');
    press(&mut a, &[Key::Enter, Key::Enter]);
    click(&mut a, Action::NewFolder, 0.0);
    type_text(&mut a, "LAB");
    a.key(Key::Enter);
    assert!(a.browser_rows().iter().any(|(name, dir)| name == "LAB" && *dir));
    let row = a.browser_rows().iter().position(|(name, _)| name == "LAB").unwrap();
    click(&mut a, Action::Row(row), 0.1);
    click(&mut a, Action::Row(row), 0.2);
    type_text(&mut a, "CLASS");
    press(&mut a, &[Key::Enter, Key::Enter]);
    finish(&mut a, "Image Creation Completed Successfully");
    let at = a.file.clone().unwrap();
    assert_eq!(at.path, "LAB\\CLASS.GHO");
    assert!(!engine::image(&a.drives, &at).unwrap().disk);
    a.screen = Screen::Browser;
    a.focus = Some(Action::FileName);
    a.key(Key::Enter);
    assert!(a.alert.as_ref().unwrap().confirm);
    click(&mut a, Action::No, 1.0);
    assert_eq!(a.screen, Screen::Browser);
    assert!(engine::image(&a.drives, &at).is_ok());
}

#[test]
fn partition_backup_accepts_mouse_and_keyboard_multi_selection() {
    let mut a = start('p', 'i');
    a.key(Key::Enter);
    a.key(Key::Space);
    click(&mut a, Action::MarkPart(1), 0.0);
    a.key(Key::Enter);
    click(&mut a, Action::Look, 0.1);
    click(&mut a, Action::Volume(Volume(0, 1)), 0.2);
    assert!(a.alert.as_ref().unwrap().message.contains("source"));
    a.key(Key::Escape);
    click(&mut a, Action::Volume(Volume(1, 0)), 0.3);
    type_text(&mut a, "MULTI");
    press(&mut a, &[Key::Enter, Key::Enter]);
    finish(&mut a, "Image Creation Completed Successfully");
    let image = engine::image(&a.drives, a.file.as_ref().unwrap()).unwrap();
    assert_eq!(image.parts.iter().map(|part| part.label).collect::<Vec<_>>(), ["SYSTEM", "DATA"]);
}

#[test]
fn partition_restore_rejects_image_host_then_replaces_destination() {
    let mut a = start('p', 'f');
    click(&mut a, Action::Look, 0.0);
    click(&mut a, Action::Volume(Volume(0, 1)), 0.1);
    click(&mut a, Action::Row(1), 0.2);
    click(&mut a, Action::Row(1), 0.3);
    press(&mut a, &[Key::Enter, Key::Enter, Key::Enter, Key::Down, Key::Enter]);
    assert!(a.alert.as_ref().unwrap().message.contains("containing"));
    press(&mut a, &[Key::Escape, Key::Escape, Key::Down, Key::Enter, Key::Enter]);
    finish(&mut a, "Clone Completed Successfully");
    assert_eq!(a.drives[1].parts[0].label, "SYSTEM");
}

#[test]
fn integrity_check_supports_both_image_and_disk() {
    let mut a = start('c', 'i');
    file(&mut a, Volume(0, 2), "DISK1_BAK");
    finish(&mut a, "Image File passed Integrity Check");
    let mut a = start('c', 'd');
    a.key(Key::Enter);
    finish(&mut a, "Disk passed Integrity Check");
}

#[test]
fn options_control_spans_names_verification_and_crc_errors() {
    let mut a = App::default();
    press(&mut a, &[Key::Enter, Key::Char('o', true), Key::Tab(false), Key::Space]);
    assert!(a.draft.span);
    a.span_size.set("2000".into());
    click(&mut a, Action::Yes, 1.0);
    assert!(a.options.span);
    assert_eq!(a.options.span_mb, 2000);

    a.begin(Flow::PartSave);
    press(&mut a, &[Key::Enter, Key::Enter]);
    file(&mut a, Volume(1, 0), "IMAGE");
    a.key(Key::Enter);
    finish(&mut a, "Image Creation Completed Successfully");
    let at = a.file.clone().unwrap();
    let image = engine::image(&a.drives, &at).unwrap();
    assert_eq!(image.spans[0], ("IMAGE001.GHS".to_owned(), 2000));
    assert_eq!(image.spans.len(), 6);
    assert!(image.checksum.is_some());
    let altered = crate::model::image::Image {
        disk: image.disk, parts: image.parts.clone(), compression: image.compression,
        spans: image.spans.clone(), checksum: Some(image.checksum() ^ 1),
    };
    let entry = engine::volume_mut(&mut a.drives, at.volume).entries.get_mut(&at.path).unwrap();
    *entry = Entry::Image(std::sync::Arc::new(altered), 2000);
    assert_eq!(engine::check_image(&a.drives, &at, &a.options), Err("Image file failed CRC check."));
    a.options.ignore_crc = true;
    assert!(engine::check_image(&a.drives, &at, &a.options).is_ok());
    engine::volume_mut(&mut a.drives, at.volume).entries.remove("IMAGE001.GHS");
    assert!(engine::check_image(&a.drives, &at, &a.options).is_err());

    let mut drives = preset::drives();
    let at = Location { volume: Volume(1, 0), path: "NAME.GHO".into() };
    a.options.verify = false;
    a.options.auto_name = false;
    let parts = vec![drives[0].parts[0].clone()];
    engine::Job::Write { at: at.clone(), parts, disk: false, compression: Compression::High }
        .run(&mut drives, &a.options).unwrap();
    let image = engine::image(&drives, &at).unwrap();
    assert_eq!(image.spans[0].0, "NAME.001.GHS");
    assert_eq!(image.checksum, None);
}

#[test]
fn hover_keyboard_editing_and_cancel_use_the_rendered_controls() {
    let mut a = App::default();
    let mut canvas = Canvas::default();
    view(&a, Some(&mut canvas));
    assert_eq!(canvas.0[60 * 640 + 20], 0x848484);
    assert!(canvas.0[..640].windows(2).any(|pixels| pixels[0] != pixels[1]));
    click(&mut a, Action::Yes, 0.0);
    let c = view(&a, None).controls[0];
    a.pointer(c.rect.0 + 1, c.rect.1 + 1);
    assert_eq!(a.depth, 2);
    a.key(Key::Escape);
    press(&mut a, &[Key::Char('g', true), Key::Char('m', false)]);
    assert_eq!(a.screen, Screen::Session);
    type_text(&mut a, "LAB1");
    press(&mut a, &[Key::Left, Key::Backspace, Key::Char('N', false)]);
    assert_eq!(a.session.text, "LAN1");
    press(&mut a, &[Key::Tab(false), Key::Tab(true), Key::Enter, Key::Escape]);
    assert_eq!(a.screen, Screen::Session);
    a.key(Key::Escape);
    press(&mut a, &[Key::Char('p', true), Key::Char('t', false), Key::Char('s', false)]);
    assert_eq!(a.connection, "TCP/IP Slave");
    a.key(Key::Escape);
    a.key(Key::Char('q', true));
    assert_eq!(a.screen, Screen::Quit);
    a.key(Key::Enter);
    assert!(!a.exit);
    a.key(Key::Char('q', true));
    click(&mut a, Action::Yes, 1.0);
    assert!(a.exit);
}

#[test]
fn help_opens_about_and_quit_remains_the_last_root_item() {
    let mut a = App::default();
    a.key(Key::Enter);
    assert_eq!(MENU[4], ("&Help", false));
    assert_eq!(MENU[5], ("&Quit", false));
    click(&mut a, Action::Menu(0, 4), 0.0);
    assert_eq!(a.screen, Screen::About);
    a.key(Key::Escape);
    assert_eq!(a.screen, Screen::Menu);
    a.key(Key::Char('h', true));
    assert_eq!(a.screen, Screen::About);
    a.key(Key::Enter);
    click(&mut a, Action::Menu(0, 5), 1.0);
    assert_eq!(a.screen, Screen::Quit);
    a.key(Key::Enter);
    assert_eq!(a.screen, Screen::Menu);
    assert!(!a.exit);
    a.key(Key::Char('q', true));
    a.key(Key::Left);
    a.key(Key::Enter);
    assert!(a.exit);
}
