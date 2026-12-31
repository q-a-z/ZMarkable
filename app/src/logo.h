/*
 * The display of the tablet: bring the e-paper pipeline up and put a logo
 * on the screen.  The whole sequence is the one of the boot loader, see
 * board/reMarkable/common/imx8m/cumulus_splash.c in the vendor U-Boot.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#ifndef FERRARI_OS_LOGO_H
#define FERRARI_OS_LOGO_H

#include <stdint.h>

/*
 * Take the display hardware for the calling thread: everything below
 * that touches the bridge, the PMIC or the fuel gauge, and ferrari_logo_panel()
 * among them, wants the caller to hold it.  Returns 0, or -1 when
 * another thread has it.
 */
extern int ferrari_display_take(void);

/* Give the display hardware back, see ferrari_display_take(). */
extern void ferrari_display_give(void);

/* The steps of programming the display bridge FPGA, in order. */
enum logo_fpga_step {
	LOGO_FPGA_POWER = 1,
	LOGO_FPGA_INITN,
	LOGO_FPGA_ID,
	LOGO_FPGA_ISC,
	LOGO_FPGA_BURST,
	LOGO_FPGA_BUSY,
	LOGO_FPGA_DONE,
};

/* The steps of bringing the PMIC of the panel up, in order. */
enum logo_pmic_step {
	LOGO_PMIC_PADS = 1,
	LOGO_PMIC_PS,
	LOGO_PMIC_SETUP,
	LOGO_PMIC_READBACK,
};

/*
 * Program the display bridge FPGA over ECSPI2, powered from its own
 * regulator.  `step` receives the first step that was not reached, or
 * LOGO_FPGA_DONE when all of them were.  Returns 0 on success.
 */
extern int ferrari_logo_fpga(int *step);

/* The bitstream, embedded in the image. */
extern const uint8_t logo_fpga_bitstream[];
extern const uint8_t logo_fpga_bitstream_end[];

/* What the last identity read gave, see logo.c. */
extern uint8_t logo_fpga_id_response[8];
extern int logo_fpga_id_match;
extern int logo_fpga_spi_error;

/* What the last busy check and status read gave, see logo.c. */
extern uint8_t logo_fpga_busy_response[8];
extern int logo_fpga_busy_polls;
extern uint8_t logo_fpga_status_response[8];

/* What they gave right after the identity, see logo.c. */
extern uint8_t logo_fpga_early_busy[8];
extern uint8_t logo_fpga_early_status[8];

/* The steps the last programming attempt reached, see logo.c. */
extern uint8_t logo_fpga_trace[32];
extern size_t logo_fpga_trace_len;

/*
 * Bring the PMIC of the panel up over the second I2C bus.  `step`
 * receives the first step that was not reached, or 0 on success.
 */
extern int ferrari_logo_pmic(int *step);

/* The steps of putting the picture on the panel, in order. */
enum logo_panel_step {
	LOGO_PANEL_POWER = 1,
	LOGO_PANEL_CLOCKS,
	LOGO_PANEL_BLKCTL,
	LOGO_PANEL_PADS,
	LOGO_PANEL_DSI,
	LOGO_PANEL_LCDIF,
	LOGO_PANEL_VOLTAGES,
	LOGO_PANEL_PMU,
	LOGO_PANEL_PANS,
};

/*
 * Bring the pipeline up to where it can take a frame, through the LCD
 * interface and the DSI host, the way the boot loader brings it up for
 * its splash.  `step` receives the first step that was not reached, or
 * 0 on success.  The bridge has to be programmed and the PMIC of the
 * panel set up before.
 */
extern int ferrari_panel_bring_up(int *step);

/* The update of the panel a frame at a time, for the encoder that
 * drives a waveform of many frames: the panel brought up, one frame
 * sent and waited out, and the panel put to rest again.  The steps and
 * the returns of the first are those of ferrari_panel_show(). */
extern int ferrari_panel_update_begin(int *step);
extern int ferrari_panel_update_frame(const uint32_t *frame, unsigned repeat);
extern int ferrari_panel_update_end(void);

/*
 * Put `frame`, 32 bits a pixel and 405 by 1084 pixels, on the panel the
 * way the boot loader puts its splash there.  `step` receives the first
 * step that was not reached, or 0 on success.  The pipeline has to be
 * up, see ferrari_panel_bring_up().
 */
extern int ferrari_panel_show(const uint32_t *frame, int *step);

/*
 * Both of them in a row, with the logo as the frame: for the probes and
 * the shell.  `step` receives the first step that was not reached, or
 * 0 on success.
 */
extern int ferrari_logo_panel(int *step);

/* The two frames of the pipeline, 32 bits a pixel, 405 by 1084: what
 * the panel is shown before the update and after it, and the pattern it
 * is prepared with. */
extern uint32_t logo_frame_blank[];
extern uint32_t logo_frame_prepare[];

/*
 * Tell the programmed display bridge the total of a line of the mode
 * over the third I2C bus.  Returns 0 on success.
 */
extern int ferrari_bridge_set_htotal(void);

#ifdef FERRARI_DIAG
/* For the commands of the shell: one register of the bridge, read or
 * written, and one 16-bit register of the PMIC.  Return 0 on success. */
extern int ferrari_bridge_register(uint8_t reg, uint8_t *value);
extern int ferrari_bridge_set(uint8_t reg, uint8_t value);
extern int ferrari_pmic_register(uint8_t reg, uint16_t *value);
extern int ferrari_pmic_set(uint8_t reg, uint16_t value);

/* Put a frame of one pattern on the panel, see ferrari_panel_show().
 * `step` receives the first step that was not reached, or 0 on
 * success.  Returns 0 on success. */
extern int ferrari_logo_pattern(uint32_t pattern, int *step);

/* The same on a pipeline that is up already, see ferrari_panel_show(). */
extern int ferrari_logo_pattern_show(uint32_t pattern, int *step);

/* Temporary: the measuring pattern of the panel on a pipeline that is
 * up, see ferrari_logo_bars_show(). */
extern int ferrari_logo_bars_show(int *step);

/* Temporary: the pipeline brought up and left sending, put to rest
 * again, and what the lanes of the host did over twenty milliseconds,
 * see dsigo of the shell. */
extern int ferrari_dsi_go(int *step);
extern void ferrari_dsi_off(void);
extern uint32_t ferrari_lanes_probe(void);
#endif

/*
 * The state of the battery from the fuel gauge on the second bus: the
 * charge in percent and the voltage of the pack in millivolts.
 * Returns 0 on success.
 */
extern int ferrari_battery(int *percent, int *voltage_mv);

/* What the setup registers read back after the last attempt, and where
 * it gave up: 1 a write was not acknowledged, 2 a register read back
 * with something else than was written into it. */
extern uint16_t logo_pmic_readback[8];
extern int logo_pmic_error;

#endif /* FERRARI_OS_LOGO_H */
