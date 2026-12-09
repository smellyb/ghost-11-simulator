#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod model;
mod sim;
mod ui;

use app::{input::Key as GhostKey, state::{App, Screen}};
use softbuffer::{Context, Surface};
use std::{num::NonZeroU32, rc::Rc, time::{Duration, Instant}};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use ui::{canvas::{Canvas, HEIGHT, WIDTH}, render};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};

const TOUCH_MOUSE_SUPPRESSION: Duration = Duration::from_millis(300);
const TOUCH_SCROLL_STEP: i32 = 18;

#[cfg(windows)]
fn open_touch_keyboard() {
    use std::{env, path::PathBuf, process::Command};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let tab_tip = env::var_os("CommonProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files\Common Files"))
        .join(r"microsoft shared\ink\TabTip.exe");
    if Command::new(tab_tip).creation_flags(CREATE_NO_WINDOW).spawn().is_err() {
        let _ = Command::new("osk.exe").creation_flags(CREATE_NO_WINDOW).spawn();
    }
}

#[cfg(not(windows))]
fn open_touch_keyboard() {}

#[derive(Default)]
struct TouchDrag {
    last_y: Option<i32>,
    remainder: i32,
}

impl TouchDrag {
    fn update(&mut self, y: Option<i32>) -> i32 {
        let previous = std::mem::replace(&mut self.last_y, y);
        let (Some(previous), Some(y)) = (previous, y) else {
            self.remainder = 0;
            return 0;
        };
        // Upward finger movement reveals later rows.
        let distance = self.remainder + previous - y;
        self.remainder = distance % TOUCH_SCROLL_STEP;
        distance / TOUCH_SCROLL_STEP
    }
}

struct Viewport {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

impl Viewport {
    fn new(size: PhysicalSize<u32>) -> Option<Self> {
        let unit = (size.width / 4).min(size.height / 3) as usize;
        if unit == 0 { return None; }
        let (w, h) = (unit * 4, unit * 3);
        Some(Self { x: (size.width as usize - w) / 2, y: (size.height as usize - h) / 2, w, h })
    }

    fn logical(&self, p: PhysicalPosition<f64>) -> Option<(i32, i32)> {
        let x = p.x - self.x as f64;
        let y = p.y - self.y as f64;
        if x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64 {
            Some(((x * WIDTH as f64 / self.w as f64) as i32, (y * HEIGHT as f64 / self.h as f64) as i32))
        } else {
            None
        }
    }
}

struct Display {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
}

impl Display {
    fn present(&mut self, canvas: &Canvas) -> Result<(), softbuffer::SoftBufferError> {
        let size = self.window.inner_size();
        let Some(v) = Viewport::new(size) else { return Ok(()); };
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return Ok(()); };
        self.surface.resize(w, h)?;
        let mut buffer = self.surface.buffer_mut()?;
        buffer.fill(0);
        for row in 0..v.h {
            let dst_start = (v.y + row) * size.width as usize + v.x;
            let src_start = row * HEIGHT / v.h * WIDTH;
            for (col, pixel) in buffer[dst_start..dst_start + v.w].iter_mut().enumerate() {
                *pixel = canvas.0[src_start + col * WIDTH / v.w];
            }
        }
        buffer.present()
    }
}

struct Program {
    app: App,
    display: Option<Display>,
    ime_allowed: bool,
    canvas: Canvas,
    modifiers: ModifiersState,
    pointer: Option<PhysicalPosition<f64>>,
    active_touch: Option<u64>,
    touch_drag: TouchDrag,
    last_touch_at: Option<Instant>,
    started: Instant,
    last_frame: Instant,
    error: Option<String>,
}

impl Default for Program {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            app: App::default(), display: None, canvas: Canvas::default(), modifiers: ModifiersState::empty(),
            pointer: None, active_touch: None, touch_drag: TouchDrag::default(), last_touch_at: None,
            started: now, last_frame: now, error: None, ime_allowed: false,
        }
    }
}

impl Program {
    fn suppress_mouse(&self, now: Instant) -> bool {
        self.active_touch.is_some() || self.last_touch_at.is_some_and(|last| {
            now.saturating_duration_since(last) < TOUCH_MOUSE_SUPPRESSION
        })
    }

    fn touch(&mut self, touch: Touch, size: PhysicalSize<u32>, now: Instant) -> bool {
        let logical = Viewport::new(size).and_then(|v| v.logical(touch.location));
        let mut show_keyboard = false;
        match touch.phase {
            TouchPhase::Started if self.active_touch.is_none() => {
                self.active_touch = Some(touch.id);
                self.pointer = Some(touch.location);
                self.touch_drag = TouchDrag { last_y: logical.map(|(_, y)| y), remainder: 0 };
                if let Some((x, y)) = logical {
                    self.app.touch_click(x, y, now.duration_since(self.started).as_secs_f64());
                    show_keyboard = self.app.is_editing();
                }
            }
            TouchPhase::Moved if self.active_touch == Some(touch.id) => {
                self.pointer = Some(touch.location);
                if self.app.screen == Screen::Menu {
                    if let Some((x, y)) = logical { self.app.pointer(x, y); }
                }
                let scrollable = self.app.screen == Screen::Browser && !self.app.browser.dropdown
                    && self.app.alert.is_none() && self.app.folder.is_none();
                let y = logical.filter(|_| scrollable).map(|(_, y)| y);
                let steps = self.touch_drag.update(y);
                if steps != 0 {
                    self.app.last_click = None;
                    for _ in 0..steps.abs() { self.app.scroll(steps > 0); }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.active_touch == Some(touch.id) => {
                self.active_touch = None;
                self.touch_drag = TouchDrag::default();
                self.pointer = None;
            }
            _ => {}
        }
        self.last_touch_at = Some(now);
        show_keyboard
    }

    fn sync_ime(&mut self) {
        let editing = self.app.is_editing();
        if let Some(display) = &self.display {
            if editing != self.ime_allowed {
                display.window.set_ime_allowed(editing);
                self.ime_allowed = editing;
            }
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, message: impl ToString) {
        self.error = Some(message.to_string());
        event_loop.exit();
    }
}

impl ApplicationHandler for Program {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_some() { return; }
        let attrs = Window::default_attributes()
            .with_title("Symantec Ghost 11.0.2")
            .with_inner_size(LogicalSize::new(960.0, 720.0));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Rc::new(window),
            Err(error) => { self.fail(event_loop, error); return; }
        };
        let context = match Context::new(Rc::clone(&window)) {
            Ok(context) => context,
            Err(error) => { self.fail(event_loop, error); return; }
        };
        let surface = match Surface::new(&context, Rc::clone(&window)) {
            Ok(surface) => surface,
            Err(error) => { self.fail(event_loop, error); return; }
        };
        window.request_redraw();
        self.display = Some(Display { window, surface });
        self.sync_ime();
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.display = None;
        self.ime_allowed = false;
        self.pointer = None;
        self.active_touch = None;
        self.touch_drag = TouchDrag::default();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(size) = self.display.as_ref()
            .filter(|display| display.window.id() == id)
            .map(|display| display.window.inner_size())
        else { return; };
        let dynamic_before = matches!(self.app.screen, Screen::Progress | Screen::Reset);
        let mut redraw = true;
        let mut show_keyboard = false;
        match event {
            WindowEvent::CloseRequested => {
                if matches!(self.app.screen, Screen::Progress | Screen::Reset) { return; }
                if self.app.screen == Screen::Quit {
                    self.app.back();
                } else if self.app.alert.is_none() && self.app.folder.is_none() {
                    self.app.push(Screen::Quit, Some(app::state::Action::No));
                } else {
                    self.app.back();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::Focused(false) => {
                self.modifiers = ModifiersState::empty();
                if self.active_touch.take().is_some() {
                    self.touch_drag = TouchDrag::default();
                    self.last_touch_at = Some(Instant::now());
                    self.pointer = None;
                }
            }
            WindowEvent::Touch(touch) => show_keyboard = self.touch(touch, size, Instant::now()),
            WindowEvent::CursorMoved { position, .. } => {
                if self.suppress_mouse(Instant::now()) { return; }
                self.pointer = Some(position);
                if let Some((x, y)) = Viewport::new(size).and_then(|v| v.logical(position)) {
                    self.app.pointer(x, y);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if self.suppress_mouse(Instant::now()) { return; }
                self.pointer = None;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if self.suppress_mouse(Instant::now()) { return; }
                if let Some((x, y)) = self.pointer.and_then(|p| {
                    Viewport::new(size).and_then(|v| v.logical(p))
                }) {
                    self.app.click(x, y, self.started.elapsed().as_secs_f64());
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta { MouseScrollDelta::LineDelta(_, y) => f64::from(y), MouseScrollDelta::PixelDelta(p) => p.y };
                if y != 0.0 { self.app.scroll(y < 0.0); }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let Some(key) = translate(&event.logical_key, self.modifiers) {
                    if !event.repeat || matches!(key, GhostKey::Up | GhostKey::Down | GhostKey::Left | GhostKey::Right |
                        GhostKey::Backspace | GhostKey::Delete | GhostKey::Char(_, false)) {
                        self.app.key(key);
                    }
                } else if !self.modifiers.control_key() && !self.modifiers.super_key() && self.app.is_editing() {
                    if let Some(text) = &event.text {
                        self.app.commit_text(text.as_str());
                    }
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.app.commit_text(&text),
            WindowEvent::RedrawRequested => {
                render::view(&self.app, Some(&mut self.canvas));
                let Some(display) = self.display.as_mut() else { return; };
                if let Err(error) = display.present(&self.canvas) {
                    self.fail(event_loop, error);
                }
                return;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {}
            _ => redraw = false,
        }
        self.sync_ime();
        if show_keyboard { open_touch_keyboard(); }
        if self.app.exit { event_loop.exit(); }
        else if redraw {
            if !dynamic_before && matches!(self.app.screen, Screen::Progress | Screen::Reset) {
                self.last_frame = Instant::now();
            }
            if let Some(display) = &self.display { display.window.request_redraw(); }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if matches!(self.app.screen, Screen::Progress | Screen::Reset) {
            let now = Instant::now();
            self.app.advance(now.duration_since(self.last_frame).as_secs_f64());
            self.sync_ime();
            self.last_frame = now;
            if let Some(display) = &self.display { display.window.request_redraw(); }
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(33)));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

fn translate(key: &Key, modifiers: ModifiersState) -> Option<GhostKey> {
    Some(match key {
        Key::Named(NamedKey::ArrowUp) => GhostKey::Up,
        Key::Named(NamedKey::ArrowDown) => GhostKey::Down,
        Key::Named(NamedKey::ArrowLeft) => GhostKey::Left,
        Key::Named(NamedKey::ArrowRight) => GhostKey::Right,
        Key::Named(NamedKey::Tab) => GhostKey::Tab(modifiers.shift_key()),
        Key::Named(NamedKey::Enter) => GhostKey::Enter,
        Key::Named(NamedKey::Space) => GhostKey::Space,
        Key::Named(NamedKey::Escape) => GhostKey::Escape,
        Key::Named(NamedKey::Home) => GhostKey::Home,
        Key::Named(NamedKey::End) => GhostKey::End,
        Key::Named(NamedKey::Backspace) => GhostKey::Backspace,
        Key::Named(NamedKey::Delete) => GhostKey::Delete,
        Key::Character(text) if !modifiers.control_key() && !modifiers.super_key() => {
            GhostKey::Char(text.chars().next()?, modifiers.alt_key())
        }
        _ => return None,
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    let mut program = Program::default();
    event_loop.run_app(&mut program)?;
    if let Some(error) = program.error {
        return Err(std::io::Error::other(error).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::state::{Action, Flow};
    use winit::event::DeviceId;

    fn contact(phase: TouchPhase, id: u64, x: f64, y: f64) -> Touch {
        Touch { device_id: DeviceId::dummy(), phase, location: PhysicalPosition::new(x, y), force: None, id }
    }

    #[test]
    fn viewport_scales_and_rejects_black_bars() {
        let viewport = Viewport::new(PhysicalSize::new(1280, 720)).unwrap();
        assert_eq!((viewport.x, viewport.y, viewport.w, viewport.h), (160, 0, 960, 720));
        assert_eq!(viewport.logical(PhysicalPosition::new(640.0, 360.0)), Some((320, 240)));
        assert_eq!(viewport.logical(PhysicalPosition::new(159.0, 360.0)), None);
        assert!(Viewport::new(PhysicalSize::new(0, 0)).is_none());
    }

    #[test]
    fn touch_opens_partition_restore_without_hover_at_scaled_coordinates() {
        let mut program = Program::default();
        program.app.menu();
        let size = PhysicalSize::new(1280, 720);
        let now = program.started;
        for (level, index) in [(0, 0), (1, 1), (2, 2)] {
            let rect = render::view(&program.app, None).controls.into_iter()
                .find(|control| control.action == Action::Menu(level, index)).unwrap().rect;
            let x = 160.0 + f64::from(rect.0 + rect.2 / 2) * 1.5;
            let y = f64::from(rect.1 + rect.3 / 2) * 1.5;
            program.touch(contact(TouchPhase::Started, 1, x, y), size, now);
            program.touch(contact(TouchPhase::Ended, 1, x, y), size, now);
        }
        assert_eq!(program.app.screen, Screen::Browser);
        assert_eq!(program.app.flow, Flow::PartLoad);
    }

    #[test]
    fn touch_in_save_browser_requests_keyboard_only_for_editing() {
        for action in [Action::Yes, Action::Cancel, Action::Row(0)] {
            let mut program = Program::default();
            program.app.begin(Flow::DiskSave);
            program.app.key(GhostKey::Enter);
            assert_eq!(program.app.screen, Screen::Browser);

            let sample = program.app.drives[0].parts[2].entries["DISK1_BAK.GHO"].clone();
            let volume = program.app.browser.volume.unwrap();
            sim::engine::volume_mut(&mut program.app.drives, volume)
                .entries.insert("EXISTING.GHO".into(), sample);
            program.app.browser.filename.set("WIN11_BAK.GHO".into());

            let size = PhysicalSize::new(640, 480);
            let now = program.started;
            let mut tap = |target| {
                let rect = render::view(&program.app, None).controls.into_iter()
                    .find(|control| control.action == target).unwrap().rect;
                let x = f64::from(rect.0 + rect.2 / 2);
                let y = f64::from(rect.1 + rect.3 / 2);
                let show_keyboard = program.touch(contact(TouchPhase::Started, 1, x, y), size, now);
                assert!(!program.touch(contact(TouchPhase::Ended, 1, x, y), size, now));
                assert_eq!(show_keyboard, program.app.is_editing());
                show_keyboard
            };
            assert!(tap(Action::FileName));
            assert!(!tap(action));
        }
    }

    #[test]
    fn touch_drag_accumulates_signed_steps_and_resets_outside_viewport() {
        let mut drag = TouchDrag::default();
        assert_eq!(drag.update(Some(100)), 0);
        assert_eq!(drag.update(Some(90)), 0);
        assert_eq!(drag.update(Some(58)), 2);
        assert_eq!(drag.update(Some(82)), -1);
        assert_eq!(drag.update(Some(88)), 0);
        assert_eq!(drag.update(None), 0);
        assert_eq!(drag.update(Some(10)), 0);
    }

    #[test]
    fn mouse_is_suppressed_during_contact_and_for_300_ms_after_cancellation() {
        let mut program = Program::default();
        let size = PhysicalSize::new(640, 480);
        let now = program.started;
        assert!(!program.suppress_mouse(now));
        program.touch(contact(TouchPhase::Started, 1, 0.0, 0.0), size, now);
        let later = now + Duration::from_secs(1);
        program.touch(contact(TouchPhase::Ended, 2, 0.0, 0.0), size, now);
        assert_eq!(program.active_touch, Some(1));
        assert!(program.suppress_mouse(later));
        program.touch(contact(TouchPhase::Cancelled, 1, 0.0, 0.0), size, later);
        assert_eq!(program.active_touch, None);
        assert!(program.suppress_mouse(later + Duration::from_millis(299)));
        assert!(!program.suppress_mouse(later + Duration::from_millis(300)));
    }
}
