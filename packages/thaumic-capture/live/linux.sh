#!/bin/bash
# Runs a command beside a sound server of its own, which has no sound card and
# reaches no speaker:
#
#   linux.sh <pulseaudio|wireplumber|pipewire-media-session> <folder> <command...>
#
# The folder is new or empty. It takes the server's socket, state and logs. The
# command finds the server's name in THAUMIC_TEST_PULSE_SERVER, and nothing
# else: the live tests refuse to run without it, so they never reach the sound
# of a desktop.
#
# The command can write orders to the file that is named in
# THAUMIC_TEST_SERVER_ORDERS, a line each. "stop" and "start" are for what answers
# the clients, which with PipeWire is only `pipewire-pulse`. "stop all" and "start
# all" are for PipeWire and the session manager too. An output named
# "thaumic-lasting" is there again afterwards, as muted as the system leaves it.
# "hold" has what answers the clients stand still, until "go on".
set -euo pipefail

if [ -z "${THAUMIC_TEST_BUS:-}" ]; then
    # Nothing of the desktop around us, if there is one.
    unset PULSE_SERVER PULSE_RUNTIME_PATH PULSE_COOKIE PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR
    unset DBUS_SESSION_BUS_ADDRESS DISPLAY WAYLAND_DISPLAY
    mkdir -p "$2"
    folder=$(realpath "$2")
    export HOME=$folder/home XDG_RUNTIME_DIR=$folder/run
    export XDG_CONFIG_HOME=$HOME/.config XDG_STATE_HOME=$HOME/.local/state
    mkdir -p "$XDG_CONFIG_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR/pulse"
    chmod 700 "$XDG_RUNTIME_DIR" "$XDG_RUNTIME_DIR/pulse"
    # Both systems name themselves on the session bus, and WirePlumber wants it.
    THAUMIC_TEST_BUS=1 exec dbus-run-session -- "$0" "$1" "$folder" "${@:3}"
fi

manager=$1 folder=$2
shift 2

started=()
# Stops the given processes, also those that stand still.
stop() {
    kill "$@" 2>/dev/null || true
    kill -CONT "$@" 2>/dev/null || true
    wait "$@" 2>/dev/null || true
}
trap 'stop "${started[@]}"' EXIT

start() {
    "$@" >>"$folder/$(basename "$1").log" 2>&1 &
    started+=($!)
}

# Runs `beneath` and `server`, as a child of its own that carries out the orders.
# The one that `server` starts is the last of them.
serve() {
    mkfifo "$folder/orders"
    (
        # It is opened for both, so that it does not end with a writer.
        exec 3<>"$folder/orders"
        started=()
        trap 'stop "${started[@]}"; exit' TERM
        beneath
        server
        while read -r order <&3; do
            case $order in
            stop) stop "${started[-1]}" && unset 'started[-1]' ;;
            start) server ;;
            "stop all") stop "${started[@]}" && started=() ;;
            "start all") beneath && server ;;
            hold) kill -STOP "${started[-1]}" ;;
            "go on") kill -CONT "${started[-1]}" ;;
            esac
        done
    ) &
    started+=($!)
}

socket=$XDG_RUNTIME_DIR/pulse/native
if [ "$manager" = pulseaudio ]; then
    outputs=(-L "module-null-sink sink_name=thaumic-lasting")
    if [ -n "${THAUMIC_TEST_PORTS_MODULE:-}" ]; then
        outputs+=(-L "module-null-sink sink_name=thaumic-two-ports")
        outputs+=(-L "$THAUMIC_TEST_PORTS_MODULE thaumic-two-ports")
    fi
    beneath() { :; }
    # Its default modules, without those that look for sound cards.
    server() {
        start pulseaudio -n --daemonize=no --exit-idle-time=-1 --use-pid-file=no --log-level=info \
            -L module-device-restore -L module-stream-restore -L module-card-restore \
            -L module-default-device-restore -L module-rescue-streams "${outputs[@]}" \
            -L module-always-sink -L module-suspend-on-idle \
            -L "module-native-protocol-unix socket=$socket"
    }
else
    # As a desktop starts them, with their own settings. WirePlumber 0.4 ends
    # when it cannot watch systemd's logins, and a container has none.
    mkdir -p /run/systemd/{seats,sessions,users,machines} 2>/dev/null || true
    if [ "$manager" = pipewire-media-session ]; then
        # A desktop has it look after sound with a file named "with-pulseaudio".
        # That also loads what looks for sound cards, which crashes without
        # /dev/snd, so this names the others.
        export MEDIA_SESSION_CONFIG_DIR=$folder/media-session.d
        cp -r /usr/share/pipewire/media-session.d "$MEDIA_SESSION_CONFIG_DIR"
        sed -i 's/^ *default = \[/& metadata default-nodes restore-stream streams-follow-default/' \
            "$MEDIA_SESSION_CONFIG_DIR/media-session.conf"
    fi
    mkdir -p "$XDG_CONFIG_HOME/pipewire/pipewire.conf.d"
    cat >"$XDG_CONFIG_HOME/pipewire/pipewire.conf.d/lasting.conf" <<END
context.objects = [
    { factory = adapter args = {
        factory.name = support.null-audio-sink node.name = thaumic-lasting
        media.class = Audio/Sink audio.position = [ FL FR ] monitor.channel-volumes = false
    } }
]
END
    beneath() {
        # The last one may have left it behind.
        rm -f "$XDG_RUNTIME_DIR/pipewire-0"
        start pipewire
        until [ -S "$XDG_RUNTIME_DIR/pipewire-0" ]; do sleep 0.1; done
        start "$manager"
    }
    server() { start pipewire-pulse; }
fi
serve

export THAUMIC_TEST_SERVER_ORDERS=$folder/orders
export THAUMIC_TEST_PULSE_SERVER=unix:$socket
for _ in $(seq 100); do
    if PULSE_SERVER=$THAUMIC_TEST_PULSE_SERVER pactl info >"$folder/server.txt" 2>&1; then
        grep '^Server ' "$folder/server.txt"
        "$@"
        exit
    fi
    sleep 0.1
done
echo "The sound server did not start:" >&2
tail -n 50 "$folder"/*.log "$folder/server.txt" >&2
exit 1
