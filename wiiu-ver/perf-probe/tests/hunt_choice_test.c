/* Match the repr(C) Rust HuntChoice. The same offset table is asserted in
 * src/hunt_setup.rs (abi_offsets!), so a field added to one side only fails
 * a build or this test. Keep both tables in step. */
#include <stdint.h>
#include <stddef.h>
#include "../hunt_choice.h"
#define OFF(f, n) _Static_assert(offsetof(HuntChoice, f) == (n), #f " ABI offset")
_Static_assert(sizeof(HuntChoice) == 120, "HuntChoice ABI size");
_Static_assert(_Alignof(HuntChoice) == 8, "HuntChoice ABI alignment");
OFF(area, 0); OFF(time, 4); OFF(animals, 8);
OFF(weapons, 16);
OFF(radar, 20);
OFF(camo, 24);
OFF(scent, 28);
OFF(double_ammo, 32);
OFF(tranq, 36);
OFF(observer, 40);
OFF(run_pct, 44);
OFF(blood, 48);
OFF(death_anim, 52);
OFF(ambient, 56);
OFF(units_us, 60);
OFF(mode, 64);
OFF(survival, 68);
OFF(map_mobile, 72);
OFF(teleport, 76);
OFF(hints, 80);
OFF(all_huntable, 84);
OFF(secret_radar, 88);
OFF(dynamic_time, 92);
OFF(night_vision, 96);
OFF(flashlight, 100);
OFF(multi_ammo, 104);
OFF(half_tranq, 108);
OFF(free_observer, 112);
OFF(bounded_flee, 116);
int main(void) { return 0; }
