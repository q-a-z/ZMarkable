/*
 * The way back for a diagnostic probe that may use nothing of the kernel:
 * mark the active slot as failed, as the fallback gesture does, and reset
 * the tablet.  The stock firmware starts after this single boot.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PROBE_RETURN_H
#define PROBE_RETURN_H

#define SNVS_LPGPR0_LOW		0x0090
#define SNVS_LPGPR0_HIGH	0x3037
#define ROOT_PART_SHIFT		4
#define ROOT_PART_A		1
#define ROOT_PART_B		2
/* ROOT_ERROR_MAX in U-Boot: SPL switches slots once a counter reaches it. */
#define ROOT_ERROR_MAX		3
/* SWU_APPLIED in U-Boot: the other slot starts as usual, not in rescue mode. */
#define SWU_APPLIED		(1 << 22)
/* PSCI SYSTEM_RESET, the SMC32 calling convention. */
#define PSCI_SYSTEM_RESET_LOW	0x0009
#define PSCI_SYSTEM_RESET_HIGH	0x8400

/* The same, with the address of the slot-state register in `\lpgpr0`, for
 * when the memory management unit is on and the register is not at its
 * physical address.  Clobbers x0-x2.  Does not return. */
.macro	PROBE_RETURN_AT	lpgpr0
	ldr	w1, [\lpgpr0]
	ubfx	w2, w1, #ROOT_PART_SHIFT, #2
	cmp	w2, #ROOT_PART_A
	b.eq	3f
	cmp	w2, #ROOT_PART_B
	b.ne	4f
	orr	w1, w1, #(ROOT_ERROR_MAX << 8)
	b	2f
3:
	orr	w1, w1, #(ROOT_ERROR_MAX << 6)
2:
	orr	w1, w1, #SWU_APPLIED
	str	w1, [\lpgpr0]
4:
	mov	w0, #PSCI_SYSTEM_RESET_LOW
	movk	w0, #PSCI_SYSTEM_RESET_HIGH, lsl #16
	smc	#0
	b	.
.endm

/* Clobbers x0-x2.  Does not return. */
.macro	PROBE_RETURN
	mov	x0, #SNVS_LPGPR0_LOW
	movk	x0, #SNVS_LPGPR0_HIGH, lsl #16
	PROBE_RETURN_AT	x0
.endm

#endif /* PROBE_RETURN_H */
