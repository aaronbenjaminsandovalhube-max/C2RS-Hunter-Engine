#pragma once
/* Structs passed between main.c and the Rust library (src/lib.rs, repr(C),
 * where the same offsets are asserted). A field added or moved on one side
 * only fails a build or tests/ffi_layout_test.c; keep both tables in step. */
#include <stddef.h>
#include <stdint.h>

typedef struct { int32_t x, y, z, yaw_milli, speed_milli; uint32_t sprint, crouch; } Snapshot;
typedef struct { int32_t ammo; uint32_t weapon_ready; int32_t call; int32_t weapon; uint32_t kills; uint32_t prompt;
                 int32_t lethal, tranq; uint32_t darts; uint32_t mode; } HudState;
typedef struct { float x, z; uint32_t rgba; } RadarBlip;

#define FFI_OFF(s, f, n) _Static_assert(offsetof(s, f) == (n), #s "." #f " ABI offset")
_Static_assert(sizeof(Snapshot) == 28, "Snapshot ABI size");
FFI_OFF(Snapshot, x, 0); FFI_OFF(Snapshot, y, 4); FFI_OFF(Snapshot, z, 8);
FFI_OFF(Snapshot, yaw_milli, 12); FFI_OFF(Snapshot, speed_milli, 16);
FFI_OFF(Snapshot, sprint, 20); FFI_OFF(Snapshot, crouch, 24);
_Static_assert(sizeof(HudState) == 40, "HudState ABI size");
FFI_OFF(HudState, ammo, 0); FFI_OFF(HudState, weapon_ready, 4); FFI_OFF(HudState, call, 8);
FFI_OFF(HudState, weapon, 12); FFI_OFF(HudState, kills, 16); FFI_OFF(HudState, prompt, 20);
FFI_OFF(HudState, lethal, 24); FFI_OFF(HudState, tranq, 28); FFI_OFF(HudState, darts, 32);
FFI_OFF(HudState, mode, 36);
_Static_assert(sizeof(RadarBlip) == 12, "RadarBlip ABI size");
FFI_OFF(RadarBlip, x, 0); FFI_OFF(RadarBlip, z, 4); FFI_OFF(RadarBlip, rgba, 8);
