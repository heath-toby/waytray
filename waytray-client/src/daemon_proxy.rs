//! D-Bus proxy for communicating with the daemon

use waytray_daemon::dbus_service::{MenuItemDto, ModuleInfoDto, ModuleItemDto, TrayItemDto};
use waytray_daemon::{ModuleInfo, ModuleItem, TrayItem};
use zbus::proxy;
use zbus::Connection;

/// Proxy for the WayTray daemon D-Bus interface
#[proxy(
    interface = "org.waytray.Daemon",
    default_service = "org.waytray.Daemon",
    default_path = "/org/waytray/Daemon"
)]
trait WayTrayDaemon {
    // =========================================================================
    // Legacy API (backwards compatible)
    // =========================================================================

    /// Get all registered tray items (legacy)
    fn get_items(&self) -> zbus::Result<Vec<TrayItemDto>>;

    /// Get a single item by ID (legacy)
    fn get_item(&self, item_id: &str) -> zbus::Result<TrayItemDto>;

    /// Activate an item (legacy - primary action)
    fn activate(&self, item_id: &str, x: i32, y: i32) -> zbus::Result<()>;

    /// Secondary activate an item (legacy)
    fn secondary_activate(&self, item_id: &str, x: i32, y: i32) -> zbus::Result<()>;

    /// Show context menu for an item (legacy)
    fn context_menu(&self, item_id: &str, x: i32, y: i32) -> zbus::Result<()>;

    /// Scroll on an item (legacy)
    fn scroll(&self, item_id: &str, delta: i32, orientation: &str) -> zbus::Result<()>;

    /// Get the number of registered items
    fn item_count(&self) -> zbus::Result<u32>;

    /// Signal emitted when items change (legacy)
    #[zbus(signal)]
    fn items_changed(&self) -> zbus::Result<()>;

    // =========================================================================
    // New Module API
    // =========================================================================

    /// Get all items from all modules
    fn get_all_module_items(&self) -> zbus::Result<Vec<ModuleItemDto>>;

    /// Get items from a specific module
    fn get_module_items(&self, module_name: &str) -> zbus::Result<Vec<ModuleItemDto>>;

    /// Get list of registered modules
    fn get_modules(&self) -> zbus::Result<Vec<ModuleInfoDto>>;

    /// Invoke an action on a module item
    fn invoke_action(
        &self,
        item_id: &str,
        action_id: &str,
        x: i32,
        y: i32,
    ) -> zbus::Result<()>;

    /// Signal emitted when module items change
    #[zbus(signal)]
    fn module_items_changed(&self, module_name: String) -> zbus::Result<()>;

    // =========================================================================
    // Menu API
    // =========================================================================

    /// Get menu items for a tray item via DBusMenu
    fn get_item_menu(&self, item_id: &str) -> zbus::Result<Vec<MenuItemDto>>;

    /// Activate a menu item by sending a "clicked" event
    fn activate_menu_item(&self, item_id: &str, menu_item_id: i32) -> zbus::Result<()>;
}

/// Client for communicating with the WayTray daemon
pub struct DaemonClient {
    proxy: WayTrayDaemonProxy<'static>,
}

impl DaemonClient {
    /// Create a new daemon client
    pub async fn new() -> anyhow::Result<Self> {
        let connection = Connection::session().await?;
        let proxy = WayTrayDaemonProxy::new(&connection).await?;
        Ok(Self { proxy })
    }

    // =========================================================================
    // Legacy API
    // =========================================================================

    /// Get all tray items (legacy)
    pub async fn get_items(&self) -> anyhow::Result<Vec<TrayItem>> {
        let items = self.proxy.get_items().await?;
        Ok(items.into_iter().map(TrayItem::from).collect())
    }

    /// Activate an item (legacy)
    pub async fn activate(&self, item_id: &str, x: i32, y: i32) -> anyhow::Result<()> {
        self.proxy.activate(item_id, x, y).await?;
        Ok(())
    }

    /// Secondary activate an item (legacy)
    pub async fn secondary_activate(&self, item_id: &str, x: i32, y: i32) -> anyhow::Result<()> {
        self.proxy.secondary_activate(item_id, x, y).await?;
        Ok(())
    }

    /// Show context menu for an item (legacy)
    pub async fn context_menu(&self, item_id: &str, x: i32, y: i32) -> anyhow::Result<()> {
        self.proxy.context_menu(item_id, x, y).await?;
        Ok(())
    }

    // =========================================================================
    // New Module API
    // =========================================================================

    /// Get all items from all modules
    pub async fn get_all_module_items(&self) -> anyhow::Result<Vec<ModuleItem>> {
        let items = self.proxy.get_all_module_items().await?;
        Ok(items.into_iter().map(ModuleItem::from).collect())
    }

    /// Get items from a specific module
    pub async fn get_module_items(&self, module_name: &str) -> anyhow::Result<Vec<ModuleItem>> {
        let items = self.proxy.get_module_items(module_name).await?;
        Ok(items.into_iter().map(ModuleItem::from).collect())
    }

    /// Get list of registered modules
    pub async fn get_modules(&self) -> anyhow::Result<Vec<ModuleInfo>> {
        let modules = self.proxy.get_modules().await?;
        Ok(modules.into_iter().map(ModuleInfo::from).collect())
    }

    /// Invoke an action on a module item
    pub async fn invoke_action(
        &self,
        item_id: &str,
        action_id: &str,
        x: i32,
        y: i32,
    ) -> anyhow::Result<()> {
        self.proxy.invoke_action(item_id, action_id, x, y).await?;
        Ok(())
    }

    // =========================================================================
    // Menu API
    // =========================================================================

    /// Get menu items for a tray item via DBusMenu
    pub async fn get_item_menu(&self, item_id: &str) -> anyhow::Result<Vec<MenuItemDto>> {
        let items = self.proxy.get_item_menu(item_id).await?;
        Ok(items)
    }

    /// Activate a menu item by sending a "clicked" event
    pub async fn activate_menu_item(&self, item_id: &str, menu_item_id: i32) -> anyhow::Result<()> {
        self.proxy.activate_menu_item(item_id, menu_item_id).await?;
        Ok(())
    }
}

/// Spawn a worker thread that subscribes to the daemon's `ItemsChanged` signal
/// and forwards each notification through the returned channel.
///
/// The worker runs zbus on its own dedicated tokio runtime, completely isolated
/// from the GTK main loop. Previous attempts to await zbus signal streams
/// directly under `glib::spawn_future_local` didn't reliably surface updates —
/// likely because the zbus stream's cross-runtime waker wasn't waking GLib's
/// main context. By running zbus on a thread that owns its own executor, we
/// remove that coupling: the worker handles all the D-Bus plumbing, and the
/// main thread just `recv().await`s on an `async_channel`, which is a simple
/// glib-friendly primitive.
///
/// Each received item carries no payload — the consumer should call
/// `DaemonClient::get_all_module_items()` and apply an incremental diff.
///
/// If the worker thread fails to start or the signal subscription drops, the
/// worker retries after a 1-second backoff. The receiver stays open for the
/// lifetime of the process.
pub fn spawn_change_listener() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::unbounded::<()>();

    std::thread::Builder::new()
        .name("waytray-signal-listener".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    tracing::error!(
                        "Signal listener: failed to build tokio runtime: {}",
                        e
                    );
                    return;
                }
            };
            rt.block_on(signal_listener_loop(tx));
        })
        .expect("spawn signal listener thread");

    rx
}

/// Reconnect loop for the signal worker. Runs until the receiver is dropped.
async fn signal_listener_loop(tx: async_channel::Sender<()>) {
    loop {
        match run_signal_listener(&tx).await {
            Ok(()) => {
                tracing::warn!("Signal listener: stream ended, reconnecting in 1s");
            }
            Err(e) => {
                tracing::warn!("Signal listener error: {}; reconnecting in 1s", e);
            }
        }

        if tx.is_closed() {
            tracing::debug!("Signal listener: receiver dropped, exiting");
            return;
        }

        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

/// One subscription session. Returns Ok when the stream ends naturally.
async fn run_signal_listener(tx: &async_channel::Sender<()>) -> anyhow::Result<()> {
    use futures::StreamExt;

    let connection = Connection::session().await?;
    let proxy = WayTrayDaemonProxy::new(&connection).await?;
    let mut stream = proxy.receive_items_changed().await?;

    tracing::info!("Signal listener: subscribed to ItemsChanged");

    while stream.next().await.is_some() {
        if tx.send(()).await.is_err() {
            // Receiver dropped; we're done.
            return Ok(());
        }
    }

    Ok(())
}
