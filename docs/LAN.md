# Sending games to consoles over the local network

The PC launcher can send the 3DS packs, Wii U installs and Android games it built to a console or phone on the
same network, and the 3DS, Wii U and Android apps can download them. The 3DS and Wii U apps can also update
themselves from it.

## For players

**Settings > Send games to consoles > Share on my network.** It is off every time the launcher starts.
**Pair a console...** shows a 4-digit code for five minutes; type it on the console once. The launcher offers
every build it finds in the 3DS, Wii U and Android output folders you have built into, so the SD card or
folder has to be connected.

On the other device:

| Device | Where "Connect to PC" is | Where the game goes |
|---|---|---|
| 3DS | X twice on the title screen. Also shown when there is no pack the app can play, and as the last row when there are several packs | The app's own folder |
| Wii U | X twice on the title screen. Also shown when there is no game in the app's folder | `wiiu/apps/<folder>/` |
| Android | **Get from PC**, shown when there is no game | The app's files folder; open the app again to play |

A game fetched because there was none starts at once. After X on the title screen, the app closes when you
leave; open it again to play.

The app looks for the PC by itself; if it does not find it, type the address the launcher shows. A stopped or
interrupted download continues where it left off. What is installed stays as it was until the whole download
has arrived and been checked, and saves are not touched.

- Only your local network can reach it. VPNs, including Tailscale, are not offered.
- The transfer is **not encrypted**. Use a network you trust.
- Five wrong codes block a device until you press **Unblock**.
- Allow the launcher through your firewall if asked: TCP 47624 and UDP 47625.

A pack is about 180–225 MB, an estimated five minutes to a 3DS.

## Updating the console app

Consoles update only from your own PC, never from the internet. The launcher does not come with the console
apps, so first give it the new one:

1. Put the new `c2-3ds.3dsx` (and `c2-3ds.elf` for `.cia` installs) or `c2-wiiu-perf-probe.rpx` in the tools
   folder (**Settings > tools**). The launcher says when one of these is older than itself.
2. **Build the install again** under the same name. The new build keeps its name, title ID and art.
3. Turn sharing on. On the console, press X twice on the title screen, connect, and pick **Update this app**.
4. When it says **Updated**, close the app and start it again.

Packs, games and saves are not touched.

If the console will not take the new app, the screen says so and your app still works:

- **`.cia`:** install `3ds/<name>/c2rs-app/<name>.cia` with FBI. The 3DS may refuse to install an older
  version over a newer one; if FBI does too, delete the title first. Saves are on the SD card and stay.
- **`.3dsx`, `.wuhb`, `.rpx`:** put the SD card in a PC and copy the file the screen names (ending `.new`) over
  the app file, keeping the app file's name.

After an update, the old app stays beside the new one as `<name>-previous` until the new one has started once;
if the new one does not start, start the previous one and update again, or rename it back on a PC. It is then
kept as `<name>.<ext>.old`, which can be deleted.

**Updating on real hardware has not been tested yet** (it has been run in emulators). Keep a copy of the app you
have on the PC.

Apps older than this feature have no **Update this app**: copy the new app to the SD card by hand once.

## Code

| | |
|---|---|
| Wire format and protocol client | `c2_formats::net::lan` (feature `lan`; no `std` needed, no allocation) |
| The client's screens, download and install | `c2_core::from_pc` (feature `lan`; `no_std` with `alloc`) |
| Server, pairing, file list | `pc-ver/crates/c2-launcher/src/lan/` |
| Replacing the running app | `c2_core::from_pc` (`update.rs`), `c2_formats::net::app` |
| The launcher reading app versions | `pc-ver/crates/c2-launcher/src/console_app.rs` |
| 3DS, Wii U, Android platform code | `3ds-ver/c2-3ds/src/get.rs`, `wiiu-ver/perf-probe/src/from_pc.rs` and `from_pc.h`, `pc-ver/crates/c2-pc/src/from_pc.rs` |
| End-to-end tests over loopback | `pc-ver/crates/c2-launcher/src/lan/tests.rs` and `tests/client.rs` (the whole client flow) |

## Writing a client

An app uses `c2_core::from_pc`: implement `Platform` (card, sockets, a screen and input) and call `run`. It
does everything below and the installing. The steps are what it does, for a client that cannot use it.

```toml
c2-formats = { path = "...", default-features = false, features = ["lan"] }  # add "std" where there is one
```

1. **Find the PC.** Broadcast the datagram from `lan::encode_discover` to UDP port `lan::DISCOVERY_PORT`;
   `lan::decode_announce` reads each reply, and the reply's source address with `ServerInfo::port` is where to
   connect. Offer typing an address as well (TCP port `lan::PORT`): broadcasts do not always get through.
2. **Connect** with TCP, set read and write timeouts, and implement `lan::Link` for the socket (`lan::StdLink`
   does it for `std::net::TcpStream`). `lan::Client::new` takes it and a 4096-byte buffer.
3. **Pair** once: `client.pair(client_id, name, code)`. `client_id` is 16 random bytes made on first use.
   Store it and the returned token. `ClientError::Refused` carries the reason and, for a wrong code, the tries
   left.
4. **List** with `client.packages(&token, start)`, following `next_start()`. Compare each `Package::identity`
   with the app's (`PackIdentity::compare`), and look at `areas` and `target`: a matching fingerprint does not
   mean a pack was cooked with every area, or for this console. `Unauthorized` means pair again.
5. **Files:** `client.files(&token, package.id, start)`. Each has a path, a size and a SHA-256. A page borrows
   the client's buffer, so copy what the download needs first.
6. **Download** each file with `client.download(&token, id, index, size, sha256, FileCheck::new())`, call
   `read` with a buffer of about 32 KiB until it returns 0, then `finish()`.
   - Write to a temporary name and rename only after `finish()` succeeds. `HashMismatch`: delete it.
   - To resume, feed the part already on the card to a `FileCheck` and pass that instead.
   - `Changed` or `NotFound`: the build was rebuilt or removed. List again.
   - After any error other than `Refused`, drop the client and reconnect.
7. **Place it.** A 3DS pack is one `.c2pk`; the app puts it in its own folder. A Wii U install's paths are
   relative to `wiiu/apps/<folder>/`. An Android game's are relative to the app's files folder (`game/`, and
   `balance.toml` and `offer-survival` if present). Replacing must leave saves.

### Installing

`c2_core::from_pc` gathers a download in `c2rs-download/` beside its destination and changes nothing installed
until it is complete:

- A file already there with the same hash is not downloaded again, so updating a Wii U or Android game fetches
  only what changed.
- A file is renamed from `.part` to `.ok` once its hash matches; a `.part` is continued next time.
- When all have arrived, the build is checked (its `INFO.TXT` identity; a pack's header, index and version; a
  Wii U `FILES.TXT` names nothing missing), then the moves are written to `c2rs-download/COMMIT` and made.
  `from_pc::recover`, called when an app starts, finishes them if the power went.
- A build may only write the files its kind is made of: one `.c2pk`; `HUNTDAT/`, `FILES.TXT`, `INFO.TXT` and
  the app file; or `game/`, `balance.toml` and `offer-survival`. A Wii U install is refused if the folder holds
  another app, and a game download does not replace the app file of the running install.
- The pairing (client ID, token, last address) is in `3ds/c2rs-link.txt`, `wiiu/c2rs-link.txt`, or
  `c2rs-link.txt` in the Android app's files folder.

Paths and folder names are checked by the decoder (relative, no `..`, nothing FAT or Windows reserves), so a
host posing as the launcher cannot name a file outside the destination. A client still cannot tell that it is
talking to the real launcher.

### App updates

A package of kind 4 is the app of the install named by `folder`: one file, `<folder>.<target>`, where `target`
is `3dsx`, `cia`, `wuhb` or `rpx`, with its version in `version`. A client takes only the one for its own
install and form, at most 64 MiB. It downloads into `c2rs-app/` beside the app, checks the SHA-256 and the
file's magic (for a `.cia`, also that its title ID is the running one), and only then:

- **`.cia`:** hands it to the system's installer (`Platform::install_title`).
- **A file app:** renames `app.ext` to `app-previous.ext`, then `c2rs-app/app.ext.new` to `app.ext`.
  `c2rs-app/UPDATE` holds the new version. `from_pc::recover_app`, called at every start, finishes a swap the
  power cut short; `from_pc::confirm`, called once the new version has drawn its menu, renames the previous
  one to `app.ext.old`.

The version is the text in the app's stamp, `C2RS-APP:<3ds|wiiu>:<version>;`. The launcher reads it from the app
a build uses (unpacking a `.rpx`'s compressed sections) and writes `<built file>.version`; a build without that
file is not offered.

## Protocol, version 1

All integers are little-endian. `str` is a `u8` length and UTF-8; `str16` has a `u16` length.

Every message, TCP or UDP, starts with an 8-byte header:

| Offset | Type | Field |
|---|---|---|
| 0 | `[u8; 4]` | `"C2LN"` |
| 4 | `u8` | transfer protocol version, 1 |
| 5 | `u8` | message kind |
| 6 | `u16` | body length |

The version here is `lan::VERSION`, separate from the gameplay `PROTOCOL_VERSION`: a console app that is out of
date can still reach a newer launcher to be updated.

A request body is at most 128 bytes; a whole reply is at most 4096.

### Discovery (UDP 47625)

| Kind | Message | Body |
|---|---|---|
| `0x10` | discover | 56 zero bytes (64 with the header, so the reply is never longer) |
| `0x90` | announce | server info |

Server info: `u32` gameplay protocol, `u16` TCP port, `u8` flags (1: a pairing code is showing), `str` name
(≤ 32).

### Requests (TCP 47624)

One reply per request; a connection takes any number in turn.

| Kind | Request | Body | Reply |
|---|---|---|---|
| `0x01` | hello | empty | `0x81` server info |
| `0x02` | pair | `[16]` client ID, `[4]` code (ASCII digits), `str` device name (≤ 32) | `0x82` `[32]` token |
| `0x03` | list | `[32]` token, `u32` first entry | `0x83` package page |
| `0x04` | files | `[32]` token, `[8]` package ID, `u32` first entry | `0x84` file page |
| `0x05` | get | `[32]` token, `[8]` package ID, `u32` file number, `u64` offset, `[32]` the file's SHA-256 | `0x85` data |

A page is `u32` total, `u32` first, `u16` count, then `count` entries, each a `u16` length and that many bytes.
A reader skips bytes after the fields it knows, so entries can grow. As many entries come as fit.

- **Package entry:** `[8]` ID, `u8` kind (1: 3DS pack; 2: Wii U install; 3: Android game; 4: console app),
  `u8` flags (1: identity present), `u32` file count, `u64` total bytes, `u32` gameplay protocol, `[32]`
  fingerprint, `str` folder (≤ 63), `str` title (≤ 64), `str16` areas (≤ 1024), `str` target (≤ 8; `o3ds` or
  `n3ds` for a 3DS pack, the file's extension for a console app), `str` version (≤ 16; a console app's, else
  empty; absent from an older launcher).
- **File entry:** `u64` size, `[32]` SHA-256, `str` path (≤ 200, `/`-separated).

**Data** is `u64` offset and `u64` length; that many raw bytes of the file follow the message.

### Errors

Kind `0xFF`: `u8` code, `u8` tries left (with code 6). The launcher closes the connection after every error but
7 and 8.

| Code | Meaning |
|---|---|
| 1 | other transfer protocol version |
| 2 | malformed request |
| 3 | not paired |
| 4 | blocked |
| 5 | pairing is not open (or the code expired) |
| 6 | wrong code |
| 7 | no such package or file |
| 8 | the file changed since it was listed |
| 9 | the launcher could not read it |

## Pairing and limits

- A code lasts 5 minutes and pairs one device. The launcher stores only a hash of each token; a pairing lasts
  until **Forget**.
- The fifth wrong code from a device (by address or client ID, counted across codes and restarts, cleared by a
  successful pairing) blocks it. A block closes pairing; the next code is new.
- Ten wrong codes against one code, from any devices, also close pairing, so changing address and ID between
  tries buys nothing.
- Paired and blocked devices are in `lan.toml` in the launcher's data folder. If it cannot be read, sharing
  does not start.
- 8 connections at once, 3 per address (a fourth replaces the oldest). An unpaired connection has 10 seconds per
  request and 4 requests; a paired one may idle for 2 minutes.

## What is shared, and with whom

- **Networks:** interfaces with a private IPv4 address (10/8, 172.16/12, 192.168/16) that are not tunnels,
  VPNs or virtual machine bridges. On Linux the system's interface type decides; elsewhere the point-to-point
  flag, the mask and the name. A VPN that presents itself as an ordinary network adapter with a private address
  and an unrecognised name could be listed on Windows or macOS: check the network shown.
- **Peers:** only addresses in that network's subnet are answered, and packets are sent with a TTL of 1. A
  router that translates addresses onto this network (another machine acting as a VPN gateway) is
  indistinguishable from a local device; it still needs pairing.
- **Files:** `3ds/*/*.c2pk`; the apps `3ds/<name>/<name>.3dsx`, `cia/<name>.cia` and
  `wiiu/apps/<name>/<name>.wuhb` or `.rpx` that have a recorded version; for each `wiiu/apps/*/` the files `FILES.TXT` lists under `HUNTDAT/`, that
  list, the `.wuhb` or `.rpx` named like the folder, and `INFO.TXT`; and for each Android package the launcher
  made, `files/game/`, `files/balance.toml` and `files/offer-survival` (not the APK). Saves and logs are never
  listed. Links are not followed. A request names a file by number, never by path.
- **No encryption.** Someone who can capture traffic on the network can read the files, the code and the token.
- **No proof of the PC's identity.** A device on the network posing as the launcher could offer a paired console
  an app, which the console would run if the player picked it. Update only on a network you trust.

## Later

Incremental transfer (only the parts of a pack that changed) is not built. Wii U installs already list a hash
per file, so a client can skip the files it has. For a `.c2pk`, it needs a new request for the hashes of the
entries inside and one for a byte range; unknown request kinds are answered with error 2, so a client can tell
an older launcher.
