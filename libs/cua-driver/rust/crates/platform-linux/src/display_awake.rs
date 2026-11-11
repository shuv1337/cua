//! Temporary idle inhibition for Linux. Prefer a compositor-owned Wayland
//! inhibitor where idle-inhibit and layer-shell exist; otherwise use the desktop's
//! org.freedesktop.ScreenSaver service. Resources die with the driver connection.
//! Never change the user's idle settings or synthesize input to reset a timer.

use std::sync::OnceLock;
use std::time::Duration;

use cua_driver_core::display_awake::{idle_window_from_env, ActivityGuard, KEEP_DISPLAY_AWAKE_ENV};

mod wayland;

/// Registry construction only installs a hook; the first tool starts the worker.
pub fn install() {
    let Some(idle) = idle_window_from_env(std::env::var(KEEP_DISPLAY_AWAKE_ENV).ok().as_deref())
    else {
        return;
    };
    cua_driver_core::tool_activity::set_tool_activity_fn(move || {
        static WORKER: OnceLock<Option<ActivityGuard>> = OnceLock::new();
        if let Some(worker) = WORKER.get_or_init(|| {
            ActivityGuard::start(idle, acquire)
                .map_err(|error| tracing::warn!(%error, "could not start display-awake worker"))
                .ok()
        }) {
            worker.note_activity();
        }
    });
}

fn acquire() -> Option<Box<dyn std::any::Any>> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        match wayland::Inhibitor::acquire() {
            Ok(guard) => {
                tracing::debug!("display-awake guard held (Wayland)");
                return Some(Box::new(guard));
            }
            Err(error) => tracing::debug!(%error, "Wayland idle inhibitor unavailable"),
        }
    }
    match ScreenSaverInhibitor::acquire() {
        Ok(guard) => {
            tracing::debug!("display-awake guard held (D-Bus)");
            Some(Box::new(guard))
        }
        Err(error) => {
            tracing::warn!(%error, "display-awake inhibition unavailable; desktop idle policy still applies");
            None
        }
    }
}

const BUS_TIMEOUT: Duration = Duration::from_secs(2);
const SERVICE: &str = "org.freedesktop.ScreenSaver";
const OBJECT: &str = "/org/freedesktop/ScreenSaver";

struct ScreenSaverInhibitor {
    connection: zbus::Connection,
    cookie: u32,
    runtime: tokio::runtime::Runtime,
}

impl ScreenSaverInhibitor {
    fn acquire() -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (connection, cookie) = runtime.block_on(async {
            tokio::time::timeout(BUS_TIMEOUT, async {
                let connection = zbus::Connection::session().await?;
                let cookie: u32 = zbus::Proxy::new(&connection, SERVICE, OBJECT, SERVICE)
                    .await?
                    .call("Inhibit", &("Cua Driver", "An agent is using the desktop"))
                    .await?;
                Ok::<_, zbus::Error>((connection, cookie))
            })
            .await
        })??;
        Ok(Self {
            connection,
            cookie,
            runtime,
        })
    }
}

impl Drop for ScreenSaverInhibitor {
    fn drop(&mut self) {
        self.runtime.block_on(async {
            let _ = tokio::time::timeout(BUS_TIMEOUT, async {
                let proxy = zbus::Proxy::new(&self.connection, SERVICE, OBJECT, SERVICE).await?;
                proxy.call::<_, _, ()>("UnInhibit", &(self.cookie,)).await
            })
            .await;
        });
    }
}
