#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod model;
mod sim;
mod ui;

use app::{input::Key as GhostKey, state::{App, Screen}};
use softbuffer::{Context, Surface};
use std::{num::NonZeroU32, rc::Rc, time::{Duration, Instant}};
use ui::{canvas::{Canvas, HEIGHT, WIDTH}, render};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};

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
    canvas: Canvas,
    modifiers: ModifiersState,
    pointer: Option<PhysicalPosition<f64>>,
    started: Instant,
    last_frame: Instant,
    error: Option<String>,
}

impl Default for Program {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            app: App::default(), display: None, canvas: Canvas::default(), modifiers: ModifiersState::empty(),
            pointer: None, started: now, last_frame: now, error: None,
        }
    }
}

impl Program {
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
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.display = None;
        self.pointer = None;
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(display) = self.display.as_mut() else { return; };
        if id != display.window.id() { return; }
        let dynamic_before = matches!(self.app.screen, Screen::Progress | Screen::Reset);
        let mut redraw = true;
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
            WindowEvent::Focused(false) => self.modifiers = ModifiersState::empty(),
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = Some(position);
                if let Some((x, y)) = Viewport::new(display.window.inner_size()).and_then(|v| v.logical(position)) {
                    self.app.pointer(x, y);
                }
            }
            WindowEvent::CursorLeft { .. } => self.pointer = None,
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some((x, y)) = self.pointer.and_then(|p| {
                    Viewport::new(display.window.inner_size()).and_then(|v| v.logical(p))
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
                }
            }
            WindowEvent::RedrawRequested => {
                render::view(&self.app, Some(&mut self.canvas));
                if let Err(error) = display.present(&self.canvas) {
                    self.fail(event_loop, error);
                }
                return;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {}
            _ => redraw = false,
        }
        if self.app.exit { event_loop.exit(); }
        else if redraw {
            if !dynamic_before && matches!(self.app.screen, Screen::Progress | Screen::Reset) {
                self.last_frame = Instant::now();
            }
            display.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if matches!(self.app.screen, Screen::Progress | Screen::Reset) {
            let now = Instant::now();
            self.app.advance(now.duration_since(self.last_frame).as_secs_f64());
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

    #[test]
    fn viewport_scales_and_rejects_black_bars() {
        let viewport = Viewport::new(PhysicalSize::new(1280, 720)).unwrap();
        assert_eq!((viewport.x, viewport.y, viewport.w, viewport.h), (160, 0, 960, 720));
        assert_eq!(viewport.logical(PhysicalPosition::new(640.0, 360.0)), Some((320, 240)));
        assert_eq!(viewport.logical(PhysicalPosition::new(159.0, 360.0)), None);
        assert!(Viewport::new(PhysicalSize::new(0, 0)).is_none());
    }
}
