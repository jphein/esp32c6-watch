# hosts-env.sh: source this from a tool that needs a host name (never executed on its own).
#
# The public tree names no machine. A tool that talks to one reads its name from the environment:
#   BUILD_HOST       ssh name of the remote build host (tools/build-s3.sh, preflight --builder remotebuild, ota_push.sh)
#   OTA_SSH_HOST     ssh name of the host that serves the OTA image and can reach the broker (ota_push.sh, watchctl)
#   OTA_REMOTE_DIR   directory on that host the image is copied to (ota_push.sh)
#   BRIDGE_HOST      user@host the watch bridge is deployed to (tools/watch-bridge/deploy.sh)
# Set them in the shell, or put KEY=value lines in the gitignored tools/hosts.local.env (see hosts.example.env);
# a variable already in the environment wins over the file. A missing one is an error where it is used
# (`${VAR:?...}`), never a default that names a machine.
_hosts_file=${WATCH_HOSTS_FILE:-$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/hosts.local.env}
if [ -r "$_hosts_file" ]; then
  while IFS='=' read -r _k _v; do
    case $_k in ''|'#'*) continue ;; BUILD_HOST|OTA_SSH_HOST|OTA_REMOTE_DIR|BRIDGE_HOST) ;; *) continue ;; esac
    _v=${_v%$'\r'}; _v=${_v%\"}; _v=${_v#\"}
    [ -n "${!_k:-}" ] || export "$_k=$_v"
  done <"$_hosts_file"
fi
# A value that starts with `-` would be read by ssh/scp/rsync as an option (-oProxyCommand=...): refuse it, from the
# file or the environment, and leave the variable empty so the tool that needs it stops and names it.
for _k in BUILD_HOST OTA_SSH_HOST OTA_REMOTE_DIR BRIDGE_HOST; do
  case ${!_k:-} in -*) echo "hosts-env: refusing $_k: a host value may not start with '-'" >&2; export "$_k=" ;; esac
done
unset _hosts_file _k _v
