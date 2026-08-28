#!/usr/bin/env bash
# ota_push.sh — push a firmware update to the watch over WiFi, zero-touch.
#
#   tools/ota_push.sh                  # stamp + build + image + upload + announce
#   tools/ota_push.sh --features story # build WITH an opt-in feature. REQUIRED if
#                                      # the target watch is running one, or the
#                                      # OTA silently downgrades it away.
#   tools/ota_push.sh --announce-only  # re-announce the already-uploaded image
#   tools/ota_push.sh --target <sigil> # announce to ONE watch only, via its
#                                      # per-watch topic watch/<sigil>/ota (#34)
#                                      # e.g. --target eldritch-lantern
#                                      # (combines with --announce-only)
#   tools/ota_push.sh --clear          # REMOVE the retained announce (empty
#                                      # retained publish). Use before bench
#                                      # sessions with cable-flashed dev builds
#                                      # (OTA_BUILD=0 accepts ANY announce and
#                                      # zero-touch replaces your build — #55).
#                                      # (combines with --target)
#   tools/ota_push.sh --url <url>      # OVERRIDE the announced OTA_URL for this
#                                      # push. The config's OTA_URL host is a
#                                      # PER-SEAT reachability bet: the S3-CYD
#                                      # sits on VLAN8 (iot), from which ubox0's
#                                      # 10.0.11.11:8000 is FIREWALL-DEAD (the
#                                      # same per-seat trap as the MQTT broker
#                                      # leg). Announce a URL reachable from the
#                                      # TARGET watch's VLAN instead — e.g.
#                                      # http://disks:8087/ota/... (iot->family
#                                      # is allowed). --url changes only what the
#                                      # watch is TOLD to fetch; upload the image
#                                      # to that host yourself (the default
#                                      # ubox0 upload path assumes the C6 seat).
#
# Flow (see docs/ota-deploy.md "Push OTA"):
#   1. Stamp OTA_BUILD=<unix-seconds> into .cargo/config.toml [env] (gitignored)
#      so the new image carries its own build id (the watch's monotonicity gate).
#   2. fambuild build --release --bin esp32c6-watch   (builds on `familiar`)
#   3. Fetch the ELF from familiar, espflash save-image -> watch.bin (app image).
#   4. scp watch.bin ubox0:/home/jp/watch-ota/watch.bin  (the OTA HTTP server).
#   5. mosquitto_pub a RETAINED announce `OTA|<epoch>|<OTA_URL>` to
#      watch/ota/announce — the watch picks it up on its next MQTT window
#      (boot burst or an open Climate/Energy session) and updates itself.
#
# Credentials/config are READ from the gitignored .cargo/config.toml — never
# hardcoded here (this script is committed).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CFG="$ROOT/.cargo/config.toml"
[ -f "$CFG" ] || { echo "ota_push: missing $CFG (gitignored — copy .cargo/config.example.toml and fill it in)" >&2; exit 2; }

# Read KEY="value" from the [env] section (simple grep — the file is flat).
cfg_get() { sed -n "s/^${1}=\"\(.*\)\"/\1/p" "$CFG" | head -1; }

MQTT_BROKER="$(cfg_get MQTT_BROKER)"
MQTT_USER="$(cfg_get MQTT_USER)"
MQTT_PASS="$(cfg_get MQTT_PASS)"
OTA_URL="$(cfg_get OTA_URL)"
[ -n "$MQTT_BROKER" ] || { echo "ota_push: MQTT_BROKER not set in $CFG" >&2; exit 2; }
[ -n "$OTA_URL" ] || { echo "ota_push: OTA_URL not set in $CFG" >&2; exit 2; }
BROKER_HOST="${MQTT_BROKER%%:*}"
BROKER_PORT="${MQTT_BROKER##*:}"

# --- board table (#cyd-c5) ---------------------------------------------------
# Every value below was a HARDCODED C6 assumption before a second board existed.
# They are grouped here so adding a third board is one block, not a grep.
#
# ANNOUNCE_VIA: the host the retained publish is issued FROM. The C6's VLAN-11
# broker leg needs the ubox0 hop — publishing from katana (VLAN-6) connects and
# then stalls mid-handshake ("Keepalive exceeded"), an asymmetric-routing quirk.
# The CYD's VLAN-8 leg does NOT need it (verified: a direct publish from katana
# to that leg runs fine). Empty = publish locally. Addresses come from
# .cargo/config.toml at runtime, never from this committed file.
BOARD="waveshare-c6"

board_setup() {
    case "$BOARD" in
        waveshare-c6)
            BUILD_FLAGS=""
            ESP_CHIP="esp32c6"
            OTA_DEST="ubox0:/home/jp/watch-ota/watch.bin"
            ANNOUNCE_VIA="ubox0"
            ;;
        cyd-c5)
            BUILD_FLAGS="--no-default-features --features board-cyd-c5"
            ESP_CHIP="esp32c5"
            # Distinct filename on purpose: the C3 fleet and the watch fleet
            # share this rangeserver, and a collision here is a cross-fleet
            # brick, not a mix-up.
            OTA_DEST="disks:~/smol-ota/ota/watch-cyd-c5.bin"
            ANNOUNCE_VIA=""
            ;;
        *) echo "ota_push: unknown --board '$BOARD' (waveshare-c6 | cyd-c5)" >&2; exit 2 ;;
    esac
}

# Publish helper — routes through ANNOUNCE_VIA when the leg needs a hop.
announce_pub() {
    if [ -n "$ANNOUNCE_VIA" ]; then
        ssh "$ANNOUNCE_VIA" "$1"
    else
        eval "$1"
    fi
}

# --- args: --announce-only, --clear, --target <sigil>, --board <name> --------
ANNOUNCE_ONLY=0
CLEAR=0
TARGET=""
OTA_URL_OVERRIDE=""
while [ $# -gt 0 ]; do
    case "$1" in
        --announce-only) ANNOUNCE_ONLY=1 ;;
        --features)
            FEATURES="$2"
            [ -n "$FEATURES" ] || { echo "ota_push: --features needs a value" >&2; exit 2; }
            shift ;;
        --clear) CLEAR=1 ;;
        --board)
            BOARD="${2:-}"
            [ -n "$BOARD" ] || { echo "ota_push: --board needs a name (waveshare-c6 | cyd-c5)" >&2; exit 2; }
            shift ;;
        --target)
            TARGET="${2:-}"
            [ -n "$TARGET" ] || { echo "ota_push: --target needs a sigil (e.g. eldritch-lantern)" >&2; exit 2; }
            shift ;;
        --url)
            OTA_URL_OVERRIDE="${2:-}"
            [ -n "$OTA_URL_OVERRIDE" ] || { echo "ota_push: --url needs a URL (e.g. http://disks:8087/ota/watch.bin)" >&2; exit 2; }
            shift ;;
        *) echo "ota_push: unknown argument: $1" >&2; exit 2 ;;
    esac
    shift
done

board_setup
echo "ota_push: board=$BOARD chip=$ESP_CHIP dest=$OTA_DEST"

# Per-seat OTA_URL override (#s3-cyd VLAN8 firewall trap): the config's OTA_URL
# is only reachable from the seat it was written for. Announce a URL the TARGET
# watch's VLAN can actually reach when they differ. Only the ANNOUNCE changes —
# the image upload (OTA_DEST) is unchanged, so upload to the override host first.
if [ -n "$OTA_URL_OVERRIDE" ]; then
    echo "ota_push: OTA_URL override: $OTA_URL -> $OTA_URL_OVERRIDE (per-seat reachability)"
    OTA_URL="$OTA_URL_OVERRIDE"
fi

# Fleet topic by default; per-watch topic (watch/<sigil>/ota, both watches'
# firmware subscribes its own alongside the fleet topic) when targeted. The
# sigil for each watch is printed at boot: `[SIGIL] <name> (node id N, ...)`,
# and shown on the System page.
ANNOUNCE_TOPIC="watch/ota/announce"
if [ -n "$TARGET" ]; then
    ANNOUNCE_TOPIC="watch/$TARGET/ota"
    echo "ota_push: targeting ONE watch: $TARGET ($ANNOUNCE_TOPIC)"
fi

if [ "$CLEAR" = 1 ]; then
    # Empty retained publish deletes the retained announce; the firmware's
    # handle_announce treats an empty payload as a retained-clear, not an
    # announce. (Same ubox0 publish path as below — see that comment.)
    announce_pub "mosquitto_pub -h '$BROKER_HOST' -p '$BROKER_PORT' \
        ${MQTT_USER:+-u '$MQTT_USER'} ${MQTT_PASS:+-P '$MQTT_PASS'} \
        -r -n -t '$ANNOUNCE_TOPIC'"
    echo "ota_push: retained announce CLEARED on $ANNOUNCE_TOPIC"
    exit 0
fi

if [ "$ANNOUNCE_ONLY" = 1 ]; then
    # Re-announce the current stamped build (image must already be uploaded).
    EPOCH="$(cfg_get OTA_BUILD)"
    [ -n "$EPOCH" ] || { echo "ota_push: no OTA_BUILD in $CFG — run a full push first" >&2; exit 2; }
else
    EPOCH="$(date +%s)"

    # 1. Stamp OTA_BUILD into [env] (replace an existing line, else append
    #    directly under the [env] header).
    if grep -q '^OTA_BUILD=' "$CFG"; then
        sed -i "s|^OTA_BUILD=.*|OTA_BUILD=\"$EPOCH\"|" "$CFG"
    else
        sed -i "/^\[env\]/a # Push-OTA build id (unix-seconds), stamped by tools/ota_push.sh.\nOTA_BUILD=\"$EPOCH\"" "$CFG"
    fi
    echo "ota_push: stamped OTA_BUILD=$EPOCH"

    # 2. Build on familiar (fambuild syncs this worktree incl. .cargo/config.toml).
    # --features MATTERS AND ITS ABSENCE IS A TRAP. Opt-in features (`story`,
    # `tts`) are OFF by default, so a plain push builds WITHOUT them and the
    # zero-touch OTA then SILENTLY REMOVES a feature the watch was running. That
    # is a downgrade the wearer never asked for and cannot see coming.
    #
    # Caught the first time an OTA was attempted for a watch running `--features
    # story`: the push would have replaced it with a default image and taken the
    # Story app away mid-use.
    if [ -n "$FEATURES" ]; then
        echo "ota_push: building WITH --features $FEATURES"
        (cd "$ROOT" && fambuild build --release --bin esp32c6-watch $BUILD_FLAGS --features "$FEATURES")
    else
        echo "ota_push: building with DEFAULT features (no --features given)"
        echo "ota_push: NOTE if the target watch runs an opt-in feature (story/tts),"
        echo "ota_push:      this push will REMOVE it. Pass --features to keep it."
        (cd "$ROOT" && fambuild build --release --bin esp32c6-watch $BUILD_FLAGS)
    fi

    # 3. ELF -> app image. fambuild keeps target/ on familiar, so fetch the ELF.
    WORKTREE_NAME="$(basename "$ROOT")"
    ELF_REMOTE="fambuild/$WORKTREE_NAME/target/riscv32imac-unknown-none-elf/release/esp32c6-watch"
    # Project tmp/, never katana's RAM-backed /tmp (JP directive 2026-08-25) —
    # an 80MB ELF was being copied into tmpfs with no cleanup on every push.
    mkdir -p "$(dirname "$0")/../tmp"
    TMP="$(mktemp -d "$(dirname "$0")/../tmp/ota-push-XXXXXX")"
    trap 'rm -rf "$TMP"' EXIT
    trap 'rm -rf "$TMP"' EXIT
    scp -q "familiar:$ELF_REMOTE" "$TMP/esp32c6-watch.elf"
    # espflash may be absent from a non-login shell's PATH; fall back to cargo bin.
    ESPFLASH="$(command -v espflash || echo "$HOME/.cargo/bin/espflash")"
    "$ESPFLASH" save-image --chip "$ESP_CHIP" --flash-size 16mb --partition-table "$ROOT/partitions.csv" "$TMP/esp32c6-watch.elf" "$TMP/watch.bin"
    # Slot-fit gate: the A/B app slots are 4,128,768 B; refuse early with a
    # clear message instead of espflash's mid-flow error (and keep margin).
    BIN_SIZE=$(stat -c%s "$TMP/watch.bin")
    if [ "$BIN_SIZE" -gt 6291456 ]; then
        echo "ota_push: ABORT - image ${BIN_SIZE}B exceeds the 6291456B OTA slot (see the partition-grow issue)" >&2
        exit 3
    fi
    echo "ota_push: image ${BIN_SIZE}B fits the slot ($((6291456 - BIN_SIZE))B headroom)"

    # Read the build sigil OUT OF THE IMAGE (marker: src/net/sigil.rs BUILD_STAMP)
    # rather than recomputing it from the working tree. The tree may have moved on
    # since the remote build, and a label that disagrees with the bytes is worse
    # than none. This line is what to compare against the watch's SYSTEM page.
    # `strings` splits on the NUL terminator, which a portable grep pattern
    # cannot express; the marker is NUL-terminated for exactly this reason.
    SIGIL_STAMP=$(strings -a "$TMP/watch.bin" | grep -o 'WSIGIL:.*' | head -1 | cut -c8-)
    if [ -n "$SIGIL_STAMP" ]; then
        echo "ota_push: ============================================"
        echo "ota_push:  BUILD  $(echo "$SIGIL_STAMP" | cut -d'|' -f1)"
        echo "ota_push:  HASH   $(echo "$SIGIL_STAMP" | cut -d'|' -f2)"
        echo "ota_push:  VER    $(echo "$SIGIL_STAMP" | cut -d'|' -f3)"
        echo "ota_push: ---- compare on SYSTEM page / Settings p4 ----"
        # EPOCH GUARD (S3 probe-v2 loop, 2026-08-27): the accept-gate is
        # `announce > baked BUILD_EPOCH` with zero-touch reinstall, so announcing
        # an epoch GREATER than the image actually bakes = an infinite
        # self-reinstall loop (install → still-lower baked epoch < announce →
        # reinstall → …). The WSIGIL marker now carries the baked epoch as
        # `OTA=<n>` (field 4); refuse if we're about to announce past it.
        BAKED_EPOCH=$(echo "$SIGIL_STAMP" | sed -n 's/.*|OTA=\([0-9]\{1,\}\).*/\1/p')
        if [ -n "$BAKED_EPOCH" ]; then
            echo "ota_push:  OTA    baked epoch $BAKED_EPOCH (announce $EPOCH)"
            if [ "$EPOCH" -gt "$BAKED_EPOCH" ]; then
                echo "ota_push: ABORT - announce epoch $EPOCH > image's baked OTA_BUILD $BAKED_EPOCH." >&2
                echo "ota_push:         Zero-touch + monotonic-accept would self-reinstall-LOOP this." >&2
                echo "ota_push:         The image was not stamped with this epoch at build time — rebuild" >&2
                echo "ota_push:         with OTA_BUILD=$EPOCH in .cargo/config.toml [env], or announce <= $BAKED_EPOCH." >&2
                exit 3
            fi
        else
            echo "ota_push: WARNING image predates the OTA= epoch marker — cannot verify the"
            echo "ota_push:         announce>baked reinstall-loop guard for this push."
        fi
    else
        # An image with no marker predates this change (or LTO dropped it) — say
        # so, because silence would read as "sigil matches".
        echo "ota_push: WARNING no WSIGIL marker in the image — it predates the build stamp;"
        echo "ota_push:         the watch's BUILD row cannot be compared for this push."
    fi

    # 4. Publish the image to the OTA HTTP server.
    scp -q "$TMP/watch.bin" "$OTA_DEST"
    echo "ota_push: image uploaded -> $OTA_DEST ($(stat -c%s "$TMP/watch.bin") bytes)"

    # 4b. #489: SIGNED MANIFEST beside the image. The firmware fetches
    # `<image-url>.manifest` and ed25519-verifies M = "build|size|sha256hex"
    # (the fleet's exact manifest shape and key) BEFORE its first flash write;
    # a push without this file is REFUSED by the watch. Signing mirrors smol's
    # tools/ota_publish.sh: key from Vaultwarden, /dev/shm temp, shredded.
    SIGNING_KEY_ITEM="${WATCH_OTA_SIGNING_KEY_ITEM:-smol-ota-signing-ed25519}"
    SIZE=$(stat -c%s "$TMP/watch.bin")
    SHA=$(sha256sum "$TMP/watch.bin" | cut -d' ' -f1)
    M="${EPOCH}|${SIZE}|${SHA}"
    _msgf="$(mktemp)"; _keyf="$(mktemp -p /dev/shm 2>/dev/null || mktemp)"
    trap 'shred -u "$_msgf" "$_keyf" 2>/dev/null' EXIT INT TERM
    bw get notes "$SIGNING_KEY_ITEM" > "$_keyf" 2>/dev/null || {
        shred -u "$_msgf" "$_keyf" 2>/dev/null
        echo "ota_push: ABORT - couldn't read signing key '$SIGNING_KEY_ITEM' from bw" >&2
        echo "ota_push:         (locked vault and 'Not found.' are DIFFERENT failures;" >&2
        echo "ota_push:         check \`bw status\` + \`bw config server\`)" >&2
        exit 4
    }
    printf '%s' "$M" > "$_msgf"   # printf, NOT echo: M is exact wire bytes
    SIG="$(openssl pkeyutl -sign -rawin -inkey "$_keyf" -in "$_msgf" | xxd -p -c 64)"
    shred -u "$_msgf" "$_keyf" 2>/dev/null
    case "$SIG" in *[!0-9a-f]*|"") echo "ota_push: ABORT - ed25519 signing failed" >&2; exit 4;; esac
    [ "${#SIG}" -eq 128 ] || { echo "ota_push: ABORT - sig wrong length ${#SIG}" >&2; exit 4; }
    printf '%s\n%s\n' "$M" "$SIG" > "$TMP/watch.bin.manifest"
    scp -q "$TMP/watch.bin.manifest" "${OTA_DEST}.manifest"
    echo "ota_push: signed manifest uploaded -> ${OTA_DEST}.manifest (M=$M)"
fi

# 5. RETAINED announce: the watch triggers only if <epoch> > its running
#    OTA_BUILD (monotonic gate), so re-announces and the post-reboot retained
#    copy are harmless FOR STAMPED BUILDS. A cable-flashed dev build
#    (OTA_BUILD=0) accepts any retained announce and zero-touch replaces
#    itself on its next MQTT window — run `tools/ota_push.sh --clear` before
#    bench-debugging. (#55 post-mortem: with the pre-fix firmware this
#    combination plus stale otadata self-overwrote the RUNNING slot and
#    bricked the watch; the booted_partition fix removes the brick, the
#    surprise self-update remains.)
#    Published FROM ubox0 (VLAN-11, same subnet as the broker's reachable leg):
#    publishing from katana (VLAN-6) connects but stalls mid-handshake
#    ("Keepalive exceeded") — an asymmetric-routing quirk on the katana→VLAN-11
#    path. ubox0 already hosts the image, so the announce rides the same ssh.
announce_pub "mosquitto_pub -h '$BROKER_HOST' -p '$BROKER_PORT' \
    ${MQTT_USER:+-u '$MQTT_USER'} ${MQTT_PASS:+-P '$MQTT_PASS'} \
    -r -t '$ANNOUNCE_TOPIC' -m 'OTA|$EPOCH|$OTA_URL'"
echo "ota_push: retained announce published: OTA|$EPOCH|$OTA_URL"
echo "ota_push: the watch updates on its next MQTT window (reboot it, or open Climate/Energy)"
