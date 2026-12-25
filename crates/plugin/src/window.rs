//! The plugin's window, which lives inside the host's.

use std::cell::RefCell;

use clack_extensions::gui::{
    AspectRatioStrategy, GuiApiType, GuiConfiguration, GuiResizeHints, GuiSize, HostGui, PluginGuiImpl, Window as HostWindow,
};
use clack_plugin::prelude::*;
use dexide_core::Settings;
use dexide_ui::{Gui, HEIGHT, WIDTH};
use egui_baseview::{
    App, EguiWindow, EguiWindowSettings, Frame, KeyCapture,
    baseview::{
        self, HandlerError, ParentWindowHandle, Window, WindowSize,
        dpi::{LogicalSize, NativeSize},
        host::{Host, HostCallbacks, HostMainThreadCaller},
    },
};

use crate::MainThread;

/// The open window, if there is one.
#[derive(Default)]
pub struct Slot(RefCell<Option<Window>>);

impl Slot {
    pub fn main_thread(&self) {
        if let Ok(slot) = self.0.try_borrow() {
            if let Some(w) = &*slot {
                w.host_main_thread_callback();
            }
        }
    }
}

/// Lets the window's thread ask the host for a moment on the main thread.
struct Wake(HostSharedHandle<'static>);

impl Wake {
    fn new(host: HostSharedHandle) -> Self {
        // SAFETY: the handle is used by the window only. The window is dropped with the plugin's
        // main thread data or before it, and the host outlives both. Dropping it waits until its
        // thread has ended and its callbacks are gone.
        Self(unsafe { std::mem::transmute::<HostSharedHandle<'_>, HostSharedHandle<'static>>(host) })
    }
}

impl HostMainThreadCaller for Wake {
    fn call_main_thread(&mut self) {
        self.0.request_callback();
    }
}

/// Asks the host to make room when the user picks another size in our own settings.
struct Resize {
    host: HostSharedHandle<'static>,
    gui: Option<HostGui>,
}

impl HostCallbacks for Resize {
    fn request_resize(&mut self, size: WindowSize) -> Result<(), HandlerError> {
        let size: NativeSize<u32> = size.to_native_size();
        let gui = self.gui.as_ref().ok_or_else(|| HandlerError::from_boxed("the host has no window support".into()))?;
        gui.request_resize(&self.host, size.width, size.height).map_err(|e| HandlerError::from_boxed(e.into()))
    }

    fn destroyed(&mut self) {
        if let Some(gui) = &self.gui {
            gui.closed(&self.host, true);
        }
    }
}

struct PluginApp {
    gui: Gui,
    wake: Wake,
}

impl App for PluginApp {
    fn build(&mut self, ctx: dexide_ui::egui::Context, _frame: &mut Frame) -> Result<(), HandlerError> {
        Gui::setup(&ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut dexide_ui::egui::Ui, frame: &mut Frame) {
        self.gui.show(ui, None);
        // Keys go to the host, whose own keyboard playing should work, unless text is being typed.
        let typing = self.gui.is_typing(ui.ctx());
        frame.set_key_capture(if typing { KeyCapture::CaptureAll } else { KeyCapture::IgnoreAll });
        let state = &self.gui.shared;
        if !state.host_events.is_empty() || state.rescan.load(std::sync::atomic::Ordering::Acquire) {
            self.wake.0.request_callback();
        }
    }
}

impl Drop for PluginApp {
    fn drop(&mut self) {
        // The size of the window is remembered for the next time.
        let mut settings = Settings::load();
        settings.plugin_zoom = self.gui.scale;
        let _ = settings.save();
    }
}

fn native() -> Option<GuiApiType<'static>> {
    GuiApiType::default_for_current_platform()
}

/// The nearest size with the panel's proportions.
fn fit(size: GuiSize) -> GuiSize {
    let s = (size.width as f32 / WIDTH).min(size.height as f32 / HEIGHT).clamp(0.4, 4.0);
    GuiSize { width: (WIDTH * s).round() as u32, height: (HEIGHT * s).round() as u32 }
}

const CLOSED: PluginError = PluginError::Message("the window is not open");

impl PluginGuiImpl for MainThread<'_> {
    fn is_api_supported(&self, c: GuiConfiguration) -> bool {
        !c.is_floating && Some(c.api_type) == native()
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration { api_type: native()?, is_floating: false })
    }

    fn create(&self, c: GuiConfiguration) -> Result<(), PluginError> {
        if !self.is_api_supported(c) {
            return Err(PluginError::Message("this kind of window is not supported"));
        }
        let settings = Settings::load();
        let zoom = settings.plugin_zoom.clamp(0.4, 4.0);
        let gui = Gui::new(self.state().clone(), settings, false);
        let app = PluginApp { gui, wake: Wake::new(self.host()) };
        let options = EguiWindowSettings::new()
            .with_title("Dexide")
            .with_size(LogicalSize::new((WIDTH * zoom) as f64, (HEIGHT * zoom) as f64))
            .wait_for_parent();
        let host = Host::new().with_main_thread(Wake::new(self.host())).with_callbacks(Resize {
            host: Wake::new(self.host()).0,
            gui: self.host().get_extension(),
        });
        let window = EguiWindow::create_with_host(options, app, Some(host)).map_err(|e| PluginError::Error(e.into()))?;
        *self.window.0.borrow_mut() = Some(window);
        Ok(())
    }

    fn destroy(&self) {
        let window = self.window.0.borrow_mut().take();
        drop(window);
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        self.with_window(|w| w.suggest_fallback_scale_factor(scale))
    }

    fn get_size(&self) -> Option<GuiSize> {
        let slot = self.window.0.borrow();
        let size: NativeSize<u32> = slot.as_ref()?.size().to_native_size();
        Some(GuiSize { width: size.width, height: size.height })
    }

    fn can_resize(&self) -> bool {
        true
    }

    fn get_resize_hints(&self) -> Option<GuiResizeHints> {
        Some(GuiResizeHints {
            can_resize_horizontally: true,
            can_resize_vertically: true,
            strategy: AspectRatioStrategy::Preserve { width: WIDTH as u32, height: HEIGHT as u32 },
        })
    }

    fn adjust_size(&self, size: GuiSize) -> Option<GuiSize> {
        Some(fit(size))
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        self.with_window(|w| w.resize(NativeSize::new(size.width, size.height)))
    }

    fn set_parent(&self, parent: HostWindow) -> Result<(), PluginError> {
        self.with_window(|w| w.set_parent(ParentWindowHandle::from_window(&parent)))
    }

    fn set_transient(&self, _window: HostWindow) -> Result<(), PluginError> {
        Err(PluginError::Message("floating windows are not supported"))
    }

    fn show(&self) -> Result<(), PluginError> {
        self.with_window(|w| w.show())
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.with_window(|w| w.hide())
    }
}

impl MainThread<'_> {
    fn with_window(&self, f: impl FnOnce(&Window) -> Result<(), baseview::Error>) -> Result<(), PluginError> {
        let slot = self.window.0.borrow();
        f(slot.as_ref().ok_or(CLOSED)?).map_err(|e| PluginError::Error(e.into()))
    }
}
