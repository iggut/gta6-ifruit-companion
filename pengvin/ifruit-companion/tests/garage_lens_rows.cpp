// Exercise the patched plugin's card and arrow selection without a game host.
#include "port/plugin.cpp"
#include <cassert>

template<class T> constexpr bool has_empty_slots = requires(T g) { g.rows(); };

static void draw(State& s) {
    observer = instance = &s;
    auto focus = [](uint32_t row) {
        const uint32_t msg[] = {0x984750E7, row, row};
        const uint64_t args[] = {0xC44A10D7, reinterpret_cast<uintptr_t>(msg)};
        const uint64_t ok = 1;
        lens_peek_before(0, 0, args, 2, nullptr);
        lens_peek_after(0, 0, args, 2, &ok);
    };
    s.panel.pixels = make_shared<Pixels>(CW * CH);
    s.panel.active = true;
    s.panel.revision = 7;
    s.pulse = gl_monotonic_ms();
    pengvin_overlay_t overlay{};
    overlay.width = 1920;
    overlay.height = 1080;
    overlay.canvas_create = [](uintptr_t, uint32_t, uint32_t) { return 1u; };
    overlay.canvas_update = [](uintptr_t, uint32_t, const uint8_t*, size_t bytes, uint32_t stride) {
        return int(bytes == CW * CH * 4 && stride == CW * 4);
    };
    overlay.canvas_draw = [](uintptr_t change, uint32_t, float, float, float, float,
                             float, float, float, float) {
        if (change) {
            instance->row = 1;
            choose(*instance);
        }
        return 1;
    };
    static int cards = 0;
    auto present = [](uint32_t revision, uint8_t directions, const uint8_t* rgba, size_t bytes) {
        assert(revision == 7 && directions == 2 && rgba && bytes == CW * CH * 4);
        ++cards;
    };
    assert(garage_lens_draw_overlay(&overlay, present));
    assert(cards == 1);
    // A focus change during the desktop draw must not renew the old card.
    overlay.ctx = 1;
    assert(!garage_lens_draw_overlay(&overlay, present));
    assert(cards == 1);
    s.row = 0;
    choose(s);
    s.panel.active = true;
    focus(0);
    assert(s.panel.active);
    focus(1);
    assert(s.pendingRow == 1 && !s.panel.active && !s.wanted);
    assert(!garage_lens_draw_overlay(&overlay, present));
    assert(cards == 1);
    observer = instance = nullptr;
}

int main() {
    State s;
    auto& list = s.reader.list;
    auto add = [&](uint64_t hash) {
        if (hash) {
            list.observe(GarageList::make, hash);
            list.observe(GarageList::label, hash);
        }
        list.observe(GarageList::added, 0, list.bound + 1);
    };
    auto check = [&](int row, const Car* expected, unsigned directions) {
        s.row = row;
        choose(s);
        assert(s.panel.row == row);
        assert(s.wanted == expected);
        assert(s.panel.directions == directions);
    };
    const auto a = models[0].hash, b = models[1].hash;
    const auto *first = byHash(a), *second = byHash(b);
    assert(first && second && first != second);
    add(a);
    add(b);
    check(0, first, 0); // Script polling alone cannot enable a remote move.
    s.watching = true;
    check(0, first, 2);
    check(1, second, 1);
    check(2, nullptr, 0);
    s.sub = true;
    check(0, first, 0);
    s.sub = false;
    check(0, first, 2);
    draw(s);
    if constexpr (has_empty_slots<GarageList>) {
        list = {};
        add(a);
        add(0);
        add(b);
        add(b);
        check(0, first, 0);
        check(1, nullptr, 0);
        check(2, second, 2);
        s.panel.active = true;
        check(3, second, 1);
        assert(!s.panel.active); // Same model, new row needs its own ticket.
        check(4, nullptr, 0);
    }
}
