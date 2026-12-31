/*
 * Diagnostic probe "entry": Zephyr calls these hooks before it touches
 * anything, with the MMU off and before it has its own stack, so only
 * registers are used.  The probe marks the active slot as failed, as the
 * fallback gesture does, and resets the tablet: the stock firmware starts
 * after this single boot.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include <zephyr/toolchain.h>
#include <zephyr/linker/sections.h>

#include "probe_return.h"

	_ASM_FILE_PROLOGUE

GTEXT(z_arm64_el2_plat_prep_c)
SECTION_FUNC(TEXT, z_arm64_el2_plat_prep_c)
	PROBE_RETURN

/* Only called when the image is entered at EL1. */
GTEXT(z_arm64_el1_plat_prep_c)
SECTION_FUNC(TEXT, z_arm64_el1_plat_prep_c)
	PROBE_RETURN
