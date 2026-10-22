#include "wheel_scroll.hpp"
#include <cassert>
#include <initializer_list>
#include <limits>

struct Pointer {
    unsigned protocol;
    int discrete = 0, value120 = 0, axis = -1, packets = 0;
    unsigned version() const { return protocol; }
    void sendAxisDiscrete(int a, int d) { axis = a; discrete += d; ++packets; }
    void sendAxisValue120(int a, int v) { axis = a; value120 += v; ++packets; }
};

int main() {
    for (unsigned version : {4u, 5u, 7u, 8u, 9u}) {
        for (int ticks : {-100, -3, -1, 1, 3, 100}) {
            Pointer p{version};
            cua::hyprland::send_wheel_detents(p, 1, ticks * 10.0);
            assert(p.packets == (version < 5 ? 0 : 1));
            assert(p.discrete == (version >= 5 && version < 8 ? ticks : 0));
            assert(p.value120 == (version >= 8 ? ticks * 120 : 0));
            assert(p.axis == (version < 5 ? -1 : 1));
        }
        for (double value : {0.0, 0.5, 11.0, 1001.0, std::numeric_limits<double>::infinity(),
                             std::numeric_limits<double>::quiet_NaN()}) {
            Pointer p{version};
            cua::hyprland::send_wheel_detents(p, 0, value);
            assert(p.packets == 0); // no invented ticks, duplicates or overflow
        }
    }
}
