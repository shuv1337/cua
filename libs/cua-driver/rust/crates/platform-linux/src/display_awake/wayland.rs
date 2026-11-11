//! A tiny, transparent, input-empty layer surface gives the idle inhibitor a
//! mapped surface without opening an app window or taking keyboard focus.

use std::os::fd::{AsFd, FromRawFd};

use anyhow::Context;
use wayland_client::{
    delegate_noop,
    globals::{registry_queue_init, GlobalListContents},
    protocol::{wl_buffer, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface},
    Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

pub(super) struct Inhibitor {
    // Keep the queue and connection alive until the activity lease expires.
    _queue: EventQueue<State>,
    _connection: Connection,
    inhibitor: ZwpIdleInhibitorV1,
    surface: wl_surface::WlSurface,
    layer: ZwlrLayerSurfaceV1,
}

#[derive(Default)]
struct State {
    configured: bool,
}

impl Inhibitor {
    pub(super) fn acquire() -> anyhow::Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let qh = queue.handle();
        let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=4, ())?;
        let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ())?;
        let shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=1, ())?;
        let manager: ZwpIdleInhibitManagerV1 = globals.bind(&qh, 1..=1, ())?;
        let surface = compositor.create_surface(&qh, ());
        let layer = shell.get_layer_surface(
            &surface,
            None,
            Layer::Overlay,
            "cua-display-awake".into(),
            &qh,
            (),
        );
        layer.set_size(1, 1);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        let input = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&input));
        input.destroy();
        surface.commit();
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        anyhow::ensure!(state.configured, "idle-inhibitor layer did not configure");

        // A zero-filled ARGB pixel is fully transparent. The compositor must see
        // a buffer commit: an unmapped surface need not inhibit idle at all.
        let fd = unsafe { libc::memfd_create(c"cua-display-awake".as_ptr(), libc::MFD_CLOEXEC) };
        anyhow::ensure!(fd >= 0, "memfd_create: {}", std::io::Error::last_os_error());
        let pixel = unsafe { std::fs::File::from_raw_fd(fd) };
        pixel
            .set_len(4)
            .context("allocate transparent idle surface")?;
        let pool = shm.create_pool(pixel.as_fd(), 4, &qh, ());
        let buffer = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, &qh, ());
        surface.attach(Some(&buffer), 0, 0);
        surface.commit();
        queue.roundtrip(&mut state)?;
        let inhibitor = manager.create_inhibitor(&surface, &qh, ());
        queue.roundtrip(&mut state)?;
        pool.destroy();
        connection.flush()?;
        Ok(Self {
            _queue: queue,
            _connection: connection,
            inhibitor,
            surface,
            layer,
        })
    }
}

impl Drop for Inhibitor {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        self.layer.destroy();
        self.surface.destroy();
        let _ = self._connection.flush();
        tracing::debug!("display-awake guard released (Wayland)");
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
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

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_layer_surface_v1::Event::Configure { serial, .. } = event {
            layer.ack_configure(serial);
            state.configured = true;
        }
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore ZwlrLayerShellV1);
delegate_noop!(State: ignore ZwpIdleInhibitManagerV1);
delegate_noop!(State: ignore ZwpIdleInhibitorV1);
