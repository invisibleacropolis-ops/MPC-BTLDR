#!/bin/sh
# The same device, with the workbench open on the USB-C port.
HERE="${AZ0X_SCRIPT_SRCDIR:-$(cd "$(dirname "$0")" && pwd)}/../01-PROTOSS"
AZ0X_SCRIPT_SRCDIR="$HERE" exec /bin/sh "$HERE/start.sh" workbench
