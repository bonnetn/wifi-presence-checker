#!/bin/sh

set -eu

TARGET="aarch64-unknown-linux-musl"
DEFAULT_LISTEN="127.0.0.1:8080"
REMOTE_BINARY="/usr/bin/wifi-presence-server"
REMOTE_CONFIG="/etc/config/wifi_presence"
REMOTE_INIT="/etc/init.d/wifi-presence-server"

router="${ROUTER:-}"
listen="${LISTEN:-$DEFAULT_LISTEN}"
tracked_macs=""

usage() {
    cat <<'EOF'
Usage:
  scripts/install-router.sh [options]

Options:
  --router HOST                 SSH host (required; may be set with ROUTER)
  --listen ADDRESS              Listen address (default: 127.0.0.1:8080)
  --track-mac MAC               MAC address to track; repeat for multiple clients
  -h, --help                    Show this help

Environment:
  ROUTER                        Overrides the default SSH host
  LISTEN                        Overrides the default listen address

Example:
  scripts/install-router.sh \
    --track-mac aa:bb:cc:dd:ee:01 \
    --track-mac aa:bb:cc:dd:ee:02
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --router)
            [ "$#" -ge 2 ] || { echo "--router requires a value" >&2; exit 2; }
            router="$2"
            shift 2
            ;;
        --listen)
            [ "$#" -ge 2 ] || { echo "--listen requires a value" >&2; exit 2; }
            listen="$2"
            shift 2
            ;;
        --track-mac)
            [ "$#" -ge 2 ] || { echo "--track-mac requires a value" >&2; exit 2; }
            case "$2" in
                *[!0-9A-Fa-f:]*|*:*:*:*:*:*:*:*:*:*:*:*)
                    echo "invalid MAC address: $2" >&2
                    exit 2
                    ;;
            esac
            tracked_macs="$tracked_macs$2
"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

[ -n "$tracked_macs" ] || {
    echo "at least one --track-mac is required" >&2
    exit 2
}

[ -n "$router" ] || {
    echo "--router or ROUTER is required" >&2
    exit 2
}

command -v cargo >/dev/null 2>&1 || { echo "cargo is required" >&2; exit 1; }
command -v cargo-zigbuild >/dev/null 2>&1 || {
    echo "cargo-zigbuild is required; install it with: cargo install cargo-zigbuild --locked" >&2
    exit 1
}
command -v ssh >/dev/null 2>&1 || { echo "ssh is required" >&2; exit 1; }
command -v scp >/dev/null 2>&1 || { echo "scp is required" >&2; exit 1; }

project_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
build_dir=$(mktemp -d "${TMPDIR:-/tmp}/wifi-presence-build.XXXXXX")
cleanup() {
    rm -rf "$build_dir"
}
trap cleanup EXIT HUP INT TERM

echo "Building $TARGET release binary..."
(cd "$project_dir" && cargo zigbuild --locked --release --target "$TARGET" --target-dir "$build_dir")

binary="$build_dir/$TARGET/release/wifi-presence-server"
[ -x "$binary" ] || {
    echo "build succeeded but binary was not found at $binary" >&2
    exit 1
}

echo "Checking SSH access to $router..."
ssh "$router" true

echo "Copying binary to $router..."
scp -O "$binary" "$router:/tmp/wifi-presence-server.new"

echo "Installing binary and service configuration..."
ssh "$router" "cp /tmp/wifi-presence-server.new '$REMOTE_BINARY.new' && chmod 0755 '$REMOTE_BINARY.new' && mv -f '$REMOTE_BINARY.new' '$REMOTE_BINARY' && rm -f /tmp/wifi-presence-server.new"

ssh "$router" "cat > '$REMOTE_CONFIG'" <<EOF
config wifi_presence 'main'
    option enabled '1'
    option listen '$listen'
    option ubus '/bin/ubus'
    option command_timeout_milliseconds '1000'
    option log_level 'info'
$(printf '%s' "$tracked_macs" | sed "s/^/    list track_mac '/; s/$/'/")
EOF

ssh "$router" "cat > '$REMOTE_INIT'" <<'EOF'
#!/bin/sh /etc/rc.common

START=95
USE_PROCD=1

PROG=/usr/bin/wifi-presence-server

add_mac() {
    procd_append_param command --track-mac "$1"
}

start_service() {
    config_load wifi_presence
    config_get enabled main enabled '1'
    [ "$enabled" = '1' ] || return 0

    config_get listen main listen '127.0.0.1:8080'
    config_get ubus main ubus '/bin/ubus'
    config_get timeout main command_timeout_milliseconds '1000'
    config_get log_level main log_level 'info'

    procd_open_instance
    procd_set_param command "$PROG"
    procd_append_param command --listen "$listen"
    procd_append_param command --ubus "$ubus"
    procd_append_param command --command-timeout-milliseconds "$timeout"
    procd_append_param command --log-level "$log_level"
    config_list_foreach main track_mac add_mac
    procd_set_param respawn 3600 5 5
    procd_set_param stdout 1
    procd_set_param stderr 1
    procd_close_instance
}

service_triggers() {
    procd_add_reload_trigger wifi_presence
}
EOF

ssh "$router" "chmod 0755 '$REMOTE_INIT' && '$REMOTE_INIT' enable && '$REMOTE_INIT' restart"

echo "Service installed and restarted on $router."
echo "Check status with: ssh $router '$REMOTE_INIT status'"
echo "View logs with:   ssh $router 'logread -e wifi-presence-server'"
