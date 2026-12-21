# Downloaded Official GPL Archives (`docs/downloads/gpl-archives/`)

These official open-source archives were fetched directly from [`inmusic-software/az0x-open-source`](https://github.com/inmusic-software/az0x-open-source/tree/mpc-g2/3.10) (branch `mpc-g2/3.10`) via GitHub Git LFS.

> **Git / GitHub Note:** `docs/downloads/gpl-archives/*.tar.xz` is listed in the root `.gitignore` because `linux-imb-6.18.44+git-r0-patched.tar.xz` (`152 MiB`) exceeds GitHub's 100 MiB file size limit. All critical MPC One (Gen 2) source files (device trees, kernel defconfig, U-Boot board files, audio/control-surface drivers) have been extracted into [`../extracted-sources/`](../extracted-sources/) so they are lightweight and directly browsable/committable, and any teammate can re-download the full `.tar.xz` archives at any time using [`../scripts/fetch-gpl-sources.sh`](../scripts/fetch-gpl-sources.sh).

## Inventory & SHA-256 Checksums

| Archive | Size | SHA-256 (Git LFS OID) | Contents |
| --- | --- | --- | --- |
| `linux-imb-6.18.44+git-r0-patched.tar.xz` | `159,720,512 B` (~152.3 MiB) | `c0a42fadf73820e5be73e8db882ae07c18beba26f1e42be6bfd60896e24f66d9` | Complete Linux `6.18.44` (`PREEMPT_RT`) kernel source with all inMusic AZ04/AZ04B DTS & drivers (`rk3588s-az04b-acva3.dts`, `inmusic-az04.c`, `inmusic-cs.c`, `az04_defconfig`). |
| `u-boot-imb-1_v2026.07-inmusic-20260721-r0-patched.tar.xz` | `29,994,208 B` (~28.6 MiB) | `f46fc8a23d06dbe0456aadbf21e0d2bf4fd7024de77533cca18921e26a601a0d` | Complete U-Boot `v2026.07-inmusic` bootloader source (`board/inmusic/az04/`, `az04.h`, `az04_acva3.cfg`, `az0x-akai-keys.dtsi`, `imb_optee_client.c`). |
| `libubootenv-0.3.5-r0-patched.tar.xz` | `61,932 B` (~60.5 KiB) | `ba08488dbbbaa0ec762e4dd17615a2f5d0d50b69cc65a9b9650030270856544c` | Userspace library & `fw_printenv` tools for U-Boot environment partitions (`env1`/`env2`). |
| `edisksd-0.21-r0-patched.tar.xz` | `45,184 B` (~44.1 KiB) | `e3a251262129e1bdacbe24cce60c5df8fcf8f24517f659729aed7283c85084d4` | inMusic's embedded Linux disk automounter daemon (`io.github.inmusicdev.edisksd`). |
| `base-files-3.0.14-r0-patched.tar.xz` | `8,692 B` (~8.5 KiB) | `a10e6a6fa42ffaa1412537273be1c6294025e0ece81d0f8a10f77738067f65c4` | Base `/etc/fstab`, `/etc/profile`, `/etc/nsswitch.conf`, `/etc/shells`. |
| `alsa-state-0.2.0-r0-patched.tar.xz` | `672 B` | `e86c396c0f03b17f077a7e73101a0ac62124d739c5a8356ec92fe1260e9676b8` | Base ALSA state init/config skeleton. |
