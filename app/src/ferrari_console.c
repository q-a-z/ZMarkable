/*
 * The USB console of the image, brought up with a context of its own.
 *
 * The sequence is the one of the boot initializer of the CDC class of
 * the stack, cdc_acm_serial.c, which leaves the controller untouched on
 * this board: run from here, it programs it and the host sees the
 * serial port.  The diagnostic probe "usb" found this by running the
 * sequence step by step, see probe.c.  The initializer of the stack is
 * not built, CONFIG_CDC_ACM_SERIAL_INITIALIZE_AT_BOOT: it would run
 * after this one, find the class taken, and complain on the console.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"

#include <zephyr/device.h>
#include <zephyr/devicetree.h>
#include <zephyr/init.h>
#include <zephyr/kernel.h>
#include <zephyr/usb/usbd.h>

USBD_DEVICE_DEFINE(ferrari_usbd,
		   DEVICE_DT_GET(DT_NODELABEL(zephyr_udc0)),
		   0x2fe3, 0x0004);
USBD_DESC_LANG_DEFINE(ferrari_lang);
USBD_DESC_MANUFACTURER_DEFINE(ferrari_mfr, "ferrari-os");
USBD_DESC_PRODUCT_DEFINE(ferrari_product, "ferrari-os console");
/* A string of its own: the stack would otherwise take the number from
 * the hardware information driver, which this SoC has none of. */
USBD_DESC_STRING_DEFINE(ferrari_sn, "ferrari-os", USBD_DUT_STRING_SERIAL_NUMBER);
USBD_DESC_CONFIG_DEFINE(ferrari_fs_cfg_desc, "FS Configuration");
USBD_DESC_CONFIG_DEFINE(ferrari_hs_cfg_desc, "HS Configuration");
USBD_CONFIGURATION_DEFINE(ferrari_fs_config, 0, 125, &ferrari_fs_cfg_desc);
USBD_CONFIGURATION_DEFINE(ferrari_hs_config, 0, 125, &ferrari_hs_cfg_desc);

static int ferrari_console_init(void)
{
	/* The device support waits for the reset of the controller to end
	 * without a limit: on a controller whose clocks never came up that
	 * wait never ends, and the image with it.  Its registers answering
	 * is the proof the clocks are there. */
	uintptr_t usb = ferrari_map_device(0x32e40000u, 0x400);

	if ((*(volatile uint32_t *)(usb + 0x100) & 0xffu) != 0x40u) {
		printk("usb console: the controller does not answer, not bringing it up\n");
		return 0;
	}

	int err = usbd_add_descriptor(&ferrari_usbd, &ferrari_lang);

	if (err == 0) {
		err = usbd_add_descriptor(&ferrari_usbd, &ferrari_mfr);
	}
	if (err == 0) {
		err = usbd_add_descriptor(&ferrari_usbd, &ferrari_product);
	}
	if (err == 0) {
		err = usbd_add_descriptor(&ferrari_usbd, &ferrari_sn);
	}

	if (USBD_SUPPORTS_HIGH_SPEED && usbd_caps_speed(&ferrari_usbd) == USBD_SPEED_HS) {
		if (err == 0) {
			err = usbd_add_configuration(&ferrari_usbd, USBD_SPEED_HS,
						     &ferrari_hs_config);
		}
		if (err == 0) {
			err = usbd_register_all_classes(&ferrari_usbd, USBD_SPEED_HS, 1,
							NULL);
		}
		if (err == 0) {
			usbd_device_set_code_triple(&ferrari_usbd, USBD_SPEED_HS,
						    USB_BCC_MISCELLANEOUS, 0x02, 0x01);
		}
	}

	if (err == 0) {
		err = usbd_add_configuration(&ferrari_usbd, USBD_SPEED_FS,
					     &ferrari_fs_config);
	}
	if (err == 0) {
		err = usbd_register_all_classes(&ferrari_usbd, USBD_SPEED_FS, 1,
						NULL);
	}

	if (err == 0) {
		usbd_device_set_code_triple(&ferrari_usbd, USBD_SPEED_FS,
					    USB_BCC_MISCELLANEOUS, 0x02, 0x01);
	}
	if (err == 0) {
		err = usbd_init(&ferrari_usbd);
	}
	if (err == 0) {
		err = usbd_enable(&ferrari_usbd);
	}

	if (err) {
		printk("usb console: bring-up failed, %d\n", err);
	}

	return 0;
}
/* Late enough for everything the sequence depends on: the diagnostic
 * probe that found the working order runs at the same level. */
SYS_INIT(ferrari_console_init, APPLICATION, 90);
