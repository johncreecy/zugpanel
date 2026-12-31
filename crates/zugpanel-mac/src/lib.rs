// devtest harness for mac

use std::cell::Cell;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use softbuffer::{Context, Surface};
use tiny_skia::Pixmap;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use zugpanel_engine::pixel_to_0rgb;

type DrawFn = Box<dyn FnMut(u32, u32) -> Option<Pixmap>>;
type MouseFn = Box<dyn FnMut(Mouse)>;

/// The left mouse button, with the mouse position in pixels
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    /// The button went down
    Down { x: f64, y: f64 },
    /// The button came up
    Up { x: f64, y: f64 },
}

// how often the window is redrawn while something on screen is animating
const ANIMATION_INTERVAL: Duration = Duration::from_millis(200);

struct Display {
    window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    _context: Context<Arc<Window>>,
}

struct App {
    title: String,
    size: LogicalSize<u32>,
    redraw_interval: Duration,
    draw: DrawFn,
    on_mouse: MouseFn,
    // set by the draw callback, true while something on screen is animating
    animating: Rc<Cell<bool>>,
    cursor: (f64, f64),
    display: Option<Display>,
    // when the window was last drawn, the next draw is due a redraw interval after it
    last_drawn_at: Instant,
}

/// Opens the window and draws it until it is closed
///
/// `on_mouse` is called when the left button goes down and comes up
/// The window is redrawn every `redraw_interval`, and much faster while `animating` is true
pub fn run(
    title: &str,
    width: u32,
    height: u32,
    redraw_interval: Duration,
    animating: Rc<Cell<bool>>,
    draw: impl FnMut(u32, u32) -> Option<Pixmap> + 'static,
    on_mouse: impl FnMut(Mouse) + 'static,
) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;

    let mut app = App {
        title: title.to_string(),
        size: LogicalSize::new(width, height),
        redraw_interval,
        draw: Box::new(draw),
        on_mouse: Box::new(on_mouse),
        animating,
        cursor: (0.0, 0.0),
        display: None,
        last_drawn_at: Instant::now(),
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

impl App {
    fn create_display(&self, event_loop: &ActiveEventLoop) -> Result<Display, Box<dyn Error>> {
        let attrs = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(self.size);
        let window = Arc::new(event_loop.create_window(attrs)?);
        let context = Context::new(window.clone())?;
        let surface = Surface::new(&context, window.clone())?;

        Ok(Display {
            window,
            surface,
            _context: context,
        })
    }

    fn request_redraw(&self) {
        if let Some(display) = &self.display {
            display.window.request_redraw();
        }
    }

    fn render(&mut self) {
        self.last_drawn_at = Instant::now();

        let Some(display) = self.display.as_mut() else {
            return;
        };

        // its 2x the actual pixels for retina display
        let size = display.window.inner_size();
        let Some((width, height)) = convert_nonzero(size) else {
            return; // minimized
        };

        if display.surface.resize(width, height).is_err() {
            return;
        }

        let Some(pixmap) = (self.draw)(size.width, size.height) else {
            eprintln!("draw callback returned no frame");
            return;
        };

        let Ok(mut buffer) = display.surface.buffer_mut() else {
            return;
        };
        for (dst, px) in buffer.iter_mut().zip(pixmap.pixels()) {
            *dst = pixel_to_0rgb(*px);
        }
        if let Err(e) = buffer.present() {
            eprintln!("failed to show frame: {e}");
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        match self.create_display(event_loop) {
            Ok(display) => self.display = Some(display),
            Err(e) => {
                eprintln!("failed to open window: {e}");
                event_loop.exit();
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        // redrawer timer
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // wait until the next redraw, counted from the last one
        // counting from now would push it back every time the mouse moves, and the window would not change
        let wait = if self.animating.get() {
            ANIMATION_INTERVAL
        } else {
            self.redraw_interval
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.last_drawn_at + wait));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.render(),
            WindowEvent::Resized(_) => self.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor;
                match state {
                    ElementState::Pressed => (self.on_mouse)(Mouse::Down { x, y }),
                    ElementState::Released => (self.on_mouse)(Mouse::Up { x, y }),
                }
                self.request_redraw();
            }
            _ => {}
        }
    }
}

fn convert_nonzero(size: PhysicalSize<u32>) -> Option<(NonZeroU32, NonZeroU32)> {
    let width = NonZeroU32::new(size.width)?;
    let height = NonZeroU32::new(size.height)?;
    Some((width, height))
}
