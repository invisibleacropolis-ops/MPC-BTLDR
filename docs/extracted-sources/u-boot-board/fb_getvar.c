// SPDX-License-Identifier: GPL-2.0+
/*
 * (C) Copyright 2024 InMusic Brands, Ltd.
 */

#include <adc.h>
#include <dm/device.h>
#include <dm/uclass.h>
#include <fastboot.h>


static void get_power_source(char *parameter, char *response)
{
	static const char *const path = "/mains-power";

	struct ofnode_phandle_args args;
	struct udevice *dev;
	u32 online_threshold_mV, scale;
	unsigned int raw_value;
	int ret, adc_uV, mains_mV;
	ofnode node;

	node = ofnode_path(path);
	if (!ofnode_valid(node))
		goto not_found_ac;

	online_threshold_mV = ofnode_read_u32_default(node,
						      "online-threshold-mv",
						      0);
	if (!online_threshold_mV)
		goto not_found_ac;

	scale = ofnode_read_u32_default(node, "adc-scale", 1);

	ret = ofnode_parse_phandle_with_args(node,
					     "io-channels",
					     "#io-channel-cells", 0, 0, &args);
	if (ret) {
		pr_err("failed to parse io-channels: %d\n", ret);
		goto fail;
	}

	ret = uclass_get_device_by_ofnode(UCLASS_ADC, args.node, &dev);
	if (ret) {
		pr_err("failed to find adc: %d\n", ret);
		goto fail;
	}

	ret = adc_channel_single_shot(dev->name, args.args[0], &raw_value);
	if (ret) {
		pr_err("failed to read adc channel: %d\n", ret);
		goto fail;
	}

	ret = adc_raw_to_uV(dev, raw_value, &adc_uV);
	if (ret) {
		pr_err("failed to convert adc value to uV: %d\n", ret);
		goto fail;
	}

	mains_mV = (adc_uV / 1000) * scale;

	printf("read %dmV as mains input (adc %duV; scale %u)\n",
	       mains_mV, adc_uV, scale);

	if (mains_mV < online_threshold_mV)
		fastboot_okay("battery", response);
	else
not_found_ac:
		fastboot_okay("ac", response);

	return;

fail:
	fastboot_fail("failed to read value", response);
	return;
}

static const struct {
	const char *variable;
	void (*dispatch)(char *parameter, char *response);
} az01_fb_var_dispatch[] = {
	{
		.variable = "power-source",
		.dispatch = get_power_source,
	},
};

int fb_board_getvar(char *var, char *parameter, char *response)
{
	size_t i;

	for (i = 0; i < ARRAY_SIZE(az01_fb_var_dispatch); i++) {
		if (strcmp(az01_fb_var_dispatch[i].variable, var))
			continue;

		az01_fb_var_dispatch[i].dispatch(parameter, response);
		return 0;
	}

	return -ENOENT;
}
