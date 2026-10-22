#!/usr/bin/env python3
"""Disposable native fullscreen color/event oracle; never changes output configuration."""
import argparse
import json
import os
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

parser = argparse.ArgumentParser()
parser.add_argument("--output", required=True)
parser.add_argument("--journal", required=True)
args = parser.parse_args()
journal = open(args.journal, "x", buffering=1)
screen = Gdk.Screen.get_default()
matches = [i for i in range(screen.get_n_monitors())
           if screen.get_monitor_plug_name(i) == args.output]
if len(matches) != 1:
    raise RuntimeError("exact GDK output identity unavailable: " + args.output)

state = {"clicks": 0, "scrolls": 0}
written = 0
records = 0


def record(kind, **values):
    global written, records
    line = json.dumps({"kind": kind, "time": time.monotonic_ns(), **values}) + "\n"
    if records >= 20000 or written + len(line.encode()) > 3 * 1024 * 1024:
        journal.write('{"kind":"journal-resource-cap"}\n')
        journal.flush()
        os._exit(75)  # Only this disposable fixture exits; never truncate/recycle evidence.
    journal.write(line)
    written += len(line.encode())
    records += 1


window = Gtk.Window(title="Cua Dual Display " + args.output)
window.set_decorated(False)
canvas = Gtk.DrawingArea()
# This oracle measures discrete wheel ticks. GTK3 prefers smooth-only events
# when SMOOTH_SCROLL_MASK is also requested (ALL_EVENTS_MASK includes it), even
# for a native axis_discrete packet. Subscribe to the actual contract instead
# of asking GTK to suppress the discrete events that the oracle requires.
canvas.add_events(Gdk.EventMask.BUTTON_PRESS_MASK | Gdk.EventMask.BUTTON_RELEASE_MASK
                  | Gdk.EventMask.POINTER_MOTION_MASK | Gdk.EventMask.SCROLL_MASK)
window.add(canvas)


def draw(widget, cr):
    # Static and output-distinct, so independent grim captures can be compared
    # without temporal text, animation, counters or user content.
    colors = ((0.12, 0.32, 0.70), (0.85, 0.20, 0.10))
    cr.set_source_rgb(*colors[args.output == "DP-1"])
    cr.paint()
    cr.set_source_rgb(0.2, 0.8, 0.3)
    cr.rectangle(0, 0, widget.get_allocated_width() / 2,
                 widget.get_allocated_height() / 2)
    cr.fill()
    cr.set_source_rgb(1, 1, 1)
    cr.rectangle(widget.get_allocated_width() / 2 - 24,
                 widget.get_allocated_height() / 2 - 24, 48, 48)
    cr.fill()
    return False


def event(widget, e):
    if e.type in (Gdk.EventType.BUTTON_PRESS, Gdk.EventType.BUTTON_RELEASE,
                  Gdk.EventType.MOTION_NOTIFY, Gdk.EventType.SCROLL):
        button = None
        if e.type in (Gdk.EventType.BUTTON_PRESS, Gdk.EventType.BUTTON_RELEASE):
            _button_ok, button = e.get_button()
            if not _button_ok or type(button) is not int or button <= 0:
                record("fixture-event-error", code="invalid-button-payload",
                       event_type=e.type.value_nick)
                return False  # No counter/effect evidence for an invalid packet.
        if e.type == Gdk.EventType.BUTTON_RELEASE:
            state["clicks"] += 1
        scroll = {}
        if e.type == Gdk.EventType.SCROLL:
            direction = e.direction.value_nick
            _ok, dx, dy = e.get_scroll_deltas()
            if not _ok:  # Discrete directions have no smooth-delta payload.
                dx, dy = 0.0, 0.0
            is_stop = bool(e.is_scroll_stop_event())
            scroll = dict(direction=direction, delta_x=dx, delta_y=dy,
                          delta_available=bool(_ok), is_stop=is_stop)
            if direction != "smooth" and not is_stop:
                state["scrolls"] += 1  # Meaningful discrete ticks, not smooth/stop packets.
        record(e.type.value_nick, x=e.x, y=e.y, button=button, **scroll, **state)
    return False


canvas.connect("draw", draw)
canvas.connect("event", event)
window.connect("destroy", Gtk.main_quit)
window.fullscreen_on_monitor(screen, matches[0])
window.show_all()


def heartbeat():
    record("state", width=canvas.get_allocated_width(),
           height=canvas.get_allocated_height(), **state)
    return True


GLib.timeout_add(500, heartbeat)
Gtk.main()
journal.close()
