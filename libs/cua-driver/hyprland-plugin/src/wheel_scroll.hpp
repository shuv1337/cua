#pragma once

#include <cmath>
#include <cstdint>

namespace cua::hyprland {
// SCROLL's wheel unit is ten logical units per detent (the Driver chunks at
// 100 detents per packet). Keep fractional legacy values smooth-only rather
// than inventing a tick. wl_pointer v8 replaces axis_discrete with value120;
// sending both would double-count the same native wheel effect.
template <typename Pointer, typename Axis>
void send_wheel_detents(Pointer& pointer, Axis axis, double value) {
    if (!std::isfinite(value) || std::abs(value) > 1000.0) return;
    const auto detents = value / 10.0;
    const auto ticks = static_cast<std::int32_t>(std::round(detents));
    if (!ticks || std::abs(detents - ticks) > 0.000001) return;
    if (pointer.version() >= 8) pointer.sendAxisValue120(axis, ticks * 120);
    else if (pointer.version() >= 5) pointer.sendAxisDiscrete(axis, ticks);
}
}
