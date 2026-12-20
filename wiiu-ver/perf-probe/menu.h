/* The menus are drawn in Rust (src/menu.rs, src/ui.rs) at each display's
 * own resolution; C feeds them input and shows the result. */

#include "hunt_choice.h"
#include "hunt_screen.h"
/* HuntChoice.mode (hunt_setup.rs MODE_*). */
enum { MODE_HUNT = 0, MODE_SURVIVAL = 1, MODE_TROPHY = 2 };
/* c2_move_tick input bits beyond movement (lib.rs): + (exit prompt), A / B /
 * Y while a question shows, D-pad Right (pause), the trophy room's buttons. */
enum { IN_ESCAPE = 1 << 13, IN_YES = 1 << 14, IN_NO = 1 << 15,
       IN_TROPHY_PREV = 1 << 20, IN_TROPHY_NEXT = 1 << 21, IN_TROPHY_REMOVE = 1 << 22, IN_TROPHY_LOCK = 1 << 23,
       IN_RESTART = 1 << 24, IN_PAUSE = 1 << 25 };
/* A tapped call: its index + 1 from this bit (lib.rs CALL_SHIFT). */
enum { IN_CALL_SHIFT = 26, IN_NIGHT_VISION = 1024, IN_FLASHLIGHT = 2048 };
/* D-pad Left: multi ammo's ammo switch (advanced observer: fly); Y in advanced
 * observer mode: stop / start time (lib.rs AMMO_SWITCH, TIME_STOP). */
enum { IN_AMMO_SWITCH = 1 << 16, IN_TIME_STOP = 1 << 17 };
/* A tap on the GamePad's weapon strip: the gun's firing mode (lib.rs MODE_SWITCH). */
enum { IN_MODE_SWITCH = 1 << 19 };
/* The hunter's files (menu.rs PROFILE_*), for the logs. */
static const char *profile_files[2] = {"trophy00.sav", "trophy00.rec"};
/* Button edges for c2_menu_input (menu.rs `button`). */
enum { MENU_UP = 1, MENU_DOWN = 2, MENU_LEFT = 4, MENU_RIGHT = 8, MENU_A = 16, MENU_B = 32,
       MENU_PLUS = 64, MENU_L = 128, MENU_R = 256, MENU_X = 512, MENU_Y = 1024 };
/* c2_menu_action (menu.rs `Action`). */
enum { MENU_NONE = 0, MENU_HUNT = 1, MENU_EXIT = 2, MENU_RESTART = 3, MENU_MAIN = 4, MENU_FROM_PC = 5 };
extern void *c2_menu_new(const uint8_t *, uint32_t);
extern int32_t c2_install_open(void *);
extern void c2_menu_load_settings(void *, const uint8_t *, uint32_t);
extern uint32_t c2_menu_settings(void *, char *, uint32_t);
extern uint32_t c2_menu_logging(void *);
extern uint32_t c2_settings_logging(const uint8_t *, uint32_t);
extern void c2_menu_open(void *, uint32_t, uint32_t, uint32_t);
extern uint32_t c2_menu_input(void *, uint32_t);
extern uint32_t c2_menu_touch(void *, float, float);
extern uint32_t c2_menu_action(void *);
extern void c2_menu_choice(void *, HuntChoice *);
/* The last argument is the surface: 0 the TV, 1 the GamePad (the Field
 * Guide shows its lists on the GamePad and the file on the TV). */
extern void c2_menu_draw(void *, uint8_t *, uint32_t, uint32_t, uint32_t, uint32_t);
extern void c2_menu_drawn(void *);
extern uint32_t c2_menu_tick(void *);
/* Read and write the hunter's files (hunt_end_ffi.rs): a bit per file that
 * couldn't be, by PROFILE_*. */
extern uint32_t c2_profile_load(void *);
extern uint32_t c2_profile_save(void *);
/* Before the SD card is released: what couldn't be written is tried once more,
 * else kept in a recovery copy. */
extern void c2_profile_close(void *);
/* The DHC OS screens (hunt_screen.h): whether this hunt has them; a frame of
 * them, after the ticks (simulation, menu, MENU_* edges, a button down, a
 * finger down, its 854x480 place, the frame's ms); and the last try at an
 * unsaved hunt. */
extern uint32_t c2_hunt_screens_on(void *);
extern uint32_t c2_hunt_screens(void *, void *, uint32_t, uint32_t, uint32_t, float, float, uint32_t);
extern void c2_hunt_screens_close(void *, void *);
/* The hunt overlay: 1024x1024 texture, up to 13 quads of 6 vertices; flags
 * bit 0 shows the map (R). */
enum { OVERLAY_QUADS = 13, OVERLAY_MAP = 1 };
extern uint32_t c2_overlay_draw(void *, void *, uint8_t *, uint32_t, float *, float *, uint32_t);
/* The GamePad's mission HUD (src/mission_hud.rs): its 1024x1024 texture and
 * one quad (6 vertices of 4 floats; returns the count, plus 256 if the
 * texture changed); and a touch (854x480), 1 if it took it. */
extern uint32_t c2_mission_hud_draw(void *, void *, uint8_t *, uint32_t, float *, float *);
extern uint32_t c2_mission_hud_touch(void *, float, float);
/* A tap on the GamePad map: teleport there (world units), if it's on. */
extern uint32_t c2_teleport(void *, float, float);

/* Result values also route the outer hunt-session loop. */
enum { HUNT_EXIT = 0, HUNT_RESTART = 1, HUNT_MAIN_MENU = 2 };

/* The in-hunt GamePad panels (call picker) still draw into 512x256 textures. */
static void menu_box(GX2Texture *t, int x, int y, int w, int h, uint8_t r, uint8_t g, uint8_t b) {
    uint8_t *p = t->surface.image;
    for (int yy = y; yy < y+h; ++yy) for (int xx = x; xx < x+w; ++xx) {
        if (xx < 0 || xx >= 512 || yy < 0 || yy >= 256) continue;
        uint8_t *q = p + (yy*t->surface.pitch + xx)*4; q[0]=r; q[1]=g; q[2]=b; q[3]=255;
    }
}
static void menu_text(GX2Texture *t, int x, int y, const char *text, int scale, uint8_t r, uint8_t g, uint8_t b) {
    for (int i=0; text[i]; ++i) {
        const char *ch = strchr(glyph_chars, text[i]); if (!ch) continue;
        int index = (int)(ch-glyph_chars);
        for (int yy=0; yy<7; ++yy) for (int xx=0; xx<5; ++xx)
            if (glyph_rows[index][yy] & (1 << (4-xx))) menu_box(t,x+(i*6+xx)*scale,y+yy*scale,scale,scale,r,g,b);
    }
}
