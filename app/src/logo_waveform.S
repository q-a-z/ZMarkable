/*
 * The waveform table of the stock system, as it serves it to its own
 * display, see ferrari-os/firmware/waveform.eink: the drives of the
 * panel for every step of grey, read by the encoder of the Rust part.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

	.section	.rodata
	.global		logo_waveform_table
	.type		logo_waveform_table, %object
logo_waveform_table:
	.incbin		"waveform.eink"
	.global		logo_waveform_table_end
logo_waveform_table_end:
	.size		logo_waveform_table, logo_waveform_table_end - logo_waveform_table
