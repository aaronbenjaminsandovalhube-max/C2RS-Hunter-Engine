/* The GamePad's MENU button: drawn where it is touched, clear of the map's
 * zoom button, from its own part of the HUD texture. */
#include <assert.h>
#include "../hunt_screen.h"
int main(void) {
    for (int i = 0; i < 6; ++i) {
        float x = (menu_button_verts[i * 4] + 1.0f) * 427.0f;
        float y = (1.0f - menu_button_verts[i * 4 + 1]) * 240.0f;
        assert(x > 192.5f && x < 265.5f && y > 5.5f && y < 50.5f);
        /* The drawn corners are inside the touch target. */
        assert(menu_button_hit((int)x, (int)y));
        /* Texels 0..128 x 64..128 of 512x128. */
        assert(menu_button_uvs[i * 4] >= 0.0f && menu_button_uvs[i * 4] <= 0.25f);
        assert(menu_button_uvs[i * 4 + 1] >= 0.5f && menu_button_uvs[i * 4 + 1] <= 1.0f);
    }
    assert(menu_button_hit(229, 28));
    /* The weapons left of the map, the zoom button right of it, and the map
     * below keep their touches. */
    assert(!menu_button_hit(186, 28));
    assert(!menu_button_hit(610, 28));
    assert(!menu_button_hit(229, 58));
    return 0;
}
