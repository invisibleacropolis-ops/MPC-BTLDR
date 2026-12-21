// SPDX-License-Identifier: GPL-2.0+
/*
 * Copyright (c) 2023 inMusic Brands, Ltd.
 */

#include <adc.h>
#include <bootcount.h>
#include <command.h>
#include <dm/device.h>
#include <dm/ofnode.h>
#include <dm/uclass.h>
#include <fdtdec.h>
#include <fdt_support.h>
#include <g_dnl.h>
#include <misc.h>

#include <asm/io.h>

#include <asm/arch-rockchip/boot_mode.h>

#include "../common/fb_bootloader.h"
#include "../common/idbloader.h"
#include "../common/imb_optee_client.h"

static __maybe_unused const char *startup_mode;

#ifdef CONFIG_SPL_BUILD
static int mmc_attempt;
struct mmc;

unsigned long board_spl_mmc_get_uboot_raw_sector(struct mmc *mmc,
						 unsigned long raw_sect)
{
	switch (mmc_attempt++) {
	default:
	case 0:
		return raw_sect;

	case 1:
		return raw_sect + 0x2000;
	}
}
#endif

#define AZ04_SOC_INFO_MAGIC	0x34305a41

static struct az04_soc_info {
	unsigned int magic;
	char code[4];
	char specification;
	char package;
	char mapped_board;
} az04_soc_info;

#define RK3588_OTP_CPU_CODE_OFFSET		0x02
#define RK3588_OTP_SPECIFICATION_OFFSET		0x06

static int az04_soc_info_load(void)
{
	struct udevice *dev;
	int ret;

	if (az04_soc_info.magic == AZ04_SOC_INFO_MAGIC)
		return 0;

	if (!CONFIG_IS_ENABLED(ROCKCHIP_OTP) || !CONFIG_IS_ENABLED(MISC)) {
		log_debug("will not load SoC info, missing drivers\n");
		return -ENOENT;
	}

	ret = uclass_get_device_by_driver(UCLASS_MISC,
					  DM_DRIVER_GET(rockchip_otp), &dev);
	if (ret) {
		log_debug("Could not find otp device, ret=%d\n", ret);
		return ret;
	}

	/* cpu-code: SoC model, e.g. 0x35 0x82 or 0x35 0x88 */
	ret = misc_read(dev, RK3588_OTP_CPU_CODE_OFFSET, &az04_soc_info.code[0], 2);
	if (ret < 0) {
		log_debug("Could not read cpu-code, ret=%d\n", ret);
		return ret;
	}

	/* specification: SoC variant, e.g. 0xA for RK3588J and 0x13 for RK3588S */
	ret = misc_read(dev, RK3588_OTP_SPECIFICATION_OFFSET, &az04_soc_info.code[2], 1);
	if (ret < 0) {
		log_debug("Could not read specification, ret=%d\n", ret);
		return ret;
	}

	az04_soc_info.specification = az04_soc_info.code[2] & 0x1f;
	az04_soc_info.package = az04_soc_info.code[2] >> 5;

	if (az04_soc_info.specification > 1)
		az04_soc_info.specification += '@';

	if (az04_soc_info.specification == 1)		// RK3588
		az04_soc_info.mapped_board = 'A';
	else if (az04_soc_info.specification == 'S' &&
		 az04_soc_info.package == 2)		// RK3588S2
		az04_soc_info.mapped_board = 'B';
	else
		az04_soc_info.mapped_board = '?';

	printf("loaded soc info: %02x %02x %02x %02x -> AZ04%c\n",
		az04_soc_info.code[0], az04_soc_info.code[1],
		az04_soc_info.code[2], az04_soc_info.code[3],
		az04_soc_info.mapped_board);

	az04_soc_info.magic = AZ04_SOC_INFO_MAGIC;

	return 0;
}

#if IS_ENABLED(CONFIG_SPL_LOAD_FIT) || CONFIG_IS_ENABLED(MULTI_DTB_FIT)
int board_fit_config_name_match(const char *name)
{
	if (az04_soc_info_load() < 0)
		return -EINVAL;

	switch (az04_soc_info.mapped_board) {
	case 'A':
		return !strstr(name, "rk3588-az04-");
	case 'B':
		return !strstr(name, "rk3588s-az04b-");
	default:
		return -EINVAL;
	}
}
#endif

#ifdef CONFIG_OF_BOARD_SETUP
static int az04_add_reserved_memory_fdt_nodes(void *new_blob)
{
	struct fdt_memory gap1 = {
		.start = 0x3fc000000,
		.end = 0x3fc4fffff,
	};
	struct fdt_memory gap2 = {
		.start = 0x3fff00000,
		.end = 0x3ffffffff,
	};
	unsigned long flags = FDTDEC_RESERVED_MEMORY_NO_MAP;
	unsigned int ret;

	/*
	 * Inject the reserved-memory nodes into the DTS
	 */
	ret = fdtdec_add_reserved_memory(new_blob, "gap1", &gap1,  NULL, 0,
					 NULL, flags);
	if (ret)
		return ret;

	return fdtdec_add_reserved_memory(new_blob, "gap2", &gap2,  NULL, 0,
					  NULL, flags);
}

static int az04_read_hw_rev_adc_7_levels(int channel, unsigned int *val)
{
	unsigned int raw;
	int ret;

	ret = adc_channel_single_shot("adc@fec10000", channel, &raw);
	if (ret < 0) {
		debug("failed to read HW rev ADC: %d\n", ret);
		return ret;
	}

	if (raw < 341)
		*val = 0;
	else if (raw < 1024)
		*val = 1;
	else if (raw < 1706)
		*val = 2;
	else if (raw < 2389)
		*val = 3;
	else if (raw < 3071)
		*val = 4;
	else if (raw < 3754)
		*val = 5;
	else
		*val = 6;

	return 0;
}

static int az04_ft_add_pcb_rev(void *blob)
{
	unsigned int adc5_val;
	char pcb_rev[2] = { '\0' };
	int revision;
	int ret;

	ret = az04_read_hw_rev_adc_7_levels(5, &adc5_val);
	if (ret < 0)
		return ret;

	/* Starting revision is C. */
	revision = 2 + adc5_val;
	if (adc5_val >= 2) {
		unsigned int adc6_val, adc7_val;

		/*
		 * These will have 10 levels, but that is not defined yet,
		 * although the zero threshold will be the same as the 7 level
		 * encoding.
		 */
		ret = az04_read_hw_rev_adc_7_levels(6, &adc6_val);
		if (ret < 0)
			return ret;

		ret = az04_read_hw_rev_adc_7_levels(7, &adc7_val);
		if (ret < 0)
			return ret;

		/* The exact encoding for these has not yet been defined! */
		if (adc6_val || adc7_val)
			revision = -1;
	}

	if (revision >= 0 && revision < 26)
		pcb_rev[0] = 'A' + (char)revision;

	ret = fdt_open_into(blob, blob, fdt_totalsize(blob) + 128);
	if (ret < 0) {
		log_err("Device Tree can't be expanded to accommodate new node");
		return ret;
	}

	ret = fdt_setprop_string(blob, 0, "inmusic,az04-pcb-rev", pcb_rev);
	if (ret < 0)
		return ret;

	if (az04_soc_info_load() == 0) {
		char suffix[2] = { az04_soc_info.mapped_board, '\0' };

		ret = fdt_setprop_string(blob, 0, "inmusic,az04-pcb-suffix", suffix);
		if (ret < 0)
			return ret;
	}

	return 0;
}

static int az04_ft_set_startup_mode(void *fdt)
{
	int chosen_offset;
	u32 size;
	int ret;

	if (!startup_mode)
		return 0;

	size = fdt_totalsize(fdt);
	ret = fdt_open_into(fdt, fdt, size + 32 + strlen(startup_mode));
	if (ret < 0) {
		log_err("Device Tree can't be expanded to accommodate new node");
		return ret;
	}

	chosen_offset = fdt_path_offset(fdt, "/chosen");
	if (chosen_offset < 0) {
		chosen_offset = fdt_path_offset(fdt, "/chosen");
		if (chosen_offset < 0) {
			log_err("chosen node cannot be added\n");
			return chosen_offset;
		}
	}

	ret = fdt_setprop(fdt, chosen_offset, "inmusic,startup-mode",
			  startup_mode, strlen(startup_mode) + 1);

	return ret;
}

int ft_board_setup(void *blob, struct bd_info *bd)
{
	int ret;

	ret = az04_ft_add_pcb_rev(blob);
	if (ret < 0)
		return ret;

	ret = az04_add_reserved_memory_fdt_nodes(blob);
	if (ret < 0)
		return ret;

	ret = az04_ft_set_startup_mode(blob);
	if (ret < 0)
		return ret;

	return 0;
}
#endif

#define KEY_PRESSED_THRESHOLD	1350

/*
 * Override the default implementation as the device is named "adc" not
 * "saradc" in the rk3588 device tree.
 */
int rockchip_dnl_key_pressed(void)
{
	unsigned int val;
	int ret;

	ret = adc_channel_single_shot("adc@fec10000", 1, &val);
	if (ret) {
		printf("%s: read ADC key val failed: %d\n", __func__, ret);
		return false;
	}

	return val < KEY_PRESSED_THRESHOLD;
}

#define BOOT_UPDATE		(REBOOT_FLAG + 0x55)

static void az04_handle_recovery_button(void)
{
	ulong count = bootcount_load();

	// Only handle the recovery button on a clean reboot, if we're already
	// in the fallback path then continuing to handle the button will
	// bypass some stages.
	if (count < 1) {
		// Ensure the next attempt will be "update" should recovery
		// fail.  One or the other should be valid, the main thing to
		// avoid is attempting a "normal" boot in case recovery fails
		// but the normal boot succeeds yet the image has a bug
		// preventing reboot-to-update!
		bootcount_store(1);

		env_set("bootpart", "recovery");
	}
}

void rockchip_dnl_mode_check(void)
{
	void *reg = (void *)CONFIG_ROCKCHIP_BOOT_MODE_REG;
	int boot_mode = readl(reg);

	if (boot_mode == BOOT_LOADER) {
		writel(BOOT_FASTBOOT, reg);
		return;
	}

	switch (boot_mode) {
	case BOOT_UPDATE:
		startup_mode = "update-mode";
		break;
	case BOOT_RECOVERY:
		env_set("bootpart", "recovery");
		break;
	}

	if (rockchip_dnl_key_pressed())
		az04_handle_recovery_button();
}

static int imb_load_env(void)
{
	static const char *const partitions[] = {
		"env1",
		"env2",
		NULL
	};
	int ret;

	for (const char *const *part = partitions; *part; part++) {
		env_set("part", *part);
		ret = run_command_list("run imb_env_import", -1, 0);

		if (!ret)
			break;
	}

	return ret;
}

static int setup_bootconf(void)
{
	const char *fdtfile;
	char bootconf[64];
	const char *dot;
	size_t len;

	fdtfile = fdt_getprop(gd->fdt_blob, 0, "inmusic,fdtfile", NULL);
	if (!fdtfile)
		fdtfile = env_get("fdtfile");

	if (!fdtfile)
		return -ENOENT;

	if (!strncmp(fdtfile, "rockchip/", strlen("rockchip/")))
		fdtfile += strlen("rockchip/");

	dot = strrchr(fdtfile, '.');
	if (dot)
		len = dot - fdtfile;
	else
		len = strlen(fdtfile);

	snprintf(bootconf, sizeof(bootconf), "conf-%.*s", (int) len, fdtfile);
	bootconf[sizeof(bootconf) - 1] = '\0';
	printk("%s: found fdtfile=%s -> bootconf=%s\n", __func__, fdtfile ?: "<not set>", bootconf);

	env_set("bootconf", bootconf);
	return 0;
}

static void set_boot_mode(void)
{
	ulong count = bootcount_load();

	if (count >= 6) {
		printf("too many reboots... falling back to fastboot\n");
		env_set("preboot", "setenv preboot; fastboot usb 0");
		bootcount_store(0);
	} else if (count >= 4) {
		printf("too many reboots... switching to recovery\n");
		env_set("bootpart", "recovery");
	} else if (count >= 2) {
		printf("too many reboots... trying update mode\n");
		startup_mode = "update-mode";
	}
}

extern int rockchip_cpuid_set_from_efuse(void);
extern int rockchip_setup_macaddr(void);

int misc_init_r(void)
{
	int ret;

	ret = imb_load_env();
	if (ret)
		log_warning("failed to load environment variables\n");

	ret = rockchip_cpuid_set_from_efuse();
	if (ret)
		log_warning("failed to read CPUID from eFuse\n");

	ret = rockchip_setup_macaddr();
	if (ret)
		log_warning("failed to setup mac addr\n");

	if (run_command("gpt verify mmc 0 ${partitions} || gpt write mmc 0 ${partitions}", 0))
		log_warning("failed to update partition table");

	ret = setup_bootconf();
	if (ret)
		log_warning("failed to setup bootconf variable\n");

	set_boot_mode();

	imb_optee_end_access();
	return 0;
}

#if CONFIG_IS_ENABLED(USB_GADGET_DOWNLOAD)
int g_dnl_bind_fixup(struct usb_device_descriptor *dev, const char *name)
{
	const char *model;
	ofnode root = ofnode_path("/");

	model = ofnode_get_property(root, "model", NULL);
	if (model)
		g_dnl_set_product(model);

	return 0;
}
#endif

int imb_board_verify_idbloader(const void *data, size_t length)
{
	return idbloader_verify(data, length, NULL);
}
