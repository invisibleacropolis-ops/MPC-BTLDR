# Enabling launchers

Launchers are a **beta enhancement**. They are looked for, and shown in the mode menu, only while
both of these preferences are on:

| Preference | Where | Default |
| --- | --- | --- |
| **Enable Enhancements** | Preferences > Enhancements, under the heading "Enhancements (Beta)" | Off |
| **Launchers** | Preferences > Enhancements | On |

So on a product that has the feature, switching on **Enable Enhancements** is all that is needed;
the **Launchers** box is already ticked. Un-tick it to keep the other enhancements without
launchers.

Both settings are saved with MPC's preferences and restored at start-up.

## What the user sees

Switching on **Enable Enhancements** shows a warning that must be accepted:

> **Important note: Beta enhancements**
>
> The enhancements in this section are "beta" features, provided for test purposes.
>
> Enabling these enhancements may make your product unstable, so please use them carefully.
>
> Please read the important information beside each item for further details.

**Cancel** leaves enhancements off.

The information shown beside the **Launchers** preference reads:

> Adds a page to the mode menu with a button for each launcher found in the "Launchers" folder on
> the internal drive or an attached drive.
>
> Pressing a launcher's button runs the script or program that it contains, with the same rights
> as the product itself. It can change or delete system files, project data and the contents of
> attached drives, and can stop the product working or stop it starting.
>
> Launchers are not tested or supported by inMusic. Only use launchers, and drives containing
> them, that come from a source you trust.
>
> Save your work before using one.

## Effect of switching off

When either preference is switched off, all launcher pages disappear from the mode menu and MPC
stops scanning for launchers. Launchers that are already running are not stopped.

## Checking that it works

1. Enable enhancements as above.
2. Put a known-good launcher (for example
   [`examples/hello-launcher`](../examples/hello-launcher/)) in a `Launchers` folder in the root
   of a drive, and connect the drive.
3. Open the mode menu and move to the page after the last page of modes.

If the page or tile is missing, see the checklist in
[launcher-format.md](launcher-format.md#parser-tolerance): an invalid launcher is ignored without
any message.
