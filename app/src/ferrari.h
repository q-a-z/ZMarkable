/*
 * Calls of the Rust part that are implemented in C.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef FERRARI_OS_FERRARI_H
#define FERRARI_OS_FERRARI_H

#include <stddef.h>
#include <stdint.h>

/* Implemented in Rust, see rust/src/lib.rs. */
extern void rust_main(void);

/* Shared with display.rs. The caller must own the display throughout. */
struct ui_status {
	uint32_t page;
	int32_t error;
	uint32_t frames, draw_ms, transfer_ms, logo_ms;
};
extern int rust_ui(uint32_t command, struct ui_status *out);

/* Valid until the caller releases the display, 405 x 1084 words. */
extern const uint32_t *rust_logo_frame(void);

/* Go back to the stock firmware: mark the active slot as failed, so that
 * the boot loader starts the other slot next time, and reset the tablet.
 * Does not return. */
extern void ferrari_return_to_stock(void);

/* Which stage the Rust part has to reach before a diagnostic image goes back
 * to the stock firmware, or -1 for the image itself.  See probe.c.
 */
extern int ferrari_probe_stage(void);

/* After how many milliseconds a diagnostic image goes back to the stock
 * firmware, or 0 for the image itself.
 */
extern int32_t ferrari_auto_return_ms(void);

/* Reset the tablet.  Does not return. */
extern void ferrari_reset(void);

/* Wait for about the given number of milliseconds without sleeping. */
extern void ferrari_busy_wait_ms(int32_t ms);

/* Map a physical device region, and return the address to access it
 * through.
 */
extern uintptr_t ferrari_map_device(uintptr_t phys_addr, size_t size);

/* Bring the clocks of the USB controller up, see ferrari_usb.c. */
extern int ferrari_usb_bring_up_clocks(void);

/* Restart the timeout of the watchdog the boot loader arms. */
extern void ferrari_watchdog_kick(void);

/* Bring up the status LED, or leave it dark when it cannot be reached. */
extern int ferrari_led_init(void);

/* Switch the status LED on or off. */
extern void ferrari_led_set(int on);

#endif /* FERRARI_OS_FERRARI_H */
