#!/bin/sh
# Hello Launcher: the smallest useful MPC launcher.
#
# MPC runs this as "/bin/sh launch.sh" when the launcher's tile is pressed in
# the mode menu. It appends a line to hello.log in the launcher's own folder,
# so that you can see that it ran, when, and with what.
#
# Keep to POSIX sh: the "#!" line is not what picks the interpreter.

# The launcher's folder. MPC sets AZ0X_SCRIPT_SRCDIR to it on standalone
# products, and it is also the working directory.
dir="${AZ0X_SCRIPT_SRCDIR:-$(pwd)}"

log="$dir/hello.log"

# The drive may be read-only: fall back to somewhere that can be written.
if ! touch "$log" 2>/dev/null; then
    log="/tmp/hello-launcher.log"
fi

{
    echo "---- Hello from an MPC launcher: $(date)"
    echo "folder:  $dir"
    echo "cwd:     $(pwd)"
    echo "user:    $(id -un 2>/dev/null || id -u)"
    echo "machine: $(uname -m)"
} >> "$log" 2>&1

exit 0
