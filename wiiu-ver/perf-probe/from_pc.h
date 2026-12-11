/* "Get from PC": what src/from_pc.rs needs from the system (the SD card,
 * sockets, the screens and controllers). The screens, the protocol and the
 * install are in Rust (c2_core::from_pc). */
#pragma once
#include <errno.h>
#include <netinet/in.h>
#include <nn/ac.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

extern void c2_install_recover(const char *, size_t, uint32_t);
extern uint32_t c2_get_game(const uint8_t *, uint32_t, const char *, size_t, uint32_t, int32_t, char *, uint32_t);

/* The card. Paths are as c2_sd_* take them ("card:" is the card's root). */

static uint8_t card_bounce[64 * 1024] __attribute__((aligned(64)));
/* The file last read is kept open: it is read a piece at a time. */
static FSCmdBlock card_read_cmd, card_write_cmd, card_dir_cmd;
static FSFileHandle card_reader, card_writer;
static FSDirectoryHandle card_dir;
static char card_read_path[256];
static uint32_t card_read_at;
static int card_reading, card_writing, card_listing;

void c2_card_drop(void) {
    if (card_reading) FSCloseFile(&client, &card_read_cmd, card_reader, FS_ERROR_FLAG_ALL);
    card_reading = 0;
}
/* A file's size; -1: nothing there; -2: a folder; -3: the card failed. */
int64_t c2_card_kind(const char *path, size_t len) {
    char full[256]; FSCmdBlock cmd; FSStat stat;
    if (!sd_relative(full, sizeof(full), path, len)) return -3;
    FSInitCmdBlock(&cmd);
    FSStatus s = FSGetStat(&client, &cmd, full, &stat, FS_ERROR_FLAG_ALL);
    if (s == FS_STATUS_NOT_FOUND || s == FS_STATUS_NOT_DIR) return -1;
    if (s != FS_STATUS_OK) return -3;
    return stat.flags & FS_STAT_DIRECTORY ? -2 : (int64_t)stat.size;
}
/* Up to `size` bytes from `offset`: how many, or the system's error. */
int32_t c2_card_read(const char *path, size_t len, uint32_t offset, uint8_t *out, uint32_t size) {
    char full[256];
    if (!sd_relative(full, sizeof(full), path, len)) return -1002;
    if (!card_reading || strcmp(full, card_read_path)) {
        c2_card_drop();
        FSInitCmdBlock(&card_read_cmd);
        FSStatus s = FSOpenFile(&client, &card_read_cmd, full, "r", &card_reader, FS_ERROR_FLAG_ALL);
        if (s != FS_STATUS_OK) return s;
        card_reading = 1;
        card_read_at = 0;
        strcpy(card_read_path, full);
    }
    if (card_read_at != offset) {
        FSStatus s = FSSetPosFile(&client, &card_read_cmd, card_reader, offset, FS_ERROR_FLAG_ALL);
        if (s != FS_STATUS_OK) { c2_card_drop(); return s; }
        card_read_at = offset;
    }
    if (size > sizeof(card_bounce)) size = sizeof(card_bounce);
    FSStatus got = FSReadFile(&client, &card_read_cmd, card_bounce, 1, size, card_reader, 0, FS_ERROR_FLAG_ALL);
    if (got < 0) { c2_card_drop(); return got; }
    memcpy(out, card_bounce, (size_t)got);
    card_read_at += (uint32_t)got;
    return got;
}
int32_t c2_card_close(void) {
    if (!card_writing) return 0;
    FSStatus flushed = FSFlushFile(&client, &card_write_cmd, card_writer, FS_ERROR_FLAG_ALL);
    FSStatus closed = FSCloseFile(&client, &card_write_cmd, card_writer, FS_ERROR_FLAG_ALL);
    card_writing = 0;
    return flushed != FS_STATUS_OK ? flushed : closed;
}
int32_t c2_card_create(const char *path, size_t len, uint32_t append) {
    char full[256];
    if (!sd_relative(full, sizeof(full), path, len)) return -1002;
    c2_card_drop();
    c2_card_close();
    FSInitCmdBlock(&card_write_cmd);
    FSStatus s = FSOpenFile(&client, &card_write_cmd, full, append ? "a" : "w", &card_writer, FS_ERROR_FLAG_ALL);
    card_writing = s == FS_STATUS_OK;
    return s;
}
int32_t c2_card_write(const uint8_t *data, uint32_t size) {
    if (!card_writing) return -1002;
    while (size) {
        uint32_t n = size > sizeof(card_bounce) ? sizeof(card_bounce) : size;
        memcpy(card_bounce, data, n);
        FSStatus wrote = FSWriteFile(&client, &card_write_cmd, card_bounce, 1, n, card_writer, 0, FS_ERROR_FLAG_ALL);
        if (wrote != (FSStatus)n) return wrote < 0 ? wrote : -1001;
        data += n;
        size -= n;
    }
    return 0;
}
/* 0: open; 1: no such folder; else the system's error. */
int32_t c2_card_list_open(const char *path, size_t len) {
    char full[256];
    if (!sd_relative(full, sizeof(full), path, len)) return -1002;
    if (card_listing) FSCloseDir(&client, &card_dir_cmd, card_dir, FS_ERROR_FLAG_ALL);
    FSInitCmdBlock(&card_dir_cmd);
    FSStatus s = FSOpenDir(&client, &card_dir_cmd, full, &card_dir, FS_ERROR_FLAG_ALL);
    card_listing = s == FS_STATUS_OK;
    return s == FS_STATUS_OK ? 0 : s == FS_STATUS_NOT_FOUND || s == FS_STATUS_NOT_DIR ? 1 : (int32_t)s;
}
/* The next entry's name: 0 a file, 1 a folder; -1 no more (the folder is
 * closed); else the system's error. */
int32_t c2_card_list_next(char *name, uint32_t capacity) {
    static FSDirectoryEntry entry __attribute__((aligned(64)));
    if (!card_listing) return -1;
    FSStatus s = FSReadDir(&client, &card_dir_cmd, card_dir, &entry, FS_ERROR_FLAG_ALL);
    if (s != FS_STATUS_OK) {
        FSCloseDir(&client, &card_dir_cmd, card_dir, FS_ERROR_FLAG_ALL);
        card_listing = 0;
        return s == FS_STATUS_END ? -1 : (int32_t)s;
    }
    snprintf(name, capacity, "%s", entry.name);
    return entry.info.flags & FS_STAT_DIRECTORY ? 1 : 0;
}
/* Free bytes on the card, -1 if the system won't say. */
int64_t c2_card_free(void) {
    FSCmdBlock cmd; uint64_t bytes = 0;
    FSInitCmdBlock(&cmd);
    if (FSGetFreeSpaceSize(&client, &cmd, WHBGetSdCardMountPath(), &bytes, FS_ERROR_FLAG_ALL) != FS_STATUS_OK) return -1;
    return (int64_t)bytes;
}

/* Sockets, all non-blocking. Addresses are in network order, which is this
 * CPU's. */

uint32_t c2_net_address(void) {
    uint32_t ip = 0;
    ACInitialize();
    ACGetAssignedAddress(&ip);
    ACFinalize();
    return ip;
}
static int net_nonblocking(int fd) {
    int yes = 1;
    return setsockopt(fd, SOL_SOCKET, SO_NONBLOCK, &yes, sizeof(yes));
}
static struct sockaddr_in net_to(uint32_t ip, uint16_t port) {
    struct sockaddr_in to;
    memset(&to, 0, sizeof(to));
    to.sin_family = AF_INET;
    to.sin_port = htons(port);
    to.sin_addr.s_addr = ip;
    return to;
}
/* A connected TCP socket, or -1. */
int32_t c2_net_tcp(uint32_t ip, uint16_t port, uint32_t timeout_ms) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    struct sockaddr_in to = net_to(ip, port);
    if (net_nonblocking(fd)) { close(fd); return -1; }
    if (connect(fd, (struct sockaddr *)&to, sizeof(to))) {
        struct pollfd wait = {.fd = fd, .events = POLLOUT};
        int failed = 0; socklen_t size = sizeof(failed);
        if ((errno != EINPROGRESS && errno != EWOULDBLOCK) || poll(&wait, 1, (int)timeout_ms) != 1
            || !(wait.revents & POLLOUT) || getsockopt(fd, SOL_SOCKET, SO_ERROR, &failed, &size) || failed) {
            close(fd);
            return -1;
        }
    }
    return fd;
}
/* Bytes moved (0 from recv: closed); -1: nothing yet; -2: failed. */
int32_t c2_net_recv(int32_t fd, uint8_t *out, uint32_t size) {
    int n = recv(fd, out, size, 0);
    return n >= 0 ? n : errno == EWOULDBLOCK || errno == EAGAIN ? -1 : -2;
}
int32_t c2_net_send(int32_t fd, const uint8_t *data, uint32_t size) {
    int n = send(fd, data, size, 0);
    return n >= 0 ? n : errno == EWOULDBLOCK || errno == EAGAIN ? -1 : -2;
}
void c2_net_close(int32_t fd) { close(fd); }
/* A UDP socket that may broadcast, or -1. */
int32_t c2_net_udp(void) {
    int fd = socket(AF_INET, SOCK_DGRAM, 0), yes = 1;
    if (fd < 0) return -1;
    setsockopt(fd, SOL_SOCKET, SO_BROADCAST, &yes, sizeof(yes));
    if (net_nonblocking(fd)) { close(fd); return -1; }
    return fd;
}
void c2_net_udp_send(int32_t fd, uint32_t ip, uint16_t port, const uint8_t *data, uint32_t size) {
    struct sockaddr_in to = net_to(ip, port);
    sendto(fd, data, size, 0, (struct sockaddr *)&to, sizeof(to));
}
/* A datagram and its sender: its length, or -1 if none is waiting. */
int32_t c2_net_udp_recv(int32_t fd, uint8_t *out, uint32_t size, uint32_t *from_ip) {
    struct sockaddr_in from; socklen_t from_size = sizeof(from);
    int n = recvfrom(fd, out, size, 0, (struct sockaddr *)&from, &from_size);
    if (n < 0) return -1;
    *from_ip = from.sin_addr.s_addr;
    return n;
}

uint64_t c2_time_ms(void) { return OSTicksToMilliseconds(OSGetTime()); }
uint64_t c2_time_ticks(void) { return (uint64_t)OSGetTime(); }
void c2_sleep_ms(uint32_t ms) { OSSleepTicks(OSMillisecondsToTicks(ms)); }

/* The screens and controllers. */

static MenuScreen get_screen;

/* The surface to draw into (0 TV, 1 GamePad). */
uint8_t *c2_screen_pixels(uint32_t surface, uint32_t *pitch, uint32_t *width, uint32_t *height) {
    GX2Texture *t = &get_screen.tex[surface & 1];
    GX2DrawDone();
    *pitch = t->surface.pitch; *width = t->surface.width; *height = t->surface.height;
    return t->surface.image;
}
/* Shows both surfaces; `drawn`: they were just redrawn. */
void c2_screen_show(uint32_t drawn) {
    if (drawn) {
        for (int i = 0; i < 2; ++i)
            GX2Invalidate(GX2_INVALIDATE_MODE_CPU_TEXTURE, get_screen.tex[i].surface.image, get_screen.tex[i].surface.imageSize);
    }
    if (!lifecycle_exiting) menu_screen_present(&get_screen);
}
uint32_t c2_screen_running(void) { return (uint32_t)app_running(); }
/* The GamePad's last reading: its motion sensors and sticks are never still. */
static VPADStatus pad_sample;
/* What no one else can guess, for the random numbers pairing needs (this
 * system offers apps no generator): that reading and the clock. Returns how
 * many bytes. */
uint32_t c2_noise(uint8_t *out, uint32_t size) {
    uint64_t ticks = (uint64_t)OSGetTime();
    if (size < sizeof(ticks) + sizeof(pad_sample)) return 0;
    memcpy(out, &ticks, sizeof(ticks));
    memcpy(out + sizeof(ticks), &pad_sample, sizeof(pad_sample));
    return sizeof(ticks) + sizeof(pad_sample);
}
/* Newly pressed MENU_* buttons, from what is held (this is not called every
 * frame), and bit 31 with a new GamePad touch at x, y (854x480). */
uint32_t c2_screen_input(float *x, float *y) {
    static uint32_t vpad_before, pro_before[4];
    static int touch_before;
    uint32_t buttons = 0;
    VPADStatus v = {0}; VPADReadError verr = VPAD_READ_NO_SAMPLES;
    if (VPADRead(VPAD_CHAN_0, &v, 1, &verr) > 0) {
        pad_sample = v;
        uint32_t held = vpad_menu_buttons(v.hold);
        buttons |= held & ~vpad_before;
        vpad_before = held;
        VPADTouchData touch = {0}; VPADGetTPCalibratedPointEx(VPAD_CHAN_0, VPAD_TP_854X480, &touch, &v.tpNormal);
        int touched = touch.touched && touch.validity == VPAD_VALID;
        if (touched && !touch_before) { buttons |= 1u << 31; *x = touch.x; *y = touch.y; }
        touch_before = touched;
    }
    for (int channel = 0; channel < 4; ++channel) {
        KPADStatus p = {0}; KPADError err = KPAD_ERROR_NO_SAMPLES;
        if (KPADReadEx((KPADChan)channel, &p, 1, &err) && p.extensionType == WPAD_EXT_PRO_CONTROLLER) {
            uint32_t held = pro_menu_buttons(p.pro.hold);
            buttons |= held & ~pro_before[channel];
            pro_before[channel] = held;
        }
    }
    return buttons;
}

/* The screens (c2_get_game; why 0: asked for from the menu). `first`: GX2 is
 * not running yet. 1: `folder` names a game to open. */
static int get_screens(int32_t why, int first, char folder[sizeof(app_folder)]) {
    void *font = NULL; uint32_t font_size = 0;
    if (!OSGetSharedData(OS_SHAREDDATATYPE_FONT_STANDARD, 0, &font, &font_size)) { font = NULL; font_size = 0; }
    menu_screen_open(&get_screen, first);
    KPADInit(); WPADEnableURCC(TRUE);
    int got = c2_get_game(font, font_size, app_folder, strlen(app_folder), app_bundled, why, folder, sizeof(app_folder)) != 0;
    if (!lifecycle_exiting) GX2DrawDone();
    c2_card_drop();
    menu_screen_close(&get_screen);
    KPADShutdown();
    return got;
}
/* With no game in the app's folder: the screens that get one from the PC, or
 * pick another folder's. Takes GX2 from the loading console and gives it back.
 * 1: app_folder now names a game to open; 0: the player wants to leave. */
static int get_game(int32_t why) {
    char folder[sizeof(app_folder)];
    int got = get_screens(why, 1, folder);
    WHBGfxShutdown();
    if (got) memcpy(app_folder, folder, sizeof(folder));
    return got;
}
