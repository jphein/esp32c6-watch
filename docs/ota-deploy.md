# OTA firmware deploy (WiFi, no USB)

Push a new firmware image to the watch over WiFi instead of USB-flashing.

## Push OTA (one command, zero-touch) — preferred

```bash
tools/ota_push.sh
```

Does everything: stamps a build id, builds on the build host, converts to an app
image, uploads to the OTA server, and publishes a **retained** MQTT announce.
The watch picks the announce up on its **next MQTT window** — the boot burst
(so: reboot the watch, or wait for its next boot) or any open Climate/Energy
session — and updates itself with no taps ("Updating firmware…" toast, then it
reboots into the new build).

- **Topic**: `watch/ota/announce` on the HA broker (`MQTT_BROKER`,
  `192.0.2.110:1883`).
- **Payload**: `OTA|<build_id>|<url>` — `<build_id>` is unix-seconds, `<url>`
  optional (empty/absent = the baked `OTA_URL`).
- **Retained** is what makes push work on the single bursty radio: a watch
  offline at publish time still gets the announce on its next window.
- **Monotonicity gate**: the running firmware bakes its own build id
  (`OTA_BUILD` in `.cargo/config.toml [env]`, stamped by the script). An
  announce triggers only if its `build_id` is **strictly greater**, so the
  still-retained announce after the reboot can never re-trigger-loop; dev
  builds without `OTA_BUILD` run as id 0 (any announce triggers them).
- The script **reads** `MQTT_BROKER`/`MQTT_USER`/`MQTT_PASS`/`OTA_URL` from the
  gitignored `.cargo/config.toml` — no credentials live in the committed script.
- `tools/ota_push.sh --announce-only` re-publishes the announce for the
  already-uploaded image (same stamped build id).
- Watch-side log lines: `[OTA] announce received/accepted/rejected …`, then
  `[OTA] push: build <id> queued (zero-touch)`.

## How it works

- The image URL is **baked in at build time** via `OTA_URL` in `.cargo/config.toml`
  (gitignored). Current value:

  ```
  OTA_URL="http://192.0.2.11:8000/watch.bin"
  ```

  Plain HTTP only — no TLS, no DNS. The host must be a dotted-quad IPv4. The
  server is **the proxy host on the roam network** (`192.0.2.11:8000`), the same subnet as the
  watch's `roam` WiFi, serving `/home/jp/watch-ota/`.
- On the watch: **Settings → UPDATE FIRMWARE**. It gates on WiFi being ready
  (associated + DHCP), downloads the image into the *inactive* A/B slot, stages
  it, and reboots to apply. The running slot is never touched, so a failed or
  interrupted download cannot brick the watch.
- **Rollback-safety**: a freshly-OTA'd image boots "on trial". If it stays alive
  ~10 s (peripherals up + main loop running), the firmware marks the slot valid
  (`ota_http::mark_valid_if_pending`, `OtaImageState::PendingVerify → Valid`).
  If the new image crashes before that, the bootloader reverts to the previous
  slot on the next boot. (Auto-revert requires the esp-idf bootloader to be built
  with app-rollback enabled; the app-side confirm is always correct either way.)

## Deploy steps (JP runs these)

1. **Build the ELF** on the remotebuild host:

   ```bash
   remotebuild build --release --bin esp32c6-watch
   ```

   ELF lands at `target/riscv32imac-unknown-none-elf/release/esp32c6-watch`.

2. **Convert the ELF to an app image** (`.bin` the bootloader can flash). This is
   the *app* image, NOT a merged/full-flash image — OTA writes only the app slot:

   ```bash
   espflash save-image --chip esp32c6 \
     target/riscv32imac-unknown-none-elf/release/esp32c6-watch \
     watch.bin
   ```

3. **Publish to the OTA server** (the proxy host, the roam network):

   ```bash
   scp watch.bin the proxy host:/home/jp/watch-ota/watch.bin
   ```

   (The HTTP server on the proxy host serves `/home/jp/watch-ota/` on port 8000 as
   `http://192.0.2.11:8000/watch.bin`.)

4. **On the watch**: open **Settings**, make sure WiFi shows **CONNECTED**
   (tap CONNECT if not), then tap **UPDATE FIRMWARE**.
   - Status line shows `Updating…` during the download,
   - then `Staged – rebooting` on success (the watch reboots itself),
   - or an error on failure — the running firmware is untouched, just retry.
     The download errors name the failure mode:
     - `stalled (10s, no data)` — the transfer went quiet mid-body (server or
       link died); also `stalled in headers` / `connect timeout (10s, server
       down?)` for the earlier phases,
     - `timeout (5 min overall)` — the transfer stayed alive but was too slow
       to finish inside the hard cap,
     - plus `image larger than ota slot`, `http status not 200`, ….

## Notes

- The image size must fit the OTA app slot (the download aborts with
  `image larger than ota slot` otherwise). The first byte is checked for the ESP
  app-image magic (`0xE9`) before anything is flashed.
- `OTA_URL` is compile-time. Change the server/path → edit `.cargo/config.toml`
  and rebuild.
- Serving the file: any static HTTP server rooted at `/home/jp/watch-ota/` works,
  e.g. `cd /home/jp/watch-ota && python3 -m http.server 8000`.
- **An image is a credential-bearing artifact (#114).** Every value the build reads
  with `option_env!` is compiled in as a plain string: `WIFI_SSID`/`WIFI_PASS` (one
  network, `src/main.rs`), `MQTT_USER`/`MQTT_PASS`, `SCRY_SIGN_KEY` (or `SCRY_TOKEN`), `OTA_URL`. Anyone
  who gets `watch.bin` gets those. So:
  - set exactly ONE network in the build tree's `[env]`; the firmware reads no other,
    and further networks belong in the on-glass config record (Settings → WiFi or
    `tools/provision.py`), which never leaves the watch;
  - serve the image one-shot: start the HTTP server for the update and stop it
    after, and do not leave copies in shared or synced folders;
  - before a release, check what it carries: `strings watch.bin | grep -c <name>`
    for each value you did NOT mean to ship should print 0.

## ⚠️ USB-flash rule (learned 2026-07-23)

`espflash flash <elf>` **without `--partition-table partitions.csv` silently
rewrites the DEFAULT factory-only table**, destroying the A/B OTA layout
(next OTA attempt fails "no otadata partition"). EVERY USB flash of this
project must pass `--partition-table partitions.csv`. OTA updates
(`/watch/announce` or the Settings button) never touch the table — only USB
flashes can break it.

## Targeted (per-watch) push

Every watch derives a **sigil identity** from its efuse MAC (v0.8.4+) and
subscribes to its own topic alongside the fleet one:

```
tools/ota_push.sh                          # fleet: watch/ota/announce (all watches)
tools/ota_push.sh --target <sigil>   # one watch: watch/<sigil>/ota
```

The fleet's sigils and MACs live in the gitignored `tools/fleet.local.json`. A watch's sigil is on its System page and in the
`[SIGIL]` boot log line.

## Partition layout v2 (#50, 2026-07-25)

Slots grew 4MB → **6MB** (ota_0 @0x10000, ota_1 @0x610000, config @0xC10000).
Deployed via a full USB flash with the new `partitions.csv` on every watch —
**config records wiped by the move** (theme/toggles re-set once; creds are
baked). OTA images up to ~6.2MB now fit; the ota_push gate is updated.

## An image is a credential-bearing artifact (#114)

`watch.bin` embeds the WiFi SSID and password the build was given (`WIFI_SSID`, `WIFI_PASS` in the gitignored
`.cargo/config.toml`), as plain strings. Anyone who gets a copy of the image reads them.

- **Embed one network only.** Build with the credentials of the network that watch joins. Roaming between access
  points of that SSID (#57) needs nothing else; do not put other networks' credentials in the build environment.
- **Serve it one-shot.** Start the static server for the update, then take it down; do not leave an OTA server
  running, and do not leave copies of `watch.bin` on shared or synced disks.
- **Check the image.** `tools/image-cred-audit.py watch.bin --allow <joined ssid> --allow <joined password>
  --deny-file <private list>` fails (exit 1) if any value from your private list is in the image outside the joined
  network's own values, and refuses to pass (exit 2) if it cannot find the joined values in it, if the list is empty,
  a file is missing, an argument is wrong, or any value is shorter than 4 bytes. It names deny-file line numbers and
  argument positions, never values, and prints only the class name of an unexpected error.
  - *What counts:* an occurrence of a listed value that does not lie wholly inside an occurrence of an allowed value.
    A listed name that merely contains the joined name (a 5 GHz sibling `<joined>-5g`) is a leak; one that sits inside
    the joined name is not.
  - *Deny file:* one value per line, kept outside the repo, mode 0600. A comment is `#` alone or a line starting with
    `# `; `#value` is a value. An entry with a leading or trailing blank is refused (a typo there would never match):
    put it in double quotes (`"my pass "`), which is also how to list a value that starts with `# `.
    An entry with a quote at one end only is refused too (a typo would never match); a value that starts or ends with
    a quote is written wrapped: `""like this""`. A file with a NUL byte or a UTF-16/UTF-32 mark is refused
    ("encoding"): save it as UTF-8. The summary line counts the comment lines it skipped, so an unquoted `# password`
    that became a comment shows up.
  - *Limits:* the "wholly inside" test is quadratic in the worst case (a real image is nowhere near it); plain UTF-8 strings only; a compressed or flash-encrypted image is not searched (a clean result for one
    proves nothing, and the check refuses it because the joined values are not found). The allowed values are on the
    command line, so another user of a shared host can read them in the process list; they are the joined network's
    own values, already in the image.
