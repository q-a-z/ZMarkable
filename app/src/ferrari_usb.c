/*
 * The clocks and the extras of the USB OTG controller, which the clock
 * driver of the SoC knows nothing about: the bus root and the controller
 * gate in the CCM, and the over-current disable of the USBNC block, as the
 * stock firmware has them, see drivers/clk/imx/clk-imx8mm.c and
 * drivers/usb/chipidea/usbmisc_imx.c there.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"

#include <stdint.h>

#include <zephyr/init.h>

/* The block of the controller's analog part, USB_PHY1 at 0x400 in the
 * map of the pack of the SoC; the clock block is known there as
 * CCM_BASE. */
#define USBNC_MISC_BASE	0x32e40200u

/* The roots of the USB controllers, as enable_usboh3_clk() in the boot
 * loader has them: the bus from the 500 MHz system PLL, and the core and
 * the PHY references at 100 MHz from the first one.  The offsets are
 * into the root registers of the clock block: the bus slice starts at
 * 0x8800 and the peripheral slice at 0xa000, each root taking 0x80; a
 * root is on with bit 28 and takes its source in bits 24 to 26. */
#define CCM_USB_BUS_ROOT	0x8b80
#define CCM_USB_CORE_REF_ROOT	0xb100
#define CCM_USB_PHY_REF_ROOT	0xb180
#define CCM_USB1_CTRL_GATE	0x44d0
#define CCM_ROOT_ON		(1u << 28)
#define CCM_ROOT_SEL(n)		((n) << 24)

/* The first control register of the USBNC block. */
#define USBNC_USB_CTRL1		0x0
#define USBNC_OVER_CUR_DIS	(1u << 7)

static void out32(uintptr_t block, uint32_t off, uint32_t value)
{
	*(volatile uint32_t *)(block + off) = value;
}

static uint32_t in32(uintptr_t block, uint32_t off)
{
	return *(volatile uint32_t *)(block + off);
}

int ferrari_usb_bring_up_clocks(void)
{
	uintptr_t ccm = ferrari_map_device(CCM_BASE, 0x10000);
	uintptr_t usbnc = ferrari_map_device(USBNC_MISC_BASE, 0x1000);

	/* The controller clocks, and its gate. */
	out32(ccm, CCM_USB1_CTRL_GATE, in32(ccm, CCM_USB1_CTRL_GATE) & ~3u);
	out32(ccm, CCM_USB_BUS_ROOT, CCM_ROOT_ON | CCM_ROOT_SEL(1));
	out32(ccm, CCM_USB_CORE_REF_ROOT, CCM_ROOT_ON | CCM_ROOT_SEL(1));
	out32(ccm, CCM_USB_PHY_REF_ROOT, CCM_ROOT_ON | CCM_ROOT_SEL(1));
	out32(ccm, CCM_USB1_CTRL_GATE, in32(ccm, CCM_USB1_CTRL_GATE) | 3u);

	/* The jack has no over-current sensing, as the stock firmware
	 * says with disable-over-current. */
	out32(usbnc, USBNC_USB_CTRL1, in32(usbnc, USBNC_USB_CTRL1) | USBNC_OVER_CUR_DIS);

	return 0;
}

static int ferrari_usb_init(void)
{
	return ferrari_usb_bring_up_clocks();
}

/* Late enough that the device mapping is on solid ground, and still
 * before the device stack touches the controller, which it first does
 * when the devices come up. */
SYS_INIT(ferrari_usb_init, POST_KERNEL, 90);
