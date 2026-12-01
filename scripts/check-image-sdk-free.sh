#!/bin/sh
# Proves that a droidless build image holds nothing of Google's Android SDK (M7b D3(b), (c)).
#
#   scripts/check-image-sdk-free.sh <image>
#
# The image's configuration must set neither ANDROID_HOME nor ANDROID_SDK_ROOT, and its root file
# system, searched as root with no network, must hold no file and no directory named like a part
# of the SDK. The script first checks itself: an image built FROM <image> with an empty
# /opt/x/build-tools/36.0.0/aapt2 must fail the same scan, or the script fails.
set -eu

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    echo "usage: $0 <image>" >&2
    exit 64
fi
image=$1

# What the SDK ships: files (any kind but a directory) and directories, by name.
files='sdkmanager avdmanager aapt aapt2 d8 zipalign apksigner adb android.jar source.properties android-sdk-license'
dirs='cmdline-tools build-tools platform-tools platforms ndk'

# Prints what of the SDK <target> holds, one line each, and fails when it holds anything. It is
# called inside `if`, where `set -e` does not hold, so a docker that fails ends the script itself.
scan() {
    target=$1
    found=0
    env=$(docker image inspect --format '{{range .Config.Env}}{{println .}}{{end}}' "$target") || {
        echo "docker image inspect $target failed" >&2
        exit 2
    }
    for name in ANDROID_HOME ANDROID_SDK_ROOT; do
        if printf '%s\n' "$env" | grep -q "^$name="; then
            echo "$target: its configuration sets $name"
            found=1
        fi
    done

    # find / -xdev ( ! -type d ( -name f1 -o … ) -o -type d ( -name d1 -o … ) ) -print
    set -- '(' '!' -type d '('
    first=1
    for name in $files; do
        if [ "$first" -eq 0 ]; then set -- "$@" -o; fi
        set -- "$@" -name "$name"
        first=0
    done
    set -- "$@" ')' -o -type d '('
    first=1
    for name in $dirs; do
        if [ "$first" -eq 0 ]; then set -- "$@" -o; fi
        set -- "$@" -name "$name"
        first=0
    done
    set -- "$@" ')' ')' -print
    hits=$(docker run --rm --network none --user 0 --platform linux/amd64 \
        --entrypoint find "$target" / -xdev "$@") || {
        echo "find in $target failed" >&2
        exit 2
    }
    if [ -n "$hits" ]; then
        printf '%s\n' "$hits" | sed "s|^|$target: holds |"
        found=1
    fi
    return "$found"
}

# The self-test: a scan that passes an image holding build-tools/36.0.0/aapt2 proves nothing.
decoy="droidless-sdk-free-selftest:$$"
trap 'docker image rm -f "$decoy" >/dev/null 2>&1 || true' EXIT
printf 'FROM %s\nRUN mkdir -p /opt/x/build-tools/36.0.0 && touch /opt/x/build-tools/36.0.0/aapt2\n' \
    "$image" | docker build --quiet --platform linux/amd64 -t "$decoy" - >/dev/null
if scan "$decoy" >/dev/null; then
    echo "self-test failed: the scan passed $decoy, which holds /opt/x/build-tools/36.0.0/aapt2" >&2
    exit 1
fi
echo "self-test passed: the scan finds build-tools/36.0.0/aapt2 in $decoy"

if ! scan "$image"; then
    echo "$image holds a part of Google's Android SDK" >&2
    exit 1
fi
echo "$image holds nothing of Google's Android SDK"
