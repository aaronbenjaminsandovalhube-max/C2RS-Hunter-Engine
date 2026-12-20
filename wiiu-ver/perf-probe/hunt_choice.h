#ifndef C2_HUNT_CHOICE_H
#define C2_HUNT_CHOICE_H
#include <stdint.h>

/* Mirrors hunt_setup::HuntChoice. Flags are 0 or 1. */
typedef struct {
    uint32_t area, time;
    uint64_t animals[8], weapons[8];
    uint32_t radar, camo, scent, double_ammo, tranq, observer,
             run_pct, blood, death_anim, ambient, units_us, mode, survival, map_mobile, teleport, hints, all_huntable, secret_radar, dynamic_time, night_vision, flashlight,
             multi_ammo, half_tranq, free_observer, bounded_flee;
} HuntChoice;

#endif
