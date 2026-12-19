#!/bin/bash
# Run from the project root. Use a dummy screen and Xorg inputtest devices only.
set -eu
cc -Wall -Wextra -Werror tests/xshape.c -lX11 -lXext -o target/xshape
cc -Wall -Wextra -Werror -Itarget/xorg/usr/include/xorg -I/usr/include/xorg tests/xorg-input.c -o target/xorg-input
prefix=()
if [ -x target/xorg/usr/lib/Xorg ]; then
    prefix=(--overlay-src /usr --overlay-src "$PWD/target/xorg/usr" --tmp-overlay /usr)
fi
exec timeout 20 bwrap --ro-bind / / "${prefix[@]}" \
    --tmpfs /tmp --tmpfs /run --tmpfs /etc/X11 \
    --ro-bind "$PWD/tests/xorg.conf" /etc/X11/xorg.conf \
    --dev /dev --proc /proc --unshare-pid --unshare-net --die-with-parent --new-session \
    --setenv HOME /tmp --setenv XDG_RUNTIME_DIR /tmp --setenv XDG_SESSION_TYPE x11 \
    --unsetenv DBUS_SESSION_BUS_ADDRESS --unsetenv WAYLAND_DISPLAY --unsetenv XAUTHORITY \
    --setenv DISPLAY :77 --setenv GDK_BACKEND x11 \
    --setenv PATH "$PWD/target/desktop/usr/bin:/usr/bin" \
    --setenv LD_LIBRARY_PATH "$PWD/target/desktop/usr/lib" bash -ec '
    touch /tmp/isolated-overlay-test
    /usr/lib/Xorg :77 -noreset -nolisten tcp >/tmp/server 2>&1 &
    for i in {1..50}; do
        [ -S /tmp/stylus ] && [ -S /tmp/touch ] && break
        sleep .1
    done
    test -S /tmp/stylus && test -S /tmp/touch || { tail /tmp/server; exit 1; }
    xcompmgr -n &
    python3 tests/passive.py --xorg
'
