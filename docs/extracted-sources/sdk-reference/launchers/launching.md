# How a launcher is run

## In the mode menu

With the feature [enabled](enabling.md) and at least one valid launcher found, the touch screen's
mode menu gains one or more extra pages after the pages of modes. Each launcher is a tile on those
pages: its [`button.png`](launcher-format.md#tile-buttonpng) with its name beneath. With no valid
launchers there are no extra pages.

Pressing a tile starts the launcher immediately. There is no confirmation prompt.

## What MPC does when a tile is pressed

1. Checks again that the file to run still exists and is still inside the launcher's folder with
   no symbolic link on the way (the drive may have changed since the scan).
2. If the file is not a `.sh` script, checks that it has execute permission.
3. Starts it in a new process, fully detached from MPC.
4. If it was started: closes the mode menu. If it could not be started: shows an
   [error message](#failure).

MPC does **not** wait for the launcher, read its output, look at its exit status, or tell the user
when it finishes. MPC itself keeps running exactly as before: audio, sequencer and UI are not
paused, and the current mode does not change.

Each press starts a new, independent instance; MPC does not check whether a previous instance is
still running. Guard against this in the launcher (a lock file, for instance) if it matters.

## The process

The launcher is started in a transient systemd unit of its own, separate from the MPC
application's. The command MPC runs is:

```
/usr/bin/systemd-run --collect
    --property=WorkingDirectory=<launcher folder>
    --setenv=AZ0X_SCRIPT_SRCDIR=<launcher folder>
    /bin/sh <absolute path of file>          # when the file name ends .sh
    <absolute path of file>                  # otherwise
```

| Aspect | Value |
| --- | --- |
| Arguments | None. A script gets no positional parameters; an executable gets only `argv[0]`, its own absolute path. |
| Working directory | The launcher's folder (the one holding `launcher.json`), even when the file to run is in a sub-folder. |
| Environment | `AZ0X_SCRIPT_SRCDIR` is set to the absolute path of the launcher's folder. The variable's name is fixed: use it exactly as written, including the digit zero in `AZ0X`. Nothing else is passed by MPC; the process does not inherit the MPC application's environment. `PATH` is the standard system path, `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin`. `HOME` and `USER` are not set. |
| Shell | `.sh` files are run by `/bin/sh`, which is the BusyBox `ash` shell: write portable POSIX `sh` and do not rely on `bash` features. The script's `#!` line is not used and the file needs no execute permission. |
| Privileges | The same as the MPC application itself, which runs as the system administrator (`root`) user. A launcher can change or delete system files, project data and the contents of attached drives. |
| Lifetime | Independent of MPC. The launcher keeps running if it stops or restarts the MPC application, or if MPC exits for any other reason. |
| Standard input/output | Not connected to MPC. Anything the launcher prints goes to the system log, which users cannot see and which is cleared when the unit powers off. Write your own log file, for example in the launcher's folder. |
| Unit name | Not specified by MPC (systemd assigns one). `--collect` means the unit is cleaned up when it ends, whether it succeeded or failed. |

The [`shutdown`](../examples/shutdown/) and [`updater`](../examples/updater/) examples call
`poweroff` and `reboot update` directly, so they rely on a launcher being allowed to power off and
restart the unit.

The MPC system is deliberately minimal, to keep its disk requirements low. Standard BusyBox
utilities and the system's `systemctl` and `journalctl` are available. Python, `bash` and `curl`
are not, and BusyBox `wget` cannot be relied on for HTTPS. If a launcher needs anything else, ship
it in the launcher's folder.

The set of BusyBox commands can differ between models. To see what a unit has, run
`busybox --list` from a launcher and write the output to a file; a script should check for any
command beyond the basics (`command -v wget`) before using it.

A non-`.sh` entry point must have execute permission where it is. Unlike for plugins, MPC does not
remount a drive to allow execution, so on a drive mounted without it such a launcher does not
run. A `.sh` entry point avoids the question, as scripts do not need execute permission.

### User interface

A launcher gets no window, screen area or input from MPC, and MPC provides no way for it to report
progress or a result. The MPC application continues to own the screen and controls while the
launcher runs.

A launcher cannot draw on the screen or change what MPC shows while MPC is running. It can:

- run in the background while the user carries on in MPC;
- shut the unit down or restart it, as the [`shutdown`](../examples/shutdown/) and
  [`updater`](../examples/updater/) examples do;
- stop the MPC application, and then run another program in its place.

### Stopping the MPC application

On standalone MPC the application is the systemd service `acvs`. Stop it with:

```sh
sync
systemctl stop acvs
```

- Use `systemctl stop`, not `kill`. The service is set to restart whenever the application exits, so
  killing the process only brings MPC back.
- MPC exits at once without saving anything. Unsaved changes to the project are lost, so tell the user
  to save before using a launcher that does this. MPC does not treat the exit as a crash when it next
  starts.
- `sync` first, so that anything still to be written to a drive reaches it.
- The launcher keeps running, because it is in a systemd unit of its own.
- While MPC is stopped, the screen and controls are free for another program to use.

To bring MPC back, start the service again, or restart the unit:

```sh
systemctl start acvs
```

## Failure

If the launcher cannot be started, the mode menu stays open and MPC shows a warning titled
**Launcher**:

> "*name*" could not be started.
>
> Check that its drive is still connected, and that the file named in its launcher.json is there.

with a single **OK** button. This happens when:

- the file to run no longer exists (drive removed, file deleted);
- the file is now outside the folder or reached through a symbolic link;
- the file is not a `.sh` script and has no execute permission;
- the system could not start the process.

"Started" means only that the process (the systemd unit) was created. A script that
starts and then fails, exits non-zero or crashes produces **no** message; as far as MPC is
concerned it was launched, and the mode menu closes.

## Writing a robust launcher

- Use `"$AZ0X_SCRIPT_SRCDIR"` (falling back to the working directory) to find your files.
- Keep the entry point a POSIX `sh` script with Unix (LF) line endings. A script saved with
  Windows (CRLF) line endings will misbehave, as `sh` treats the carriage return as part of each
  line's last word.
- Log to a file; nobody sees standard output.
- The launcher's drive may be read-only, or be removed while the launcher runs.
- Expect to be started more than once at a time.
- Tell users to save their work first: a launcher runs alongside a live MPC session with full
  rights.
