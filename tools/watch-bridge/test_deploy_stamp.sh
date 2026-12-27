#!/usr/bin/env bash
# deploy.sh stamps the commit only when the shipped snapshot is HEAD's blob (2026-11-17). Stub ssh/scp, a temp repo.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"; fails=0
T=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/wb-deploy-test.XXXXXX"); trap 'rm -rf "$T"' EXIT
mkdir -p "$T/bin" "$T/remote" "$T/repo/tools/watch-bridge"
cat > "$T/bin/ssh" <<S
#!/bin/sh
shift; cmd="\$*"; cmd=\$(printf '%s' "\$cmd" | sed "s#\\\$DEST_DIR#$T/remote#g; s#\\\$HOME/Projects/speech-to-cli#$T/remote#g; s#/tmp/#$T/remote/tmp-#g; s#sudo rc-service[^|]*||##; s#sudo systemctl restart [a-z-]*#true#")
case "\$cmd" in *curl*) echo '{"ok": true}'; exit 0;; esac
sh -c "\$cmd"
S
cat > "$T/bin/scp" <<S
#!/bin/sh
for a; do last=\$a; done; src=""; for a; do case "\$a" in -*) ;; "\$last") ;; *) src="\$a";; esac; done
dst=\${last#*:}; dst=\$(printf '%s' "\$dst" | sed "s#^/tmp/#$T/remote/tmp-#"); cp -r "\$src" "\$dst"
S
chmod +x "$T/bin/ssh" "$T/bin/scp"
cp "$here/deploy.sh" "$here/watch_bridge.py" "$T/repo/tools/watch-bridge/"
git -C "$T/repo" init -q && git -C "$T/repo" add -A && git -C "$T/repo" -c user.email=t@t -c user.name=t commit -qm init
H=$(git -C "$T/repo" rev-parse --short HEAD)
run() {   # the deploy must succeed and the remote file must be exactly the source shipped
  : > "$T/remote/watch_bridge.py"
  PATH="$T/bin:$PATH" REALM_SIGIL_PY="$T/none" bash "$T/repo/tools/watch-bridge/deploy.sh" --host x >"$T/out" 2>&1 \
    || { echo "FAIL: deploy exited non-zero: $(tail -3 "$T/out")"; fails=$((fails+1)); return 1; }
  cmp -s "$T/remote/watch_bridge.py" "$T/repo/tools/watch-bridge/watch_bridge.py" \
    || { echo "FAIL: remote bytes differ from the source"; fails=$((fails+1)); return 1; }
}
run; [ "$(cat "$T/remote/watch_bridge.hash" 2>/dev/null)" = "$H" ] && echo "ok: clean HEAD file is stamped $H" || { echo "FAIL: clean not stamped"; fails=$((fails+1)); }
echo "# local edit" >> "$T/repo/tools/watch-bridge/watch_bridge.py"; run
[ ! -e "$T/remote/watch_bridge.hash" ] && echo "ok: modified copy ships no stamp" || { echo "FAIL: modified copy stamped"; fails=$((fails+1)); }
git -C "$T/repo" checkout -q -- tools/watch-bridge/watch_bridge.py
git -C "$T/repo" rm -q --cached tools/watch-bridge/watch_bridge.py && git -C "$T/repo" -c user.email=t@t -c user.name=t commit -qm untrack
run; [ ! -e "$T/remote/watch_bridge.hash" ] && echo "ok: untracked copy ships no stamp" || { echo "FAIL: untracked copy stamped"; fails=$((fails+1)); }
# the realm_sigil package: only its own top-level *.py go (no dotfile, stray, cache or symlink), and the list is logged
P="$T/sigil/realm_sigil"; mkdir -p "$P/__pycache__"
echo 'X = 1' > "$P/__init__.py"; echo 'Y = 2' > "$P/handler.py"; echo 'KEY=fake' > "$P/.env.local"
echo stray > "$P/notes.txt"; echo junk > "$P/__pycache__/handler.cpython-312.pyc"; ln -s /etc/hostname "$P/link.py"
runpkg() { PATH="$1:$PATH" REALM_SIGIL_PY="$T/sigil" bash "$T/repo/tools/watch-bridge/deploy.sh" --host x >"$T/out" 2>&1; }
rm -rf "$T/remote/realm_sigil"; runpkg "$T/bin"
got=$(cd "$T/remote/realm_sigil" 2>/dev/null && ls -A | LC_ALL=C sort | tr '\n' ' ')
[ "$got" = "__init__.py handler.py " ] && echo "ok: only the package's *.py are shipped" || { echo "FAIL: shipped [$got]"; fails=$((fails+1)); }
logged=$(sed -n 's/^realm_sigil shipped: //p' "$T/out" | tr ' ' '\n' | LC_ALL=C sort | tr '\n' ' ')
[ "$logged" = "__init__.py handler.py " ] && echo "ok: the shipped list is logged" || { echo "FAIL: logged [$logged]: $(grep -i sigil "$T/out")"; fails=$((fails+1)); }
# a failed move of the new package puts the previous one back (never delete first)
echo 'OLD = 1' > "$T/remote/realm_sigil/__init__.py"
mkdir -p "$T/badmv"; cat > "$T/badmv/mv" <<'S'
#!/bin/sh
case "$*" in *realm_sigil.new*) exit 1;; esac
exec /bin/mv "$@"
S
chmod +x "$T/badmv/mv"; PATH="$T/badmv:$T/bin:$PATH" REALM_SIGIL_PY="$T/sigil" bash "$T/repo/tools/watch-bridge/deploy.sh" --host x >"$T/out" 2>&1
grep -q '^OLD = 1$' "$T/remote/realm_sigil/__init__.py" 2>/dev/null && [ ! -e "$T/remote/realm_sigil.old" ] \
  && echo "ok: a failed package move keeps the previous package" || { echo "FAIL: previous package lost: $(ls -A "$T/remote" | tr '\n' ' ')"; fails=$((fails+1)); }
grep -q 'realm_sigil not shipped' "$T/out" && echo "ok: the failed move is reported" || { echo "FAIL: failed move not reported"; fails=$((fails+1)); }
# a .old with no package beside it is the only copy (a crash between the two moves): a failed move must not delete it
only_old() { rm -rf "$T/remote/realm_sigil" "$T/remote/realm_sigil.old"; mkdir -p "$T/remote/realm_sigil.old"; echo 'OLD = 1' > "$T/remote/realm_sigil.old/__init__.py"; }
only_old; PATH="$T/badmv:$T/bin:$PATH" REALM_SIGIL_PY="$T/sigil" bash "$T/repo/tools/watch-bridge/deploy.sh" --host x >"$T/out" 2>&1
grep -q '^OLD = 1$' "$T/remote/realm_sigil/__init__.py" 2>/dev/null && [ ! -e "$T/remote/realm_sigil.old" ] \
  && echo "ok: an only-copy .old survives a failed move" || { echo "FAIL: only-copy .old lost: $(ls -A "$T/remote" | tr '\n' ' ')"; fails=$((fails+1)); }
only_old; runpkg "$T/bin"
grep -q '^X = 1$' "$T/remote/realm_sigil/__init__.py" 2>/dev/null && [ ! -e "$T/remote/realm_sigil.old" ] \
  && echo "ok: an only-copy .old is replaced by a good move" || { echo "FAIL: good move over an only-copy .old: $(ls -A "$T/remote" | tr '\n' ' ')"; fails=$((fails+1)); }
# a deploy stopped mid-stamp leaves no local temp: one EXIT trap covers the stamp too
REALGIT=$(command -v git); mkdir -p "$T/rt" "$T/killgit"
cat > "$T/killgit/git" <<S
#!/bin/sh
case " \$* " in *" hash-object "*) kill -TERM \$(ps -o ppid= -p \$PPID); sleep 2; exit 1;; esac
exec $REALGIT "\$@"
S
chmod +x "$T/killgit/git"
PATH="$T/killgit:$T/bin:$PATH" XDG_RUNTIME_DIR="$T/rt" REALM_SIGIL_PY="$T/none" bash "$T/repo/tools/watch-bridge/deploy.sh" --host x >"$T/out" 2>&1
left=$(ls -A "$T/rt" | tr '\n' ' ')
[ -z "$left" ] && echo "ok: a deploy stopped mid-stamp leaves no temp" || { echo "FAIL: temps left: [$left]"; fails=$((fails+1)); }
# one HEAD resolution: the blob is checked against, and the stamp derived from, the same commit (xreview r4)
n=$(grep -v '^\s*#' "$here/deploy.sh" | grep -cE 'git [^|]*rev-parse[^|]*HEAD')
[ "$n" = 1 ] && echo "ok: deploy.sh resolves HEAD once" || { echo "FAIL: deploy.sh resolves HEAD $n times"; fails=$((fails+1)); }
[ "$fails" = 0 ] && echo "ALL PASS" || { echo "$fails FAILED"; exit 1; }
