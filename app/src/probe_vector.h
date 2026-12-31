/*
 * Helpers of the diagnostic probes with their own exception vector table,
 * see probe_vector.S.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef PROBE_VECTOR_H
#define PROBE_VECTOR_H

	/* One entry of the table: each takes 128 bytes. */
	.macro	VECTOR	name
	.align	7
	b	\name
	.endm

	/* Wait for half a second as many times as the 64-bit register `count`
	 * says.  x9-x12 are clobbered. */
	.macro	WAIT_HALF_SECONDS	count
	mrs	x9, cntfrq_el0
	mrs	x10, cntvct_el0
	mul	x11, x9, \count
	lsr	x11, x11, #1
	add	x11, x11, x10
1:
	mrs	x12, cntvct_el0
	cmp	x12, x11
	b.lo	1b
	.endm

#endif /* PROBE_VECTOR_H */
