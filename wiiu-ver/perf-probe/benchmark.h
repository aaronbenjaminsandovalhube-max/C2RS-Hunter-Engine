/* The benchmark install (src/benchmark.rs): its pages, and the timing of a
 * scene's frames. The scenes are drawn by the hunt's own frame loop, one
 * session (load, draw, free) per scene. Included after menu_screen.h and the
 * lifecycle log. */
#pragma once

extern void *c2_bench_new(void);
extern uint32_t c2_bench_begin(void *, char *, uint32_t);
extern void c2_bench_choice(HuntChoice *);
extern uint32_t c2_bench_load(void *, void *, void **);
extern void c2_bench_step(void *, void *, uint32_t);
extern uint32_t c2_bench_frame(void *, void *, uint32_t, const float *);
extern void c2_bench_stop(void *, uint32_t);
extern void c2_bench_page(void *, void *, uint32_t, uint8_t *, uint32_t, uint32_t, uint32_t);

/* c2_bench_page's pages and c2_bench_frame's answers. */
enum { BENCH_OFFER = 0, BENCH_LOADING = 1, BENCH_RESULTS = 2 };
enum { BENCH_CONTINUE = 0, BENCH_PAUSE = 1, BENCH_SCENE_DONE = 2 };

static struct {
    /* NULL unless this is a benchmark install that is to be run. */
    void *handle;
    int running;
    /* The offer page left GX2 running for the first scene. */
    int gx2;
    /* The scene's frame, and whether this one follows an SD write: it
     * neither advances the scene nor is timed, so the write's cost (and the
     * GPU catching up during it) stays out of the figures. */
    uint32_t frame;
    int pause;
    /* When the last frame ended, this frame's wait for the display
     * (WHBGfxBeginRender) and its HUD and overlay drawing. */
    OSTime last;
    uint64_t begin_wait, hud;
} bench;
/* The progress file's name, for a panic. */
static char bench_progress[64];

/* The buttons newly pressed on any controller, as MENU_* bits. */
static uint32_t bench_buttons(void) {
    uint32_t buttons = 0;
    VPADStatus v = {0}; VPADReadError error = VPAD_READ_NO_SAMPLES;
    if (VPADRead(VPAD_CHAN_0, &v, 1, &error) > 0) buttons |= vpad_menu_buttons(v.trigger);
    for (int channel = 0; channel < 4; ++channel) {
        KPADStatus p = {0}; KPADError err = KPAD_ERROR_NO_SAMPLES;
        if (KPADReadEx((KPADChan)channel, &p, 1, &err) && p.extensionType == WPAD_EXT_PRO_CONTROLLER)
            buttons |= pro_menu_buttons(p.pro.trigger);
    }
    return buttons;
}

/* Shows a page until one of `wanted` is pressed (none wanted: for a few
 * frames). `first`: GX2 is not running yet. Returns the press, 0 if the app
 * is leaving. */
static uint32_t bench_page(void *ui, uint32_t page, uint32_t wanted, int first) {
    MenuScreen screen;
    menu_screen_open(&screen, first);
    KPADInit(); WPADEnableURCC(TRUE);
    for (int i = 0; i < 2; ++i) {
        c2_bench_page(bench.handle, ui, page, screen.tex[i].surface.image, screen.tex[i].surface.pitch,
                      screen.tex[i].surface.width, screen.tex[i].surface.height);
        GX2Invalidate(GX2_INVALIDATE_MODE_CPU_TEXTURE, screen.tex[i].surface.image, screen.tex[i].surface.imageSize);
    }
    uint32_t pressed = 0;
    for (uint32_t frame = 0; !pressed && app_running(); ++frame) {
        menu_screen_present(&screen);
        if (!wanted && frame >= 3) break;
        pressed = bench_buttons() & wanted;
#if C2_AUTOHUNT
        /* Testing without input (Cemu): run it, then quit from the results. */
        if (page == BENCH_OFFER && frame == 60) pressed = MENU_A;
        if (page == BENCH_RESULTS && frame == 60) pressed = MENU_PLUS;
#endif
    }
    if (!lifecycle_exiting) GX2DrawDone();
    menu_screen_close(&screen);
    KPADShutdown();
    return pressed;
}

/* At a session's start: in a benchmark install, offers the run (once).
 * Returns 1 while running, 0 to play normally, -1 to quit. */
static int bench_session(void *ui) {
    static int asked;
    if (bench.running) return 1;
    if (asked) return 0;
    asked = 1;
    bench.handle = c2_bench_new();
    if (!bench.handle) return 0;
    if (startup_console) { WHBLogConsoleFree(); startup_console = 0; }
    uint32_t pressed = bench_page(ui, BENCH_OFFER, MENU_A | MENU_B | MENU_PLUS, 1);
    if (pressed & MENU_A) {
        if (c2_bench_begin(bench.handle, bench_progress, sizeof(bench_progress))) {
            bench.running = bench.gx2 = 1;
            return 1;
        }
        startup_checkpoint("Benchmark: the results files could not be made");
    }
    WHBGfxShutdown();
    if (pressed & MENU_B) { bench.handle = NULL; return 0; }
    return -1;
}

/* Loads the next scene behind its loading page (which starts GX2, as the
 * menu does before a hunt); after the last, shows the results until + and
 * leaves `*sim` NULL. */
static void bench_next(void *ui, HuntChoice *choice, void **sim) {
    if (startup_console) { WHBLogConsoleFree(); startup_console = 0; }
    bench_page(ui, BENCH_LOADING, 0, !bench.gx2);
    bench.gx2 = 0;
    if (lifecycle_exiting) return;
    c2_bench_choice(choice);
    bench.frame = 0; bench.pause = 0; bench.last = 0;
    if (c2_bench_load(bench.handle, ui, sim)) {
        *sim = NULL;
        bench_page(ui, BENCH_RESULTS, MENU_PLUS, 0);
        bench.running = 0;
        if (!lifecycle_exiting) lifecycle_request_exit();
    }
}

/* After a frame is submitted: times it (the parts of `bench_plan::PARTS`:
 * frame, sim, world, 2d, wait). Returns 1 when the scene is over. */
static int bench_frame_end(void *sim, const Perf *p, const Perf *b, uint64_t frame_wait) {
    OSTime now = OSGetTime();
    if (bench.pause) {
        bench.pause = 0;
        bench.last = OSGetTime();
        return 0;
    }
    uint64_t geometry = (p->terrain - b->terrain) + (p->scenery - b->scenery) + (p->water - b->water) +
        (p->sky - b->sky) + (p->actors - b->actors);
    uint64_t draw = p->draw - b->draw;
    const float ms[5] = {
        (float)performance_ms(bench.last ? (uint64_t)(now - bench.last) : 0),
        (float)performance_ms(p->simulation - b->simulation),
        (float)performance_ms(geometry + (draw > bench.begin_wait ? draw - bench.begin_wait : 0)),
        (float)performance_ms((p->map - b->map) + bench.hud),
        (float)performance_ms(frame_wait + bench.begin_wait),
    };
    uint32_t answer = c2_bench_frame(bench.handle, sim, bench.frame, ms);
    ++bench.frame;
    bench.pause = answer == BENCH_PAUSE;
    bench.last = OSGetTime();
    return answer == BENCH_SCENE_DONE;
}

/* + during a scene stops the run. */
static int bench_stop_asked(void) { return (bench_buttons() & MENU_PLUS) != 0; }

/* The session ended before its scene did: + or HOME. */
static void bench_stop(void) {
    if (!bench.running) return;
    c2_bench_stop(bench.handle, bench.frame);
    bench.running = 0;
}
