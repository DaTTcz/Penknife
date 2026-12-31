#!/bin/sh
# Po instalaci i odebrání balíčku: platí hned, i pro už připojený plotr.
# V kontejneru udev neběží, instalace kvůli tomu nesmí selhat.
if command -v udevadm > /dev/null 2>&1; then
    udevadm control --reload > /dev/null 2>&1 || true
    udevadm trigger --action=change --subsystem-match=usbmisc > /dev/null 2>&1 || true
fi
exit 0
