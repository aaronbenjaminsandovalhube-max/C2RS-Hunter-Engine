#pragma once
/* The DHC OS screens over a hunt (src/debrief.rs): what c2_hunt_screens
 * answers (the same values there), and the GamePad's button that opens the
 * field menu by touch. No GX2 or controller dependencies. */

/* No screen; a screen over a hunt that goes on, or over a finished one that
 * stands still; the hunt is to start again; back to the title. */
enum { SCREEN_NONE = 0, SCREEN_LIVE = 1, SCREEN_STILL = 2, SCREEN_RESTART = 3, SCREEN_MAIN_MENU = 4 };

/* The MENU button at the map's top left: HUD texels 0..128 x 64..128, shown
 * at 193..265 x 6..50 of the 854x480 screen. */
static int menu_button_hit(int x, int y) { return x >= 187 && x < 272 && y >= 0 && y < 58; }
/* Its quad (positions in NDC) and texture coordinates in the 512x128 HUD
 * texture, as main.c's other HUD quads. */
static const float menu_button_verts[24] = {
    -0.548f, 0.975f, 0, 1, -0.3794f, 0.975f, 0, 1, -0.3794f, 0.7917f, 0, 1,
    -0.548f, 0.975f, 0, 1, -0.3794f, 0.7917f, 0, 1, -0.548f, 0.7917f, 0, 1};
static const float menu_button_uvs[24] = {
    0, .5f, 1, 1, .25f, .5f, 1, 1, .25f, 1, 1, 1,
    0, .5f, 1, 1, .25f, 1, 1, 1, 0, 1, 1, 1};
