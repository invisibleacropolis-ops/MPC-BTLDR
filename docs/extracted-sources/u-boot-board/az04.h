/* SPDX-License-Identifier: GPL-2.0+ */
/*
 * Copyright (c) 2023 inMusic Brands, Ltd.
 */

#ifndef __AZ04_H
#define __AZ04_H

#ifndef CONFIG_AZ0X_EXTRA_PARTITIONS
#define CONFIG_AZ0X_EXTRA_PARTITIONS
#endif

#define ROCKCHIP_DEVICE_SETTINGS \
		"stdout=serial\0" \
		"stderr=serial\0"

#include <configs/rk3588_common.h>

#ifndef CONFIG_SPL_BUILD

#undef BOOT_TARGETS
#define BOOT_TARGETS	"mmc0"

#undef PARTS_DEFAULT
#define PARTS_DEFAULT \
	"uuid_disk=8298f2af-84f6-59ad-aee0-08df4262ed89;" \
	"name=spl1,start=544K,size=480K,type=baafa14b-964b-53b5-8ffe-0223e56924a6,uuid=23c69e0b-a8cf-5706-b569-cf6a7f8b75ca;" \
	"name=spl2,start=1056K,size=480K,type=baafa14b-964b-53b5-8ffe-0223e56924a6,uuid=6206f186-032f-505d-8b8e-28d414e1d88b;" \
	"name=env1,size=512K,type=u-boot-env,uuid=60849ce3-fa20-5e5a-a67c-402552cfaf44;" \
	"name=env2,size=512K,type=u-boot-env,uuid=56d8d0dc-3948-5370-8960-8dcdc38e43a5;" \
	"name=uboot1,size=4M,type=aaa01589-8cd3-5f10-8785-832ffbc41d64,uuid=3ade6d1f-0527-555c-988c-4489a97d4135;" \
	"name=uboot2,size=4M,type=aaa01589-8cd3-5f10-8785-832ffbc41d64,uuid=71c60ca6-d542-5d84-ad24-3c20dfc41123;" \
	"name=factory,size=64M,uuid=f2a055c0-1536-5020-a0c9-3944f89ba52b;" \
	"name=boot,bootable,size=128M,uuid=72a55024-7d84-5f30-9e7e-92366ace0627;" \
	"name=recovery,bootable,size=128M,uuid=b209cb1d-e99a-552c-8eda-d59515bcbeab;" \
	"name=rootfs,size=4096MiB,uuid=fb5ae791-1e9d-53f5-a923-9f6ce79dcaf6;" \
	CONFIG_AZ0X_EXTRA_PARTITIONS \
	"name=data,size=-,uuid=d6a62570-4c37-4a42-ae77-8f45bcbfda65;\0"

#define IMB_BOOT_ENV \
	"bootpart=boot\0"								\
	"imb_env_import="								\
		"part start mmc 0 $part block; "					\
		"mmc read $loadaddr $block 0x20; "					\
		"env import -c $loadaddr 0x4000 serial# ethaddr\0"			\
	"imb_bootcmd="									\
		"dev=0; "								\
		"part number mmc 0 ${bootpart} part; "					\
		"load mmc ${dev}:${part} $loadaddr kernel.fit; "			\
		"fdtarg=$loadaddr#${bootconf}; "					\
		"bootm $fdtarg; "							\
		"reset\0"

#undef CFG_EXTRA_ENV_SETTINGS
#define CFG_EXTRA_ENV_SETTINGS \
	"fdtfile=" CONFIG_DEFAULT_FDT_FILE "\0" \
	"partitions=" PARTS_DEFAULT \
	ENV_MEM_LAYOUT_SETTINGS \
	ROCKCHIP_DEVICE_SETTINGS \
	IMB_BOOT_ENV \
	"boot_targets=" BOOT_TARGETS "\0"

#endif

#endif
