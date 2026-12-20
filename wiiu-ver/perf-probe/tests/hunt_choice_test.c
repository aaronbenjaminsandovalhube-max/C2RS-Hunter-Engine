/* Match the repr(C) Rust HuntChoice. The same offset table is asserted in
 * src/hunt_setup.rs (abi_offsets!), so a field added to one side only fails
 * a build or this test. Keep both tables in step. */
#include <stdint.h>
#include <stddef.h>
#include "../hunt_choice.h"
#define OFF(f, n) _Static_assert(offsetof(HuntChoice, f) == (n), #f " ABI offset")
_Static_assert(sizeof(HuntChoice) == 240, "HuntChoice ABI size");
_Static_assert(_Alignof(HuntChoice) == 8, "HuntChoice ABI alignment");
OFF(area, 0); OFF(time, 4); OFF(animals, 8);
OFF(weapons, 72);
OFF(radar, 136);
OFF(camo, 140);
OFF(scent, 144);
OFF(double_ammo, 148);
OFF(tranq, 152);
OFF(observer, 156);
OFF(run_pct, 160);
OFF(blood, 164);
OFF(death_anim, 168);
OFF(ambient, 172);
OFF(units_us, 176);
OFF(mode, 180);
OFF(survival, 184);
OFF(map_mobile, 188);
OFF(teleport, 192);
OFF(hints, 196);
OFF(all_huntable, 200);
OFF(secret_radar, 204);
OFF(dynamic_time, 208);
OFF(night_vision, 212);
OFF(flashlight, 216);
OFF(multi_ammo, 220);
OFF(half_tranq, 224);
OFF(free_observer, 228);
OFF(bounded_flee, 232);
int main(void) { return 0; }
