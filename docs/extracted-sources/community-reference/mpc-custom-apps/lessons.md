# Starting an alternate OS: what we learned

Read this before you write a new alternate OS (or a new version of one) for an MPC standalone device. It is the
short list of things that cost us time, in the order you will meet them. Facts are for the **MPC Live III, MPC OS
3.10.1, Developer Mode** unless a line says otherwise. Other devices are untested.

Detail lives elsewhere: [how-it-works](how-it-works.md), [findings](findings.md) (measurements),
[surface/live3.md](../surface/live3.md) (panel messages), [recovery](recovery.md), [app-structure](app-structure.md),
[launcher/](../launcher/).

## 1. Ground rules

1. **Never leave the device without MPC.** Run every app through the launcher (`mpc-launch start APP SECONDS`):
   self-test first, a time limit, and systemd starts MPC again however the app ends. Test unattended with a limit;
   drop the limit only for an app you trust.
2. **Nothing in MPC is changed.** An app only runs while MPC is stopped; a normal boot is stock MPC.
3. **One owner at a time.** Screen, sound card and panel MIDI belong to one program. Anything else that logs in
   and starts MPC (a second tool, a script, a person) takes the hardware from under your app. Keep other tools off
   the device during a test.
4. **The user's data is not test data.** Use a copy of a project, back up first, and say what a test changed.
5. **Every app carries the remote add-in** (the launcher preloads it). It is how you see and drive the device from
   a computer; without it you are blind.

## 2. Bring-up order that worked

Do these in order; each step is checkable on its own.

1. Stop MPC, start MPC (`systemctl stop|start acvs`) from a script you trust. Write the recovery path first.
2. Screen: DRM, not `/dev/fb0`. Draw a coloured square, check the orientation (portrait panel, landscape UI).
3. Touch: open by device name (the event number changes), map raw to landscape, check both axes with a diagonal.
4. Sound: ALSA card `hw:III`, 44,100 Hz only. No amplifier or codec setup needed.
5. Panel input: raw MIDI on the Public port (pads, buttons, wheel).
6. **Panel handshake, then lights, then Q-Links** (section 4). This is the step that looks done long before it is.
7. Only then the application on top.

Have a self-test that runs without the hardware and exits non-zero; the launcher runs it before it stops MPC.

## 3. Hardware facts worth knowing early

- Panel is USB `09e8:0058` (model byte `0x58`); ALSA card `III`, raw MIDI `hw:0,0,0` Public, `hw:0,0,1` Private,
  plus DIN A/B. Open Public and Private both and treat both as panel ports.
- Screen: connector DSI-1, 800x1280@60 portrait; landscape `(x, y)` is drawn at portrait `(y, 1279 - x)`.
  Touch is raw 0..2047 on both axes (landscape X = (2047 - raw_y) * 1280 / 2048, Y = raw_x * 800 / 2048).
- A late reader of the touch device gets no value for multitouch axes from `EVIOCGABS`; read slot 0 with
  `EVIOCGMTSLOTS`.
- Sound: 30 outputs, 26 inputs, S32_LE. 128-frame periods, three periods, ran with no xruns.
- `/dev/uinput` does not exist on 3.10.1 (no synthetic keyboard); `/` is read-only (dm-verity) and `/etc` has no
  writable layer. Anything MPC-side that normally goes in `/etc` goes in `/run` and is gone at reboot, unless
  something restores it. `/data` and `/nvme` persist.
- BusyBox userland: no `head -n`, `pkill`, brace expansion, `python`, `curl`, sparse `tar`.
- MPC's skin cache (`/var/tmp/filmstrips`) grows without limit; clear it with MPC stopped.
- After MPC stops, `az0x-splash` may still hold the display. A tool that asks it to keep the screen (the default
  of `az0x-splashctl show-image`) leaves it as DRM master and `acvs` then crash-loops with "Failed to initialise
  display". Recovery: `az0x-splashctl drop-display; systemctl reset-failed acvs; systemctl start acvs`.

## 4. The panel: handshake before start-up (the big one)

With MPC stopped the panel is still bound to MPC's last session. A program that replays MPC's start-up straight
away gets lights and buttons but **a half-configured panel**: the four Q-Links (CC 16-19) send **absolute
positions 0..127** instead of relative steps, and the panel never answers MPC's config read (`6B`). Every symptom
looks like an input-decoding bug: a short turn jumps to full scale and never comes back. It is not. The start-up
went out too early.

How MPC (and now we) do it:

1. Send the heartbeat `F0 47 00 58 52 00 04 c1 c2 c3 c4 F7` (four challenge bytes of your choice) on Public. Repeat
   every second until accepted, then every 3 s.
2. The panel answers `F0 47 7F 58 53 00 05 c1 c2 c3 c4 S F7`. `S` = **2**: this host was just accepted. **1**: still
   ours. **0**: still bound to the previous host (the reply then echoes **MPC's** challenge, not yours). It takes
   about 9 s after MPC stops to go from 0 to 2.
3. Send the 725-byte, 15-message start-up (one sysex at a time, 3 ms apart) only **after** `S` = 2 (or 1 when you
   have not been accepted before). Send it again after a later `S` = 2; then resend every light.
4. After a proper start-up the Q-Links are **relative** (1..3 clockwise, `0x7D`..`0x7F` anticlockwise, no end stops).
   The wheel (CC 100) is relative either way, which is why it hid the problem.
5. Until the start-up is done, drop Q-Link turns. A position read as a step is a jump.
6. Keep a fallback (we use 20 s) so the lights still come up if no reply ever arrives.

Measured 2026-12-01: after the fix, every Q-Link message logged from hand turns (213 in one run) was a step (1, 2, 125..127).

Related: the app's pad and step lights are not wasted by the late start; they are simply resent on acceptance.

## 5. Things that look like bugs and are not

| Symptom | Actual cause |
| --- | --- |
| Q-Link jumps to full on a short turn | start-up sent before the panel accepted the host (section 4) |
| Remote `turn_knob` works but real knobs do not | the remote injects steps; the real panel sent positions. A remote pass proves nothing about the hardware path |
| Transport lights (PLAY, REC, STOP, OVERDUB) stay dark | they light on their own CC numbers, not their note numbers (surface/live3.md) |
| MAIN never lights | no light message is known; MPC sends nothing for it |
| A hardware test is spoiled halfway | another login started MPC (rule 3), or the device's Wi-Fi dropped; the app keeps running and the time limit restores MPC |
| Everything on the card is slow after many restarts | filmstrip cache (section 3) |
| App starts, screen black, MPC will not start | display still held by the splash process (section 3) |

## 6. Working method

- **Look at stock MPC first.** Capture what MPC itself sends and reads (preload a small library into MPC that logs
  `snd_rawmidi_read` / `write`) and compare byte for byte with your app. The Q-Link and the transport-light problems were both
  answered by a stock capture. Before deriving anything, search your other projects for the same device: the
  Q-Link answer was already in a capture made weeks earlier.
- **Log what arrives, with its port.** Keep a ring of raw panel packets that you can read over the control socket
  (`--ctl surface-log`), including which port each came from. Our first Q-Link log had no port column, so we could
  not tell Public from Private.
- **Test the real path, then the remote path.** Remote taps and injected knob turns are for repeatable checks of
  your UI logic. Anything about the hardware path (panel, audio, touch) is only proven by hand on the device.
- **One fix, one hand test.** The user presses and looks; you read logs. Do not loop on screenshots.
- **Ask before anything that restarts MPC or reboots**, except launcher runs with a time limit.
- **Build reproducibly.** arm64 builds run in Docker under QEMU (`binfmt` must be registered again after every WSL
  restart). Docker writes root-owned files; copy through a container. When a fix lives in a base-layer fork that
  the app pulls in as a submodule, build with the fork mounted over the submodule until it is committed and the
  submodule is moved, or the build silently uses the old code.
- **Do not edit sources while a build runs.** A file compiled just before an edit can get an object newer than the edited
  source, so `make` keeps it: the binary then lacks the change with no error. If a change seems to do nothing, `touch` the
  edited files and build again (we lost an hour to a large page that was never called).
- **Check the installed binary.** After install, compare checksums on the device with the build.
- **Do not `pkill -f` on the host**: it matched the working shell once.
- **Keep one handoff file** for the next session: where things stand, repos, device state, rules, the next step.

## 7. Designing the app layer

What we found while putting a 1280 x 800 interface on a 320 x 240 sequencer (Melodee):

- Keep a clean line between the **hardware layer** (screen, touch, sound, panel; AGPL in sample-base) and the
  **application** on top. The Live III work sits in the base layer, so a second app reuses it.
- **Do not show the old UI scaled up as a fallback and then forget it.** Our shell draws the original small page 2.25
  times larger for any page without a large version. It made the first release quick, but every held key (Shift,
  Erase, Seq) swapped the large page for it. List the pages with no large version from day one, and decide what
  holding Shift does on each of the large ones before you write them.
- **Held keys are modifiers, not new screens.** A held Shift should change the labels of the soft keys and Q cards
  (and make a finer turn), not the page.
- A control that moves a value must **take over** from where the value is (pickup or scaled takeover) so a page
  change does not make the value jump. Relative knobs need no takeover; absolute ones do.
- Touch is read on one thread and acted on from the MIDI thread; set small atomics each frame that say what is
  tappable, and keep hit-testing pure.
- A skin or plug-in page can own Shift and Erase (fine turn, clear a lock); other pages should not lose them.

## 8. Open questions (not yet tested)

- Whether MPC asks "run autorun?" at power-on with a drive already in (a stick as a boot key).
- Light for MAIN; the other devices (Live II, One, X, Key, Sample, Force) are in the launcher's table, untested.
- Headphone and speaker routing among the card's 30 outputs.
- A start route that needs no drive: a tile in MPC's MENU or a button combination.

## 9. Checklist for a new alternate OS

- [ ] Recovery path written and tried (`docs/recovery.md`), launcher installed, a time-limited run restores MPC.
- [ ] Self-test that runs without hardware; run by the launcher before MPC stops.
- [ ] Screen orientation, touch mapping and sound verified with a probe, not assumed.
- [ ] Heartbeat, wait for state 2/1, then start-up, then lights; resend lights on re-acceptance.
- [ ] Q-Links read as relative steps only after the start-up; a hand test turning each one slowly, quickly and with
      Shift.
- [ ] Raw panel packet log with ports available over the control socket.
- [ ] Remote add-in loaded; screenshot and tap work with the app up.
- [ ] Checksums compared after every install; one hand test per fix.
- [ ] A handoff note kept up to date.
