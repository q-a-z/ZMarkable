/*
 * Diagnostic probes "seq" and "dep": the way of the kernel through the trap
 * of a floating-point instruction, step by step, under an exception vector
 * table of its own.  A step that raises an exception lands in the same
 * handler again, which then waits half a second per step before it
 * goes back, so that the time until the tablet is back tells the first step
 * that failed, see probe.c.  When every step passes, the handler returns to
 * the thread.  The probe "dep" tells only the exception depth of the thread
 * instead, which the steps are sensitive to.  The probe "fwd" has the
 * kernel's handling whole, from the table below.
 *
 * The table and the handlers of the other exceptions are shared with
 * probe_vector.S.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/toolchain.h>
#include <zephyr/linker/sections.h>

#include "probe_return.h"
#include "probe_vector.h"

	_ASM_FILE_PROLOGUE

	/* The size of the exception frame of the kernel, struct arch_esf. */
#define ESF_SIZE	176

/* Where a synchronous exception goes from the table is chosen by the build:
 * the handler below, the entry of the kernel for it, or a copy of that
 * entry, see probe.c. */
#if defined(FERRARI_PROBE_DIRECT)
#define PROBE_SYNC_ENTRY	_vector_table
#elif defined(FERRARI_PROBE_COPY)
#define PROBE_SYNC_ENTRY	probe_copy_stub
#else
#define PROBE_SYNC_ENTRY	probe_steps_sync
#endif

GDATA(probe_steps_table)
SECTION_FUNC(TEXT, probe_steps_table)
	/* The whole table must be 2K aligned. */
	.align	11
	/* Current EL with SP_EL0 */
	VECTOR	PROBE_SYNC_ENTRY
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Current EL with SP_ELx */
	VECTOR	PROBE_SYNC_ENTRY
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Lower EL using AArch64 */
	VECTOR	PROBE_SYNC_ENTRY
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror
	/* Lower EL using AArch32 */
	VECTOR	PROBE_SYNC_ENTRY
	VECTOR	probe_irq
	VECTOR	probe_fiq
	VECTOR	probe_serror

/*
 * The entry of the kernel for a synchronous exception from the current
 * exception level, instruction for instruction, in the code of the probe.
 */
GTEXT(probe_copy_stub)
SECTION_FUNC(TEXT, probe_copy_stub)
	sub	sp, sp, #ESF_SIZE
	stp	x0, x1, [sp]
	stp	x2, x3, [sp, #16]
	stp	x4, x5, [sp, #32]
	stp	x6, x7, [sp, #48]
	stp	x8, x9, [sp, #64]
	stp	x10, x11, [sp, #80]
	stp	x12, x13, [sp, #96]
	stp	x14, x15, [sp, #112]
	stp	x16, x17, [sp, #128]
	stp	x18, x30, [sp, #144]
	mrs	x0, spsr_el1
	mrs	x1, elr_el1
	stp	x0, x1, [sp, #160]
	mrs	x0, tpidrro_el0
	mov	x1, #0x100000000000000
	and	x0, x0, #0xfffffffffffffffe
	add	x0, x0, x1
	msr	tpidrro_el0, x0
	bl	z_arm64_fpu_enter_exc
	b	z_arm64_sync_exc

/* How many times the handler has been entered, and the step that is on. */
GDATA(probe_syncs)
SECTION_VAR(BSS, probe_syncs)
	.word	0
GDATA(probe_step)
SECTION_VAR(BSS, probe_step)
	.word	0

/*
 * Diagnostic probe "fwd": this table hands every exception over to the stub
 * of the kernel for it, so that the handling of the kernel runs from a
 * table that is known to be reached.
 */
	/* One entry of the table, going on to the one of the kernel. */
	.macro	FORWARD_TO_KERNEL	entry
	.align	7
	adrp	x16, _vector_table
	add	x16, x16, #(\entry << 7)
	br	x16
	.endm

GDATA(probe_forward_table)
SECTION_FUNC(TEXT, probe_forward_table)
	/* The whole table must be 2K aligned. */
	.align	11
	.irp	entry, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
	FORWARD_TO_KERNEL \entry
	.endr

	/* Set the step.  Clobbers x1 and x2. */
	.macro	STEP	number
	adr	x1, probe_step
	mov	w2, #\number
	str	w2, [x1]
	.endm

GTEXT(probe_steps_sync)
SECTION_FUNC(TEXT, probe_steps_sync)
	/* Two registers are put aside below the stack pointer: the check below
	 * needs them, the frame comes over them, and a nested exception does
	 * not return.  Interrupts are masked here. */
	stp	x16, x17, [sp, #-16]
#ifdef FERRARI_PROBE_TRIGGER
	str	x18, [sp, #-24]
#endif
	adr	x16, probe_syncs
	ldr	w17, [x16]
#ifdef FERRARI_PROBE_TRIGGER
	mov	w18, w17
#endif
	cbnz	w17, 9f
	mov	w17, #1
	str	w17, [x16]
#ifdef FERRARI_PROBE_TRIGGER
	/* The address for the way back is read here, before anything can
	 * happen to it, and stays in the register on an entry that follows. */
	adr	x20, probe_lpgpr0
	ldr	x20, [x20]
#endif
#if defined(FERRARI_PROBE_DEPTH)
	/* Only the exception depth of the thread is told, as the step. */
	mrs	x16, tpidrro_el0
	lsr	x16, x16, #56
	adr	x17, probe_step
	str	w16, [x17]
	b	9f
#elif defined(FERRARI_PROBE_ECR)
	/* Only the class of the exception is told, as the step. */
	mrs	x16, esr_el1
	lsr	x16, x16, #26
	cmp	x16, #11
	b.lo	7f
	mov	x16, #11
7:
	adr	x17, probe_step
	str	w16, [x17]
	b	9f
#else
	/* 1. The exception frame of the kernel. */
	sub	sp, sp, #ESF_SIZE
	ldp	x16, x17, [sp, #ESF_SIZE]
#ifdef FERRARI_PROBE_TRIGGER
	ldr	x18, [sp, #(ESF_SIZE - 24)]
#endif
	stp	x0, x1, [sp]
	stp	x2, x3, [sp, #16]
	stp	x4, x5, [sp, #32]
	stp	x6, x7, [sp, #48]
	stp	x8, x9, [sp, #64]
	stp	x10, x11, [sp, #80]
	stp	x12, x13, [sp, #96]
	stp	x14, x15, [sp, #112]
	stp	x16, x17, [sp, #128]
	stp	x18, x30, [sp, #144]
	mrs	x0, spsr_el1
	mrs	x1, elr_el1
	stp	x0, x1, [sp, #160]
	STEP	1

	/* 2. What the kernel does with the register that holds the current
	 *    processor and the exception depth, see z_arm64_enter_exc.  What
	 *    each step leaves in the registers is checked before the next. */
	STEP	2
	mrs	x0, tpidrro_el0
	bic	x0, x0, #1
	mov	x1, #1
	lsl	x1, x1, #56
	add	x0, x0, x1
	msr	tpidrro_el0, x0
	isb
	mrs	x0, tpidrro_el0
	lsr	x0, x0, #56
	cmp	x0, #1
	b.ne	9f

#ifdef FERRARI_PROBE_SYNC
	/* Only the way of the kernel from here on. */
	b	z_arm64_sync_exc
#else
	/* 3. and 4. The kernel's handling of the trap: deny the floating-point
	 *    registers, then grant them to the thread. */
	STEP	3
	bl	z_arm64_fpu_enter_exc
	mrs	x0, cpacr_el1
	tst	x0, #0x300000
	b.ne	9f

	STEP	4
	mov	x0, sp
	mov	w1, #7
	bl	z_arm64_fpu_trap
	mrs	x0, cpacr_el1
	tst	x0, #0x300000
	b.eq	9f

	/* 5. and 6. The way back to the thread. */
	STEP	5
	bl	z_arm64_fpu_exit_exc
	mrs	x0, cpacr_el1
	tst	x0, #0x300000
	b.eq	9f

	STEP	6
	b	z_arm64_exit_exc_fpu_done
#endif /* FERRARI_PROBE_SYNC */
#endif /* FERRARI_PROBE_DEPTH */

#ifdef FERRARI_PROBE_CLASS
	/* A check failed: half a second per its step, then back.  An exception
	 * on the way back is told by its class instead: 6 floating-point
	 * access, 7 data abort, 8 instruction abort, 9 illegal execution
	 * state, 10 a trapped system register access, 11 anything else. */
9:
	adr	x1, probe_step
	ldr	w1, [x1]
	mov	w3, w1
	cmp	w1, #6
	b.ne	38f
	mrs	x2, esr_el1
	lsr	x2, x2, #26
	mov	w3, #11
	cmp	w2, #0x25
	b.hi	38f
	cmp	w2, #0x21
	b.hi	32f
	cmp	w2, #0x20
	b.hs	37f
	cmp	w2, #0x18
	b.eq	36f
	cmp	w2, #0x0e
	b.eq	35f
	cmp	w2, #0x07
	b.eq	34f
	b	38f
32:
	cmp	w2, #0x24
	b.lo	38f
	mov	w3, #7
	b	38f
34:
	mov	w3, #6
	b	38f
35:
	mov	w3, #9
	b	38f
36:
	mov	w3, #10
	b	38f
37:
	mov	w3, #8
38:
#ifndef FERRARI_PROBE_NOSTORE
	str	w3, [x1]
#endif
	mov	x1, x3
#ifdef FERRARI_PROBE_NOWAIT
	mov	x1, xzr
#endif
	adr	x0, probe_lpgpr0
	ldr	x0, [x0]
	WAIT_HALF_SECONDS x1
	PROBE_RETURN_AT	x0
#elif defined(FERRARI_PROBE_TRIGGER)
	/* Diagnostic probe "trg": the store that the reports of the class did
	 * not survive is made here, once, on the first entry.  An exception
	 * that it raises comes back here with the count of the entries at one,
	 * and is told by its class less three, in half seconds; half a second
	 * tells that the store returned. */
9:
	adr	x1, probe_step
	ldr	w1, [x1]
	cbnz	w18, 7f
	str	w1, [x1]
	mov	w1, #4
7:
	sub	w1, w1, #3
	WAIT_HALF_SECONDS x1
	PROBE_RETURN_AT	x20
#else
	/* A step failed, or raised an exception: one second per step, then
	 * back.  The floating-point instruction trapping again after the way
	 * back is a step of its own. */
9:
	adr	x1, probe_step
	ldr	w1, [x1]
#ifdef FERRARI_PROBE_X3
	orr	w3, wzr, w1
	str	w3, [x1]
	mov	x1, x3
#endif
	cmp	w1, #6
	b.ne	8f
	mrs	x2, esr_el1
	lsr	x2, x2, #26
	cmp	x2, #7
	b.ne	8f
	mov	w1, #7
	str	w1, [x1]
8:
#ifndef FERRARI_PROBE_HALF
	add	x1, x1, x1
#endif
	adr	x0, probe_lpgpr0
	ldr	x0, [x0]
	WAIT_HALF_SECONDS x1
	PROBE_RETURN_AT	x0
#endif
