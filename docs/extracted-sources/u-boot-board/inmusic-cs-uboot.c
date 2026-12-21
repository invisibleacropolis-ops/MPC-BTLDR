/*
 * Copyright 2024 InMusic Brands Ltd.
 *
 * SPDX-License-Identifier:	GPL-2.0+
 */

#include <dm.h>
#include <dm/device_compat.h>
#include <dm/devres.h>
#include <log.h>
#include <misc.h>
#include <spi.h>
#include <asm/gpio.h>

#include <linux/delay.h>

#include <inmusic/inmusic-cs.h>


struct inmusic_cs_startup_mode {
	const char *name;
	union {
		u8 data[sizeof(u8*)];
		u8 *ptr;
	};
};

struct inmusic_cs_priv {
	struct gpio_desc load_gpio;
	int nbuttons;
	int n_startup_modes;

	void *buf;

	struct inmusic_cs_startup_mode *startup_modes;
};

static int inmusic_cs_poll(struct udevice *dev)
{
	struct inmusic_cs_priv *priv = dev_get_priv(dev);
	int ret;

	ret = dm_spi_claim_bus(dev);
	if (ret < 0)
		return ret;

	dm_gpio_set_value(&priv->load_gpio, 1);
	udelay(1);
	dm_gpio_set_value(&priv->load_gpio, 0);
	udelay(1);

	ret = dm_spi_xfer(dev, 8 * DIV_ROUND_UP(priv->nbuttons, 8), NULL,
			  priv->buf, SPI_XFER_ONCE);

	dm_spi_release_bus(dev);

	return ret;
}

static int inmusic_cs_read(struct udevice *dev, int offset, void *buf, int size)
{
	struct inmusic_cs_priv *priv = dev_get_priv(dev);
	int max_len = DIV_ROUND_UP(priv->nbuttons, 8);
	int ret;

	if (offset >= max_len)
		return 0;

	ret = inmusic_cs_poll(dev);
	if (ret < 0)
		return ret;

	if ((offset + size) > max_len)
		size = max_len - offset;

	memcpy(buf, priv->buf, size);
	return size;
}

static int inmusic_cs_startup_mode(struct udevice *dev, void *buf)
{
	struct inmusic_cs_priv *priv = dev_get_priv(dev);
	int buf_len = DIV_ROUND_UP(priv->nbuttons, 8);
	const char *result = NULL;
	const char **out = buf;
	int ret;

	ret = inmusic_cs_poll(dev);
	if (ret < 0)
		return ret;

	for (int i = 0; i < priv->n_startup_modes; i++) {
		const u8 *arg;

		if (buf_len <= sizeof(u8*))
			arg = priv->startup_modes[i].data;
		else
			arg = priv->startup_modes[i].ptr;

		if (memcmp(priv->buf, arg, buf_len))
			continue;

		result = priv->startup_modes[i].name;
		break;
	}

	*out = result;
	return 0;
}

static int inmusic_cs_ioctl(struct udevice *dev, unsigned long request, void *buf)
{
	switch (request) {
	case INMUSIC_CS_STARTUP_MODE:
		return inmusic_cs_startup_mode(dev, buf);

	default:
		return -ENOTSUPP;
	}
}

static int inmusic_cs_probe_startup_modes(struct udevice *dev)
{
	struct inmusic_cs_priv *priv = dev_get_priv(dev);
	int buf_len = DIV_ROUND_UP(priv->nbuttons, 8);
	const char *prefix = "startup-mode-";
	size_t prefix_len = strlen(prefix);
	struct ofprop prop;
	int i = 0;

	priv->n_startup_modes = 0;
	dev_for_each_property(prop, dev) {
		const char *name;

		if (!dev_read_prop_by_prop(&prop, &name, NULL))
			continue;

		if (!strncmp(name, prefix, prefix_len))
			priv->n_startup_modes++;
	}

	if (priv->n_startup_modes == 0)
		return 0;

	priv->startup_modes = devm_kcalloc(dev,
					   sizeof(struct inmusic_cs_startup_mode),
					   priv->n_startup_modes,
					   GFP_KERNEL);

	dev_for_each_property(prop, dev) {
		const char *name;
		const void *data;
		int data_len;

		data = dev_read_prop_by_prop(&prop, &name, &data_len);
		if (!data)
			continue;

		if (strncmp(name, prefix, prefix_len))
			continue;

		priv->startup_modes[i].name = &name[prefix_len];
		if (buf_len <= sizeof(u8*)) {
			memcpy(priv->startup_modes[i].data, data, buf_len);
		} else {
			priv->startup_modes[i].ptr = kmemdup(data, buf_len, GFP_KERNEL);
			if (!priv->startup_modes[i].ptr)
				return -ENOMEM;
		}

		i++;
		if (i >= priv->n_startup_modes)
			break;
	}

	return 0;
}

static int inmusic_cs_probe(struct udevice *dev)
{
	struct inmusic_cs_priv *priv = dev_get_priv(dev);
	int ret;

	ret = gpio_request_by_name(dev, "inmusic,load-gpios", 0,
				   &priv->load_gpio,
				   GPIOD_IS_OUT | GPIOD_IS_OUT_ACTIVE);
	if (ret) {
		dev_err(dev, "failed to get load gpio: %d\n", ret);
		return ret;
	}

	priv->nbuttons = dev_get_child_count(dev);

	priv->buf = devm_kcalloc(dev, DIV_ROUND_UP(priv->nbuttons, 8), 1, GFP_KERNEL);
	if (!priv->buf)
		return -ENOMEM;

	return inmusic_cs_probe_startup_modes(dev);
}

static const struct misc_ops inmusic_cs_ops = {
	.read	= inmusic_cs_read,
	.ioctl	= inmusic_cs_ioctl,
};

static const struct udevice_id inmusic_cs_ids[] = {
	{ .compatible = "inmusic,cs-spi", },
	{}
};

U_BOOT_DRIVER(inmusic_cs) = {
	.name		= "inmusic-cs",
	.id		= UCLASS_MISC,
	.of_match	= inmusic_cs_ids,
	.probe		= inmusic_cs_probe,
	.priv_auto	= sizeof(struct inmusic_cs_priv),
	.ops		= &inmusic_cs_ops,
};
