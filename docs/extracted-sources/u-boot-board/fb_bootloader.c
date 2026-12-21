// SPDX-License-Identifier: GPL-2.0+
/*
 * (C) Copyright 2022 InMusic Brands, Ltd.
 */

#include <fastboot.h>
#include <image.h>
#include <malloc.h>
#include <part.h>

#include <linux/delay.h>

#include <string.h>

#include "fb_bootloader.h"

#if CONFIG_IS_ENABLED(FASTBOOT_CMD_OEM_FLASH_BOOTLOADER)
struct az0x_boot_image {
	const void *fit;
	ulong fit_size;

	const void *spl_data;
	size_t spl_size;

	const void *u_boot_data;
	size_t u_boot_size;
};

struct az0x_boot_device {
	struct blk_desc *desc;

	struct disk_partition spl[2];
	struct disk_partition u_boot[2];
};

static void set_next_partition(struct disk_partition out[2],
			       const struct disk_partition *in)
{
	int index;

	for (index = 0; index < 2; index++) {
		if (out[index].size)
			continue;

		debug("boot update: setting option %d\n", index);
		memcpy(&out[index], in, sizeof(*in));
		break;
	}
}

static int find_az0x_boot_devices(struct az0x_boot_device *boot)
{
	static const efi_guid_t spl_guid = PARTITION_U_BOOT_SPL;
	static const efi_guid_t u_boot_guid = PARTITION_U_BOOT;

	int i;

	if (blk_get_device_by_str("mmc", "0", &boot->desc) < 0) {
		debug("boot update: failed to find mmc0\n");
		return -ENODEV;
	}

	for (i = 1; i < MAX_SEARCH_PARTITIONS; i++) {
		struct disk_partition info;
		efi_guid_t guid;

		if (part_get_info(boot->desc, i, &info))
			continue;

		if (uuid_str_to_bin(info.type_guid, guid.b, UUID_STR_FORMAT_GUID))
			continue;

		if (!memcmp(&guid, &spl_guid, sizeof(guid))) {
			debug("boot update: found spl partition at %d\n", i);
			set_next_partition(boot->spl, &info);
		} else if (!memcmp(&guid, &u_boot_guid, sizeof(guid))) {
			debug("boot update: found u-boot partition at %d\n", i);
			set_next_partition(boot->u_boot, &info);
		}
	}

	if (!boot->spl[0].size || !boot->spl[1].size ||
	    !boot->u_boot[0].size || !boot->u_boot[1].size)
		return -ENODEV;

	debug("boot update: target partitions found\n");
	return 0;
}

static int check_az0x_generation(const void *fit, int conf_node)
{
	int generation;

	generation = fdt_getprop_u32_default_node(fit, conf_node, 0,
						  "inmusic,generation-number",
						  0);

	if (generation < CONFIG_AZ0X_GENERATION_NUMBER)
		return -EPERM;

	return 0;
}

static int verify_az0x_boot_update(struct az0x_boot_image *image)
{
	int ret, conf_node, spl_node, u_boot_node;

	ret = fit_check_format(image->fit, image->fit_size);
	if (ret) {
		printf("boot update invalid: %d\n", ret);
		return ret;
	}

	conf_node = fit_conf_get_node(image->fit, NULL);
	if (conf_node < 0) {
		printf("boot update invalid: no configurations node\n");
		return -EINVAL;
	}

	ret = fit_config_verify(image->fit, conf_node);
	if (ret) {
		printf("boot update configurations invalid: %d\n", ret);
		return ret;
	}

	ret = check_az0x_generation(image->fit, conf_node);
	if (ret) {
		printf("boot rollback is not permitted\n");
		return ret;
	}

	spl_node = fit_conf_get_prop_node(image->fit, conf_node, "spl", IH_PHASE_NONE);
	if (spl_node < 0) {
		printf("boot update invalid: no spl image\n");
		return spl_node;
	}

	u_boot_node = fit_conf_get_prop_node(image->fit, conf_node, "u-boot", IH_PHASE_NONE);
	if (u_boot_node < 0) {
		printf("boot update invalid: no u-boot image\n");
		return u_boot_node;
	}

	if (!fit_image_verify(image->fit, spl_node) ||
	    !fit_image_verify(image->fit, u_boot_node)) {
		printf("boot update invalid: images failed to verify\n");
		return -EPERM;
	}

	if (fit_image_get_data(image->fit, spl_node,
			       &image->spl_data, &image->spl_size)) {
		printf("boot update invalid: no spl data\n");
		return -ENOENT;
	}

	if (fit_image_get_data(image->fit, u_boot_node,
			       &image->u_boot_data, &image->u_boot_size)) {
		printf("boot update invalid: no u-boot data\n");
		return -ENOENT;
	}

	printf("found parts, moving to idbloader_verify...\n");

	ret = imb_board_verify_idbloader(image->spl_data, image->spl_size);
	if (ret) {
		printf("boot update invalid: failed verification: %d\n", ret);
		return ret;
	}

	return 0;
}

static bool partition_is_unchanged(struct blk_desc *desc,
				   const struct disk_partition *part,
				   const void *data, size_t len)
{
	lbaint_t blkcnt = DIV_ROUND_UP(len, desc->blksz);
	lbaint_t srcblk = part->start;
	void *buffer = malloc(blkcnt * desc->blksz);
	char *out = buffer;
	bool result = false;

	/* If out of memory, just treat as modified. */
	if (!buffer)
		return false;

	if (blkcnt > part->size)
		goto done;

	while (blkcnt) {
		long read;

		read = blk_dread(desc, srcblk, blkcnt, out);
		if (read < 0)
			goto done;

		blkcnt -= read;
		srcblk += read;

		out += read * desc->blksz;
	}

	/*
	 * Both partitions we care about are formatted such that the length
	 * is included in a header, so there's no need to worry about the
	 * on-disk size, just use the new data length and if it doesn't
	 * match what's there then the header will flag a difference.
	 */
	result = !memcmp(data, buffer, len);

done:
	free(buffer);
	return result;
}

static int write_image(struct blk_desc *desc, const struct disk_partition *part,
		       const void *data, size_t len)
{
	lbaint_t blkcnt = DIV_ROUND_UP(len, desc->blksz);
	lbaint_t destblk = part->start;
	const char *buffer = data;

	if (blkcnt > part->size)
		return -ENOSPC;

	while (blkcnt) {
		long written;

		written = blk_dwrite(desc, destblk, blkcnt, buffer);
		if (written < 0)
			return (int)written;

		blkcnt -= written;
		destblk += written;

		buffer += written * desc->blksz;
	}

	return 0;
}

void board_fb_flash_bootloader(void *buf, u32 size, char *response)
{
	struct az0x_boot_image image = { buf, size };
	struct az0x_boot_device boot = { NULL };

	if (verify_az0x_boot_update(&image))
		goto fail;

	printf("boot update verified OK\n");

	if (find_az0x_boot_devices(&boot))
		goto fail;

	if (partition_is_unchanged(boot.desc, &boot.spl[0],
				   image.spl_data, image.spl_size) &&
	    partition_is_unchanged(boot.desc, &boot.u_boot[0],
				   image.u_boot_data, image.u_boot_size)) {
		fastboot_okay("unchanged", response);
		return;
	}

	if (write_image(boot.desc, &boot.spl[1], image.spl_data, image.spl_size) ||
	    write_image(boot.desc, &boot.u_boot[1], image.u_boot_data, image.u_boot_size))
		goto fail;

	mdelay(50);

	if (write_image(boot.desc, &boot.spl[0], image.spl_data, image.spl_size) ||
	    write_image(boot.desc, &boot.u_boot[0], image.u_boot_data, image.u_boot_size))
		goto fail;

	fastboot_okay(NULL, response);
	return;

fail:
	fastboot_fail("corrupt image", response);
}
#endif
