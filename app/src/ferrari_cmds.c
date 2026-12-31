/*
 * The commands of the shell of the image, built with PROBE=shell: the
 * image stays up and answers over the USB console, so that the display
 * sequence can be run from the host without a new image for every
 * attempt.  The commands of the shell itself read and write the
 * registers of the tablet, devmem among them.
 *
 * The image is left to itself while it answers, so it does not depend
 * on the Rust part for two things it otherwise provides:
 *
 *  - the watchdog is serviced here as well, as long as the kernel
 *    clock runs: whatever happens to the Rust part, the tablet is not
 *    reset into the boot loader, where nothing can reach it;
 *  - in diagnostic builds only, fifteen minutes without a command send the tablet back to the
 *    stock firmware by the way of the command "reboot".  A session
 *    that lost its port costs a quarter of an hour, not the tablet.
 *
 * The light of the image is served by the Rust part as always.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"
#include "pen.h"
#include "logo.h"

#include <errno.h>
#include <stddef.h>
#include <string.h>

#include <zephyr/kernel.h>
#include <zephyr/init.h>
#include <zephyr/shell/shell.h>

/* How long the tablet stays in the image without a command. */
#define QUIET_RETURN_MS		(15 * 60 * 1000)

/* The last time a command was given. */
static int64_t last_command_ms;

static void watchdog_feed(struct k_timer *timer)
{
	ARG_UNUSED(timer);

	ferrari_watchdog_kick();
}

#ifndef FERRARI_READER
static void quiet_return(struct k_work *work)
{
	ARG_UNUSED(work);

	if (k_uptime_get() - last_command_ms >= QUIET_RETURN_MS) {
		printk("shell: fifteen minutes without a command, going back to the stock firmware\n");
		k_msleep(200);
		ferrari_return_to_stock();
	}
}

K_WORK_DEFINE(quiet_work, quiet_return);

static void quiet_check(struct k_timer *timer)
{
	ARG_UNUSED(timer);

	k_work_submit(&quiet_work);
}

K_TIMER_DEFINE(quiet_timer, quiet_check, NULL);
#endif
K_TIMER_DEFINE(watchdog_timer, watchdog_feed, NULL);



/* Every command counts as the session being alive. */
static void touched(void)
{
	last_command_ms = k_uptime_get();
}

/* The display commands touch what the main thread touches for its
 * screens, so they are refused while the image has the display: its
 * screens are on their way then, and a try afterwards gets through.
 */
static bool display_taken(const struct shell *sh)
{
	touched();
	if (ferrari_display_take() == 0) {
		return false;
	}
	shell_print(sh, "the display is in use by the image: try again later");

	return true;
}

static int cmd_ui(const struct shell *sh, size_t argc, char **argv)
{
	static const char *const names[] = { "status", "logo", "home", "notes", "grid", "refresh", "", "reader", "day", "radio", "book" };
	struct ui_status s;
	ARG_UNUSED(argc);
	for (unsigned i = 0; i < ARRAY_SIZE(names); i++) {
		if (i == 1 || i == 6 || strcmp(argv[1], names[i]) != 0) {
			continue;
		}
		if (display_taken(sh)) {
			return -EBUSY;
		}
		int ret = rust_ui(i, &s);
		ferrari_display_give();
		shell_print(sh, "ui page=%s rc=%d error=%d frames=%u draw_ms=%u transfer_ms=%u logo_ms=%u",
			    s.page == 12 ? "dashboard" : s.page == 13 ? "apps" :
			    s.page == 11 ? "settings" :
			    (s.page && s.page < ARRAY_SIZE(names)) ? names[s.page] : "none",
			    ret, s.error, s.frames,
			    s.draw_ms, s.transfer_ms, s.logo_ms);
		return ret;
	}
	shell_help(sh);
	return -EINVAL;
}

/* A manual probe can change the panel without updating Rust's history. */
static void invalidate_ui(void)
{
	struct ui_status ignored;
	(void)rust_ui(6, &ignored);
}

static int cmd_fpga(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	if (display_taken(sh)) {
		return -EBUSY;
	}
	(void)ferrari_logo_fpga(&step);
	ferrari_display_give();
	shell_print(sh, "fpga: step %d, spi error %d, id match %d, id",
		    step, logo_fpga_spi_error, logo_fpga_id_match);
	for (size_t i = 4; i < 8; i++) {
		shell_fprintf(sh, SHELL_NORMAL, " %02x", logo_fpga_id_response[i]);
	}
	shell_print(sh, "");

	return step == LOGO_FPGA_DONE ? 0 : -EIO;
}

static int cmd_pmic(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;
	int ret;

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	if (display_taken(sh)) {
		return -EBUSY;
	}
	ret = ferrari_logo_pmic(&step);
	ferrari_display_give();
	shell_print(sh, "pmic: return %d, step %d, error %d, mode/vcom/voltages",
		    ret, step, logo_pmic_error);
	for (size_t i = 0; i < 8; i++) {
		shell_fprintf(sh, SHELL_NORMAL, " %04x", logo_pmic_readback[i]);
	}
	shell_print(sh, "");

	return ret ? -EIO : 0;
}

static int cmd_panel(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;
	int ret;

	if (display_taken(sh)) {
		return -EBUSY;
	}
	invalidate_ui();
	if (argc == 2 && strcmp(argv[1], "ink") == 0) {
		ret = ferrari_logo_pattern(0x000000u, &step);
	} else if (argc == 2 && strcmp(argv[1], "paper") == 0) {
		ret = ferrari_logo_pattern(0x249249u, &step);
	} else if (argc == 1 || strcmp(argv[1], "logo") == 0) {
		ret = ferrari_logo_panel(&step);
	} else {
		ferrari_display_give();
		shell_help(sh);
		return -EINVAL;
	}
	ferrari_display_give();
	shell_print(sh, "panel: return %d, step %d", ret, step);

	return ret ? -EIO : 0;
}

/* Put a frame on the panel without touching the pipeline, so that
 * its registers can be changed in between and the effect seen. */
static int hex_number(const char *text, uint32_t *number);

static int cmd_frame(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;
	int ret;
	uint32_t pattern;

	touched();
	if (display_taken(sh)) {
		return -EBUSY;
	}
	invalidate_ui();
	if (argc == 2 && hex_number(argv[1], &pattern) == 0) {
		ret = ferrari_logo_pattern_show(pattern, &step);
	} else {
		ferrari_display_give();
		shell_help(sh);
		return -EINVAL;
	}
	ferrari_display_give();
	shell_print(sh, "frame: return %d, step %d", ret, step);

	return ret ? -EIO : 0;
}

/* A number in hexadecimal, as the shell is given it.  Returns 0 when
 * it is one. */
static int hex_number(const char *text, uint32_t *number)
{
	uint32_t value = 0;

	if (*text == '\0') {
		return -1;
	}
	for (; *text; text++) {
		uint32_t digit;

		if (*text >= '0' && *text <= '9') {
			digit = (uint32_t)(*text - '0');
		} else if (*text >= 'a' && *text <= 'f') {
			digit = (uint32_t)(*text - 'a' + 10);
		} else if (*text >= 'A' && *text <= 'F') {
			digit = (uint32_t)(*text - 'A' + 10);
		} else {
			return -1;
		}
		value = value << 4 | digit;
	}
	*number = value;

	return 0;
}

/* The registers of the display bridge: all of them read out, or one
 * written and read back.  The bridge has to be programmed. */
static int cmd_bridge(const struct shell *sh, size_t argc, char **argv)
{
	uint32_t reg = 0;
	uint32_t value = 0;
	uint8_t read = 0;

	touched();
	if (display_taken(sh)) {
		return -EBUSY;
	}
	if (argc == 4 && strcmp(argv[1], "set") == 0 && hex_number(argv[2], &reg) == 0 &&
	    reg < 0x100 && hex_number(argv[3], &value) == 0 && value < 0x100) {
		if (ferrari_bridge_set((uint8_t)reg, (uint8_t)value)) {
			ferrari_display_give();
			shell_print(sh, "bridge: 0x%02x was not taken", (unsigned)reg);
			return -EIO;
		}
	} else if (argc != 1) {
		ferrari_display_give();
		shell_help(sh);
		return -EINVAL;
	}

	for (uint32_t base = 0; base < 0x100; base += 16) {
		char line[64];
		size_t used = 0;

		used = (size_t)snprintf(line, sizeof(line), "bridge %02x:", (unsigned)base);
		for (uint32_t i = 0; i < 16; i++) {
			if (ferrari_bridge_register((uint8_t)(base + i), &read)) {
				used += (size_t)snprintf(line + used, sizeof(line) - used, " --");
			} else {
				used += (size_t)snprintf(line + used, sizeof(line) - used, " %02x",
							 read);
			}
		}
		printk("%s\n", line);
		k_msleep(60);
	}
	ferrari_display_give();

	return 0;
}

/* One register of the PMIC of the panel, 16 bits: read, or written
 * with a value and read back. */
static int cmd_pmicreg(const struct shell *sh, size_t argc, char **argv)
{
	uint32_t reg = 0;
	uint32_t value = 0;
	uint16_t read = 0xffff;
	int ret;

	touched();
	if (display_taken(sh)) {
		return -EBUSY;
	}
	if (argc == 3 && hex_number(argv[1], &reg) == 0 && reg < 0x100 &&
	    hex_number(argv[2], &value) == 0 && value < 0x10000) {
		ret = ferrari_pmic_set((uint8_t)reg, (uint16_t)value);
		if (ret) {
			ferrari_display_give();
			shell_print(sh, "pmic 0x%02x was not written", (unsigned)reg);
			return -EIO;
		}
	} else if (argc != 2 || hex_number(argv[1], &reg) != 0 || reg >= 0x100) {
		ferrari_display_give();
		shell_help(sh);
		return -EINVAL;
	}

	ret = ferrari_pmic_register((uint8_t)reg, &read);
	ferrari_display_give();
	shell_print(sh, "pmic 0x%02x: %d %04x", (unsigned)reg, ret, read);

	return ret ? -EIO : 0;
}

static int cmd_led_on(const struct shell *sh, size_t argc, char **argv)
{
	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	touched();
	if (ferrari_led_init()) {
		shell_print(sh, "the light cannot be reached");
		return -EIO;
	}
	ferrari_led_set(1);

	return 0;
}

static int cmd_led_off(const struct shell *sh, size_t argc, char **argv)
{
	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	touched();
	if (ferrari_led_init()) {
		shell_print(sh, "the light cannot be reached");
		return -EIO;
	}
	ferrari_led_set(0);

	return 0;
}

static int cmd_battery(const struct shell *sh, size_t argc, char **argv)
{
	int percent = -1;
	int voltage_mv = -1;
	int ret;

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	if (display_taken(sh)) {
		return -EBUSY;
	}
	ret = ferrari_battery(&percent, &voltage_mv);
	ferrari_display_give();
	shell_print(sh, "battery: return %d, %d %%, %d mV", ret, percent, voltage_mv);

	return ret ? -EIO : 0;
}

/* How much of their stacks the threads have used so far: the shell on
 * this one when it drew the logo, the image on the main thread when it
 * drew its screens.  One thread a line, and a pause after each: the
 * console sends what it can and drops the rest, so the analyzer itself,
 * which prints its whole table at once, loses the end of it. */
/* The threads of the image, noted first and printed afterwards: the
 * walk through them runs with the kernel locked, where nobody sleeps. */
static const struct k_thread *seen[16];
static size_t seen_count;

static void note_thread(const struct k_thread *thread, void *user_data)
{
	ARG_UNUSED(user_data);

	if (seen_count < ARRAY_SIZE(seen)) {
		seen[seen_count++] = thread;
	}
}

/* The walk hands the threads out as constant, the name and the stack
 * of one are asked of it as changeable: the kernel says so itself. */
static void print_thread(const struct k_thread *constant)
{
	struct k_thread *thread = (struct k_thread *)constant;
	const char *name = k_thread_name_get(thread);
	size_t unused = 0;

	if (k_thread_stack_space_get(thread, &unused)) {
		printk("stacks: %-16s cannot tell\n", name ? name : "(unnamed)");
	} else {
		printk("stacks: %-16s used %u of %u\n", name ? name : "(unnamed)",
		       (unsigned)(thread->stack_info.size - unused),
		       (unsigned)thread->stack_info.size);
	}
	k_msleep(40);
}

static int cmd_stacks(const struct shell *sh, size_t argc, char **argv)
{
	ARG_UNUSED(sh);
	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	touched();
	seen_count = 0;
	k_thread_foreach(note_thread, NULL);
	printk("stacks: the threads of the image\n");
	k_msleep(40);
	for (size_t i = 0; i < seen_count; i++) {
		print_thread(seen[i]);
	}

	return 0;
}

SHELL_STATIC_SUBCMD_SET_CREATE(sub_led,
	SHELL_CMD_ARG(on, NULL, "switch the light on", cmd_led_on, 1, 0),
	SHELL_CMD_ARG(off, NULL, "switch the light off", cmd_led_off, 1, 0),
	SHELL_SUBCMD_SET_END);

static int cmd_reboot(const struct shell *sh, size_t argc, char **argv)
{
	ARG_UNUSED(argc);
	ARG_UNUSED(argv);

	touched();
	shell_print(sh, "going back to the stock firmware");
	k_msleep(100);

	ferrari_return_to_stock();

	return 0;
}

/* Temporary: the pipeline brought up and left sending, the display
 * staying with the shell until dsioff, for the registers of the tablet
 * to be changed around a pipeline that runs. */
static int cmd_dsigo(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;
	int ret;

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);
	if (display_taken(sh)) {
		return -EBUSY;
	}
	invalidate_ui();
	ret = ferrari_dsi_go(&step);
	if (ret) {
		ferrari_display_give();
	}
	shell_print(sh, "dsigo: return %d, step %d, lanes %08x", ret, step,
		    ret ? 0 : ferrari_lanes_probe());

	return ret ? -EIO : 0;
}

/* Temporary: what the lanes did over the last twenty milliseconds. */
static int cmd_lanes(const struct shell *sh, size_t argc, char **argv)
{
	uint32_t lanes = ferrari_lanes_probe();

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);
	shell_print(sh, "lanes: ever %04x, always %04x", (unsigned)(lanes >> 16),
		    (unsigned)(lanes & 0xffffu));

	return 0;
}

/* Temporary: the measuring pattern of the panel. */
static int cmd_bars(const struct shell *sh, size_t argc, char **argv)
{
	int step = 0;
	int ret;

	ARG_UNUSED(argc);
	ARG_UNUSED(argv);
	if (display_taken(sh)) {
		return -EBUSY;
	}
	invalidate_ui();
	ret = ferrari_logo_bars_show(&step);
	ferrari_display_give();
	shell_print(sh, "bars: return %d, step %d", ret, step);

	return ret ? -EIO : 0;
}

/* Temporary: the pipeline of dsigo put to rest. */
static int cmd_dsioff(const struct shell *sh, size_t argc, char **argv)
{
	ARG_UNUSED(argc);
	ARG_UNUSED(argv);
	ferrari_dsi_off();
	ferrari_display_give();
	shell_print(sh, "the pipeline is off");

	return 0;
}

SHELL_CMD_ARG_REGISTER(ui, NULL, "ui status|home|reader|day|radio|book|notes|grid|refresh", cmd_ui, 2, 0);
SHELL_CMD_REGISTER(fpga, NULL, "program the display bridge FPGA", cmd_fpga);
SHELL_CMD_REGISTER(dsigo, NULL, "pipeline up and left sending (temporary)", cmd_dsigo);
SHELL_CMD_REGISTER(bars, NULL, "the measuring pattern of the panel (temporary)", cmd_bars);
SHELL_CMD_REGISTER(lanes, NULL, "did the DSI lanes leave the stop state (temporary)", cmd_lanes);
SHELL_CMD_REGISTER(dsioff, NULL, "pipeline of dsigo off (temporary)", cmd_dsioff);
SHELL_CMD_REGISTER(pmic, NULL, "set the PMIC of the panel up", cmd_pmic);
SHELL_CMD_ARG_REGISTER(panel, NULL,
		   "put a picture on the panel: logo, ink (black) or paper (white)",
		   cmd_panel, 1, 1);
SHELL_CMD_ARG_REGISTER(frame, NULL,
		       "put a frame of one 24-pulse pattern on the panel, in hex: frame 249249",
		       cmd_frame, 2, 0);
SHELL_CMD_ARG_REGISTER(bridge, NULL,
		       "registers of the display bridge, read; bridge set <reg> <value> writes one",
		       cmd_bridge, 1, 3);
SHELL_CMD_ARG_REGISTER(pmicreg, NULL,
		       "a 16-bit register of the PMIC: pmicreg <reg> [<value>]",
		       cmd_pmicreg, 2, 1);
SHELL_CMD_REGISTER(battery, NULL, "the fuel gauge of the tablet", cmd_battery);
SHELL_CMD_REGISTER(led, &sub_led, "the light of the tablet", NULL);
SHELL_CMD_REGISTER(reboot, NULL, "go back to the stock firmware", cmd_reboot);
SHELL_CMD_REGISTER(stacks, NULL, "how much of their stacks the threads have used", cmd_stacks);

/* The shell comes up with the kernel, before the port exists, and what
 * it prints then never leaves the tablet: the greeting comes once the
 * host can have noticed the port, as in the probe "panel".  The prompt
 * of the shell appears with the first line typed. */
static int ferrari_cmds_start(void)
{
	last_command_ms = k_uptime_get();
	k_timer_start(&watchdog_timer, K_SECONDS(5), K_SECONDS(5));
#ifndef FERRARI_READER
	k_timer_start(&quiet_timer, K_SECONDS(60), K_SECONDS(60));
#endif

	k_msleep(1500);
	printk("*** ferrari-os shell: type help and press Enter ***\n");

	return 0;
}
/* After the console of the image, which comes up at priority 90. */
SYS_INIT(ferrari_cmds_start, APPLICATION, 99);

static int cmd_pen(const struct shell *sh, size_t argc, char **argv)
{
	touched();
	if (argc == 2 && !strcmp(argv[1], "taps")) {
		ferrari_pen_taps(sh);
		return 0;
	}
	if (argc == 2 && !strcmp(argv[1], "start")) {
		int rc = ferrari_pen_start();
		shell_print(sh, "pen start rc=%d", rc);
		return rc;
	}
	if (argc == 2 && !strcmp(argv[1], "stop")) {
		ferrari_pen_stop();
	} else if (argc == 2 && strcmp(argv[1], "status")) {
		return -EINVAL;
	}
	ferrari_pen_status(sh);
	return 0;
}
SHELL_CMD_ARG_REGISTER(pen, NULL, "pen start | status | taps | stop", cmd_pen, 1, 1);
