//! GTK4 Application setup

use gtk4::prelude::*;
use gtk4::{gio, glib};
use std::cell::Cell;

use crate::window::WayTrayWindow;

thread_local! {
    static BAR_MODE: Cell<bool> = const { Cell::new(false) };
}

/// The main GTK application
pub struct WayTrayApp {
    app: gtk4::Application,
}

impl WayTrayApp {
    pub fn new(bar_mode: bool) -> Self {
        BAR_MODE.set(bar_mode);

        // Bar mode runs as a single persistent instance (uniqueness via D-Bus).
        // Popup mode is ephemeral — each launch should spawn its own short-lived
        // process and exit when the window closes. Using NON_UNIQUE avoids the
        // failure mode where a stale first instance owns the D-Bus name but
        // can't re-present its destroyed/unmapped layer-shell window, leaving
        // subsequent launches as no-op `activate` calls until the user kills it.
        let flags = if bar_mode {
            gio::ApplicationFlags::FLAGS_NONE
        } else {
            gio::ApplicationFlags::NON_UNIQUE
        };

        let app = gtk4::Application::builder()
            .application_id("org.waytray.Client")
            .flags(flags)
            .build();

        app.connect_activate(|app| {
            // Check if we already have a window
            if let Some(window) = app.active_window() {
                window.present();
                return;
            }

            let bar_mode = BAR_MODE.get();

            // Create the main window
            let window = WayTrayWindow::new(app, bar_mode);
            window.present();
        });

        Self { app }
    }

    pub fn run(&self) -> glib::ExitCode {
        self.app.run()
    }
}
