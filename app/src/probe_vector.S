/*
 * Diagnostic probe "vec": its own exception vector table, with handlers that
 * use nothing of the kernel, tells the exceptions and the interrupts of the
 * tablet apart from their handling by the kernel.  The probe puts the table
 * in place, starts a kernel timer, waits, and executes a floating-point
 * instruction, see probe.c.  The time until the tablet is back then tells:
 *
 *  - 11 s  the instruction trapped, and no interrupt came: the kernel's
 *          handling of the trap is at fault
 *  - 14 s  a fast interrupt or a system error came
 *  - 16 s  the instruction trapped, after an interrupt had come
 *  - 18 s  the instruction did not trap
 *
 * The table is shared with the other probes of this kind, probe_steps.S.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/toolchain.h>
#include <zephyr/linker/sections.h>

#include "probe_return.h"
#include "probe_vector.h"

	_ASM_FILE_PROLOGUE

GDATA(probe_vector_table)
SECTION_FUNC(TEXT, probe_vector_table)
	/* The whole table must be 2K aligned. */
	.align	11
	/* Current EL with SP_EL0 */
	VECTOR	probe_sync
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Current EL with SP_ELx */
	VECTOR	probe_sync
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Lower EL using AArch64 */
	VECTOR	probe_sync
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Lower EL using AArch32 */
	VECTOR	probe_sync
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror

/*
 * The address of the slot-state register, set by the probe once the
 * register is mapped.
 */
GDATA(probe_lpgpr0)
SECTION_VAR(BSS, probe_lpgpr0)
	.quad	0

GDATA(probe_irqs)
SECTION_VAR(BSS, probe_irqs)
	.word	0

/* Count the interrupt, and let the thread go on with interrupts masked:
 * nothing acknowledges the source, so it would be taken again at once.
 * The stack is the one of the thread, which has room. */
GTEXT(probe_irq)
SECTION_FUNC(TEXT, probe_irq)
	stp	x0, x1, [sp, #-16]!
	adr	x0, probe_irqs
	ldr	w1, [x0]
	add	w1, w1, #1
	str	w1, [x0]
	mrs	x0, spsr_el1
	orr	x0, x0, #(1 << 7)
	msr	spsr_el1, x0
	ldp	x0, x1, [sp], #16
	eret

GTEXT(probe_sync)
SECTION_FUNC(TEXT, probe_sync)
	adr	x0, probe_lpgpr0
	ldr	x0, [x0]
	adr	x1, probe_irqs
	ldr	w1, [x1]
	cbz	w1, 2f
	mov	x1, #10
	WAIT_HALF_SECONDS x1
2:
	PROBE_RETURN_AT	x0

GTEXT(probe_fiq)
SECTION_FUNC(TEXT, probe_fiq)
	adr	x0, probe_lpgpr0
	ldr	x0, [x0]
	mov	x1, #5
	WAIT_HALF_SECONDS x1
	PROBE_RETURN_AT	x0

GTEXT(probe_serror)
SECTION_FUNC(TEXT, probe_serror)
	adr	x0, probe_lpgpr0
	ldr	x0, [x0]
	mov	x1, #5
	WAIT_HALF_SECONDS x1
	PROBE_RETURN_AT	x0
