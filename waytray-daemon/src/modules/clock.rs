//! Clock module - displays current time

use std::sync::Arc;
use std::time::Duration;
use async_trait::async_trait;
use chrono::{Local, Timelike};
use tokio::sync::RwLock;

use std::path::PathBuf;
use crate::config::ClockModuleConfig;
use super::{Module, ModuleContext, ModuleItem, ItemAction};

/// Check if a command exists in PATH
fn which(cmd: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")?
        .to_str()?
        .split(':')
        .map(|dir| PathBuf::from(dir).join(cmd))
        .find(|path| path.is_file())
}

/// Clock module that displays the current time
pub struct ClockModule {
    config: RwLock<ClockModuleConfig>,
}

impl ClockModule {
    pub fn new(config: ClockModuleConfig) -> Self {
        Self { config: RwLock::new(config) }
    }

    async fn create_module_item(&self) -> ModuleItem {
        let config = self.config.read().await;
        let now = Local::now();
        let time_str = now.format(&config.format).to_string();
        let date_str = now.format(&config.date_format).to_string();

        let actions = if config.click_command.is_empty() {
            Vec::new()
        } else {
            vec![ItemAction::default_action("click", "Open")]
        };

        ModuleItem {
            id: "clock:time".to_string(),
            module: "clock".to_string(),
            label: time_str,
            icon_name: Some("preferences-system-time".to_string()),
            icon_pixmap: None,
            icon_width: 0,
            icon_height: 0,
            tooltip: Some(date_str),
            actions,
        }
    }
}

#[async_trait]
impl Module for ClockModule {
    fn name(&self) -> &str {
        "clock"
    }

    fn enabled(&self) -> bool {
        self.config.try_read().map(|c| c.enabled).unwrap_or(true)
    }

    async fn start(&self, ctx: Arc<ModuleContext>) {
        if !self.config.read().await.enabled {
            return;
        }

        // Send initial time
        let item = self.create_module_item().await;
        ctx.send_items("clock", vec![item]);

        // Update every minute, synchronized to the minute boundary
        loop {
            // Calculate time until next minute
            let now = Local::now();
            let seconds_until_next_minute = 60 - now.second() as u64;
            let nanos = now.nanosecond();

            // Sleep until just after the next minute starts
            // Use saturating operations to prevent underflow panic when near minute boundary
            let sleep_duration = Duration::from_secs(seconds_until_next_minute)
                .saturating_sub(Duration::from_nanos(nanos as u64))
                .saturating_add(Duration::from_millis(100)); // Small buffer

            tokio::select! {
                _ = ctx.cancelled() => break,
                _ = tokio::time::sleep(sleep_duration) => {
                    let item = self.create_module_item().await;
                    ctx.send_items("clock", vec![item]);
                }
            }
        }
    }

    async fn stop(&self) {
        tracing::info!("Clock module stopped");
    }

    async fn invoke_action(&self, _item_id: &str, action_id: &str, _x: i32, _y: i32) {
        if action_id == "click" {
            let config = self.config.read().await;
            if !config.click_command.is_empty() {
                let cmd = config.click_command.split_whitespace().next().unwrap_or("");
                if !cmd.is_empty() && which(cmd).is_none() {
                    tracing::warn!("Clock click_command: '{}' not found in PATH", cmd);
                    let _ = tokio::process::Command::new("notify-send")
                        .args([
                            "--app-name=WayTray",
                            "Command not found",
                            &format!("'{}' is not installed or not in PATH.", cmd),
                        ])
                        .spawn();
                    return;
                }
                tracing::info!("Clock click: spawning {}", config.click_command);
                if let Err(e) = tokio::process::Command::new("sh")
                    .args(["-c", &config.click_command])
                    .spawn()
                {
                    tracing::error!("Failed to run clock click_command: {e}");
                }
            }
        }
    }

    async fn reload_config(&self, config: &crate::config::Config) -> bool {
        if let Some(ref clock_config) = config.modules.clock {
            let mut current = self.config.write().await;
            *current = clock_config.clone();
            tracing::debug!("Clock module config reloaded");
            true
        } else {
            false
        }
    }
}
