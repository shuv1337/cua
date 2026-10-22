//! Native IME lifetime proof. Uses real public Wayland protocols and independent
//! output pixels, not a shipped injector or a model of the popup guard.
#![cfg(target_os = "linux")]

use std::io::Write;
use std::os::fd::{AsFd, AsRawFd};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3, zwp_text_input_v3,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_manager_v2, zwp_input_method_v2, zwp_input_popup_surface_v2,
};

#[derive(Default)]
struct Native {
    root: Option<wl_surface::WlSurface>,
    root_buffer: Option<wl_buffer::WlBuffer>,
    text: Option<zwp_text_input_v3::ZwpTextInputV3>,
    active: bool,
    configured: bool,
    unavailable: bool,
    serial: u32,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Native {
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
delegate_noop!(Native: ignore wl_compositor::WlCompositor);
delegate_noop!(Native: ignore wl_seat::WlSeat);
delegate_noop!(Native: ignore wl_shm::WlShm);
delegate_noop!(Native: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Native: ignore wl_buffer::WlBuffer);
delegate_noop!(Native: ignore wl_surface::WlSurface);
delegate_noop!(Native: ignore xdg_toplevel::XdgToplevel);
delegate_noop!(Native: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);
delegate_noop!(Native: ignore zwp_input_method_manager_v2::ZwpInputMethodManagerV2);
delegate_noop!(Native: ignore zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2);

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for Native {
    fn event(
        _: &mut Self,
        base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for Native {
    fn event(
        state: &mut Self,
        xdg: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg.ack_configure(serial);
            let root = state.root.as_ref().unwrap();
            root.attach(state.root_buffer.as_ref(), 0, 0);
            root.damage(0, 0, 512, 256);
            root.commit();
            state.configured = true;
        }
    }
}
impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for Native {
    fn event(
        _: &mut Self,
        text: &zwp_text_input_v3::ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_text_input_v3::Event::Enter { .. } = event {
            text.enable();
            text.set_content_type(
                zwp_text_input_v3::ContentHint::None,
                zwp_text_input_v3::ContentPurpose::Normal,
            );
            text.set_cursor_rectangle(80, 80, 10, 20);
            text.commit();
        }
    }
}
impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for Native {
    fn event(
        state: &mut Self,
        method: &zwp_input_method_v2::ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_v2::Event::Activate => state.active = true,
            zwp_input_method_v2::Event::Deactivate => state.active = false,
            zwp_input_method_v2::Event::Unavailable => state.unavailable = true,
            zwp_input_method_v2::Event::Done => {
                state.serial += 1;
                method.commit(state.serial);
            }
            _ => (),
        }
    }
}

fn pump(queue: &mut EventQueue<Native>, state: &mut Native, connection: &Connection) {
    queue
        .dispatch_pending(state)
        .expect("native Wayland dispatch");
    connection.flush().expect("native Wayland flush");
    if let Some(read) = queue.prepare_read() {
        let mut fd = libc::pollfd {
            fd: connection.backend().poll_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let result = unsafe { libc::poll(&mut fd, 1, 25) };
        assert!(result >= 0, "native Wayland poll");
        if result > 0 {
            read.read().expect("native compositor connection survived");
        }
    }
    queue
        .dispatch_pending(state)
        .expect("native Wayland events");
}

fn buffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<Native>,
    width: i32,
    height: i32,
    color: [u8; 4],
) -> wl_buffer::WlBuffer {
    let mut file = tempfile::tempfile().unwrap();
    let pixels = color.repeat((width * height) as usize);
    file.write_all(&pixels).unwrap();
    let pool = shm.create_pool(file.as_fd(), pixels.len() as i32, qh, ());
    let buffer = pool.create_buffer(
        0,
        width,
        height,
        width * 4,
        wl_shm::Format::Xrgb8888,
        qh,
        (),
    );
    pool.destroy();
    buffer
}

fn query(name: &str) -> Value {
    let output = Command::new("timeout")
        .args(["5s", "hyprctl", "-j", name])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "native compositor query failed: {output:?}"
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn has_popup(output: &str, path: &std::path::Path, rgb: [u8; 3]) -> bool {
    let status = Command::new("timeout")
        .args(["8s", "grim", "-o", output])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success(), "independent native output capture failed");
    image::open(path)
        .unwrap()
        .to_rgb8()
        .pixels()
        .filter(|p| p.0.iter().zip(rgb).all(|(a, b)| a.abs_diff(b) < 5))
        .count()
        > 1000
}

#[test]
#[ignore = "prepared disposable Hyprland desktop with no existing IME, package IME guard, grim"]
fn native_ime_popup_surface_destruction_preserves_compositor() {
    assert_eq!(
        std::env::var("CUA_TEST_IME_POPUP_PREPARED").as_deref(),
        Ok("1")
    );
    assert!(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some());
    assert!(std::env::var_os("DISPLAY").is_none(), "no X11 substitute");
    assert_eq!(
        query("cua:status")["ime_popup_guard"],
        true,
        "actual hook activation required"
    );
    let artifacts = std::path::PathBuf::from(
        std::env::var_os("CUA_E2E_RECORDINGS_ROOT").expect("retained artifact root"),
    );
    std::fs::create_dir_all(&artifacts).unwrap();
    let evidence = tempfile::Builder::new()
        .prefix("native-ime-")
        .tempdir_in(artifacts)
        .unwrap()
        .keep();
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<Native>(&connection).unwrap();
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=4, ()).unwrap();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let seat: wl_seat::WlSeat = globals.bind(&qh, 5..=5, ()).unwrap();
    let shell: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=1, ()).unwrap();
    let texts: zwp_text_input_manager_v3::ZwpTextInputManagerV3 =
        globals.bind(&qh, 1..=1, ()).unwrap();
    let methods: zwp_input_method_manager_v2::ZwpInputMethodManagerV2 =
        globals.bind(&qh, 1..=1, ()).unwrap();
    let method = methods.get_input_method(&seat, &qh, ());
    let root = compositor.create_surface(&qh, ());
    let xdg = shell.get_xdg_surface(&root, &qh, ());
    let top = xdg.get_toplevel(&qh, ());
    top.set_title("Cua native IME lifetime fixture".into());
    top.set_app_id("cua-native-ime-lifetime".into());
    let mut state = Native {
        root: Some(root.clone()),
        root_buffer: Some(buffer(&shm, &qh, 512, 256, [96, 96, 96, 255])),
        text: Some(texts.get_text_input(&seat, &qh, ())),
        ..Native::default()
    };
    root.commit();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !state.configured || !state.active {
        pump(&mut queue, &mut state, &connection);
        assert!(
            !state.unavailable,
            "an existing IME owns the seat; cannot qualify this fixture"
        );
        assert!(
            Instant::now() < deadline,
            "native text-input/IME did not activate"
        );
    }
    let clients = query("clients");
    let own: Vec<_> = clients
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["pid"] == std::process::id())
        .collect();
    assert_eq!(own.len(), 1);
    let monitors = query("monitors");
    let output = monitors
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == own[0]["monitor"])
        .unwrap()["name"]
        .as_str()
        .unwrap();
    std::fs::write(evidence.join("native-identity.json"), serde_json::to_vec_pretty(&serde_json::json!({"clients":clients,"monitors":monitors,"status":query("cua:status")})).unwrap()).unwrap();
    for (index, rgb) in [[255, 0, 255], [0, 255, 255]].into_iter().enumerate() {
        let surface = compositor.create_surface(&qh, ());
        let popup = method.get_input_popup_surface(&surface, &qh, ());
        let pixels = buffer(&shm, &qh, 80, 40, [rgb[2], rgb[1], rgb[0], 255]);
        surface.attach(Some(&pixels), 0, 0);
        surface.damage(0, 0, 80, 40);
        surface.commit();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            pump(&mut queue, &mut state, &connection);
            if has_popup(output, &evidence.join(format!("{index}-mapped.png")), rgb) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "real input-method popup pixels never mapped"
            );
        }
        // Preserve the popup protocol object while destroying its backing
        // wl_surface: this is the native ordering the retained hooks defend.
        surface.destroy();
        root.damage(0, 0, 512, 256);
        root.commit();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            pump(&mut queue, &mut state, &connection);
            if !has_popup(
                output,
                &evidence.join(format!("{index}-destroyed.png")),
                rgb,
            ) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "destroyed IME surface remained rendered"
            );
        }
        assert_eq!(query("cua:status")["ime_popup_guard"], true);
        popup.destroy();
        pixels.destroy();
    }
    state.text.as_ref().unwrap().disable();
    state.text.as_ref().unwrap().commit();
    method.destroy();
    top.destroy();
    xdg.destroy();
    root.destroy();
    connection.flush().unwrap();
    eprintln!(
        "[native-ime] mapped/destroyed/recreated popup evidence: {}",
        evidence.display()
    );
}
