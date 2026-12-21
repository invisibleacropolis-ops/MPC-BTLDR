// SPDX-License-Identifier: GPL-2.0-only
/*
 * Copyright (C) 2024 inMusic Brands Ltd.
 *
 * A generic driver to read input multiplexed over SPI via
 * parallel-to-serial conversion.
 */

#include <linux/delay.h>
#include <linux/device.h>
#include <linux/gpio/consumer.h>
#include <linux/input.h>
#include <linux/of.h>
#include <linux/spi/spi.h>


struct inmusic_cs_button_data {
	unsigned int type;
	unsigned int code;
	int encoder_a;
	int value;
	int threshold;
	int last_state;
	int count;
	bool armed;
};

struct inmusic_cs {
	struct spi_device *spi;
	struct input_dev *input;
	struct gpio_desc *load_gpio;

	u8 *rx_buffer;
	struct hrtimer timer;
	ktime_t poll_interval;

	struct work_struct work;
	bool active;

	int nbuttons;
	struct inmusic_cs_button_data data[];
};

static void inmusic_cs_handle_button(struct input_dev *input,
				     struct inmusic_cs_button_data *button,
				     int state)
{
	struct inmusic_cs *cs = input_get_drvdata(input);

	if (state != button->last_state) {
		dev_dbg(&input->dev, "button %u state %u\n",
			(unsigned int)(button - &cs->data[0]), state);

		button->count = 0;
		button->last_state = state;
	}

	if (button->count < button->threshold)
		if (++button->count == button->threshold)
			input_event(input, button->type, button->code, state);
}

static void inmusic_cs_handle_encoder(struct input_dev *input,
				      struct inmusic_cs_button_data *button,
				      int state)
{
	struct inmusic_cs *cs = input_get_drvdata(input);

	if (state != button->last_state) {
		dev_dbg(&input->dev, "encoder %u state %u armed=%d dir=%d\n",
			(unsigned int)(button - &cs->data[0]),
			state, button->count, button->value);

		button->count = 0;
		button->last_state = state;
	}

	if (button->count >= button->threshold ||
	    ++button->count != button->threshold)
		return;

	switch (state) {
	case 0x0:
		if (button->armed) {
			dev_dbg(&input->dev, "encoder %u event %d\n",
				(unsigned int)(button - &cs->data[0]),
				button->value);

			input_report_rel(input, button->code, button->value);
			button->armed = false;
		}
		break;

	case 0x1:
	case 0x3:
		if (button->armed)
			button->value = 2 - state;
		break;

	case 0x2:
		button->armed = true;
		break;
	}

}

static void inmusic_cs_report(struct inmusic_cs *cs)
{
	for (int i = 0; i < cs->nbuttons; i++) {
		struct inmusic_cs_button_data *button = &cs->data[i];
		int byte = i / 8;
		int bit = i % 8;
		int state;

		/* Skip the second line on encoders. */
		if (button->type == EV_SYN)
			continue;

		state = !!(cs->rx_buffer[byte] & BIT(bit));
		if (button->encoder_a >= 0) {
			int a;

			byte = button->encoder_a / 8;
			bit = button->encoder_a % 8;

			a = !!(cs->rx_buffer[byte] & BIT(bit));

			/* Convert from gray encoding. */
			if (a & 1)
				state = !state;

			state = state | (a << 1);

			inmusic_cs_handle_encoder(cs->input, button, state);
		} else {
			inmusic_cs_handle_button(cs->input, button, state);
		}

	}

	input_sync(cs->input);
}

static void inmusic_cs_poll(struct input_dev *input)
{
	struct inmusic_cs *cs = input_get_drvdata(input);
	int ret;

	gpiod_set_value_cansleep(cs->load_gpio, 1);
	gpiod_set_value_cansleep(cs->load_gpio, 0);

	ret = spi_read(cs->spi, cs->rx_buffer, DIV_ROUND_UP(cs->nbuttons, 8));
	if (ret < 0) {
		dev_err(&cs->spi->dev,
			"failed to read control surface state: %d", ret);
		return;
	}

	inmusic_cs_report(cs);
}

static void inmusic_cs_async_restart(struct inmusic_cs *cs)
{
	if (!READ_ONCE(cs->active))
		return;

	if (WARN_ON(hrtimer_active(&cs->timer)))
		return;

	hrtimer_forward_now(&cs->timer, cs->poll_interval);
	hrtimer_start_expires(&cs->timer, HRTIMER_MODE_ABS_HARD);
}

static void inmusic_cs_work(struct work_struct *work)
{
	struct inmusic_cs *cs = container_of(work, struct inmusic_cs, work);

	inmusic_cs_poll(cs->input);
	inmusic_cs_async_restart(cs);
}

static enum hrtimer_restart inmusic_cs_hrtimer_cb(struct hrtimer *timer)
{
	struct inmusic_cs *cs = container_of(timer, struct inmusic_cs, timer);

	queue_work(system_highpri_wq, &cs->work);
	return HRTIMER_NORESTART;
}

static int inmusic_cs_hrtimer_open(struct input_dev *input)
{
	struct inmusic_cs *cs = input_get_drvdata(input);

	WRITE_ONCE(cs->active, true);
	hrtimer_start(&cs->timer, cs->poll_interval, HRTIMER_MODE_REL_HARD);
	return 0;
}

static void inmusic_cs_hrtimer_close(struct input_dev *input)
{
	struct inmusic_cs *cs = input_get_drvdata(input);

	WRITE_ONCE(cs->active, false);
	hrtimer_cancel(&cs->timer);
	cancel_work_sync(&cs->work);
}

static int inmusic_cs_suspend(struct device *dev)
{
	struct inmusic_cs *cs = dev_get_drvdata(dev);

	dev_info(dev, "%s: active=%d\n", __func__, cs->active);

	if (cs->input->open != inmusic_cs_hrtimer_open)
		return 0;

	mutex_lock(&cs->input->mutex);

	if (cs->active)
		inmusic_cs_hrtimer_close(cs->input);

	mutex_unlock(&cs->input->mutex);

	return 0;
}

static int inmusic_cs_resume(struct device *dev)
{
	struct inmusic_cs *cs = dev_get_drvdata(dev);
	int ret = 0;

	dev_info(dev, "%s: active=%d\n", __func__, cs->active);

	if (cs->input->open != inmusic_cs_hrtimer_open)
		return 0;

	mutex_lock(&cs->input->mutex);

	if (input_device_enabled(cs->input))
		ret = inmusic_cs_hrtimer_open(cs->input);

	mutex_unlock(&cs->input->mutex);

	return ret;
}

DEFINE_SIMPLE_DEV_PM_OPS(inmusic_cs_pm_ops,
		inmusic_cs_suspend, inmusic_cs_resume);

static int inmusic_cs_probe(struct spi_device *spi)
{
	struct device *dev = &spi->dev;
	struct inmusic_cs_button_data *button;
	struct fwnode_handle *child;
	struct input_dev *input;
	struct inmusic_cs *cs;
	unsigned int poll_interval_us = 0;
	int nbuttons;
	int ret;

	nbuttons = device_get_child_node_count(dev);
	if (nbuttons == 0)
		return dev_err_probe(dev, -EINVAL, "No buttons specified\n");

	cs = devm_kzalloc(dev, struct_size(cs, data, nbuttons), GFP_KERNEL);
	if (!cs)
		return -ENOMEM;

	spi_set_drvdata(spi, cs);

	cs->rx_buffer = devm_kmalloc(dev, DIV_ROUND_UP(nbuttons, 8), GFP_KERNEL);
	if (!cs->rx_buffer)
		return -ENOMEM;

	if (device_property_read_u32(dev, "poll-interval-us", &poll_interval_us)) {
		unsigned int poll_interval;

		if (device_property_read_u32(dev, "poll-interval", &poll_interval))
			return dev_err_probe(dev, -EINVAL, "No poll interval specified\n");

		poll_interval_us = poll_interval * USEC_PER_MSEC;
	}

	cs->load_gpio = devm_gpiod_get(dev, "inmusic,load", GPIOD_OUT_HIGH);
	if (IS_ERR(cs->load_gpio))
		return dev_err_probe(dev, PTR_ERR(cs->load_gpio),
				     "failed to get load gpio\n");

	input = devm_input_allocate_device(dev);
	if (!input)
		return -ENOMEM;

	input_set_drvdata(input, cs);

	input->name = fwnode_get_name(dev_fwnode(dev));
	input->id.bustype = BUS_SPI;

	cs->spi = spi;
	cs->input = input;
	cs->nbuttons = nbuttons;

	button = &cs->data[0];
	device_for_each_child_node(dev, child) {
		unsigned int debounce_interval_us;

		if (fwnode_property_read_u32(child, "linux,code", &button->code)) {
			dev_err(dev, "button without keycode\n");
			fwnode_handle_put(child);
			return -EINVAL;
		}

		if (fwnode_property_read_u32(child, "linux,input-type",
					     &button->type))
			button->type = EV_KEY;

		if (fwnode_property_read_u32(child, "linux,input-value",
					     (u32 *)&button->value))
			button->value = 1;

		if (fwnode_property_read_u32(child, "debounce-interval-us",
					     &debounce_interval_us)) {
			unsigned int debounce_interval;

			if (fwnode_property_read_u32(child, "debounce-interval",
						     &debounce_interval))
				debounce_interval = 5;

			debounce_interval_us = debounce_interval * USEC_PER_MSEC;
		}

		button->encoder_a = -1;
		button->last_state = -1;
		button->threshold = DIV_ROUND_UP(debounce_interval_us, poll_interval_us);

		/*
		 * If this is the second line for a rotary encoder, assume
		 * this is this A input and look for the B line in the
		 * controls that have already been seen.
		 */
		if (button->type == EV_REL &&
		    test_bit(button->code, input->relbit)) {
			int i;

			for (i = 0; i < nbuttons; i++) {
				if (cs->data[i].type == button->type &&
				    cs->data[i].code == button->code)
					break;
			}

			button->type = EV_SYN;
			if (i == nbuttons) {
				dev_err(dev, "Failed to find matching input\n");
				continue;
			}

			cs->data[i].encoder_a = button - &cs->data[0];
			dev_dbg(dev, "Matched %d with %d for encoder\n",
				cs->data[i].encoder_a, i);
		} else {
			input_set_capability(input, button->type, button->code);
		}

		button++;
	}

	if (poll_interval_us < USEC_PER_MSEC) {
		input->open = inmusic_cs_hrtimer_open;
		input->close = inmusic_cs_hrtimer_close;

		cs->poll_interval = ns_to_ktime(poll_interval_us * NSEC_PER_USEC);

		hrtimer_setup(&cs->timer, &inmusic_cs_hrtimer_cb,
			      CLOCK_MONOTONIC, HRTIMER_MODE_REL_HARD);

		INIT_WORK(&cs->work, inmusic_cs_work);
	} else {
		ret = input_setup_polling(input, inmusic_cs_poll);
		if (ret)
			dev_err_probe(dev, ret, "failed to setup polling\n");

		input_set_poll_interval(input, poll_interval_us / USEC_PER_MSEC);
	}

	ret = input_register_device(input);
	if (ret)
		dev_err_probe(dev, ret, "failed to register input device\n");

	/* report initial state of the control surface */
	inmusic_cs_poll(input);

	return 0;
}

static const struct of_device_id inmusic_cs_of_match[] = {
	{ .compatible = "inmusic,cs-spi", },
	{ }
};
MODULE_DEVICE_TABLE(of, inmusic_cs_of_match);

static const struct spi_device_id inmusic_cs_spi_ids[] = {
	{ .name = "cs-spi" },
	{ }
};
MODULE_DEVICE_TABLE(spi, inmusic_cs_spi_ids);

static struct spi_driver inmusic_cs_driver = {
	.probe		= inmusic_cs_probe,
	.id_table	= inmusic_cs_spi_ids,
	.driver		= {
		.name		= "inmusic-cs",
		.pm		= pm_sleep_ptr(&inmusic_cs_pm_ops),
		.of_match_table	= inmusic_cs_of_match,
	},
};
module_spi_driver(inmusic_cs_driver);

MODULE_DESCRIPTION("inMusic control surface input driver");
MODULE_AUTHOR("John Keeping <jkeeping@inmusicbrands.com>");
MODULE_LICENSE("GPL v2");
