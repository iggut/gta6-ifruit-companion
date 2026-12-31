// SPDX-License-Identifier: GPL-3.0-or-later
// Copies the retail and VISE app portrait surfaces and, while Snapmatic is open,
// the center square of the presentation surface. No runner symbols.
#include "phone_surface.hpp"
#include <windows.h>
#include <d3d12.h>
#include <wrl/client.h>
#include <atomic>
#include <iterator>
#include <algorithm>
#include <cmath>
#include <mutex>
#include <cstdint>
#include <cstring>
using Microsoft::WRL::ComPtr;
extern "C" void portrait_seen(bool app);
extern "C" bool android_presenting();
extern "C" uint64_t android_frame(uint64_t, uint64_t, void *, bool (*)(void *, const uint8_t *, size_t));
extern "C" uint64_t android_draw_revision(uint64_t, bool *);
extern "C" unsigned stream_mode();
extern "C" unsigned capture_route(bool camera);
extern "C" bool stage_hook(uintptr_t, uintptr_t, uintptr_t *);
extern "C" void report(const char *);
namespace {
using List = ID3D12GraphicsCommandList;
using List7 = ID3D12GraphicsCommandList7;
using Queue = ID3D12CommandQueue;
using Resource = ID3D12Resource;
using Barrier = D3D12_TEXTURE_BARRIER;
using Group = D3D12_BARRIER_GROUP;
using Legacy = D3D12_RESOURCE_BARRIER;
void(STDMETHODCALLTYPE *enhanced)(List7 *, UINT, const Group *);
void(STDMETHODCALLTYPE *legacy)(List *, UINT, const Legacy *);
void(STDMETHODCALLTYPE *execute)(Queue *, UINT, ID3D12CommandList *const *);
std::atomic<bool> active{};
std::atomic<UINT64> nextCopy{}, lastSubmit{};
std::atomic<unsigned> frameCount{};
std::atomic<unsigned> lastFps{};
struct Slot {
    ComPtr<Resource> buffer;
    ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12Device> device;
    ID3D12CommandList *pending{};
    UINT64 serial = 0, stamp = 0, capacity = 0;
    unsigned width = 0, height = 0, pitch = 0;
    DXGI_FORMAT format{};
    unsigned route = 0;
    bool camera = false, app = false, busy = false;
};
Slot slots[3];
std::mutex guard;
std::atomic<unsigned> pendingCount{};
std::atomic<bool> firstPhone{}, firstCamera{};
bool rgba(DXGI_FORMAT f) {
    return f == DXGI_FORMAT_R8G8B8A8_UNORM || f == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB ||
           f == DXGI_FORMAT_R8G8B8A8_TYPELESS;
}
bool bgra(DXGI_FORMAT f) {
    return f == DXGI_FORMAT_B8G8R8A8_UNORM || f == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB ||
           f == DXGI_FORMAT_B8G8R8A8_TYPELESS;
}
void transition(List *list, Resource *src, bool reverse, const Barrier *current,
                D3D12_RESOURCE_STATES state, bool write = false) {
    const auto copyState = write ? D3D12_RESOURCE_STATE_COPY_DEST : D3D12_RESOURCE_STATE_COPY_SOURCE;
    if (current) {
        Barrier b = *current;
        b.SyncBefore = D3D12_BARRIER_SYNC_RENDER_TARGET;
        b.SyncAfter = D3D12_BARRIER_SYNC_COPY;
        b.AccessBefore = D3D12_BARRIER_ACCESS_RENDER_TARGET;
        b.AccessAfter = write ? D3D12_BARRIER_ACCESS_COPY_DEST : D3D12_BARRIER_ACCESS_COPY_SOURCE;
        b.LayoutAfter = write ? D3D12_BARRIER_LAYOUT_COPY_DEST : D3D12_BARRIER_LAYOUT_COPY_SOURCE;
        b.Flags = D3D12_TEXTURE_BARRIER_FLAG_NONE;
        if (reverse) {
            std::swap(b.SyncBefore, b.SyncAfter);
            std::swap(b.AccessBefore, b.AccessAfter);
            std::swap(b.LayoutBefore, b.LayoutAfter);
        }
        Group g{};
        g.Type = D3D12_BARRIER_TYPE_TEXTURE;
        g.NumBarriers = 1;
        g.pTextureBarriers = &b;
        enhanced(static_cast<List7 *>(list), 1, &g);
    } else if (state != copyState) {
        Legacy b{};
        b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
        b.Transition = {src, 0, state, copyState};
        if (reverse)
            std::swap(b.Transition.StateBefore, b.Transition.StateAfter);
        legacy(list, 1, &b);
    }
}
#include "phone_gpu.inl"
void copy(List *list, Resource *src, bool camera, const Barrier *barrier, D3D12_RESOURCE_STATES state) {
    if (!src || list->GetType() != D3D12_COMMAND_LIST_TYPE_DIRECT)
        return;
    const auto d = src->GetDesc();
    if (d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D || d.SampleDesc.Count != 1 ||
        d.DepthOrArraySize != 1 || !(d.Flags & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET))
        return;
    if (android_presenting()) {
        if (!camera && d.Width == phone_surface::width && d.Height == phone_surface::height &&
            d.MipLevels == 1 && (!barrier || barrier->Flags == D3D12_TEXTURE_BARRIER_FLAG_NONE))
            direct::present(list, src, barrier, d.Format);
        return;
    }
    bool wide = d.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
    if (!rgba(d.Format) && !bgra(d.Format) &&
        !(camera && (wide || d.Format == DXGI_FORMAT_R10G10B10A2_UNORM)))
        return;
    // VISE pages are persistent and may only redraw for a few frames.
    const bool app = !camera && d.Width == 690 && d.Height == 1206;
    if (!camera) {
        if (!app && (d.Width != 512 || d.Height != 1024))
            return;
        portrait_seen(app);
    } else if (d.Width < d.Height || d.Height < 360 || d.Height > 4320)
        return;
    const unsigned mode = stream_mode();
    if (!mode || camera != bool(mode & 256))
        return;
    const unsigned route = capture_route(camera);
    if (!route)
        return;
    auto now = GetTickCount64();
    if (!app && now < nextCopy.load() && lastFps.load() == (mode & 255))
        return;
    std::unique_lock lock(guard, std::try_to_lock);
    if (!lock || (!app && now < nextCopy.load() && lastFps.load() == (mode & 255)))
        return;
    auto *slot = std::find_if(std::begin(slots), std::end(slots), [](auto &s) { return !s.busy; });
    if (slot == std::end(slots))
        return;
    auto &s = *slot;
    unsigned w = camera ? d.Height : UINT(d.Width), h = d.Height;
    unsigned pitch = (w * (wide ? 8 : 4) + 255) & ~255u;
    UINT64 size = UINT64(pitch) * h;
    ComPtr<ID3D12Device> device;
    if (FAILED(src->GetDevice(IID_PPV_ARGS(&device))))
        return;
    if (device.Get() != s.device.Get() || size > s.capacity) {
        s = {};
        D3D12_HEAP_PROPERTIES heap{};
        heap.Type = D3D12_HEAP_TYPE_READBACK;
        D3D12_RESOURCE_DESC desc{};
        desc.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
        desc.Width = size;
        desc.Height = desc.DepthOrArraySize = desc.MipLevels = desc.SampleDesc.Count = 1;
        desc.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        if (FAILED(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc,
                                                   D3D12_RESOURCE_STATE_COPY_DEST, nullptr,
                                                   IID_PPV_ARGS(&s.buffer))) ||
            FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(&s.fence))))
            return;
        s.device = device;
        s.capacity = size;
    }
    s.camera = camera;
    s.route = route;
    s.format = d.Format;
    s.pitch = pitch;
    s.width = w;
    s.height = h;
    s.app = app;
    s.stamp = now;
    D3D12_TEXTURE_COPY_LOCATION from{}, to{};
    from.pResource = src;
    from.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
    to.pResource = s.buffer.Get();
    to.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
    to.PlacedFootprint.Footprint = {d.Format, w, h, 1, pitch};
    UINT x = (UINT(d.Width) - w) / 2;
    D3D12_BOX box{x, 0, 0, x + w, h, 1};
    transition(list, src, false, barrier, state);
    list->CopyTextureRegion(&to, 0, 0, 0, &from, &box);
    transition(list, src, true, barrier, state);
    s.pending = list;
    s.busy = true;
    pendingCount++;
    if (app)
        return; // Never consume the ordinary phone or camera budget.
    // Pace on a moving deadline. Rounding every frame up to a whole game
    // tick cuts a 30 Hz request to 20 Hz on a 40 Hz display.
    const unsigned fps = mode & 255;
    const auto due = nextCopy.load();
    const auto interval = 1000 / fps;
    auto start = lastFps.exchange(fps) != fps || now > due + interval ? now : due;
    nextCopy = start + interval;
    if (!(camera ? firstCamera : firstPhone).exchange(true))
        report(camera ? "Viewfinder capture active" : "Portrait capture active");
}
void STDMETHODCALLTYPE onEnhanced(List7 *l, UINT n, const Group *groups) {
    if (active)
        for (UINT i = 0; i < n; i++) {
            auto &g = groups[i];
            if (g.Type != D3D12_BARRIER_TYPE_TEXTURE)
                continue;
            for (UINT j = 0; j < g.NumBarriers; j++) {
                auto &b = g.pTextureBarriers[j];
                if (b.LayoutBefore == D3D12_BARRIER_LAYOUT_RENDER_TARGET &&
                    b.LayoutAfter != b.LayoutBefore && b.SyncBefore != D3D12_BARRIER_SYNC_SPLIT &&
                    b.SyncAfter != D3D12_BARRIER_SYNC_SPLIT &&
                    (b.Subresources.IndexOrFirstMipLevel == 0 ||
                     b.Subresources.IndexOrFirstMipLevel == UINT_MAX))
                    copy(l, b.pResource, false, &b, D3D12_RESOURCE_STATE_RENDER_TARGET);
            }
        }
    enhanced(l, n, groups);
}
void STDMETHODCALLTYPE onLegacy(List *l, UINT n, const Legacy *barriers) {
    if (active)
        for (UINT i = 0; i < n; i++) {
            auto &b = barriers[i];
            if (b.Type != D3D12_RESOURCE_BARRIER_TYPE_TRANSITION ||
                b.Flags != D3D12_RESOURCE_BARRIER_FLAG_NONE)
                continue;
            auto &t = b.Transition;
            if (t.Subresource != 0 && t.Subresource != UINT_MAX)
                continue;
            if (t.StateBefore == D3D12_RESOURCE_STATE_RENDER_TARGET)
                copy(l, t.pResource, false, nullptr, t.StateBefore);
            if (t.StateAfter == D3D12_RESOURCE_STATE_PRESENT && (stream_mode() & 256))
                copy(l, t.pResource, true, nullptr, t.StateBefore);
        }
    legacy(l, n, barriers);
}
void STDMETHODCALLTYPE onExecute(Queue *q, UINT n, ID3D12CommandList *const *lists) {
    // Only direct lists can record our texture transfers. Compute and
    // copy queue submissions must not contend with the phone upload.
    if (!n || q->GetDesc().Type != D3D12_COMMAND_LIST_TYPE_DIRECT) {
        execute(q, n, lists);
        return;
    }
    if (active) {
        lastSubmit = GetTickCount64();
        frameCount++;
    }
    if (!pendingCount.load()) {
        execute(q, n, lists);
        return;
    }
    // A list can be immediately reset by a second thread after submission.
    // Keep new recordings out of this batch until its fence is queued.
    std::lock_guard lock(guard);
    direct::prepare(n, lists);
    execute(q, n, lists);
    direct::probe.signal(q, n, lists);
    for (auto &slot : direct::uploads) slot.signal(q, n, lists);
    for (auto &s : slots)
        if (s.pending && std::find(lists, lists + n, s.pending) != lists + n) {
            ++s.serial;
            if (FAILED(q->Signal(s.fence.Get(), s.serial)))
                report("Readback fence failed");
            s.pending = nullptr;
            pendingCount--;
        }
}
uint8_t linear(uint16_t v) {
    int exp = (v >> 10) & 31;
    if (v & 0x8000 || exp == 31)
        return 0;
    float f = std::ldexp(float((v & 1023) + (exp ? 1024 : 0)), std::max(1, exp) - 25);
    return uint8_t(std::clamp(255.f * std::pow(f, 1.f / 2.2f), 0.f, 255.f));
}
void convert(Slot &s, uint8_t *out, const uint8_t *pixels) {
    bool wide = s.format == DXGI_FORMAT_R16G16B16A16_FLOAT;
    if (s.camera)
        memset(out + 512 * 512 * 4, 0, 512 * 512 * 4);
    const unsigned rows = s.camera ? 512u : 1024u;
    for (unsigned y = 0; y < rows; y++) {
        auto row = pixels + size_t(y * s.height / rows) * s.pitch;
        if (!s.camera && !s.app && rgba(s.format)) {
            memcpy(out, row, 2048);
            out += 2048;
            continue;
        }
        for (unsigned x = 0; x < 512; x++, out += 4) {
            auto p = row + (x * s.width / 512) * (wide ? 8 : 4);
            if (wide) {
                for (int c = 0; c < 3; c++)
                    out[c] = linear(reinterpret_cast<const uint16_t *>(p)[c]);
            } else if (s.format == DXGI_FORMAT_R10G10B10A2_UNORM) {
                uint32_t v;
                memcpy(&v, p, 4);
                for (int c = 0; c < 3; c++)
                    out[c] = (v >> (10 * c + 2)) & 255;
            } else {
                bool swap = bgra(s.format);
                out[0] = p[swap ? 2 : 0];
                out[1] = p[1];
                out[2] = p[swap ? 0 : 2];
            }
            out[3] = 255;
        }
    }
}
} // namespace
extern "C" int read_frame(uint8_t *out, unsigned *route) {
    std::unique_lock lock(guard);
    Slot *best = nullptr;
    for (auto &s : slots) {
        if (!s.busy || s.pending)
            continue;
        auto done = s.fence->GetCompletedValue();
        if (done < s.serial)
            continue;
        s.busy = false;
        if (done == UINT64_MAX || !stream_mode() || s.camera != bool(stream_mode() & 256) ||
            s.route != capture_route(s.camera) ||
            GetTickCount64() - s.stamp > 500)
            continue;
        // A stock draw can complete after the custom page in the same batch.
        if (!best || (s.app != best->app ? s.app : s.stamp > best->stamp))
            best = &s;
    }
    if (!best)
        return 0;
    best->busy = true;
    lock.unlock();
    void *data = nullptr;
    bool ok = SUCCEEDED(best->buffer->Map(0, nullptr, &data));
    if (ok) {
        convert(*best, out, static_cast<const uint8_t *>(data));
        D3D12_RANGE empty{};
        best->buffer->Unmap(0, &empty);
    }
    lock.lock();
    *route = best->route;
    best->busy = false;
    return ok ? (best->camera ? 3 : best->app ? 2 : 1) : 0;
}
bool graphics() {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandAllocator> alloc;
    ComPtr<List7> list;
    ComPtr<Queue> q;
    D3D12_COMMAND_QUEUE_DESC desc{};
    if (FAILED(D3D12CreateDevice(nullptr, D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(&device))) ||
        FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(&alloc))) ||
        FAILED(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, alloc.Get(), nullptr,
                                         IID_PPV_ARGS(&list))) ||
        FAILED(device->CreateCommandQueue(&desc, IID_PPV_ARGS(&q))))
        return false;
    list->Close();
    auto stage = [](void *object, int slot, auto entry, auto &original) {
        return stage_hook((*reinterpret_cast<uintptr_t **>(object))[slot],
                          reinterpret_cast<uintptr_t>(entry), reinterpret_cast<uintptr_t *>(&original));
    };
    return stage(list.Get(), 80, onEnhanced, enhanced) && stage(list.Get(), 26, onLegacy, legacy) &&
           stage(q.Get(), 10, onExecute, execute);
}
void capture_enabled(bool value) { active = value; }

extern "C" bool rendering() {
    return frameCount.load() > 2 && GetTickCount64() - lastSubmit.load() < 350;
}

extern "C" void android_stage(uint64_t owner) {
    direct::stageLatest(owner);
}

extern "C" bool android_draw_due(uint64_t id, uint64_t now, phone_surface::DrawBudget *budget) {
    // Fetch the revision without copying any bytes. Release the bridge
    // lock before querying the GPU and fail open on renderer contention.
    bool idle = false;
    auto latest = android_draw_revision(id, &idle);
    unsigned pending = 0, inFlight = 0;
    {
        std::unique_lock lock(guard, std::try_to_lock);
        if (!lock || direct::owner != id || direct::ready != id) return true;
        for (auto &slot : direct::uploads) {
            if (slot.generation != id) continue;
            if (slot.pending) ++pending;
            else if (slot.fence && slot.fence->GetCompletedValue() < slot.serial) ++inFlight;
        }
    }
    return budget->due(now, latest, pending, inFlight, idle);
}

extern "C" bool android_direct(uint64_t owner) {
    direct::owner = owner;
    if (!owner || direct::ready.load() != owner) return false;
    if (GetTickCount64() - direct::lastDraw.load() <= 250) return true;
    if (direct::ready.exchange(0)) report("Android direct pass timeout, restoring VISE");
    return false;
}
