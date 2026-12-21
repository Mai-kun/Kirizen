#!/usr/bin/env bash
# A private X server, HOME, session bus and no sound socket. Nothing touches
# the ambient display, clipboard, global shortcuts, autostart or microphone.
set -euo pipefail
umask 077
size=1280x800x24
if [[ " $* " == *" --setup-scale "* ]]; then size=1600x1000x24; fi
profile=$(mktemp -d)
trap 'rm -rf -- "$profile"' EXIT
env -i HOME="$profile" PATH=/usr/bin:/bin LANG=C.UTF-8 GDK_BACKEND=x11 \
  XDG_CONFIG_HOME="$profile/config" XDG_RUNTIME_DIR="$profile" XDG_DATA_HOME="$profile/data" \
  GSETTINGS_BACKEND=memory XDG_SESSION_TYPE=x11 NO_AT_BRIDGE=1 \
  PULSE_SERVER="unix:$profile/no-audio" KZ_XVFB=1 \
  dbus-run-session -- xvfb-run -a -s "-screen 0 $size -nolisten tcp -noreset" \
  python3 -u linux/smoke.py "$@"
