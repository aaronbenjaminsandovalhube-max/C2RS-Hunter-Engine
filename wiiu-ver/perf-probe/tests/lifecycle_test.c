/* Host state-sequence check of the actual foreground polling implementation. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdarg.h>
typedef int FSCmdBlock;
typedef int FSFileHandle;
typedef int FSStatus;
typedef int FSClient;
typedef int BOOL;
typedef int64_t OSTime;
typedef enum { PROCUI_STATUS_IN_FOREGROUND, PROCUI_STATUS_IN_BACKGROUND,
    PROCUI_STATUS_RELEASE_FOREGROUND, PROCUI_STATUS_EXITING } ProcUIStatus;
#define TRUE 1
#define FS_ERROR_FLAG_NONE 0
#define FS_STATUS_OK 0
#define OSMillisecondsToTicks(n) ((OSTime)(n))
#define FS_ERROR_FLAG_ALL 0
static uint64_t title_id = 0x0005000212345600ull, now_ticks;
static unsigned launch_menu_calls, cleared, proc_shutdowns, unmounts, client_dels, procui_polls_after_launch, exit_writes;
static int launched, exiting_after = 3, fs_clients;
static uint64_t OSGetTitleID(void) { return title_id; }
static int client, audio_initialized = 1;
static unsigned polls, acknowledged, sleeps, stops, restores, flushes, closed, gpu_waits;
static ProcUIStatus sequence[] = {PROCUI_STATUS_IN_FOREGROUND,
    PROCUI_STATUS_RELEASE_FOREGROUND, PROCUI_STATUS_IN_BACKGROUND,
    PROCUI_STATUS_IN_FOREGROUND, PROCUI_STATUS_EXITING};
static ProcUIStatus ProcUIProcessMessages(int block) {
    assert(block == TRUE);
    if (launched) {
        now_ticks += 16; ++procui_polls_after_launch;
        if (procui_polls_after_launch == 1) return PROCUI_STATUS_RELEASE_FOREGROUND;
        if (exiting_after > 0 && procui_polls_after_launch > (unsigned)exiting_after) return PROCUI_STATUS_EXITING;
        return PROCUI_STATUS_IN_BACKGROUND;
    }
    assert(polls < sizeof(sequence)/sizeof(sequence[0]));
    return sequence[polls++];
}
static void SYSLaunchMenu(void) { ++launch_menu_calls; launched = 1; procui_polls_after_launch = 0; }
static void ProcUIClearCallbacks(void) { ++cleared; }
static void ProcUIShutdown(void) { ++proc_shutdowns; }
static BOOL WHBUnmountSdCard(void) { ++unmounts; return 1; }
static int FSAddClient(int *c, int flags) { (void)c; (void)flags; ++fs_clients; return 0; }
static int FSDelClient(int *c, int flags) { (void)flags; ++client_dels; if (c != &client) --fs_clients; return 0; }
/* The hunt's last frame is finished before the GPU is released. */
static void GX2DrawDone(void) { ++gpu_waits; }
static void ProcUIDrawDoneRelease(void) { assert(launched || (!audio_initialized && gpu_waits == acknowledged + 1)); ++acknowledged; }
static void OSSleepTicks(int ticks) { assert(ticks == 16); ++sleeps; }
static void performance_flush(void) { ++flushes; }
static void audio_shutdown(void) { assert(audio_initialized); audio_initialized = 0; ++stops; }
static void audio_resume(void *sim) { assert(sim && !audio_initialized); audio_initialized = 1; ++restores; }
static void OSReport(const char *format, ...) { (void)format; }
static int64_t OSGetTime(void) { return (int64_t)now_ticks; }
static int app_path(char *out, size_t n, const char *name) {
    return snprintf(out, n, "/sd/wiiu/apps/test/%s", name) < (int)n;
}
static void FSInitCmdBlock(FSCmdBlock *cmd) { *cmd = 0; }
static int FSOpenFile(int *c, int *cmd, const char *path, const char *mode, int *f, int flags) {
    (void)c; (void)cmd; (void)flags;
    assert((strstr(path, "lifecycle-") || strstr(path, "exit.log")) && (!strcmp(mode, "w") || !strcmp(mode, "a"))); *f = 1; return 0;
}
static int FSWriteFile(int *c, int *cmd, const void *data, int size, int n, int f, int zero, int flags) {
    (void)c; (void)cmd; (void)zero; (void)flags;
    assert(data && size == 1 && n > 0 && f == 1); if (c != &client) ++exit_writes; return n;
}
static int FSFlushFile(int *c, int *cmd, int f, int flags) { (void)c; (void)cmd; (void)flags; assert(f == 1); return 0; }
static int FSCloseFile(int *c, int *cmd, int f, int flags) { (void)c; (void)cmd; (void)flags; assert(f == 1); ++closed; return 0; }
#define SYSLaunchMenu_guard_off
#include "../lifecycle.h"
int main(void) {
    lifecycle_trace_open(); assert(!lifecycle_log_open); /* logging is off by default */
    logging_enabled = 1;
    lifecycle_trace_open(); assert(lifecycle_log_open);
    lifecycle_sim = &client;
    assert(app_running() && polls == 1);
    assert(app_running() && polls == 4); // Release/background never returns a drawable frame.
    assert(acknowledged == 1 && sleeps == 1 && stops == 1 && restores == 1 && flushes == 1 && gpu_waits == 1);
    assert(!lifecycle_suspended_audio && audio_initialized);
    assert(!app_running() && polls == 5);
    assert(lifecycle_exiting && lifecycle_log_open); // Resources still available for cleanup.
    assert(!app_running() && polls == 5); // No repeated ProcUI calls after exit.
    lifecycle_trace_close(); assert(!lifecycle_log_open && closed == 1);
    lifecycle_exiting = 0;
    lifecycle_home_denied(NULL);
    assert(!app_running() && polls == 5); // HBL HOME denied requests clean teardown too.
    /* Menu Quit takes the HOME path: no further ProcUI polls, no SYSLaunchMenu. */
    lifecycle_exiting = 0;
    lifecycle_request_exit();
    assert(lifecycle_exiting && !app_running() && polls == 5);
    /* Final exit, not from HBL, Quit from the menu: SYSLaunchMenu after the
     * callbacks are cleared, then poll (acknowledging the foreground release)
     * until EXITING, then ProcUIShutdown, with the SD kept until the end. */
    assert(!lifecycle_from_hbl());
    exit_log_open(); assert(exit_log_is_open && exit_client_added);
    session_sd_release(1, 1, 1);
    assert(unmounts == 0 && client_dels == 0 && exit_log_is_open && exit_sd_mounted && exit_sd_added); /* deferred */
    lifecycle_exiting = 0; lifecycle_self_exit = 0; lifecycle_exit_received = 0;
    lifecycle_request_exit();
    unsigned dels_before = client_dels;
    lifecycle_final_exit();
    assert(cleared == 1 && launch_menu_calls == 1 && proc_shutdowns == 1 && unmounts == 1);
    assert(lifecycle_exit_received && acknowledged == 2 && client_dels == dels_before + 2);
    assert(exit_writes >= 6 && !exit_log_is_open && !exit_client_added);
    /* ProcUI never says EXITING: the wait is bounded. */
    exiting_after = 0; launched = 0; launch_menu_calls = 0; cleared = 0; proc_shutdowns = 0; unmounts = 0;
    lifecycle_self_exit = 1; lifecycle_exit_received = 0; exit_sd_mounted = 1; exit_sd_added = 1;
    lifecycle_final_exit();
    assert(launch_menu_calls == 1 && !lifecycle_exit_received && proc_shutdowns == 1 && unmounts == 1);
    assert(now_ticks >= LIFECYCLE_EXIT_WAIT_MS);
    /* HBL, or ProcUI already said EXITING (HOME): no SYSLaunchMenu. */
    launch_menu_calls = 0; launched = 0; lifecycle_exit_received = 1;
    lifecycle_final_exit(); assert(launch_menu_calls == 0);
    lifecycle_exit_received = 0; title_id = LIFECYCLE_HBL_TITLE_ID; assert(lifecycle_from_hbl());
    lifecycle_final_exit(); assert(launch_menu_calls == 0);
    title_id = 0x0005000212345600ull;
    lifecycle_exit_received = 0; lifecycle_self_exit = 0;
    lifecycle_final_exit(); assert(launch_menu_calls == 0); /* HOME-denied or EXITING path */
    /* The menu's Quit must never call SYSLaunchMenu mid-session (it hung the
     * release-foreground callback against shut-down GX2). */
    FILE *main_c = fopen("wiiu-ver/perf-probe/main.c", "r");
    if (!main_c) main_c = fopen("main.c", "r");
    if (!main_c) main_c = fopen("../main.c", "r");
    assert(main_c);
    char text[1024];
    while (fgets(text, sizeof(text), main_c)) assert(!strstr(text, "SYSLaunchMenu("));
    /* lifecycle.h is the only caller, and only inside lifecycle_final_exit. */
    FILE *life_h = fopen("wiiu-ver/perf-probe/lifecycle.h", "r");
    if (!life_h) life_h = fopen("lifecycle.h", "r");
    if (!life_h) life_h = fopen("../lifecycle.h", "r");
    assert(life_h);
    int in_final = 0, calls = 0;
    while (fgets(text, sizeof(text), life_h)) {
        if (strstr(text, "static void lifecycle_final_exit(")) in_final = 1;
        if (strstr(text, "SYSLaunchMenu();")) { assert(in_final); ++calls; }
    }
    assert(calls == 1);
    fclose(life_h);
    fclose(main_c);
    return 0;
}
