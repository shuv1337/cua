//! Native compositor idle events and an isolated D-Bus screensaver service are
//! independent oracles for the driver's tool-activity guard.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::os::fd::{AsFd, AsRawFd};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cua_driver_testkit::{Driver, McpDriver};
use serde_json::json;
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_registry, wl_seat},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};

fn activity(driver: &mut McpDriver) {
    let response = driver.call("get_guide", json!({}));
    assert!(!response.is_error(), "{}", response.text());
}

#[derive(Default)]
struct IdleState {
    idle: bool,
}

struct IdleObserver {
    queue: EventQueue<IdleState>,
    state: IdleState,
    connection: Connection,
}

impl IdleObserver {
    fn new() -> Self {
        let connection = Connection::connect_to_env().expect("Wayland desktop required");
        let (globals, mut queue) = registry_queue_init::<IdleState>(&connection).unwrap();
        let qh = queue.handle();
        let manager: ExtIdleNotifierV1 = globals
            .bind(&qh, 1..=1, ())
            .expect("ext-idle-notify required");
        let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=1, ()).unwrap();
        manager.get_idle_notification(250, &seat, &qh, ());
        let mut state = IdleState::default();
        queue.roundtrip(&mut state).unwrap();
        Self {
            queue,
            state,
            connection,
        }
    }

    fn pump(&mut self, wait: Duration) {
        self.queue.dispatch_pending(&mut self.state).unwrap();
        self.connection.flush().unwrap();
        if let Some(read) = self.queue.prepare_read() {
            let mut fd = libc::pollfd {
                fd: self.connection.as_fd().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut fd, 1, wait.as_millis().min(100) as i32) };
            assert!(ready >= 0, "Wayland observer poll failed");
            if ready > 0 {
                read.read().unwrap();
            }
        }
        self.queue.dispatch_pending(&mut self.state).unwrap();
    }

    fn expect_idle(&mut self, expected: bool) {
        let deadline = Instant::now() + Duration::from_secs(6);
        while self.state.idle != expected && Instant::now() < deadline {
            self.pump(Duration::from_millis(100));
        }
        assert_eq!(
            self.state.idle, expected,
            "independent compositor idle state"
        );
    }

    fn expect_awake_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while Instant::now() < deadline {
            self.pump(deadline.saturating_duration_since(Instant::now()));
            assert!(
                !self.state.idle,
                "compositor idled while activity lease was held"
            );
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for IdleState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ExtIdleNotificationV1, ()> for IdleState {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.idle = true,
            ext_idle_notification_v1::Event::Resumed => state.idle = false,
            _ => {}
        }
    }
}
delegate_noop!(IdleState: ignore wl_seat::WlSeat);
delegate_noop!(IdleState: ignore ExtIdleNotifierV1);

#[test]
#[ignore = "requires an idle Wayland desktop with layer-shell and idle-inhibit; no other inhibitors"]
fn wayland_tool_activity_inhibits_idle_until_timeout_and_process_exit() {
    let mut observer = IdleObserver::new();
    observer.expect_idle(true);
    let mut driver = McpDriver::spawn_with_env(&[
        ("CUA_DRIVER_KEEP_DISPLAY_AWAKE", "3"),
        ("NO_AT_BRIDGE", "1"),
    ])
    .expect("exact-candidate Driver required");
    activity(&mut driver);
    observer.expect_idle(false);
    observer.expect_awake_for(Duration::from_millis(1800));
    activity(&mut driver);
    observer.expect_awake_for(Duration::from_millis(1800));
    observer.expect_idle(true);
    let reacquired = Instant::now();
    activity(&mut driver);
    observer.expect_idle(false);
    drop(driver);
    observer.expect_idle(true);
    assert!(
        reacquired.elapsed() < Duration::from_secs(2),
        "process exit must release the inhibitor before its three-second lease expires"
    );
}

struct PrivateBus {
    child: Child,
    _directory: tempfile::TempDir,
}
impl PrivateBus {
    fn start() -> (Self, String) {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("bus.conf");
        // No service directories: a private bus must not activate host services.
        std::fs::write(
            &config,
            format!(
                "<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth>\
             <policy context=\"default\"><allow send_destination=\"*\"/>\
             <allow receive_sender=\"*\"/><allow own=\"*\"/></policy></busconfig>",
                directory.path().join("bus.sock").display()
            ),
        )
        .unwrap();
        let mut child = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .args(["--nofork", "--print-address=1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon required");
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        assert!(!address.trim().is_empty(), "private bus printed no address");
        (
            Self {
                child,
                _directory: directory,
            },
            address.trim().to_owned(),
        )
    }
}
impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct ScreenSaver(tokio::sync::mpsc::UnboundedSender<(String, Option<u32>)>);
#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn inhibit(
        &self,
        application: &str,
        reason: &str,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) -> u32 {
        assert_eq!(application, "Cua Driver");
        assert!(!reason.is_empty());
        self.0
            .send((header.sender().unwrap().to_string(), None))
            .unwrap();
        42
    }
    fn un_inhibit(&self, cookie: u32, #[zbus(header)] header: zbus::message::Header<'_>) {
        self.0
            .send((header.sender().unwrap().to_string(), Some(cookie)))
            .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dbus_guard_honors_opt_out_releases_the_cookie_and_disconnects() {
    let (_bus, address) = PrivateBus::start();
    let (events, mut observed) = tokio::sync::mpsc::unbounded_channel();
    let server = zbus::connection::Builder::address(address.as_str())
        .unwrap()
        .name("org.freedesktop.ScreenSaver")
        .unwrap()
        .serve_at("/org/freedesktop/ScreenSaver", ScreenSaver(events))
        .unwrap()
        .build()
        .await
        .unwrap();
    let env = |timeout| {
        [
            ("DBUS_SESSION_BUS_ADDRESS", address.as_str()),
            ("WAYLAND_DISPLAY", "/nonexistent/cua-test-wayland"),
            ("DISPLAY", ""),
            ("NO_AT_BRIDGE", "1"),
            ("CUA_DRIVER_KEEP_DISPLAY_AWAKE", timeout),
        ]
    };
    let mut disabled = McpDriver::spawn_with_env(&env("0")).expect("built Driver required");
    activity(&mut disabled);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), observed.recv())
            .await
            .is_err()
    );
    drop(disabled);

    let mut driver = McpDriver::spawn_with_env(&env("1")).expect("built Driver required");
    activity(&mut driver);
    let held = tokio::time::timeout(Duration::from_secs(5), observed.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(held.1, None);
    let released = tokio::time::timeout(Duration::from_secs(5), observed.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(released, (held.0, Some(42)));
    activity(&mut driver);
    let held = tokio::time::timeout(Duration::from_secs(5), observed.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(held.1, None);
    drop(driver);
    let bus = zbus::fdo::DBusProxy::new(&server).await.unwrap();
    assert!(!bus
        .name_has_owner(held.0.as_str().try_into().unwrap())
        .await
        .unwrap());
}
