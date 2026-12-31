/*
 * The status LED of the tablet: an AW99703 LED driver behind the LED_EN
 * GPIO on the first I2C bus.  The register sequence is the one of the boot
 * loader, board_led_init and board_led_on/off in its SPL, which also blinks
 * this LED for its recovery heartbeat.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"
#include "pen.h"

#include <stdint.h>

#include <zephyr/device.h>
#include <zephyr/devicetree.h>
#include <zephyr/drivers/gpio.h>
#include <zephyr/drivers/i2c.h>

/* The enable GPIO and the bus of the chip, see the device tree. */
#define LED_EN_NODE	DT_NODELABEL(gpio3)
#define LED_EN_PIN	24
#define LED_I2C_NODE	DT_NODELABEL(i2c1_gpio)
#define LED_I2C_ADDR	0x36

/* Registers of the AW99703. */
#define AW99703_MODE		0x02
#define AW99703_LEDCUR		0x03
#define AW99703_BSTCTR2		0x05
#define AW99703_ONOFF_RAMP	0x09

/* Backlight mode without PWM dimming, the channels off and on. */
#define AW99703_MODE_OFF	0x10
#define AW99703_MODE_ON		0x11

K_MUTEX_DEFINE(ferrari_gpio5_bus);

static const struct device *const led_bus = DEVICE_DT_GET(LED_I2C_NODE);

/* One register of the chip.  The bus is bit-banged, and on every edge
 * of the clock the driver gives the chip up to a hundred milliseconds
 * to let it go: a write to a chip that holds the clock takes three
 * seconds, four of them the bring-up.  That is long past what the
 * watchdog forgives, and this runs in the main thread, which is the
 * one that services it; so the watchdog is restarted before every
 * write, and no write takes a tenth of its timeout.
 */
static int led_write(uint8_t reg, uint8_t value)
{
	uint8_t buf[2] = { reg, value };
	struct i2c_msg msg = {
		.buf = buf,
		.len = sizeof(buf),
		.flags = I2C_MSG_WRITE | I2C_MSG_STOP,
	};

	ferrari_watchdog_kick();

	if (k_mutex_lock(&ferrari_gpio5_bus, K_NO_WAIT)) {
		return -EBUSY;
	}
	int rc = i2c_transfer(led_bus, &msg, 1, LED_I2C_ADDR);
	k_mutex_unlock(&ferrari_gpio5_bus);
	return rc;
}

int ferrari_led_init(void)
{
	const struct device *en = DEVICE_DT_GET(LED_EN_NODE);
	int ret;

	/* The image has to come up without the LED, so a failure here only
	 * leaves it dark. */
	if (!device_is_ready(en) || !device_is_ready(led_bus)) {
		return -1;
	}

	ret = gpio_pin_configure(en, LED_EN_PIN, GPIO_OUTPUT_HIGH);
	if (ret) {
		return ret;
	}

	/* Full scale current 4.8 mA, channels 1-3. */
	ret = led_write(AW99703_LEDCUR, 0x03);
	if (ret) {
		return ret;
	}

	/* Auto frequency, 10 uH inductor, typical EMI. */
	ret = led_write(AW99703_BSTCTR2, 0x40);
	if (ret) {
		return ret;
	}

	/* No ramping: the pulses of the image count, and have to read
	 * one by one. */
	ret = led_write(AW99703_ONOFF_RAMP, 0x00);
	if (ret) {
		return ret;
	}

	return led_write(AW99703_MODE, AW99703_MODE_OFF);
}

void ferrari_led_set(int on)
{
	(void)led_write(AW99703_MODE, on ? AW99703_MODE_ON : AW99703_MODE_OFF);
}
