use std::collections::HashSet;
use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorIcon, Fullscreen, ResizeDirection, Theme, Window, WindowId};

mod audio;
mod font;
#[cfg(windows)]
mod gamepads;
mod input;
mod menu;
#[cfg(windows)]
mod native_menu;
mod pointer;
mod renderer;

pub use input::{Input, Key, Modifiers};
pub use menu::{
    AudioDevice, CpuMode, MenuAction, MenuState, MountKind, Scaling, Speed, StateSlot, TextMode,
    Volume,
};
pub use pointer::{PointerEvent, PointerMode};
use renderer::Renderer;

const FRAME_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// Logical width of the invisible resize border around an undecorated window.
const RESIZE_BORDER: f64 = 6.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Linux and BSD desktops get Dosa's header as the title bar, like the Windows caption menu.
/// `DOSA_SYSTEM_DECORATIONS` keeps the window manager's title bar instead.
fn draws_title_bar() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
        && std::env::var_os("DOSA_SYSTEM_DECORATIONS").is_none()
}

/// An emulator controlled by the native desktop event loop.
pub trait App {
    /// Advance the emulator by one time slice. The desktop calls this at up to 60 Hz.
    fn tick(&mut self);

    fn frame(&self) -> Frame<'_>;

    fn input(&mut self, event: Input);

    /// Two stable controller slots. A missing entry represents a disconnected controller.
    fn gamepads(&mut self, _states: [Option<GamepadState>; 2]) {}

    /// Drain mono 48 kHz audio produced by the guest since the previous tick.
    fn audio(&mut self) -> Vec<f32> {
        Vec::new()
    }

    fn audio_error(&mut self, _error: &str) {}

    fn pointer(&mut self, _event: PointerEvent) {}

    fn pointer_mode(&self) -> PointerMode {
        PointerMode::Host
    }

    /// Controls and current guest settings shown by the desktop.
    fn menu(&self) -> MenuState {
        MenuState::default()
    }

    fn menu_action(&mut self, _action: MenuAction) {}

    fn should_exit(&self) -> bool {
        false
    }

    /// Override the display aspect for modes with non-square pixels.
    fn display_aspect(&self) -> Option<f32> {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GamepadState {
    /// Left to right, from 0 to 255.
    pub x: u8,
    /// Top to bottom, from 0 to 255.
    pub y: u8,
    pub buttons: [bool; 2],
}

impl Default for GamepadState {
    fn default() -> Self {
        Self {
            x: 128,
            y: 128,
            buttons: [false; 2],
        }
    }
}

/// A tightly packed, top-to-bottom RGBA8 framebuffer.
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// Run the native event loop on the calling thread until the window closes.
pub fn run(app: impl App + 'static) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    let mut desktop = Desktop {
        app,
        window: None,
        renderer: None,
        next_tick: Instant::now(),
        keyboard: input::Keyboard::default(),
        #[cfg(windows)]
        gamepads: gamepads::Gamepads::default(),
        pointer: pointer::Pointer::default(),
        menu: menu::Menu::default(),
        #[cfg(windows)]
        native_menu: None,
        menu_keys: HashSet::new(),
        title_bar: draws_title_bar(),
        title: String::new(),
        cursor: None,
        cursor_icon: CursorIcon::Default,
        last_title_press: None,
        error: None,
        audio: None,
        audio_attempted: false,
    };

    event_loop.run_app(&mut desktop)?;
    match desktop.error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

struct Desktop<A> {
    app: A,
    audio: Option<audio::Audio>,
    audio_attempted: bool,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    next_tick: Instant,
    keyboard: input::Keyboard,
    #[cfg(windows)]
    gamepads: gamepads::Gamepads,
    pointer: pointer::Pointer,
    menu: menu::Menu,
    #[cfg(windows)]
    native_menu: Option<native_menu::NativeMenu>,
    menu_keys: HashSet<PhysicalKey>,
    /// Dosa draws the title bar and window controls itself.
    title_bar: bool,
    title: String,
    cursor: Option<PhysicalPosition<f64>>,
    cursor_icon: CursorIcon,
    last_title_press: Option<Instant>,
    error: Option<Box<dyn Error>>,
}

impl<A: App> Desktop<A> {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let window = match &self.window {
            Some(window) => Arc::clone(window),
            None => Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title("Dosa")
                        .with_window_icon(window_icon())
                        .with_theme(Some(Theme::Dark))
                        .with_inner_size(LogicalSize::new(928, 624))
                        .with_min_inner_size(LogicalSize::new(384, 360))
                        .with_decorations(!self.title_bar)
                        .with_visible(false),
                )?,
            ),
        };
        #[cfg(windows)]
        if self.native_menu.is_none() {
            self.native_menu = native_menu::NativeMenu::new(Arc::clone(&window)).ok();
            self.sync_native_menu(&window);
        }
        if self.title_bar && self.window.is_none() {
            self.menu.set_title_font(font::TitleFont::system());
        }
        self.renderer = Some(pollster::block_on(Renderer::new(
            Arc::clone(&window),
            event_loop.owned_display_handle(),
        ))?);
        window.set_visible(true);
        self.pointer.set_focus(window.has_focus());
        window.request_redraw();
        self.window = Some(window);
        self.next_tick = Instant::now();
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: Box<dyn Error>) {
        self.error = Some(error);
        event_loop.exit();
    }

    fn use_menu_command(&mut self, window: &Window, command: Option<menu::Command>) {
        match command {
            Some(menu::Command::QuickLaunch) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Launch a DOS program")
                    .add_filter("DOS programs", &["com", "exe", "bat"])
                    .pick_file()
                {
                    self.app.menu_action(MenuAction::QuickLaunch(path));
                }
            }
            Some(menu::Command::Screenshot) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(window)
                    .add_filter("PNG image", &["png"])
                    .set_file_name("dosa.png")
                    .save_file()
                {
                    self.app.menu_action(MenuAction::SaveScreenshot(path));
                }
            }
            Some(menu::Command::GuestState { save }) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                let dialog = rfd::FileDialog::new()
                    .set_parent(window)
                    .add_filter("Dosa save state", &["dosastate"]);
                let action = if save {
                    dialog
                        .set_title("Save DOS guest state")
                        .set_file_name("dosa.dosastate")
                        .save_file()
                        .map(MenuAction::SaveGuestState)
                } else {
                    dialog
                        .set_title("Load DOS guest state")
                        .pick_file()
                        .map(MenuAction::LoadGuestState)
                };
                if let Some(action) = action {
                    self.app.menu_action(action);
                }
            }
            Some(menu::Command::RecordAudio) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                if let Some(path) = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Record DOS audio")
                    .add_filter("WAV audio", &["wav"])
                    .set_file_name("dosa.wav")
                    .save_file()
                {
                    self.app.menu_action(MenuAction::StartRecording(path));
                }
            }
            Some(menu::Command::Mount(kind, drive)) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                if let Some(source) = menu::pick_path(window, kind) {
                    self.app.menu_action(MenuAction::Mount {
                        drive,
                        source,
                        kind,
                    });
                }
            }
            Some(menu::Command::MountIsoSet(drive)) => {
                self.pointer.set_position(None);
                self.sync_pointer(window, true);
                if let Some(mut paths) = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Choose ISO images for the disc set")
                    .add_filter("ISO image", &["iso"])
                    .pick_files()
                {
                    paths.sort();
                    self.app
                        .menu_action(MenuAction::MountIsoSet { drive, paths });
                }
            }
            Some(menu::Command::Fullscreen) => {
                self.menu.close();
                window.set_fullscreen(if window.fullscreen().is_some() {
                    None
                } else {
                    Some(Fullscreen::Borderless(None))
                });
            }
            Some(menu::Command::App(action)) => self.app.menu_action(action),
            None => {}
        }
        window.request_redraw();
    }

    fn uses_compact_menu(&self, _window: &Window) -> bool {
        #[cfg(windows)]
        {
            self.native_menu.is_none() || _window.fullscreen().is_some()
        }
        #[cfg(not(windows))]
        {
            true
        }
    }

    #[cfg(windows)]
    fn sync_native_menu(&mut self, window: &Window) {
        if let Some(native) = &mut self.native_menu {
            native.sync(&self.app.menu(), window.fullscreen().is_some());
        }
    }

    /// The title bar is drawn by Dosa and visible in this window state.
    fn shows_title_bar(&self, window: &Window) -> bool {
        self.title_bar && window.fullscreen().is_none()
    }

    /// The edge or corner under the pointer of an undecorated, restored window.
    fn resize_edge(&self, window: &Window) -> Option<ResizeDirection> {
        if !self.shows_title_bar(window) || window.is_maximized() {
            return None;
        }
        let position = self.cursor?;
        let size = window.inner_size();
        let border = RESIZE_BORDER * window.scale_factor();
        let left = position.x < border;
        let right = position.x >= f64::from(size.width) - border;
        let top = position.y < border;
        let bottom = position.y >= f64::from(size.height) - border;
        Some(match (left, right, top, bottom) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, ..) => ResizeDirection::West,
            (_, true, ..) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }

    fn sync_cursor_icon(&mut self, window: &Window) {
        let icon = self
            .resize_edge(window)
            .map_or(CursorIcon::Default, CursorIcon::from);
        if icon != self.cursor_icon {
            window.set_cursor(icon);
            self.cursor_icon = icon;
        }
    }

    /// Handle a press on Dosa's title bar or resize border. Returns whether it was consumed.
    fn title_bar_press(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        button: MouseButton,
    ) -> bool {
        if !self.shows_title_bar(window) {
            return false;
        }
        if button == MouseButton::Left
            && let Some(direction) = self.resize_edge(window)
        {
            let _ = window.drag_resize_window(direction);
            return true;
        }
        let width = menu::logical_width(window.inner_size(), window.scale_factor());
        let Some(hit) = self.menu.title_hit(width, &self.app.menu()) else {
            return false;
        };
        match (hit, button) {
            (menu::TitleHit::Control(control), MouseButton::Left) => match control {
                menu::Control::Minimize => window.set_minimized(true),
                menu::Control::Maximize => window.set_maximized(!window.is_maximized()),
                menu::Control::Close => {
                    self.sync_pointer(window, true);
                    event_loop.exit();
                }
            },
            (menu::TitleHit::Drag, MouseButton::Left) => {
                let now = Instant::now();
                if self
                    .last_title_press
                    .take()
                    .is_some_and(|last| now.duration_since(last) < DOUBLE_CLICK)
                {
                    window.set_maximized(!window.is_maximized());
                } else {
                    self.last_title_press = Some(now);
                    let _ = window.drag_window();
                }
            }
            (menu::TitleHit::Drag, MouseButton::Right) => {
                if let Some(position) = self.cursor {
                    window.show_window_menu(position);
                }
            }
            _ => {}
        }
        true
    }

    /// Mirror the status into the window title for task switchers and docks.
    fn sync_title(&mut self, window: &Window) {
        let state = self.app.menu();
        let title = if state.enabled {
            format!("Dosa — {}", menu::settings_label(&state))
        } else {
            String::from("Dosa")
        };
        if self.title != title {
            window.set_title(&title);
            self.title = title;
        }
    }

    fn sync_pointer(&mut self, window: &Window, blocked: bool) {
        let blocked = blocked
            || self.resize_edge(window).is_some()
            || self.uses_compact_menu(window)
                && self.menu.blocks_pointer()
                && self.app.menu().enabled;
        let mode = if blocked {
            PointerMode::Host
        } else {
            self.app.pointer_mode()
        };
        let viewport = self
            .renderer
            .as_ref()
            .filter(|_| mode != PointerMode::Host)
            .map(Renderer::presented_viewport);
        if let Some(event) = self.pointer.update(window, mode, viewport) {
            self.app.pointer(event);
        }
    }
}

fn window_icon() -> Option<winit::window::Icon> {
    let decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!("../assets/dosa.png")));
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return None;
    }
    pixels.truncate(frame.buffer_size());
    winit::window::Icon::from_rgba(pixels, frame.width, frame.height).ok()
}

#[cfg(test)]
#[test]
fn bundled_window_icon_decodes_as_rgba() {
    assert!(window_icon().is_some());
}

impl<A: App> ApplicationHandler for Desktop<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_none()
            && let Err(error) = self.open(event_loop)
        {
            self.fail(event_loop, error);
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.pointer.set_focus(false);
        if let Some(window) = self.window.clone() {
            self.sync_pointer(&window, true);
        }
        self.renderer = None;
        self.menu.close();
        self.menu.leave();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self
            .window
            .as_ref()
            .filter(|window| window.id() == window_id)
            .cloned()
        else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                self.sync_pointer(&window, true);
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => window.request_redraw(),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.keyboard.set_modifiers(modifiers.state())
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if !is_synthetic {
                    let physical = event.physical_key;
                    if event.state.is_pressed() {
                        if event.repeat && self.menu_keys.contains(&physical) {
                            return;
                        }
                        self.menu_keys.remove(&physical);
                    } else if self.menu_keys.remove(&physical) {
                        return;
                    }
                    let input = self.keyboard.translate(event);
                    let state = self.app.menu();
                    #[cfg(windows)]
                    let title_menu = state.enabled
                        && !state.running
                        && window.fullscreen().is_none()
                        && input.pressed
                        && input.key == Key::Function(10)
                        && self
                            .native_menu
                            .as_ref()
                            .is_some_and(|native| native.request_keyboard_open());
                    #[cfg(not(windows))]
                    let title_menu = false;
                    let (handled, command) = if title_menu {
                        (true, None)
                    } else if state.enabled {
                        self.menu.key(
                            &input,
                            &state,
                            window.fullscreen().is_some(),
                            self.uses_compact_menu(&window),
                        )
                    } else {
                        (false, None)
                    };
                    if handled {
                        self.menu_keys.insert(physical);
                        self.keyboard.forget(physical);
                        self.use_menu_command(&window, command);
                    } else {
                        self.app.input(input);
                    }
                    if self.app.should_exit() {
                        event_loop.exit();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.menu.move_pointer(position, window.scale_factor());
                self.pointer.set_position(Some(position));
                self.cursor = Some(position);
                self.sync_cursor_icon(&window);
                window.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                self.sync_cursor_icon(&window);
                self.menu.leave();
                self.pointer.set_position(None);
                window.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state.is_pressed() && self.title_bar_press(event_loop, &window, button) {
                    self.sync_pointer(&window, true);
                    window.request_redraw();
                    return;
                }
                let menu_state = self.app.menu();
                let (handled, command) = if menu_state.enabled && self.uses_compact_menu(&window) {
                    self.menu.mouse(
                        state.is_pressed(),
                        button == MouseButton::Left,
                        &menu_state,
                        window.fullscreen().is_some(),
                    )
                } else {
                    (false, None)
                };
                self.sync_pointer(&window, handled);
                if handled {
                    self.use_menu_command(&window, command);
                } else if let Some(event) = self.pointer.button(button, state) {
                    self.app.pointer(event);
                }
                if self.app.should_exit() {
                    event_loop.exit();
                }
                return;
            }
            WindowEvent::Focused(focused) => {
                self.pointer.set_focus(focused);
                if !focused {
                    self.menu.close();
                    for event in self.keyboard.release_all() {
                        self.app.input(event);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let compact = self.uses_compact_menu(&window);
                let controls = self.shows_title_bar(&window).then(|| window.is_maximized());
                if let Some(renderer) = &mut self.renderer {
                    let state = self.app.menu();
                    let header = (state.enabled || controls.is_some()) && compact;
                    let overlay =
                        (header || state.enabled && !state.inspection.is_empty()).then(|| {
                            self.menu.paint(
                                window.inner_size(),
                                window.scale_factor(),
                                &state,
                                window.fullscreen().is_some(),
                                header,
                                controls,
                            )
                        });
                    if let Err(error) = renderer.draw(
                        &window,
                        self.app.frame(),
                        self.app.display_aspect(),
                        state.scaling,
                        overlay,
                        header,
                    ) {
                        self.fail(event_loop, error);
                    }
                }
            }
            _ => {}
        }
        self.sync_pointer(&window, false);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = self.window.clone() else {
            return;
        };
        if self.renderer.is_none() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }

        #[cfg(windows)]
        if let Some(at) = self
            .native_menu
            .as_ref()
            .and_then(native_menu::NativeMenu::take_request)
        {
            self.pointer.set_position(None);
            self.sync_pointer(&window, true);
            let state = self.app.menu();
            if state.enabled && window.fullscreen().is_none() {
                let result = self.native_menu.as_mut().unwrap().show(&state, at);
                match result {
                    Ok(command) => self.use_menu_command(&window, command),
                    Err(_) => {
                        self.native_menu = None;
                        window.set_title("Dosa");
                    }
                }
            }
        }
        let now = Instant::now();
        if now >= self.next_tick {
            #[cfg(windows)]
            self.app
                .gamepads(self.gamepads.read(now, window.has_focus()));
            self.app.tick();
            let samples = self.app.audio();
            if !samples.is_empty() && !self.audio_attempted {
                self.audio_attempted = true;
                match audio::Audio::open() {
                    Ok(audio) => self.audio = Some(audio),
                    Err(error) => self.app.audio_error(&error.to_string()),
                }
            }
            if let Some(audio) = &self.audio {
                let menu = self.app.menu();
                if menu.enabled && (menu.paused || !menu.running) {
                    audio.clear();
                } else {
                    audio.push(samples, menu.audio_gain());
                }
            }
            #[cfg(windows)]
            self.sync_native_menu(&window);
            if self.title_bar {
                self.sync_title(&window);
            }
            self.sync_pointer(&window, false);
            if self.app.should_exit() {
                event_loop.exit();
                return;
            }
            window.request_redraw();
            self.next_tick += FRAME_INTERVAL;
            if self.next_tick <= now {
                self.next_tick = now + FRAME_INTERVAL;
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}
