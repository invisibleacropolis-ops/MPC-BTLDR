// SPDX-License-Identifier: GPL-2.0

#include <linux/clk.h>
#include <linux/delay.h>
#include <linux/gpio/consumer.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <sound/soc.h>

struct az04_codec_data {
	struct gpio_desc *mute_gpio;
	struct gpio_desc *reset_gpio;
	struct snd_soc_dai_driver dai_driver;
};

static int az04_supply_event(struct snd_soc_dapm_widget *w,
			     struct snd_kcontrol *kcontrol, int event)
{
	struct snd_soc_component *component = snd_soc_dapm_to_component(w->dapm);
	struct az04_codec_data *priv = snd_soc_component_get_drvdata(component);
	int on = SND_SOC_DAPM_EVENT_ON(event);

	gpiod_set_value_cansleep(priv->reset_gpio, !on);
	msleep(on ? 500 : 100);

	return 0;
}

static int az04_dac_event(struct snd_soc_dapm_widget *w,
			  struct snd_kcontrol *kcontrol, int event)
{
	struct snd_soc_component *component = snd_soc_dapm_to_component(w->dapm);
	struct az04_codec_data *priv = snd_soc_component_get_drvdata(component);
	int mute = !SND_SOC_DAPM_EVENT_ON(event);

	gpiod_set_value_cansleep(priv->mute_gpio, mute);
	msleep(100);

	return 0;
}

static const struct snd_soc_dapm_widget az04_codec_widgets[] = {
	/* Regulators */
	SND_SOC_DAPM_REGULATOR_SUPPLY("avdd", 0, 0),

	/* Supply */
	SND_SOC_DAPM_SUPPLY("Supply", SND_SOC_NOPM, 0, 0, az04_supply_event,
			    SND_SOC_DAPM_PRE_PMU | SND_SOC_DAPM_POST_PMD),

	/* DAC */
	SND_SOC_DAPM_DAC_E("DAC", NULL, SND_SOC_NOPM, 0, 0, az04_dac_event,
			   SND_SOC_DAPM_POST_PMU | SND_SOC_DAPM_PRE_PMD),
	SND_SOC_DAPM_OUTPUT("OUT"),

	/* ADC */
	SND_SOC_DAPM_ADC("ADC", NULL, SND_SOC_NOPM, 0, 0),
	SND_SOC_DAPM_INPUT("IN"),
};

static const struct snd_soc_dapm_route az04_codec_routes[] = {
	{ "Supply", NULL, "avdd" },

	{ "DAC", NULL, "Supply" },
	{ "DAC", NULL, "Playback" },

	{ "ADC", NULL, "Supply" },
	{ "Capture", NULL, "ADC" },

	{ "OUT", NULL, "DAC" },
	{ "ADC", NULL, "IN" },
};

static const struct snd_soc_component_driver az04_codec_component_driver = {
	.dapm_widgets = az04_codec_widgets,
	.num_dapm_widgets = ARRAY_SIZE(az04_codec_widgets),
	.dapm_routes = az04_codec_routes,
	.num_dapm_routes = ARRAY_SIZE(az04_codec_routes),
	.idle_bias_on = 1,
	.suspend_bias_off = 1,
	.use_pmdown_time = 1,
	.endianness = 1,
};

static const struct snd_soc_dai_ops az04_codec_dai_ops = {
};

static struct snd_soc_dai_driver az04_codec_dai = {
	.name = "az04-codec",
	.playback = {
		.stream_name = "Playback",
		.channels_min = 2,
		.channels_max = 8,
		.formats = SNDRV_PCM_FMTBIT_S32_LE,
		.rates = SNDRV_PCM_RATE_44100 |
			 SNDRV_PCM_RATE_48000 |
			 SNDRV_PCM_RATE_88200 |
			 SNDRV_PCM_RATE_96000,
	},
	.capture = {
		.stream_name = "Capture",
		.channels_min = 2,
		.channels_max = 8,
		.formats = SNDRV_PCM_FMTBIT_S32_LE,
		.rates = SNDRV_PCM_RATE_44100 |
			 SNDRV_PCM_RATE_48000 |
			 SNDRV_PCM_RATE_88200 |
			 SNDRV_PCM_RATE_96000,
	},
	.ops = &az04_codec_dai_ops,
	.symmetric_rate = 1,
};

static unsigned int az04_codec_read_rates(struct device *dev)
{
	int n = device_property_count_u32(dev, "inmusic,pcm-rates");
	unsigned int rates = SNDRV_PCM_RATE_44100 |
			     SNDRV_PCM_RATE_48000 |
			     SNDRV_PCM_RATE_88200 |
			     SNDRV_PCM_RATE_96000;
	u32 *value;
	int ret;

	if (n < 0)
		return rates;

	value = kmalloc_array(n, sizeof(*value), GFP_KERNEL);
	ret = device_property_read_u32_array(dev, "inmusic,pcm-rates", value, n);
	if (ret < 0)
		goto out;

	rates = 0;
	for (int i = 0; i < n; i++)
		rates |= snd_pcm_rate_to_rate_bit(value[i]);

out:
	kfree(value);
	return rates;
}

static void az04_codec_check_channels(struct snd_soc_pcm_stream *stream)
{
	if (stream->channels_min > stream->channels_max)
		stream->channels_min = stream->channels_max;
}

static int az04_codec_probe(struct platform_device *pdev)
{
	struct device *dev = &pdev->dev;
	struct az04_codec_data *priv;
	u32 val;

	dev_info(dev, "%s\n", __func__);
	priv = devm_kzalloc(dev, sizeof(*priv), GFP_KERNEL);
	if (!priv)
		return -ENOMEM;

	memcpy(&priv->dai_driver, &az04_codec_dai, sizeof(priv->dai_driver));

	priv->dai_driver.playback.rates =
		priv->dai_driver.capture.rates = az04_codec_read_rates(dev);

	if (!device_property_read_u32(dev, "inmusic,capture-channels", &val))
		priv->dai_driver.capture.channels_max = val;

	if (!device_property_read_u32(dev, "inmusic,playback-channels", &val))
		priv->dai_driver.playback.channels_max = val;

	az04_codec_check_channels(&priv->dai_driver.capture);
	az04_codec_check_channels(&priv->dai_driver.playback);

	priv->mute_gpio = devm_gpiod_get_optional(dev, "mute", GPIOD_OUT_HIGH);
	if (IS_ERR(priv->mute_gpio))
		return dev_err_probe(dev, PTR_ERR(priv->mute_gpio),
				     "Failed to get mute GPIO");

	priv->reset_gpio = devm_gpiod_get_optional(dev, "reset", GPIOD_OUT_HIGH);
	if (IS_ERR(priv->reset_gpio))
		return dev_err_probe(dev, PTR_ERR(priv->reset_gpio),
				     "Failed to get reset GPIO");

	dev_set_drvdata(dev, priv);

	return devm_snd_soc_register_component(dev, &az04_codec_component_driver,
					       &priv->dai_driver, 1);
}

static const struct of_device_id az04_codec_of_match[] = {
	{ .compatible = "inmusic,az04-codec", },
	{}
};
MODULE_DEVICE_TABLE(of, az04_codec_of_match);

static struct platform_driver az04_codec_driver = {
	.driver = {
		.name = "az04-codec",
		.of_match_table = az04_codec_of_match,
	},
	.probe = az04_codec_probe,
};
module_platform_driver(az04_codec_driver);

MODULE_AUTHOR("John Keeping <jkeeping@inmusicbrands.com>");
MODULE_DESCRIPTION("inMusic AZ04 ASoC codec driver");
MODULE_LICENSE("GPL v2");
