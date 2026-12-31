/*
 * The bitstream of the display bridge FPGA, as the stock firmware loads it,
 * see ferrari-os/firmware/cumulus_bridge.bit.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

	.section	.rodata
	.global		logo_fpga_bitstream
	.type		logo_fpga_bitstream, %object
logo_fpga_bitstream:
	.incbin		"cumulus_bridge.bit"
	.global		logo_fpga_bitstream_end
logo_fpga_bitstream_end:
	.size		logo_fpga_bitstream, logo_fpga_bitstream_end - logo_fpga_bitstream
