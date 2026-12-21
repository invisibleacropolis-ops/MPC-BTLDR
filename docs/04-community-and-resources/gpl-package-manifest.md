# Complete Official GPL Package Manifest — `inmusic-software/az0x-open-source` (`mpc-g2/3.10`)

Source repository: https://github.com/inmusic-software/az0x-open-source/tree/mpc-g2/3.10
Applies to: **MPC One (Gen 2)** (`ACVA3`), **MPC Key 37 (Gen 2)** (`ACVR2`), **MPC Live III** (`ACVG`), and **MPC XL** (`ACVC`).

All **72 archives** in this branch are stored via **Git LFS**. Use [`../scripts/fetch-gpl-sources.sh`](../scripts/fetch-gpl-sources.sh) to download any specific package (or the core bootloader/kernel/driver set) directly via GitHub's LFS Batch API.

---

## Core Bootloader, Kernel & inMusic-Specific Packages *(Already Downloaded Locally)*

| Package | Version | Path in Repo | Status in `docs/downloads/gpl-archives/` |
| --- | --- | --- | --- |
| **`linux-imb`** | `6.18.44+git-r0` | `aarch64-poky-linux/linux-imb-6.18.44+git-r0/linux-imb-6.18.44+git-r0-patched.tar.xz` | ✅ Downloaded (`159.7 MB`) + key DTS/config/drivers extracted |
| **`u-boot-imb`** | `v2026.07-inmusic-20260721-r0` | `aarch64-poky-linux/u-boot-imb-1_v2026.07-inmusic-20260721-r0/u-boot-imb-1_v2026.07-inmusic-20260721-r0-patched.tar.xz` | ✅ Downloaded (`30.0 MB`) + `az04` board code extracted |
| **`edisksd`** | `0.21-r0` | `aarch64-poky-linux/edisksd-0.21-r0/edisksd-0.21-r0-patched.tar.xz` | ✅ Downloaded (`45 KB`) |
| **`libubootenv`** | `0.3.5-r0` | `aarch64-poky-linux/libubootenv-0.3.5-r0/libubootenv-0.3.5-r0-patched.tar.xz` | ✅ Downloaded (`62 KB`) |
| **`alsa-state`** | `0.2.0-r0` | `aarch64-poky-linux/alsa-state-0.2.0-r0/alsa-state-0.2.0-r0-patched.tar.xz` | ✅ Downloaded (`672 B`) |
| **`base-files`** | `3.0.14-r0` | `aarch64-poky-linux/base-files-3.0.14-r0/base-files-3.0.14-r0-patched.tar.xz` | ✅ Downloaded (`8.7 KB`) |

---

## Full 72-Package Index (`mpc-g2/3.10`)

### Architecture: `aarch64-poky-linux` (68 Packages)
1. `acl-2.3.2-r0`
2. `alsa-lib-1.2.11-r0`
3. `alsa-state-0.2.0-r0`
4. `alsa-utils-1.2.11-r0`
5. `attr-2.5.1-r0`
6. `avahi-0.8-r0`
7. `base-files-3.0.14-r0`
8. `base-passwd-3.6.8-r0`
9. `bluez5-5.72-r0`
10. `busybox-1.36.1-r0`
11. `bzip2-1.0.8-r0`
12. `connman-1.42-r0`
13. `connman-conf-1.0-r0`
14. `dbus-1.14.10-r0`
15. `dfu-util-0.11-r0`
16. `diffutils-3.10-r0`
17. `dtc-1.7.0-r0`
18. `e2fsprogs-1.47.0-r0`
19. `edisksd-0.21-r0`
20. `ell-0.64-r0`
21. `exfatprogs-1.2.2-r0`
22. `flac-1.4.3-r0`
23. `freetype-2.13.2-r0`
24. `gdbm-1.23-r0`
25. `glib-2.0-1_2.78.6-r0`
26. `glibc-2.39+git-r0`
27. `gmp-6.3.0-r0`
28. `gnutls-3.8.4-r0`
29. `gobject-introspection-1.78.1-r0`
30. `iptables-1.8.10-r0`
31. `kmod-31-r0`
32. `ladspa-sdk-1.17-r0`
33. `lame-3.100-r0`
34. `libaio-0.3.113-r0`
35. `libcap-2.69-r0`
36. `libcap-ng-0.8.5-r0`
37. `libconfig-1.7.3-r0`
38. `libdaemon-0.14-r0`
39. `libgpiod-2.1.3-r0`
40. `libnl-1_3.9.0-r0`
41. `libnsl2-2.0.1-r0`
42. `libnss-mdns-0.15.1-r0`
43. `libseccomp-2.5.5-r0`
44. `libsndfile1-1.2.2-r0`
45. `libtasn1-4.20.0-r0`
46. `libtool-cross-2.4.7-r0`
47. `libubootenv-0.3.5-r0`
48. `libunistring-1.2-r0`
49. `liburing-2.5-r0`
50. `libusb1-1.0.27-r0`
51. `libusbgx-0.2.0+git-r0`
52. `libxcrypt-4.4.36-r0`
53. `linux-imb-6.18.44+git-r0`
54. `linux-libc-headers-6.6-r0`
55. `mpg123-1.32.10-r0`
56. `nettle-3.9.1-r0`
57. `opkg-utils-0.6.3-r0`
58. `perl-5.38.4-r0`
59. `ppp-2.5.0-r0`
60. `python3-pygobject-3.46.0-r0`
61. `readline-8.2-r0`
62. `shared-mime-info-2.4-r0`
63. `systemd-1_255.21-r0`
64. `tar-1.35-r0`
65. `u-boot-imb-1_v2026.07-inmusic-20260721-r0`
66. `util-linux-2.39.3-r0`
67. `xz-5.4.7-r0`
68. `zstd-1.5.5-r0`

### Architecture: `allarch-poky-linux` & `allarch` (4 Packages)
69. `allarch-poky-linux/ca-certificates-20260223-r0`
70. `allarch-poky-linux/linux-firmware-1_20240909-r0`
71. `allarch-poky-linux/netbase-1_6.4-r0`
72. `allarch/gcc-source-13.4.0-13.4.0-r0`
