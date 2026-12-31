/*
 * Diagnostic probes for the first boots on the tablet.
 *
 * A probe image goes back to the stock firmware as soon as it gets to its
 * point.  It is started from the second slot, so the time until the tablet is
 * back on its own system tells whether it got there:
 *
 *  - a probe that marks the slot as failed needs a single boot,
 *  - a probe that only resets the tablet needs three,
 *  - an image that hangs before its point is reset by the watchdog three
 *    times, which takes the longest.
 *
 * tools/build.sh picks the probe with PROBE=<name>:
 *
 *  entry   the boot loader has started the image          (probe_entry.S)
 *  kernel  the kernel has begun its initialisation        (probe.c)
 *  pre1    ... and brought up the clock control, the interrupt
 *          controller and the power-state interface
 *  pre2    ... and the system timer
 *  irq     ... and survived its first interrupt
 *  post    ... and the heap
 *  app     ... and everything else before main
 *  main    the Rust part has been entered                 (rust_probe)
 *  mapped  the slot-state registers are mapped and written
 *  timer   ... and the kernel clock wakes the thread up
 *  cycle   the whole image, which goes back by itself after a while
 *
 * These look into single things the initialisation depends on:
 *
 *  fp      a floating-point instruction is executed
 *  printf  the C library formats a string
 *  sleep   the kernel clock wakes the thread up
 *  vec     the trap of the floating-point instruction, and the interrupt of
 *          a kernel timer, are caught by handlers of their own
 *          (probe_vector.S); the time tells which came
 *  vecn    the same without the instruction
 *  seq     the kernel's handling of that trap, step by step
 *          (probe_steps.S); the time tells the first step that failed
 *  dep     the exception depth of the thread at that trap
 *  fwd     the kernel's handling of that trap, whole, from a table of
 *          its own that hands every exception over to the kernel
 *  panel   the panel is brought up, see logo.c: the bridge FPGA, the
 *          PMIC and the frames; the story of it goes to the USB
 *          console of the image as text, the picture stays on for a
 *          few seconds, and the light stays on when it worked
 *  shell   not a probe: the image stays up with the command shell on the
 *          USB console, see ferrari_cmds.c, and goes back by its
 *          command "reboot"
 *  usb     (retired) the USB console, whose bring-up now lives in
 *          ferrari_console.c
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"
#include "logo.h"

#include <zephyr/device.h>
#include <zephyr/devicetree.h>
#include <zephyr/init.h>
#include <zephyr/kernel.h>

#include <stdio.h>

/* Stage numbers of rust_probe(). */
#define PROBE_MAIN 0
#define PROBE_MAPPED 1
#define PROBE_TIMER 2

/* The slot-state register of the tablet, in the SNVS block. */
#define SNVS_LPGPR0_ADDR 0x30370090
#define SNVS_LPGPR0_PAGE 0xfffff000

int ferrari_probe_stage(void)
{
#if defined(FERRARI_PROBE_MAIN)
	return PROBE_MAIN;
#elif defined(FERRARI_PROBE_MAPPED)
	return PROBE_MAPPED;
#elif defined(FERRARI_PROBE_TIMER)
	return PROBE_TIMER;
#else
	return -1;
#endif
}

/* The slot is left alone, so that this counts as a failed boot. */
static __unused int probe_reset(void)
{
	ferrari_reset();

	return 0;
}

/* printk() has the same instruction when it saves the argument registers
 * for the formatting.  It goes below the stack pointer, so that the stack
 * stays as it was when the trap of it has been handled. */
static inline void probe_floating_point(void)
{
	__asm__ volatile("str q0, [sp, #-16]" : : : "memory");
}

/* Each probe comes right after the initialisation functions it tests.
 * Within a level the functions run by priority, and the kernel runs
 * each level after the one before. */
#ifdef FERRARI_PROBE_KERNEL
SYS_INIT(probe_reset, PRE_KERNEL_1, 0);
#endif
#ifdef FERRARI_PROBE_PRE1
SYS_INIT(probe_reset, PRE_KERNEL_1, 60);
#endif
#ifdef FERRARI_PROBE_PRE2
SYS_INIT(probe_reset, PRE_KERNEL_2, 1);
#endif
#ifdef FERRARI_PROBE_IRQ
/* The system timer is armed for the first time right before this.  The wait
 * is by the counter itself, so that it does not need the kernel clock. */
static int probe_irq(void)
{
	ferrari_busy_wait_ms(500);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_irq, PRE_KERNEL_2, 1);
#endif
#ifdef FERRARI_PROBE_POST
SYS_INIT(probe_reset, POST_KERNEL, 40);
#endif
#ifdef FERRARI_PROBE_APP
SYS_INIT(probe_reset, APPLICATION, 1);
#endif

/* These run with the rest of the kernel up. */
#ifdef FERRARI_PROBE_FP
static int probe_fp(void)
{
#ifdef FERRARI_PROBE_SHIFT
	/* Moves the code of the kernel, which comes after this, by a few
	 * instructions. */
	__asm__ volatile(".rept " STRINGIFY(FERRARI_PROBE_SHIFT) "\n"
			 "nop\n"
			 ".endr");
#endif
	probe_floating_point();
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_fp, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_PRINTF
static int probe_printf(void)
{
	char text[32];

	snprintf(text, sizeof(text), "probe %s %d", "text", 7);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_printf, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_SLEEP
static int probe_sleep(void)
{
	k_msleep(200);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_sleep, POST_KERNEL, 1);
#endif

/* Map the slot-state register, which runs with the memory management unit
 * on, and return its address. */
static __unused uintptr_t probe_map_slot_state(void)
{
	return ferrari_map_device(SNVS_LPGPR0_ADDR & SNVS_LPGPR0_PAGE, 0x1000) +
	       (SNVS_LPGPR0_ADDR & ~SNVS_LPGPR0_PAGE);
}

/* Mark the active slot as failed, as the fallback gesture of the image
 * does, so that a single boot tells that this point was reached. */
static __unused void probe_fail_slot(uintptr_t lpgpr0)
{
	uint32_t state = *(volatile uint32_t *)lpgpr0;

	switch ((state >> 4) & 3) {
	case 1:
		state |= 3U << 6;
		break;
	case 2:
		state |= 3U << 8;
		break;
	default:
		return;
	}
	*(volatile uint32_t *)lpgpr0 = state | (1U << 22);
}

#ifdef FERRARI_PROBE_PANEL
/* Diagnostic probe "panel": bring the panel up the way the image has
 * to, the bridge, the PMIC and the frames, see logo.c.  The story of it
 * goes to the USB console of the host as text, and the picture stays on
 * the panel for a few seconds before the tablet goes back, so that it
 * can be seen. */
static void probe_panel_fpga_print(int step)
{
	printk("fpga: step %d, spi error %d, id match %d, id",
	       step, logo_fpga_spi_error, logo_fpga_id_match);
	for (size_t i = 4; i < 8; i++) {
		printk(" %02x", logo_fpga_id_response[i]);
	}
	printk("\n");
}

static void probe_panel_pmic_print(int ret, int step)
{
	printk("pmic: return %d, step %d, error %d, mode/vcom/voltages",
	       ret, step, logo_pmic_error);
	for (size_t i = 0; i < 8; i++) {
		printk(" %04x", logo_pmic_readback[i]);
	}
	printk("\n");
}

static int probe_panel(void)
{
	uintptr_t lpgpr0 = probe_map_slot_state();
	int step = 0;
	int ret;

	printk("*** ferrari-os probe panel ***\n");
	/* The host needs a moment to notice the port. */
	k_msleep(1500);
	ferrari_watchdog_kick();
	printk("*** ferrari-os probe panel ***\n");

	ferrari_led_init();

	/* The bridge, then the PMIC of the panel, then the frames: each
	 * only when the one before it succeeded. */
	ferrari_logo_fpga(&step);
	ret = step != 0;
	k_msleep(100);
	ferrari_watchdog_kick();
	probe_panel_fpga_print(step);

	int pmic_step = 0;
	int pmic_ret = ret ? -1 : ferrari_logo_pmic(&pmic_step);

	k_msleep(100);
	ferrari_watchdog_kick();
	probe_panel_pmic_print(pmic_ret, pmic_step);

	/* The last failing stage for the falling back to read from the
	 * error counter of the first slot: 1 the bridge, 2 the PMIC, 3
	 * the frames. */
	int stage = ret ? 1 : pmic_ret ? 2 : 0;
	int panel_step = 0;
	int panel_ret = stage ? -1 : ferrari_logo_panel(&panel_step);

	if (!stage) {
		stage = panel_ret ? 3 : 0;
	}
	uint32_t state = *(volatile uint32_t *)lpgpr0;

	state = (state & ~(3u << 6)) | ((uint32_t)stage << 6);
	*(volatile uint32_t *)lpgpr0 = state | (1u << 22);

	printk("panel: return %d, step %d\n", panel_ret, panel_step);
	ferrari_led_set(0);

	/* The picture stays on the panel for a while, where it can be
	 * seen, before the tablet goes back. */
	printk("panel: going back in twelve seconds\n");
	for (int i = 0; i < 120; i++) {
		k_msleep(100);
		ferrari_watchdog_kick();
	}
	probe_fail_slot(lpgpr0);
	ferrari_reset();

	return 0;
}
/* After the console of the image, which comes up at priority 90. */
SYS_INIT(probe_panel, APPLICATION, 95);
#endif


#ifdef FERRARI_PROBE_VECTORS
/* Assembly, see probe_vector.S and probe_steps.S. */
extern char probe_lpgpr0[];
#endif

#ifdef FERRARI_PROBE_VEC
extern char probe_vector_table[];

static int probe_vec(void)
{
	struct k_timer timer;

	*(uint64_t *)probe_lpgpr0 = probe_map_slot_state();

	/* The kernel clock has to interrupt once during the wait. */
	k_timer_init(&timer, NULL, NULL);
	k_timer_start(&timer, K_MSEC(200), K_NO_WAIT);

	__asm__ volatile("msr vbar_el1, %0; isb" : : "r"(probe_vector_table) : "memory");
	ferrari_busy_wait_ms(500);
#ifdef FERRARI_PROBE_VEC_FP
	probe_floating_point();
#endif
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_vec, POST_KERNEL, 1);
#endif

#ifdef FERRARI_PROBE_ISB
/* Only the barrier that follows the setting of the table, before the
 * trap. */
static int probe_isb(void)
{
	__asm__ volatile("isb" ::: "memory");
	probe_floating_point();
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_isb, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_SAME_VBAR
/* The table of the kernel written again, without the barrier. */
static int probe_same_vbar(void)
{
	extern char _vector_table[];

	__asm__ volatile("msr vbar_el1, %0" : : "r"((uint64_t)_vector_table) : "memory");
	probe_floating_point();
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_same_vbar, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_KERNEL_IRQ
/* The table of the kernel set again, then a second of wait for the
 * interrupts of the kernel clock to come. */
static int probe_kernel_irq(void)
{
	extern char _vector_table[];
	uintptr_t lpgpr0 = probe_map_slot_state();

	__asm__ volatile("msr vbar_el1, %0; isb" : : "r"((uint64_t)_vector_table) : "memory");
	ferrari_busy_wait_ms(1000);
	probe_fail_slot(lpgpr0);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_kernel_irq, POST_KERNEL, 1);
#endif
/* The table of the kernel, set again by hand right before the trap. */
#ifdef FERRARI_PROBE_VBAR_AT
/* Reads the register of the table at the point of the initialisation that
 * the build picks.  A second is waited when it is not the table of the
 * kernel; that comes on top of the three boots that a reset without the
 * mark takes. */
static int probe_vbar_at(void)
{
	extern char _vector_table[];
	uint64_t vbar;

	__asm__ volatile("mrs %0, vbar_el1" : "=r"(vbar));
	if (vbar != (uint64_t)_vector_table) {
		ferrari_busy_wait_ms(1000);
	}
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_vbar_at, PRE_KERNEL_1, FERRARI_PROBE_VBAR_AT);
#endif
#ifdef FERRARI_PROBE_VBAR_BOOT
/* For an image in which the frame pointer line of the initialisation of the
 * kernel is replaced, in the binary, by "msr contextidr_el1, x0": tells
 * whether the address the kernel put in the register of the table at the
 * start was the right one, and whether the register still has it.  One
 * second for each of the two that is not the case, in each of the three
 * boots that a reset without the mark takes. */
static int probe_vbar_boot(void)
{
	extern char _vector_table[];
	uint64_t vbar, start;
	unsigned code = 0;

	__asm__ volatile("mrs %0, vbar_el1; mrs %1, contextidr_el1" : "=r"(vbar), "=r"(start));
	if (start != (uint64_t)_vector_table) {
		code += 2;
	}
	if (vbar != (uint64_t)_vector_table) {
		code += 1;
	}
	ferrari_busy_wait_ms(1000 * code);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_vbar_boot, PRE_KERNEL_1, 40);
#endif
#ifdef FERRARI_PROBE_KERNEL_VBAR
static int probe_kernel_vbar(void)
{
	extern char _vector_table[];

	__asm__ volatile("msr vbar_el1, %0; isb" : : "r"((uint64_t)_vector_table) : "memory");
	probe_floating_point();
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_kernel_vbar, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_MAP_VBAR
static int probe_map_vbar(void)
{
	extern char _vector_table[];
	uintptr_t lpgpr0 = probe_map_slot_state();

	__asm__ volatile("msr vbar_el1, %0; isb" : : "r"((uint64_t)_vector_table) : "memory");
	probe_floating_point();
	probe_fail_slot(lpgpr0);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_map_vbar, POST_KERNEL, 1);
#endif
#ifdef FERRARI_PROBE_VBAR
/* Tells what is in the register of the table, in seconds: 0 the table of
 * the kernel, 1 nothing, 2 an address below the memory, 3 another address
 * in the memory, 4 anything else.  All exceptions are masked, so that only
 * this code runs. */
static int probe_vbar(void)
{
	extern char _vector_table[];
	uintptr_t lpgpr0 = probe_map_slot_state();
	uint64_t vbar;
	unsigned code;

	__asm__ volatile("msr daifset, #0xf" ::: "memory");
	__asm__ volatile("mrs %0, vbar_el1" : "=r"(vbar));
	/* The low digits of the place of the address, in units of 2K. */
	code = (unsigned)(vbar >> 11) & 0xf;
	if (code > 10) {
		code = 10;
	}
	ferrari_busy_wait_ms(500 * code);
	probe_fail_slot(lpgpr0);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_vbar, POST_KERNEL, 1);
#endif

#ifdef FERRARI_PROBE_SEQ
extern char probe_steps_table[];
#ifdef FERRARI_PROBE_FWD
#define probe_table probe_forward_table
#else
#define probe_table probe_steps_table
#endif
extern char probe_table[];

static int probe_seq(void)
{
	uintptr_t lpgpr0 = probe_map_slot_state();

	/* The handler needs the address for its way back. */
	*(uint64_t *)probe_lpgpr0 = lpgpr0;
	__asm__ volatile("msr vbar_el1, %0; isb" : : "r"(probe_table) : "memory");

	/* Here again only once the kernel's handling of the trap has gone
	 * through: fail the slot as well, so that a single boot tells. */
	probe_floating_point();
	probe_fail_slot(lpgpr0);
	ferrari_reset();

	return 0;
}
SYS_INIT(probe_seq, POST_KERNEL, 1);
#endif
