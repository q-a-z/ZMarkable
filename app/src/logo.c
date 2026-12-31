/*
 * The display of the tablet, register by register.  The sequence is the
 * one of the boot loader, board/reMarkable/common/imx8m/cumulus_splash.c
 * and board/reMarkable/common/cumulus_bridge_fpga.c in the vendor U-Boot:
 * the bridge FPGA is powered from its own regulator and programmed with
 * the Lattice slave SPI protocol.  The SPI is bit-banged over the pads of
 * ECSPI2 as plain GPIO: the controller itself never came up for the
 * image, while a bit over a megabit of configuration has all the time of
 * the watchdog anyway.
 *
 * SPDX-License-Identifier: Apache-2.0
 */

#include "ferrari.h"
#include "pen.h"
#include "logo.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

#include <zephyr/kernel.h>
#include <zephyr/sys/atomic.h>

/* The blocks the sequence touches are known to the pack of the SoC by
 * their addresses, IOMUXC_BASE, GPIO1_BASE and the rest. */

/* IOMUXC mux registers of the pads, with the mode of the sequence. */
#define PAD_ECSPI2_SCLK		0x204	/* ECSPI2_SCLK, mode 5: GPIO5_IO10 */
#define PAD_ECSPI2_MOSI		0x208	/* ECSPI2_MOSI, mode 5: GPIO5_IO11 */
#define PAD_ECSPI2_MISO		0x20c	/* ECSPI2_MISO, mode 5: GPIO5_IO12 */
#define PAD_ECSPI2_SS0		0x210	/* ECSPI2_SS0, mode 5: GPIO5_IO13 */
#define PAD_GPIO1_IO01		0x02c	/* FPGA_JTAG_EN, mode 0 */
#define PAD_GPIO1_IO12		0x058	/* FPGA_PWR_EN, mode 0 */
#define PAD_SAI2_RXC		0x1b4	/* FPGA_INITN, mode 5: GPIO4_IO22 */
#define PAD_SAI2_TXD0		0x1c4	/* FPGA_PROGRAMN, mode 5: GPIO4_IO26 */
#define PAD_SAI2_MCLK		0x1c8	/* FPGA_DONE, mode 5: GPIO4_IO27 */
#define PAD_SAI2_RXFS		0x1b0	/* SAI2_RXFS, mode 5: GPIO4_IO21: EPD_XON */
#define PAD_MODE_GPIO		5u

/* Registers of a GPIO block: data, direction, pad status. */
#define GPIO_DR		0x00
#define GPIO_GDIR	0x04
#define GPIO_PSR	0x08

/* The Lattice slave SPI commands of the boot loader. */
static const uint8_t nx_sspi_activation[] = { 0x00, 0xa4, 0xc6, 0xf4, 0x8a };
static const uint8_t nx_read_id[] = { 0xe0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0 };
static const uint8_t nx_lsc_read_status[] = { 0x3c, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0 };
static const uint8_t nx_lsc_check_busy[] = { 0xf0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0 };
static const uint8_t nx_isc_enable[] = { 0xc6, 0x00, 0x00, 0x00 };
static const uint8_t nx_isc_disable[] = { 0x26, 0x00, 0x00, 0x00 };
static const uint8_t nx_lsc_bitstream_burst[] = { 0x7a, 0x00, 0x00, 0x00 };

#define SYSCONFIG_STATUS_FAIL	(1u << 13)
#define NX_ID			0x010f0043u

/* The pins of the bit-banged SPI on the fifth GPIO block. */
#define SPI_PIN_SCLK	10
#define SPI_PIN_MOSI	11
#define SPI_PIN_MISO	12
#define SPI_PIN_CS	13

/* What the last identity read gave, on which retry it matched (-1 when
 * it never did), and where the enter of the programming mode gave up:
 * 0 the init line never went low, 1 it never came back high. */
uint8_t logo_fpga_id_response[8];
int logo_fpga_id_match = -1;
int logo_fpga_spi_error;

/* What the last busy check gave, how many of them were needed, and
 * what the last status read gave: for the story over the console. */
uint8_t logo_fpga_busy_response[8];
int logo_fpga_busy_polls;
uint8_t logo_fpga_status_response[8];

/* What the busy check and the status read gave right after the identity,
 * before anything else was sent: to tell a busy check that never worked
 * from one that the programming enable broke. */
uint8_t logo_fpga_early_busy[8];
uint8_t logo_fpga_early_status[8];

/* Who has the display hardware: the main thread while it brings the
 * panel up and shows its screens, the shell while it runs one of its
 * display commands.  The bridge, the PMIC and the fuel gauge share pads
 * and lines, so two of them at a time would only break each other's
 * transfers; the second one is told to wait, not made to. */
static atomic_t display_owner;

#ifdef FERRARI_DIAG
static void boot_leftover(void);
#else
static void boot_leftover(void)
{
}
#endif

int ferrari_display_take(void)
{
	if (atomic_cas(&display_owner, 0, 1)) {
		boot_leftover();
		return 0;
	}

	return -1;
}

void ferrari_display_give(void)
{
	atomic_set(&display_owner, 0);
}

static void out32(uintptr_t block, uint32_t off, uint32_t value)
{
	*(volatile uint32_t *)(block + off) = value;
}

static uint32_t in32(uintptr_t block, uint32_t off)
{
	return *(volatile uint32_t *)(block + off);
}

static void gpio_out(uintptr_t block, uint32_t pin, int value)
{
	uint32_t dir = in32(block, GPIO_GDIR) | (1u << pin);

	out32(block, GPIO_GDIR, dir);
	if (value) {
		out32(block, GPIO_DR, in32(block, GPIO_DR) | (1u << pin));
	} else {
		out32(block, GPIO_DR, in32(block, GPIO_DR) & ~(1u << pin));
	}
}

static int gpio_in(uintptr_t block, uint32_t pin)
{
	out32(block, GPIO_GDIR, in32(block, GPIO_GDIR) & ~(1u << pin));

	return (int)((in32(block, GPIO_PSR) >> pin) & 1u);
}

/* Temporary: the registers of the display pipeline as the boot loader
 * left them after its splash, read once before the image touches any of
 * them: whether its host ever sent, and what it had where.  Two words a
 * line, with a pause after each: the console sends what it can and drops
 * the rest.  The function itself stands below the addresses of the
 * blocks, see boot_leftover(). */
#ifdef FERRARI_DIAG
static int leftover_done;

static void leftover_words(const char *what, uintptr_t block, uint32_t from, uint32_t stride,
			   uint32_t count)
{
	for (uint32_t i = 0; i < count; i += 2) {
		uint32_t second = i + 1 < count ? in32(block, from + stride * (i + 1)) : 0;

		printk("leftover %s %02x: %08x %08x\n", what, (unsigned)(from + stride * i),
		       (unsigned)in32(block, from + stride * i), (unsigned)second);
		k_msleep(40);
		ferrari_watchdog_kick();
	}
}
#endif

/* Wait for the given number of microseconds on the counter of the
 * processor. */
static void wait_us(uint32_t us)
{
	uint64_t frequency;
	uint64_t now;
	uint64_t end;

	__asm__ volatile("mrs %0, cntfrq_el0" : "=r"(frequency));
	__asm__ volatile("mrs %0, cntvct_el0" : "=r"(now));
	end = now + (uint64_t)us * frequency / 1000000u;
	do {
		__asm__ volatile("mrs %0, cntvct_el0" : "=r"(now));
	} while (now < end);
}

static void spi_dr(uintptr_t gpio5, uint32_t pin, int value)
{
	uint32_t dr = in32(gpio5, GPIO_DR);

	if (value) {
		dr |= 1u << pin;
	} else {
		dr &= ~(1u << pin);
	}
	out32(gpio5, GPIO_DR, dr);
}

/* One byte in SPI mode 0, the most significant bit first: the clock
 * rests low, the chip is given the bit while the clock is low, and its
 * answer is read once the clock is high.  A byte that is only written
 * runs as fast as the registers take it, for the bitstream is a megabit
 * and a half; a byte that is also read gives the chip a microsecond to
 * put its answer on the wire after each edge, for the answer of a fast
 * one is garbage. */
static void spi_byte(uintptr_t gpio5, uint8_t out, uint8_t *in)
{
	uint8_t value = 0;

	for (int bit = 7; bit >= 0; bit--) {
		spi_dr(gpio5, SPI_PIN_MOSI, (out >> bit) & 1u);
		if (in) {
			wait_us(1);
		}
		spi_dr(gpio5, SPI_PIN_SCLK, 1);
		if (in) {
			wait_us(1);
			value = (value << 1) |
				(uint8_t)((in32(gpio5, GPIO_PSR) >> SPI_PIN_MISO) & 1u);
		}
		spi_dr(gpio5, SPI_PIN_SCLK, 0);
	}
	if (in) {
		*in = value;
	}
}

static int spi_xfer(const uint8_t *out, uint8_t *in, size_t len, uintptr_t gpio5,
		    bool hold)
{
	gpio_out(gpio5, SPI_PIN_CS, 0);

	for (size_t i = 0; i < len; i++) {
		spi_byte(gpio5, out ? out[i] : 0, in ? &in[i] : NULL);
	}

	if (!hold) {
		gpio_out(gpio5, SPI_PIN_CS, 1);
	}

	return 0;
}

/* The busy flag of the FPGA, in the fourth byte of the check: the boot
 * loader reads it as `busy[1] & 0xff` of two little-endian words, which
 * is the first byte after the padding, not the last byte of the answer. */
static int spi_read_busy(uintptr_t gpio5)
{
	if (spi_xfer(nx_lsc_check_busy, logo_fpga_busy_response, 8, gpio5, false)) {
		return -1;
	}

	return logo_fpga_busy_response[4];
}

static int spi_poll_busy(uintptr_t gpio5)
{
	/* The bitstream takes well below the 100 ms of the boot loader. */
	logo_fpga_busy_polls = 0;
	for (int i = 0; i < 100; i++) {
		int busy = spi_read_busy(gpio5);

		logo_fpga_busy_polls = i + 1;
		if (busy <= 0) {
			return busy < 0 ? busy : 0;
		}
		ferrari_busy_wait_ms(1);
		ferrari_watchdog_kick();
	}

	return -1;
}

/* The status of the last command: wait for the chip to be idle, then
 * one read. */
static int spi_read_status(uintptr_t gpio5, uint32_t *status)
{
	if (spi_poll_busy(gpio5)) {
		return -1;
	}
	if (spi_xfer(nx_lsc_read_status, logo_fpga_status_response, 8, gpio5, false)) {
		return -1;
	}

	*status = ((uint32_t)logo_fpga_status_response[4] << 24) |
		  ((uint32_t)logo_fpga_status_response[5] << 16) |
		  ((uint32_t)logo_fpga_status_response[6] << 8) |
		  logo_fpga_status_response[7];

	return 0;
}

/* Temporary: the story of one programming attempt, kept in memory where
 * a losing console cannot lose it, and told on the console too. */
uint8_t logo_fpga_trace[32];
size_t logo_fpga_trace_len;

#define LOGO_TRACE(what) \
	do { \
		if (logo_fpga_trace_len < sizeof(logo_fpga_trace)) { \
			logo_fpga_trace[logo_fpga_trace_len++] = 'A' + __LINE__ % 26; \
		} \
		printk("fpga trace %u: %s\n", (unsigned)logo_fpga_trace_len, what); \
		k_msleep(50); \
		ferrari_watchdog_kick(); \
	} while (0)

int ferrari_logo_fpga(int *step)
{
	LOGO_TRACE("enter");
	uintptr_t iomuxc = ferrari_map_device(IOMUXC_BASE, 0x1000);
	uintptr_t gpio5 = ferrari_map_device(GPIO5_BASE, 0x1000);
	uint8_t id[8] = { 0 };
	uint32_t status;

	*step = LOGO_FPGA_POWER;
	uintptr_t gpio1 = ferrari_map_device(GPIO1_BASE, 0x1000);
	uintptr_t gpio4 = ferrari_map_device(GPIO4_BASE, 0x1000);

	/* The pads of the sequence. */
	out32(iomuxc, PAD_ECSPI2_SCLK, PAD_MODE_GPIO);
	out32(iomuxc, PAD_ECSPI2_MOSI, PAD_MODE_GPIO);
	out32(iomuxc, PAD_ECSPI2_MISO, PAD_MODE_GPIO);
	out32(iomuxc, PAD_ECSPI2_SS0, PAD_MODE_GPIO);
	out32(iomuxc, PAD_GPIO1_IO01, 0);
	out32(iomuxc, PAD_GPIO1_IO12, 0);
	out32(iomuxc, PAD_SAI2_RXC, PAD_MODE_GPIO);
	out32(iomuxc, PAD_SAI2_TXD0, PAD_MODE_GPIO);
	out32(iomuxc, PAD_SAI2_MCLK, PAD_MODE_GPIO);
	out32(iomuxc, PAD_SAI2_RXFS, PAD_MODE_GPIO);

	/* The bus rests with the clock and the chip select low and high,
	 * with the directions of its pins set. */
	gpio_out(gpio5, SPI_PIN_SCLK, 0);
	gpio_out(gpio5, SPI_PIN_MOSI, 0);
	gpio_out(gpio5, SPI_PIN_CS, 1);
	gpio_out(gpio5, SPI_PIN_MISO, 0);
	gpio_in(gpio5, SPI_PIN_MISO);

	LOGO_TRACE("pads set");
	/* The bridge FPGA, out of reset with its own power. */
	gpio_out(gpio1, 1, 0);
	gpio_out(gpio1, 12, 1);
	ferrari_busy_wait_ms(3);

	LOGO_TRACE("powered");
	/* Enter programming mode by pulsing PROGRAMN. */
	*step = LOGO_FPGA_INITN;
	gpio_out(gpio4, 26, 1);
	ferrari_busy_wait_ms(1);
	gpio_out(gpio4, 26, 0);
	/* The line goes low within a hundred nanoseconds of the pulse, and
	 * only stays low until the chip has cleared itself: microseconds,
	 * not the milliseconds of the waits around it. */
	wait_us(5);
	if (gpio_in(gpio4, 22) != 0) {
		logo_fpga_spi_error = 0;
		return -1;
	}
	for (int i = 0; i < 100; i++) {
		if (gpio_in(gpio4, 22) == 1) {
			break;
		}
		ferrari_busy_wait_ms(1);
		ferrari_watchdog_kick();
	}
	if (gpio_in(gpio4, 22) != 1) {
		logo_fpga_spi_error = 1;
		return -1;
	}

	LOGO_TRACE("initn high");
	/* The activation and the identity of the chip. */
	*step = LOGO_FPGA_ID;
	spi_xfer(nx_sspi_activation, NULL, sizeof(nx_sspi_activation), gpio5, false);
	for (int i = 0; i < 50; i++) {
		ferrari_busy_wait_ms(1);
		ferrari_watchdog_kick();
		spi_xfer(nx_read_id, id, sizeof(nx_read_id), gpio5, false);
		uint8_t same = 1;

		for (size_t j = 0; j < sizeof(id); j++) {
			same &= logo_fpga_id_response[j] == id[j];
			logo_fpga_id_response[j] = id[j];
		}
		uint32_t rid = ((uint32_t)id[4] << 24) | ((uint32_t)id[5] << 16) |
			       ((uint32_t)id[6] << 8) | id[7];

		if (rid == NX_ID) {
			logo_fpga_id_match = i;
			break;
		}
		if (i == 49) {
			/* A stable answer is a framing off by something; one
			 * that changes between the reads is a wire that has
			 * no time. */
			logo_fpga_spi_error = same ? 5 : 6;
			return -1;
		}
	}
	LOGO_TRACE("id matched");
	/* One busy check and one status read before anything else, see
	 * the diagnostics below. */
	spi_xfer(nx_lsc_check_busy, logo_fpga_early_busy, 8, gpio5, false);
	spi_xfer(nx_lsc_read_status, logo_fpga_early_status, 8, gpio5, false);

	gpio_out(gpio4, 26, 1);

	LOGO_TRACE("early reads done");
	/* Enable programming and check that it took. */
	*step = LOGO_FPGA_ISC;
	spi_xfer(nx_isc_enable, NULL, sizeof(nx_isc_enable), gpio5, false);
	if (spi_read_status(gpio5, &status)) {
		logo_fpga_spi_error = 2;
		return -1;
	}
	if (status & SYSCONFIG_STATUS_FAIL) {
		logo_fpga_spi_error = 3;
		return -1;
	}

	LOGO_TRACE("isc enabled");
	/* The bitstream itself, with the chip select held low over all of
	 * it, then the wait for it to settle. */
	*step = LOGO_FPGA_BURST;
	spi_xfer(nx_lsc_bitstream_burst, NULL, sizeof(nx_lsc_bitstream_burst),
		 gpio5, true);
	size_t left = logo_fpga_bitstream_end - logo_fpga_bitstream;

	/* The size of the bitstream is not a multiple of the chunk: the
	 * last chunk is short, and the loop counts what is left, never
	 * below zero. */
	for (size_t off = 0, chunk = 0; left > 0; chunk++) {
		size_t len = left > 32 ? 32 : left;

		spi_xfer(&logo_fpga_bitstream[off], NULL, len, gpio5, left > 32);
		off += len;
		left -= len;
		if (chunk % 32 == 31) {
			ferrari_watchdog_kick();
		}
	}

	LOGO_TRACE("burst sent");
	*step = LOGO_FPGA_BUSY;
	if (spi_poll_busy(gpio5)) {
		logo_fpga_spi_error = 4;
		return -1;
	}
	spi_xfer(nx_isc_disable, NULL, sizeof(nx_isc_disable), gpio5, false);

	LOGO_TRACE("busy cleared, isc off");
	/* DONE, and the bridge is in charge of the panel. */
	*step = LOGO_FPGA_DONE;
	for (int i = 0; i < 100; i++) {
		if (gpio_in(gpio4, 27) == 1) {
			*step = 0;
			return 0;
		}
		ferrari_busy_wait_ms(10);
		ferrari_watchdog_kick();
	}

	return -1;
}

/* The PMIC of the panel, a G2194 on the second I2C bus.  The setup is
 * the one of the boot loader, see board/reMarkable/common/g2194.c
 * there; the VCOM of this very panel, -0.46 V, comes from its device
 * configuration, which the boot loader reads the same value from. */
#define G2194_I2C_ADDR		0x48
#define G2194_VPOS1		0x01
#define G2194_VNEG1		0x03
#define G2194_VPOS2		0x05
#define G2194_VNEG2		0x07
#define G2194_VPOS3		0x09
#define G2194_VNEG3		0x0b
#define G2194_VCOM		0x0d
#define G2194_TDLY1		0x13
#define G2194_TDLY2		0x14
#define G2194_TDLY3		0x15
#define G2194_MODE		0x16

/* -0.46 V: the boot loader counts 0x100 + millivolts / 20 and marks
 * the register negative with bit eleven. */
#define G2194_VCOM_VALUE	((0x100 + 460 / 20) | 0x800)

/* The registers the setup writes, in the order it writes them, and
 * what the last one read back as, see logo.h.  The delays and the mode
 * are written the way the boot loader writes them: one byte each, which
 * is the high byte of the register; the low byte keeps what it held. */
static const struct {
	uint8_t reg;
	uint8_t bytes;
	uint16_t value;
} logo_pmic_setup[] = {
	{ G2194_TDLY1, 1, 0x00 },
	{ G2194_TDLY2, 1, 0x00 },
	/* The power down of the panel driven by the chip itself, which the
	 * kernel asks for with gmt,enable-pdd: the sequence let at it with
	 * the bit thirteen of the third delay register. */
	{ G2194_TDLY3, 1, 0x20 },
	/* The control register the way the kernel of the stock system
	 * leaves it: the 7-level output of VGH2 and VGL with the discharge
	 * of VGH1 kept on, and the length of the power down of the panel
	 * set to its six seconds in the low byte, see g2194_parse_delay_settings()
	 * and g2194_set_mode(). */
	{ G2194_MODE, 2, 0x185e },
	{ G2194_VCOM, 2, G2194_VCOM_VALUE },
	{ G2194_VNEG1, 2, 0x0590 },
	{ G2194_VPOS1, 2, 0x0590 },
	{ G2194_VNEG2, 2, 0x05d3 },
	{ G2194_VPOS2, 2, 0x05d3 },
	{ G2194_VNEG3, 2, 0x02cb },
	{ G2194_VPOS3, 2, 0x02cb },
};

uint16_t logo_pmic_readback[8];
int logo_pmic_error;

/* One of the I2C buses of the board as plain GPIO on the fifth block,
 * driven the way the SPI above is: register by register.  A line is
 * either driven low or let go of, which is all an open drain output
 * is, and the pull-ups are the ones of the board. */
struct pmic_bus {
	uintptr_t gpio;
	uint32_t scl;
	uint32_t sda;
};

static void pmic_line_low(uintptr_t gpio, uint32_t pin)
{
	out32(gpio, GPIO_DR, in32(gpio, GPIO_DR) & ~(1u << pin));
	out32(gpio, GPIO_GDIR, in32(gpio, GPIO_GDIR) | (1u << pin));
}

static void pmic_line_free(uintptr_t gpio, uint32_t pin)
{
	out32(gpio, GPIO_GDIR, in32(gpio, GPIO_GDIR) & ~(1u << pin));
}

static void pmic_line_high(uintptr_t gpio, uint32_t pin)
{
	out32(gpio, GPIO_DR, in32(gpio, GPIO_DR) | (1u << pin));
	out32(gpio, GPIO_GDIR, in32(gpio, GPIO_GDIR) | (1u << pin));
}

static void pmic_sda_low(const struct pmic_bus *bus)
{
	pmic_line_low(bus->gpio, bus->sda);
}

static void pmic_sda_free(const struct pmic_bus *bus)
{
	pmic_line_free(bus->gpio, bus->sda);
}

static void pmic_scl_low(const struct pmic_bus *bus)
{
	pmic_line_low(bus->gpio, bus->scl);
}

static void pmic_scl_free(const struct pmic_bus *bus)
{
	pmic_line_free(bus->gpio, bus->scl);
}

static int pmic_sda_level(const struct pmic_bus *bus)
{
	return (int)((in32(bus->gpio, GPIO_PSR) >> bus->sda) & 1u);
}

/* One bit in the order of the standard: the clock rests low, the one
 * that speaks puts its bit up while the clock is low, the clock gives
 * one pulse on which the other side takes it, and comes down again. */
static void pmic_bit_out(const struct pmic_bus *bus, int bit)
{
	if (bit) {
		pmic_sda_free(bus);
	} else {
		pmic_sda_low(bus);
	}
	wait_us(5);
	pmic_scl_free(bus);
	wait_us(5);
	pmic_scl_low(bus);
	wait_us(5);
}

static int pmic_bit_in(const struct pmic_bus *bus)
{
	int bit;

	pmic_sda_free(bus);
	wait_us(5);
	pmic_scl_free(bus);
	wait_us(5);
	bit = pmic_sda_level(bus);
	pmic_scl_low(bus);
	wait_us(5);

	return bit;
}

/* Both start from a clock that rests low.  A start is the data line
 * falling while the clock is high, a stop is it rising; the data line
 * goes the other way first, which a bus at rest does not mind, so the
 * same start serves between two bytes of one transfer. */
static void pmic_start(const struct pmic_bus *bus)
{
	pmic_sda_free(bus);
	wait_us(5);
	pmic_scl_free(bus);
	wait_us(5);
	pmic_sda_low(bus);
	wait_us(5);
	pmic_scl_low(bus);
	wait_us(5);
}

static void pmic_stop(const struct pmic_bus *bus)
{
	pmic_sda_low(bus);
	wait_us(5);
	pmic_scl_free(bus);
	wait_us(5);
	pmic_sda_free(bus);
	wait_us(5);
	pmic_scl_low(bus);
	wait_us(5);
}

/* One byte out, and the answer of the other side in the ninth clock:
 * 0 when it took the byte. */
static int pmic_byte_out(const struct pmic_bus *bus, uint8_t byte)
{
	for (int bit = 7; bit >= 0; bit--) {
		pmic_bit_out(bus, (byte >> bit) & 1);
	}

	return pmic_bit_in(bus);
}

/* One byte in, and the answer of this side after it: 1 takes it, 0
 * ends the read. */
static uint8_t pmic_byte_in(const struct pmic_bus *bus, int ack)
{
	uint8_t byte = 0;

	for (int bit = 7; bit >= 0; bit--) {
		byte = (uint8_t)((byte << 1) | (uint8_t)pmic_bit_in(bus));
	}
	pmic_bit_out(bus, !ack);

	return byte;
}

/* Which addresses on the bus take theirs, lowest first.  Returns how
 * many were found, at most `max`.  Both lines are left let go of. */
static int pmic_scan(const struct pmic_bus *bus, uint8_t *found, size_t max)
{
	size_t count = 0;

	pmic_line_free(bus->gpio, bus->scl);
	pmic_line_free(bus->gpio, bus->sda);
	wait_us(5);

	for (uint8_t address = 0x08; address < 0x78 && count < max; address++) {
		pmic_start(bus);
		int nack = pmic_byte_out(bus, (uint8_t)(address << 1));

		pmic_stop(bus);
		if (nack == 0) {
			found[count++] = address;
		}
	}

	pmic_line_free(bus->gpio, bus->scl);
	pmic_line_free(bus->gpio, bus->sda);

	return (int)count;
}

/* Write the `bytes` high bytes of a register, most significant first. */
static int pmic_write(const struct pmic_bus *bus, uint8_t reg, uint8_t bytes, uint16_t value)
{
	pmic_start(bus);
	int nack = pmic_byte_out(bus, (uint8_t)(G2194_I2C_ADDR << 1));

	nack |= pmic_byte_out(bus, reg);
	for (; bytes > 0; bytes--) {
		nack |= pmic_byte_out(bus, (uint8_t)(value >> (8 * (bytes - 1))));
	}
	pmic_stop(bus);

	return nack;
}

/* Read a 16-bit register of the PMIC, the high byte first. */
static int pmic_read(const struct pmic_bus *bus, uint8_t reg, uint16_t *value)
{
	pmic_start(bus);
	int nack = pmic_byte_out(bus, (uint8_t)(G2194_I2C_ADDR << 1));

	nack |= pmic_byte_out(bus, reg);
	if (nack == 0) {
		pmic_start(bus);
		nack = pmic_byte_out(bus, (uint8_t)((G2194_I2C_ADDR << 1) | 1));
	}
	if (nack) {
		pmic_stop(bus);
		return nack;
	}

	*value = (uint16_t)((uint16_t)pmic_byte_in(bus, 1) << 8) | pmic_byte_in(bus, 0);
	pmic_stop(bus);

	return 0;
}

/* Temporary: the story of the PMIC bring-up, on the console. */
#define PMIC_TRACE(what, value) \
	do { printk("pmic trace: %s %04x\n", what, (unsigned)(value)); k_msleep(50); ferrari_watchdog_kick(); } while (0)

/* Temporary: one line of the scan on the console, in one piece. */
static void pmic_trace_scan(const char *what, const uint8_t *found, int count)
{
	char line[48];
	size_t used = 0;

	used = (size_t)snprintf(line, sizeof(line), "pmic scan %s:", what);
	for (int i = 0; i < count && used < sizeof(line); i++) {
		used += (size_t)snprintf(line + used, sizeof(line) - used, " %02x",
					 found[i]);
	}
	printk("%s\n", line);
	k_msleep(50);
	ferrari_watchdog_kick();
}

/* The second bus of the panel: the PMIC and the fuel gauge hang on
 * GPIO5_16 and GPIO5_17, as plain GPIO with the settings the running
 * system gives the pads.  The offsets are the ones of the pin function
 * table of the kernel, imx8mm-pinfunc.h. */
static void pmic_bus2_pads(uintptr_t iomuxc)
{
	out32(iomuxc, 0x21c, PAD_MODE_GPIO);	/* I2C2_SCL, GPIO5_16 */
	out32(iomuxc, 0x220, PAD_MODE_GPIO);	/* I2C2_SDA, GPIO5_17 */
	out32(iomuxc, 0x484, 0x1c3);
	out32(iomuxc, 0x488, 0x1c3);
}

/* The fuel gauge of the tablet: a MAX1726x at 0x36 on the second bus. */
#define GAUGE_I2C_ADDR	0x36
#define GAUGE_REPSOC	0x06
#define GAUGE_VCELL	0x09

static struct pmic_bus panel_bus = { 0, 16, 17 };

/* Read a 16-bit register of a device of the second bus, the low byte
 * first, the way the fuel gauge sends them.  Returns 0 on success. */
static int pmic_read_low_first(const struct pmic_bus *bus, uint8_t address, uint8_t reg,
			       uint16_t *value)
{
	pmic_start(bus);
	int nack = pmic_byte_out(bus, (uint8_t)(address << 1));

	nack |= pmic_byte_out(bus, reg);
	if (nack == 0) {
		pmic_start(bus);
		nack = pmic_byte_out(bus, (uint8_t)((address << 1) | 1));
	}
	if (nack) {
		pmic_stop(bus);
		return nack;
	}

	*value = (uint16_t)pmic_byte_in(bus, 1) | (uint16_t)((uint16_t)pmic_byte_in(bus, 0) << 8);
	pmic_stop(bus);

	return 0;
}

/*
 * The state of the battery from the fuel gauge: the charge in percent
 * and the voltage of the pack in millivolts, counted the way the
 * kernel of the stock system counts them.  Returns 0 on success.
 */
int ferrari_battery(int *percent, int *voltage_mv)
{
	uint16_t charge = 0;
	uint16_t cell = 0;
	int nack;

	if (panel_bus.gpio == 0) {
		panel_bus.gpio = ferrari_map_device(GPIO5_BASE, 0x1000);
	}
	pmic_bus2_pads(ferrari_map_device(IOMUXC_BASE, 0x1000));

	nack = pmic_read_low_first(&panel_bus, GAUGE_I2C_ADDR, GAUGE_REPSOC, &charge);
	nack |= pmic_read_low_first(&panel_bus, GAUGE_I2C_ADDR, GAUGE_VCELL, &cell);
	if (nack) {
		return -1;
	}

	/* The upper byte is whole percent, the lower one the 256th of
	 * one, which rounds up from a half. */
	*percent = (charge >> 8) + ((charge & 0xff) > 128 ? 1 : 0);
	/* 78.125 microvolt a unit, and the pack has two cells. */
	#ifdef FERRARI_CLOUD
 extern void sync_power(int);
 sync_power(*percent);
#endif
 *voltage_mv = (int)cell * 625 / 8 / 1000 * 2;

	return 0;
}

int ferrari_logo_pmic(int *step)
{
	static struct pmic_bus led_bus = { 0, 14, 15 };
	uint8_t found[8];
	int count;
	uint16_t value;
	int nack;

	*step = LOGO_PMIC_PADS;
	uintptr_t iomuxc = ferrari_map_device(IOMUXC_BASE, 0x1000);
	uintptr_t gpio4 = ferrari_map_device(GPIO4_BASE, 0x1000);
	uintptr_t gpio5 = ferrari_map_device(GPIO5_BASE, 0x1000);

	led_bus.gpio = gpio5;
	panel_bus.gpio = gpio5;

	/* The pads of the control pins as plain GPIO; the offsets are the
	 * ones of the pin function table of the kernel, imx8mm-pinfunc.h. */
	pmic_bus2_pads(iomuxc);
	out32(iomuxc, 0x190, PAD_MODE_GPIO);	/* SAI1_TXD1, GPIO4_13: EN */
	out32(iomuxc, 0x194, PAD_MODE_GPIO);	/* SAI1_TXD2, GPIO4_14: PG */
	out32(iomuxc, 0x198, PAD_MODE_GPIO);	/* SAI1_TXD3, GPIO4_15: PS */

	/* The first bus first: the LED driver of the board sits on it at
	 * 0x36, and answers to the driver of the LED in this same boot.
	 * If the scan does not find it, the scan is what is broken. */
	count = pmic_scan(&led_bus, found, sizeof(found));
	pmic_trace_scan("bus1", found, count);
	/* Its lines back the way the driver of the LED keeps them. */
	pmic_line_high(gpio5, led_bus.scl);
	pmic_line_high(gpio5, led_bus.sda);

	/* The second bus with the PMIC of the panel on it, once with the
	 * chip as the boot left it...
	 */
	*step = LOGO_PMIC_PS;
	count = pmic_scan(&panel_bus, found, sizeof(found));
	pmic_trace_scan("bus2 ps0", found, count);

	/* ...and once with it on: the pin that enables its supply, and
	 * four milliseconds before the bus is touched, as the boot loader
	 * has it. */
	gpio_out(gpio4, 15, 1);
	ferrari_busy_wait_ms(4);
	ferrari_watchdog_kick();
	/* The levels of the two pins from the pad status, which does not
	 * touch their direction: ps is the one just driven, pg the answer
	 * of the chip. */
	PMIC_TRACE("ps pg", (uint32_t)((in32(gpio4, GPIO_PSR) >> 15) & 1u) << 16 |
		   (uint32_t)((in32(gpio4, GPIO_PSR) >> 14) & 1u) << 8);

	count = pmic_scan(&panel_bus, found, sizeof(found));
	pmic_trace_scan("bus2 ps1", found, count);

	/* One read of the mode register before anything is written. */
	*step = LOGO_PMIC_READBACK;
	value = 0xffff;
	nack = pmic_read(&panel_bus, G2194_MODE, &value);
	PMIC_TRACE("mode read", (uint32_t)nack << 16 | value);
	if (nack) {
		logo_pmic_error = 1;
		return -1;
	}

	*step = LOGO_PMIC_SETUP;
	for (size_t i = 0; i < sizeof(logo_pmic_setup) / sizeof(logo_pmic_setup[0]); i++) {
		nack = pmic_write(&panel_bus, logo_pmic_setup[i].reg,
				  logo_pmic_setup[i].bytes, logo_pmic_setup[i].value);
		if (nack) {
			PMIC_TRACE("write failed", (uint32_t)i << 16 |
				   logo_pmic_setup[i].reg);
			logo_pmic_error = 1;
			return -1;
		}
		PMIC_TRACE("wrote", logo_pmic_setup[i].reg << 16 |
			   logo_pmic_setup[i].value);
	}

	/* Every register from the mode on is read back and has to hold
	 * what was written into it; a byte of it, where only one was
	 * written. */
	*step = LOGO_PMIC_READBACK;
	for (size_t i = 0; i < 8; i++) {
		const uint8_t bytes = logo_pmic_setup[i + 3].bytes;
		const uint16_t mask = bytes == 1 ? 0xff00 : 0xffff;
		const uint16_t written = bytes == 1 ? (uint16_t)(logo_pmic_setup[i + 3].value << 8)
						    : logo_pmic_setup[i + 3].value;

		value = 0xffff;
		nack = pmic_read(&panel_bus, logo_pmic_setup[i + 3].reg, &value);
		if (nack) {
			PMIC_TRACE("read failed", (uint32_t)i);
			logo_pmic_error = 2;
			return -1;
		}
		logo_pmic_readback[i] = value;
		PMIC_TRACE("read", logo_pmic_setup[i + 3].reg << 16 | value);
		if ((value & mask) != written) {
			PMIC_TRACE("read back otherwise", logo_pmic_setup[i + 3].reg << 16 | value);
			logo_pmic_error = 2;
			return -1;
		}
	}

	*step = 0;
	return 0;
}

/*
 * The pipeline from the memory to the bridge: the LCD interface of the
 * SoC, the MIPI DSI host and the wake-up of the bridge.  The sequence
 * is the one of the boot loader, drivers/video/mxsfb.c,
 * drivers/video/nxp/imx/sec_mipi_dsim.c and
 * board/reMarkable/common/imx8m/cumulus_splash.c there, with the
 * timings of the device tree of the boot loader.  The clocks of all
 * three were set by the boot loader in this very boot, for its own
 * splash, and are left as they are.  The two blocks are known to the
 * pack of the SoC by their addresses, LCDIF_BASE and MIPI_DSI_BASE.
 */

/* A root of the clock block, as the boot loader writes it: on with bit
 * 28, the source in bits 24 to 26. */
#define CCM_ROOT_ON		(1u << 28)
#define CCM_ROOT_SEL(n)		((n) << 24)

/* The block control of the display mix, drivers/power/domain/
 * imx8m-blk-ctrl.c in the boot loader: the resets and the gates of the
 * devices in it, and the resets of the lanes of the DSI. */
#define BLKCTL_BASE		0x32e28000u
#define BLKCTL_SFT_RSTN		0x00
#define BLKCTL_CLK_EN		0x04
#define BLKCTL_MIPI_RESET_DIV	0x08

/* Temporary: what the boot loader left, see leftover_words().  The clock
 * block first, for it answers whatever is on, then the lines, and the
 * two devices last. */
#ifdef FERRARI_DIAG
static void boot_leftover(void)
{
	if (leftover_done) {
		return;
	}
	leftover_done = 1;

	uintptr_t ccm = ferrari_map_device(0x30380000u, 0x10000);
	uintptr_t anatop = ferrari_map_device(0x30360000u, 0x1000);
	uintptr_t gpio1 = ferrari_map_device(GPIO1_BASE, 0x1000);
	uintptr_t gpio4 = ferrari_map_device(GPIO4_BASE, 0x1000);

	printk("leftover: before anything\n");
	k_msleep(40);
	leftover_words("ccm", ccm, 0x8a00, 0x80, 2);
	leftover_words("ccm", ccm, 0x8b00, 0x80, 1);
	leftover_words("ccm", ccm, 0xa280, 0x80, 1);
	leftover_words("ccm", ccm, 0xa500, 0x80, 1);
	leftover_words("ccm", ccm, 0xbb00, 0x80, 3);
	leftover_words("ccm", ccm, 0x45d0, 4, 1);
	leftover_words("anatop", anatop, 0x28, 4, 4);
	leftover_words("gpio1", gpio1, 0, 4, 3);
	leftover_words("gpio4", gpio4, 0, 4, 3);
	printk("leftover: done\n");
	k_msleep(40);
}
#endif

/* The power domains of the display mix, switched on by the trusted
 * firmware: the function of the SoC for the general power controller,
 * its call for a power domain, and the two domains by the numbers the
 * board code of the boot loader knows them, see board_init() in
 * board/reMarkable/ferrari/ferrari.c there. */
#define GPC_SMC			0xc2000000ul
#define GPC_SMC_PM_DOMAIN	0x03ul
#define GPC_DOMAIN_DISPMIX	9ul
#define GPC_DOMAIN_MIPI		10ul

/* Registers of the LCD interface. */
#define LCDIF_CTRL		0x00
#define LCDIF_CTRL_SET		0x04
#define LCDIF_CTRL_CLR		0x08
#define LCDIF_CTRL1		0x10
#define LCDIF_CTRL1_SET		0x14
#define LCDIF_CTRL1_CLR		0x18
#define LCDIF_CTRL2		0x20
#define LCDIF_TRANSFER_COUNT	0x30
#define LCDIF_CUR_BUF		0x40
#define LCDIF_NEXT_BUF		0x50
#define LCDIF_VDCTRL0		0x70
/* The vertical timing registers; the fourth has no mirror to set and
 * clear bits with, see lcdif_enable(). */
#define LCDIF_VDCTRL4		0xb0
#define FERRARI_LCDIF_STAT	0x1b0

/* The pack of the SoC names these bits as functions of a field; the
 * sequence wants the bits themselves. */
#undef LCDIF_CTRL_SFTRST
#undef LCDIF_CTRL_CLKGATE
#undef LCDIF_CTRL_RUN
#undef LCDIF_CTRL_DOTCLK_MODE
#undef LCDIF_CTRL_BYPASS_COUNT
#undef LCDIF_CTRL1_FIFO_CLEAR
#undef LCDIF_CTRL1_CUR_FRAME_DONE_IRQ
#undef LCDIF_VDCTRL0_ENABLE_PRESENT
#undef LCDIF_VDCTRL0_DOTCLK_POL
#undef LCDIF_VDCTRL0_VSYNC_PERIOD_UNIT
#undef LCDIF_VDCTRL0_VSYNC_PULSE_WIDTH_UNIT
#undef LCDIF_VDCTRL4_SYNC_SIGNALS_ON

#define LCDIF_CTRL_SFTRST		(1u << 31)
#define LCDIF_CTRL_CLKGATE		(1u << 30)
#define LCDIF_CTRL_RUN			(1u << 0)
#define LCDIF_CTRL_LCDIF_MASTER		(1u << 5)
#define LCDIF_CTRL_DOTCLK_MODE		(1u << 17)
#define LCDIF_CTRL_BYPASS_COUNT		(1u << 19)
#define LCDIF_CTRL1_BYTE_PACKING_3	(0x7u << 16)
#define LCDIF_CTRL1_FIFO_CLEAR		(1u << 21)
#define LCDIF_CTRL1_CUR_FRAME_DONE_IRQ	(1u << 9)
/* The recovery of the controller from an underflow, the name of
 * mxsfb_regs.h of the kernel of the stock system. */
#define FERRARI_RECOVER_ON_UNDERFLOW	(1u << 24)
#define LCDIF_CTRL2_OUTSTANDING_REQS_16	(4u << 21)
#define LCDIF_VDCTRL0_ENABLE_PRESENT	(1u << 28)
#define LCDIF_VDCTRL0_DOTCLK_POL	(1u << 25)
#define LCDIF_VDCTRL0_VSYNC_PERIOD_UNIT	(1u << 21)
#define LCDIF_VDCTRL0_VSYNC_PULSE_WIDTH_UNIT	(1u << 20)
#define LCDIF_VDCTRL4_SYNC_SIGNALS_ON	(1u << 18)

/* Registers of the DSI host. */
#define DSIM_STATUS		0x04
#define DSIM_CLKCTRL		0x10
#define DSIM_TIMEOUT		0x14
#define DSIM_CONFIG		0x18
#define DSIM_MDRESOL		0x20
#define DSIM_MVPORCH		0x24
#define DSIM_MHPORCH		0x28
#define DSIM_MSYNC		0x2c
#define DSIM_RGB_STATUS		0x08
#define DSIM_FIFOCTRL		0x4c
#define DSIM_INTSRC		0x34
#define DSIM_INTMSK		0x38
#define DSIM_PLLTMR		0xa0
#define DSIM_PLLCTRL		0x94
#define DSIM_PHYTIMING		0xb4
#define DSIM_PHYTIMING1		0xb8
#define DSIM_PHYTIMING2		0xbc

#define DSIM_STATUS_PLLSTABLE		(1u << 31)
#define DSIM_INTMSK_PLLSTABLE		(1u << 31)
#define DSIM_STATUS_TXREADYHSCLK	(1u << 10)
#define DSIM_STATUS_STOPSTATECLK	(1u << 8)
#define DSIM_STATUS_STOPSTATEDAT(n)	((1u << (n)) - 1u)
/* The P/M/S fields are relative to PMS, not to the start of PLLCTRL.
 * Use the i.MX8MM header for the outer shift, as PLLCTRL_SET_PMS()
 * does in both sec_mipi_dsim.c and sec-dsim.c. */
#define PANEL_DSI_P	2u
#define PANEL_DSI_M	108u
#define PANEL_DSI_S	2u
#define PANEL_DSI_PMS	((PANEL_DSI_P << 13) | (PANEL_DSI_M << 3) | PANEL_DSI_S)
#define PANEL_DSI_PLL	(MIPI_DSI_DSI_PLLCTRL_PllEn(1) | MIPI_DSI_DSI_PLLCTRL_PMS(PANEL_DSI_PMS))

_Static_assert(PANEL_DSI_PLL == 0x008086c4u, "check the i.MX8MM PLLCTRL fields");
_Static_assert(24000000u * PANEL_DSI_M / (PANEL_DSI_P << PANEL_DSI_S) == 324000000u,
	       "DSI lane rate must match 54 MHz RGB888 over four lanes");
#define DSIM_MDRESOL_MAINSTANDBY	(1u << 31)

/* The mask of the interrupts of the host as the kernel of the stock
 * system finds it after the reset of the block. */
#define DSIM_INTMSK_RESET		0xbb37ffffu

/* The timings of the device tree of the boot loader, the panel of the
 * tablet: 405 by 1084 pixels at 54 MHz. */
#define PANEL_HACTIVE	405u
#define PANEL_VACTIVE	1084u
#define PANEL_HFRONT	88u
#define PANEL_HBACK	52u
#define PANEL_HSYNC	10u
#define PANEL_VFRONT	59u
#define PANEL_VBACK	1u
#define PANEL_VSYNC	1u
#define PANEL_LANES	4u

#define PANEL_PIXELS	(PANEL_HACTIVE * PANEL_VACTIVE)

/* Whether the clearing of the first picture of this boot has run
 * already, see the pans below. */
static int panel_cleared;

/* The two frames of the pipeline: what the panel is shown before the
 * update and after it, and the pattern it is prepared with; the
 * picture itself comes from the caller. Each word packs eight 3-bit
 * drives. The first wash darkens the panel, then 0x249249 whitens
 * the paper while zero leaves the dark marks in place. */
#define PANEL_HOLD	0x000000u
#define PANEL_WHITEN	0x249249u
#define PANEL_PREPARE	0xdb6db6u
#define PANEL_PREPARE_FRAMES	80
#define PANEL_IMAGE_FRAMES	80
/* How many rounds of the ink and the paper the first picture of a boot
 * is preceded by. */
#define PANEL_CLEAR_ROUNDS	2

uint32_t logo_frame_blank[PANEL_PIXELS];
uint32_t logo_frame_prepare[PANEL_PIXELS];

/* The story of one attempt on the console, told by the builds with the
 * shell of the console alone: the others stay quiet and quick. */
#ifdef FERRARI_DIAG
#define PANEL_TRACE(what, value) \
	do { printk("panel trace: %s %08x\n", what, (unsigned)(value)); k_msleep(20); ferrari_watchdog_kick(); } while (0)
#else
#define PANEL_TRACE(what, value)	do { (void)(value); } while (0)
#endif

/* Returns what the firmware answers: 0 when the domain is on. */
static int gpc_domain_on(unsigned long domain)
{
	register unsigned long function __asm__("x0") = GPC_SMC;
	register unsigned long call __asm__("x1") = GPC_SMC_PM_DOMAIN;
	register unsigned long which __asm__("x2") = domain;
	register unsigned long on __asm__("x3") = 1;

	__asm__ volatile("smc #0"
			 : "+r"(function)
			 : "r"(call), "r"(which), "r"(on)
			 : "x4", "x5", "x6", "x7", "memory");

	return (int)function;
}

/* One device of the mix out of reset and clocked, the sequence of the
 * boot loader: the bus of the control block clocked and out of reset,
 * the device held in reset while its clock is let at it, and let go of
 * once the power domain of it is on.  The power domain and the clocks
 * of the device are on before this is called. */
static void blkctl_domain_on(uintptr_t blkctl, uint32_t reset, uint32_t gates,
			     uint32_t lanes)
{
	out32(blkctl, BLKCTL_CLK_EN, in32(blkctl, BLKCTL_CLK_EN) | (1u << 12));
	out32(blkctl, BLKCTL_SFT_RSTN, in32(blkctl, BLKCTL_SFT_RSTN) | (1u << 6));
	wait_us(5);

	out32(blkctl, BLKCTL_SFT_RSTN, in32(blkctl, BLKCTL_SFT_RSTN) & ~reset);
	if (lanes) {
		out32(blkctl, BLKCTL_MIPI_RESET_DIV,
		      in32(blkctl, BLKCTL_MIPI_RESET_DIV) & ~lanes);
	}

	out32(blkctl, BLKCTL_CLK_EN, in32(blkctl, BLKCTL_CLK_EN) | gates);

	wait_us(5);

	out32(blkctl, BLKCTL_SFT_RSTN, in32(blkctl, BLKCTL_SFT_RSTN) | reset);
	if (lanes) {
		out32(blkctl, BLKCTL_MIPI_RESET_DIV,
		      in32(blkctl, BLKCTL_MIPI_RESET_DIV) | lanes);
	}
}

/* Write a range back to the memory the LCD interface reads from: the
 * lines of the data cache that hold it are cleaned and emptied, as the
 * boot loader does before it lets the interface at them. */
static void panel_flush(const void *start, size_t len)
{
	uintptr_t line = (uintptr_t)start & ~(uintptr_t)63;

	for (; line < (uintptr_t)start + len; line += 64) {
		__asm__ volatile("dc civac, %0" : : "r"(line) : "memory");
	}
	__asm__ volatile("dsb sy" : : : "memory");
}

/* The reset of the boot loader: the block is held in reset with its
 * clock gated, and both are let go of again. */
/* Whether the bits `mask` of the control register come to have the
 * value `set` within a while, which they always do while the block is
 * clocked. */
static int lcdif_waits(uintptr_t lcdif, uint32_t mask, int set)
{
	for (int i = 0; i < 10000; i++) {
		if (!!(in32(lcdif, LCDIF_CTRL) & mask) == !!set) {
			return 1;
		}
	}

	return 0;
}

static int lcdif_reset(uintptr_t lcdif)
{
	int done = 1;

	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_SFTRST);
	done &= lcdif_waits(lcdif, LCDIF_CTRL_SFTRST, 0);
	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_CLKGATE);
	done &= lcdif_waits(lcdif, LCDIF_CTRL_CLKGATE, 0);
	out32(lcdif, LCDIF_CTRL_SET, LCDIF_CTRL_SFTRST);
	done &= lcdif_waits(lcdif, LCDIF_CTRL_CLKGATE, 1);
	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_SFTRST);
	done &= lcdif_waits(lcdif, LCDIF_CTRL_SFTRST, 0);
	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_CLKGATE);
	done &= lcdif_waits(lcdif, LCDIF_CTRL_CLKGATE, 0);

	return done;
}

/* The LCD interface for the panel, stopped: the boot loader brings it
 * up this far and runs it only once the frames are in place. */
static int lcdif_init(uintptr_t lcdif, const void *frame)
{
	uint32_t address = (uint32_t)(uintptr_t)frame;
	uint32_t htotal = PANEL_HBACK + PANEL_HSYNC + PANEL_HACTIVE + PANEL_HFRONT;
	uint32_t vtotal = PANEL_VBACK + PANEL_VSYNC + PANEL_VACTIVE + PANEL_VFRONT;

	if (!lcdif_reset(lcdif)) {
		return 1;
	}

	/* Twenty-four bits of a pixel in a word, on a twenty-four bit bus,
	 * the interface reading the memory by itself, without counting the
	 * lines.  The clocked mode itself is switched on with the run, see
	 * lcdif_enable(): the kernel of the stock system writes the format
	 * first and the mode when it enables the controller, see
	 * mxsfb_set_format() and mxsfb_enable_controller() there. */
	out32(lcdif, LCDIF_CTRL, (3u << 10) | (3u << 8) |
	      LCDIF_CTRL_BYPASS_COUNT | LCDIF_CTRL_LCDIF_MASTER);
	out32(lcdif, LCDIF_CTRL1, LCDIF_CTRL1_BYTE_PACKING_3);
	/* The patterns of the odd and the even lines off, the way the
	 * kernel clears them when it sets the format of the pixels. */
	out32(lcdif, 0x28, 0x77);
	out32(lcdif, LCDIF_CTRL2, LCDIF_CTRL2_OUTSTANDING_REQS_16);

	out32(lcdif, LCDIF_TRANSFER_COUNT, (PANEL_VACTIVE << 16) | PANEL_HACTIVE);

	/* The enable line is present and active low, the sync lines active
	 * low, and the pixels offered on the falling edge of the dot clock:
	 * the word of the boot loader for the timings of this tablet, where
	 * the pixel clock is not active, see mxs_lcd_init() there — with
	 * the phase the other way round the letters of the picture come
	 * out smeared, for the host reads them on the wrong edge. */
	out32(lcdif, LCDIF_VDCTRL0, LCDIF_VDCTRL0_ENABLE_PRESENT |
	      LCDIF_VDCTRL0_DOTCLK_POL |
	      LCDIF_VDCTRL0_VSYNC_PERIOD_UNIT |
	      LCDIF_VDCTRL0_VSYNC_PULSE_WIDTH_UNIT | PANEL_VSYNC);
	out32(lcdif, 0x80, vtotal);
	/* The width of the sync pulse sits over bit eighteen of the second
	 * register, the period of a line at its bottom: the field of the
	 * width takes fourteen bits, see lcdif_set_mode() of the kernel. */
	out32(lcdif, 0x90, (PANEL_HSYNC << 18) | htotal);
	out32(lcdif, 0xa0, ((PANEL_HBACK + PANEL_HSYNC) << 16) | (PANEL_VBACK + PANEL_VSYNC));
	out32(lcdif, 0xb0, PANEL_HACTIVE);

	out32(lcdif, LCDIF_CUR_BUF, address);
	out32(lcdif, LCDIF_NEXT_BUF, address);

	return 0;
}

/* RUN=0 does not imply empty queues. LFIFO_COUNT was 502 on the tablet
 * even after the last two blank frames. Follow mxsfb_reset_block(): drain
 * posted writes by reading CTRL1 after both edges of FIFO_CLEAR. Do this
 * once per power-up of the panel, never between steps of a waveform. */
static int lcdif_prepare_scan(uintptr_t lcdif, int *step)
{
	*step = LOGO_PANEL_LCDIF;
	if (!lcdif || !lcdif_waits(lcdif, LCDIF_CTRL_RUN | LCDIF_CTRL_DOTCLK_MODE, 0)) {
		return -1;
	}

	out32(lcdif, LCDIF_CTRL1_SET, LCDIF_CTRL1_FIFO_CLEAR);
	(void)in32(lcdif, LCDIF_CTRL1);
	out32(lcdif, LCDIF_CTRL1_CLR, LCDIF_CTRL1_FIFO_CLEAR);
	if (in32(lcdif, LCDIF_CTRL1) & LCDIF_CTRL1_FIFO_CLEAR) {
		return -1;
	}
	for (unsigned i = 0; i < 1000; i++) {
		uint32_t status = in32(lcdif, FERRARI_LCDIF_STAT);
		uint32_t empty = LCDIF_STAT_LFIFO_EMPTY_MASK | LCDIF_STAT_TXFIFO_EMPTY_MASK;

		if ((status & (empty | LCDIF_STAT_LFIFO_COUNT_MASK)) == empty) {
			return 0;
		}
		wait_us(1);
	}
	return -1;
}

/* Run the interface on `frame`, the way mxsfb_enable_controller() of the
 * kernel of the stock system does: the logic of the controller out of
 * its reset first, for it takes none of the valid pixels of a line while
 * it is held in it; then the clocked mode, the sync signals, and the
 * recovery from an underflow; and the engine last. */
static void lcdif_enable(uintptr_t lcdif, const void *frame)
{
	uint32_t address = (uint32_t)(uintptr_t)frame;

	out32(lcdif, LCDIF_CTRL_SET, LCDIF_CTRL_DOTCLK_MODE);
	/* The fourth register of the vertical timing has no mirror to set
	 * bits with: a write to where the mirror would be replaces the whole
	 * register, the valid pixels of a line included.  The kernel and the
	 * boot loader read it, change it and write it back, and so does
	 * this. */
	out32(lcdif, LCDIF_VDCTRL4, in32(lcdif, LCDIF_VDCTRL4) | LCDIF_VDCTRL4_SYNC_SIGNALS_ON);
	out32(lcdif, LCDIF_CTRL1_SET, FERRARI_RECOVER_ON_UNDERFLOW);

	out32(lcdif, LCDIF_CUR_BUF, address);
	out32(lcdif, LCDIF_NEXT_BUF, address);
	out32(lcdif, LCDIF_CTRL_SET, LCDIF_CTRL_RUN);
}

/* Have the interface read the frame from now on, and wait for the
 * frame before it to be gone.  Returns 1 when it never is. */
static int lcdif_pan(uintptr_t lcdif, const void *frame)
{
	out32(lcdif, LCDIF_NEXT_BUF, (uint32_t)(uintptr_t)frame);
	out32(lcdif, LCDIF_CTRL1_CLR, LCDIF_CTRL1_CUR_FRAME_DONE_IRQ);

	/* A frame takes twelve milliseconds; a hundred of them is long
	 * past any frame. */
	for (int i = 0; i < 100; i++) {
		if (in32(lcdif, LCDIF_CTRL1) & LCDIF_CTRL1_CUR_FRAME_DONE_IRQ) {
			return 0;
		}
		wait_us(1000);
	}

	return 1;
}

static void lcdif_disable(uintptr_t lcdif)
{
	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_RUN);
	/* The clocked mode off and the logic of the controller back in its
	 * reset, the way mxsfb_disable_controller() leaves it. */
	out32(lcdif, LCDIF_CTRL_CLR, LCDIF_CTRL_DOTCLK_MODE);
	out32(lcdif, LCDIF_VDCTRL4, in32(lcdif, LCDIF_VDCTRL4) & ~LCDIF_VDCTRL4_SYNC_SIGNALS_ON);
}

/* The DSI host for the bridge, brought up the way the kernel of the
 * stock system brings it up for this panel, see
 * sec_mipi_dsim_set_main_mode(), sec_mipi_dsim_config_dpi(),
 * sec_mipi_dsim_config_pll(), sec_mipi_dsim_config_dphy() and
 * sec_mipi_dsim_config_clkctrl() in its sec-dsim.c: the mode of the
 * main display and the format of its input first, then the PLL, the
 * physical layer and the fifos, the lanes resting in their stop state
 * checked before the clocks of the lanes are let at them, and those
 * clocks last.  The kernel writes neither the software reset, nor the
 * control of the physical layer, nor the escape mode here, and neither
 * does this. */
static void dsi_prepare(uintptr_t dsi, bool trace)
{
	uint32_t hfp = (PANEL_HFRONT * 3 + PANEL_LANES - 1) / PANEL_LANES;
	uint32_t hbp = (PANEL_HBACK * 3 + PANEL_LANES - 1) / PANEL_LANES;
	uint32_t hsa = (PANEL_HSYNC * 3 + PANEL_LANES - 1) / PANEL_LANES;

	/* The interrupt of the PLL stability alone let through, the way
	 * the runtime resume of the kernel leaves the mask, and whatever
	 * the reset latched forgotten. */
	out32(dsi, DSIM_INTMSK, DSIM_INTMSK_RESET & ~DSIM_INTMSK_PLLSTABLE);
	out32(dsi, DSIM_INTSRC, 0xffffffffu);

	/* The mode of the main display: the resolution, the porches in
	 * words of the lanes with the six of the packet overhead taken
	 * off them, and the sync pulses apart. */
	out32(dsi, DSIM_MDRESOL, (PANEL_VACTIVE << 16) | PANEL_HACTIVE);
	out32(dsi, DSIM_MVPORCH, (PANEL_VFRONT << 16) | PANEL_VBACK);
	out32(dsi, DSIM_MHPORCH, ((hfp - 6) << 16) | (hbp - 6));
	out32(dsi, DSIM_MSYNC, (PANEL_VSYNC << 22) | (hsa - 6));

	/* The pixels of the video engine come from the interface, not from
	 * the command fifo of the host. */
	out32(dsi, DSIM_RGB_STATUS, 0);

	/* The video mode with the sync pulses told apart and the line
	 * flushed at the vertical sync, twenty-four bits of a pixel, four
	 * lanes. */
	out32(dsi, DSIM_CONFIG,
	      (1u << 29) | (1u << 27) | (1u << 25) | (7u << 12) | (3u << 5) | 0x1f);

	/* 24 MHz * 108 / (2 * 2^2) = 324 MHz. Writing the raw PMS
	 * value here without its outer shift produces 1/54/1 instead. */
	out32(dsi, DSIM_PLLTMR, 0x8000);
	out32(dsi, DSIM_PLLCTRL, PANEL_DSI_PLL);
	if (trace) {
		PANEL_TRACE("dsi pllctrl", in32(dsi, DSIM_PLLCTRL));
	}

	/* The PLL has a hundred milliseconds to settle, the time the
	 * kernel waits for its interrupt. */
	int stable = 0;

	for (int i = 0; i < 1000; i++) {
		if (in32(dsi, DSIM_STATUS) & DSIM_STATUS_PLLSTABLE) {
			stable = 1;
			break;
		}
		wait_us(100);
	}
	uint32_t status = in32(dsi, DSIM_STATUS);
	if (trace) {
		PANEL_TRACE("dsi status", (uint32_t)stable << 31 | status);
	}
	out32(dsi, DSIM_INTSRC, 0xffffffffu);

	/* The timings of the physical layer from the table of the vendor
	 * for this bit clock, see sec_mipi_dphy_ln14lpp.h: what the driver
	 * of the stock system writes, not what the standard would have
	 * computed for it. */
	out32(dsi, DSIM_PHYTIMING, (2u << 8) | 4u);			/* lpx, hs exit */
	out32(dsi, DSIM_PHYTIMING1, (2u << 24) | (14u << 16) | (8u << 8) | 3u);
	out32(dsi, DSIM_PHYTIMING2, (3u << 16) | (3u << 8) | 5u);
	out32(dsi, DSIM_TIMEOUT, (0xffu << 16) | 0xffu);

	/* The pointers of all the fifos, from the top, with the pauses the
	 * kernel gives them. */
	uint32_t fifo = in32(dsi, DSIM_FIFOCTRL) & ~0x1fu;

	out32(dsi, DSIM_FIFOCTRL, fifo);
	ferrari_busy_wait_ms(1);
	out32(dsi, DSIM_FIFOCTRL, fifo | 0x1fu);
	ferrari_busy_wait_ms(1);

	/* The lanes have to rest in their stop state before the high speed
	 * clock is asked for: the kernel looks for that before it writes
	 * the clocks of the lanes, see sec_mipi_dsim_config_clkctrl(). */
	int ready = 0;

	for (int i = 0; i < 1000; i++) {
		status = in32(dsi, DSIM_STATUS);
		if ((status & (DSIM_STATUS_STOPSTATECLK | DSIM_STATUS_STOPSTATEDAT(PANEL_LANES))) ==
		    (DSIM_STATUS_STOPSTATECLK | DSIM_STATUS_STOPSTATEDAT(PANEL_LANES))) {
			ready = 1;
			break;
		}
		wait_us(100);
	}
	if (!trace) {
		ferrari_pen_dsi_status(stable, ready);
	}
	if (trace) {
		PANEL_TRACE("dsi lanes", (uint32_t)ready << 31 | status);
	}

	/* The escape and the byte clock on for the clock lane and the four
	 * data lanes, the byte clock from the PLL of the host, the escape
	 * clock a third of the byte clock, and the high speed clock asked
	 * for: what puts the clock lane on the wire. */
	out32(dsi, DSIM_CLKCTRL, (1u << 31) | (1u << 28) | (1u << 24) | (0xfu << 20) |
	      (1u << 19) | 3u);
	/* Temporary: the clock lane leaves its stop state when the request
	 * takes and the PLL behind it runs; the eighth bit stays set when
	 * it does not. */
	ferrari_busy_wait_ms(2);
	if (trace) {
		PANEL_TRACE("clk lane", in32(dsi, DSIM_STATUS));
	}
}

/* The sending of the host turned on: the step of the kernel right
 * after the clocks of the lanes, see sec_mipi_dsim_set_standby(). */
static void dsi_start(uintptr_t dsi)
{
	out32(dsi, DSIM_MDRESOL, in32(dsi, DSIM_MDRESOL) | DSIM_MDRESOL_MAINSTANDBY);
}

/* Match sec_mipi_dsim_bridge_atomic_disable. Leaving HS requested
 * makes the next dsi_prepare wait for a stop state it cannot reach. */
static void dsi_stop(uintptr_t dsi)
{
	out32(dsi, DSIM_MDRESOL, in32(dsi, DSIM_MDRESOL) & ~DSIM_MDRESOL_MAINSTANDBY);
	const uint32_t clocks = BIT(31) | BIT(28) | BIT(24);
	out32(dsi, DSIM_CLKCTRL, in32(dsi, DSIM_CLKCTRL) & ~clocks);
	out32(dsi, DSIM_PLLCTRL, in32(dsi, DSIM_PLLCTRL) & ~BIT(23));
}

/* The PMU of the bridge: asked for the state on the wake-up line, it
 * answers with the feedback line.  The kernel of the stock system gives
 * it a millisecond and takes the request back between three tries, see
 * rm_cumulus_bridge_enable_dsi_phy(); this gives it twelve and two,
 * which covers its tries with room.  Returns 1 when it never answers. */
static int bridge_pmu_once(uintptr_t gpio1, int awake)
{
	gpio_out(gpio1, 4, awake);
	for (int i = 0; i < 120; i++) {
		if (gpio_in(gpio1, 7) == awake) {
			return 0;
		}
		wait_us(100);
	}

	return 1;
}

static int bridge_pmu(uintptr_t gpio1, int awake)
{
	for (int try = 0; try < 3; try++) {
		if (bridge_pmu_once(gpio1, awake) == 0) {
			return 0;
		}
		gpio_out(gpio1, 4, !awake);
		wait_us(100);
	}

	return 1;
}

/* The blocks of the pipeline once they are brought up: the LCD
 * interface, the DSI host and the two ports of the control lines. */
static struct {
	uintptr_t lcdif;
	uintptr_t dsi;
	uintptr_t gpio1;
	uintptr_t gpio4;
} panel;

/* Bring the pipeline up to where it can take a frame, the way the boot
 * loader brings it up for its splash.  `step` receives the first step
 * that was not reached, or 0 on success.  Returns 0 on success. */
int ferrari_panel_bring_up(int *step)
{
	uintptr_t lcdif = ferrari_map_device(LCDIF_BASE, 0x1000);
	uintptr_t dsi = ferrari_map_device(MIPI_DSI_BASE, 0x1000);
	uintptr_t iomuxc = ferrari_map_device(IOMUXC_BASE, 0x1000);
	uintptr_t gpio1 = ferrari_map_device(GPIO1_BASE, 0x1000);
	uintptr_t gpio3 = ferrari_map_device(GPIO3_BASE, 0x1000);
	uintptr_t gpio4 = ferrari_map_device(GPIO4_BASE, 0x1000);

	#ifdef FERRARI_READER
	/* Ferrari folio, active-low GPIO3_IO01, separate from pen dock IO04. */
	out32(iomuxc, 0x0f8, PAD_MODE_GPIO);
	out32(iomuxc, 0x360, 0);
#endif
	*step = LOGO_PANEL_POWER;
	/* The horizontal total of the bridge, 1110, written to it over its
	 * bus once its bitstream is in: what the kernel of the stock system
	 * does after every programming of the bridge, see
	 * rm_cumulus_bridge_fixup_fpga_mode_settings() there. */
	ferrari_bridge_set_htotal();

	/* The display mix was powered down when the boot loader took its
	 * own splash down: the boot loader lets every device it brought up
	 * go of again before it starts another system.  It comes back the
	 * way the board code of the boot loader brings it up at every
	 * boot, through the trusted firmware. */
	for (unsigned long domain = GPC_DOMAIN_DISPMIX; domain <= GPC_DOMAIN_MIPI; domain++) {
		int ret = gpc_domain_on(domain);

		PANEL_TRACE("power domain", (uint32_t)domain << 16 | (uint32_t)(ret & 0xffffu));
		if (ret) {
			return -1;
		}
	}

	*step = LOGO_PANEL_CLOCKS;
	uintptr_t ccm = ferrari_map_device(0x30380000u, 0x10000);

	/* The clocks of the mix, the way the kernel of the stock system has
	 * them, see the assigned clocks of its device tree: the pixel clock
	 * of the LCD interface asks for 54 MHz from the 594 MHz of the video
	 * PLL, exactly the rate at which the DSI host takes the pixels for
	 * its four lanes of 324 Mbit/s, its buses are the 500 MHz and the
	 * 200 MHz of the system PLLs, and the two of the host are the 266 MHz
	 * system PLL and the 24 MHz oscillator.  The divider of a root is
	 * what both the kernel of the stock system and the boot loader write
	 * for it: eleven less one in the six bits the clock framework of
	 * both takes for one divider, the same word the boot loader leaves
	 * behind (the "over eleven" it believes in is what the panel is set
	 * up for either way, so the word is the stock one, not a rate
	 * derived here).  The offsets are into the root registers of the
	 * clock block: the bus slice starts at 0x8800 and the peripheral
	 * slice at 0xa000, each root taking 0x80; a root is on with bit 28
	 * and takes its source in bits 24 to 26. */
	out32(ccm, 0xa500, CCM_ROOT_ON | CCM_ROOT_SEL(1) | 10u);	/* the word of the stock system */
	out32(ccm, 0x8a00, CCM_ROOT_ON | CCM_ROOT_SEL(1) | 1u);		/* 1000 MHz over two */
	out32(ccm, 0x8a80, CCM_ROOT_ON | CCM_ROOT_SEL(2) | 3u);		/* 800 MHz over four */
	out32(ccm, 0x8b00, CCM_ROOT_ON | CCM_ROOT_SEL(1) | 3u);		/* the read traffic of the mix likewise */
	out32(ccm, 0xbb00, CCM_ROOT_ON | CCM_ROOT_SEL(1));	/* the 266 MHz system PLL */
	out32(ccm, 0xbb80, CCM_ROOT_ON | CCM_ROOT_SEL(0));	/* the 24 MHz oscillator */
	out32(ccm, 0x45d0, 0x3);					/* the gates of the mix */
	PANEL_TRACE("dsi clocks", in32(ccm, 0xbb80) >> 24 | (in32(ccm, 0xbb00) >> 16 & 0xff00u));

	*step = LOGO_PANEL_BLKCTL;
	uintptr_t blkctl = ferrari_map_device(BLKCTL_BASE, 0x1000);

	blkctl_domain_on(blkctl, 0, (1u << 6) | (1u << 7), 0);		/* the LCD interface */
	blkctl_domain_on(blkctl, 1u << 5, (1u << 8) | (1u << 9), 1u << 17);	/* the DSI host */
	PANEL_TRACE("blkctl rst", in32(blkctl, BLKCTL_SFT_RSTN));
	PANEL_TRACE("blkctl clk", in32(blkctl, BLKCTL_CLK_EN));
	PANEL_TRACE("blkctl lanes", in32(blkctl, BLKCTL_MIPI_RESET_DIV));

	*step = LOGO_PANEL_PADS;
	/* The control lines of the bridge and the power of the panel as
	 * plain GPIO; the pads of the LCD interface and of the DSI carry
	 * their function by default.  The line of the bus switch is held
	 * high the way the kernel of the stock system holds it from its
	 * start, see the hog bus-switch-enable of its device tree; the
	 * boot loader leaves it alone. */
	out32(iomuxc, 0x038, 0);	/* GPIO1_04: FPGA_PMU_WAKEUP */
	out32(iomuxc, 0x044, 0);	/* GPIO1_07: FPGA_OSC_WAKEUP */
	out32(iomuxc, 0x064, 0);	/* GPIO1_15: EPD_PWR_EN */
	out32(iomuxc, 0x13c, PAD_MODE_GPIO);	/* NAND_WP_B: GPIO3_18, the output enable of the bus switch */
	gpio_out(gpio3, 18, 1);
	/* gpio_in() changes GDIR. Reading the pad for diagnostics must
	 * leave the bus-switch output enabled, also in non-trace builds. */
	PANEL_TRACE("pads", ((in32(gpio3, GPIO_PSR) >> 18) & 1u) << 8 |
		    (in32(iomuxc, 0x038) & 0xffu));

	/* The power of the panel on and the voltages of the panel off
	 * until the frames are ready. */
	gpio_out(gpio4, 21, 1);
	gpio_out(gpio1, 15, 1);
	gpio_in(gpio1, 7);
	gpio_out(gpio4, 13, 0);
	gpio_in(gpio4, 14);
	PANEL_TRACE("gpio", (uint32_t)((in32(gpio1, GPIO_PSR) >> 4) & 0x1fu) << 16 |
		    (uint32_t)((in32(gpio4, GPIO_PSR) >> 13) & 3u));

	*step = LOGO_PANEL_LCDIF;
	if (lcdif_init(lcdif, logo_frame_blank)) {
		return -1;
	}
	PANEL_TRACE("lcdif ctrl", in32(lcdif, LCDIF_CTRL));

	panel.lcdif = lcdif;
	panel.dsi = dsi;
	panel.gpio1 = gpio1;
	panel.gpio4 = gpio4;

	*step = 0;
	return 0;
}

/* Put `frame` on the panel, the way the boot loader puts its splash
 * there: the voltages of the panel on, the bridge woken, the panel
 * prepared with the pattern and then shown the frame, eighty frames of
 * each, and everything put to rest again; the picture stays.  The
 * pipeline has to be up, see ferrari_panel_bring_up().  `step`
 * receives the first step that was not reached, or 0 on success.
 * Returns 0 on success. */
/* Temporary: what the lanes of the host did while frames were on their
 * way, sampled twenty times over a frame: the bits ever seen and the
 * bits always seen. */
#ifdef FERRARI_DIAG
static uint32_t lanes_or, lanes_and = 0xffffffffu, lanes_samples;

static void lanes_sample(uintptr_t dsi)
{
	for (int i = 0; i < 20; i++) {
		uint32_t status = in32(dsi, DSIM_STATUS) & 0x4ffu;

		lanes_or |= status;
		lanes_and &= status;
		lanes_samples++;
		wait_us(500);
	}
}
#else
static void lanes_sample(uintptr_t dsi)
{
	ARG_UNUSED(dsi);
}
#endif

/* Bring the panel up for an update of many frames, see
 * ferrari_panel_update_frame(): the power and the bridge awake, the
 * interface running on a blank frame.  `step` receives the first step
 * that was not reached, or 0 on success.  Returns 0 on success. */
int ferrari_panel_update_begin(int *step)
{
	uintptr_t lcdif = panel.lcdif;
	uintptr_t dsi = panel.dsi;
	uintptr_t gpio1 = panel.gpio1;
	uintptr_t gpio4 = panel.gpio4;

	if (lcdif_prepare_scan(lcdif, step)) {
		return -1;
	}
	*step = LOGO_PANEL_VOLTAGES;
	gpio_out(gpio4, 21, 1);
	gpio_out(gpio1, 15, 1);
	ferrari_busy_wait_ms(1);
	gpio_out(gpio4, 13, 1);
	int power_good = 0;

	for (int i = 0; i < 2000; i++) {
		if (gpio_in(gpio4, 14) == 1) {
			power_good = 1;
			break;
		}
		wait_us(100);
	}
	if (!power_good) {
		gpio_out(gpio4, 13, 0);
		ferrari_busy_wait_ms(2);
		gpio_out(gpio4, 21, 0);
		return -1;
	}

	panel_flush(logo_frame_blank, sizeof(logo_frame_blank));
	/* Ink sessions use the hardware ready checks without four
	 * diagnostic console sleeps on the critical path. */
	dsi_prepare(dsi, !ferrari_pen_active());
	lcdif_enable(lcdif, logo_frame_blank);
	*step = LOGO_PANEL_PMU;
	if (bridge_pmu(gpio1, 1)) {
		lcdif_disable(lcdif);
		gpio_out(gpio4, 13, 0);
		ferrari_busy_wait_ms(2);
		gpio_out(gpio4, 21, 0);
		return -1;
	}
	dsi_start(dsi);

	return 0;
}

/* The buffer is immutable for the entire run. Write it back once and
 * wait for every requested frame boundary, including repeated values. */
int ferrari_panel_update_frame(const uint32_t *frame, unsigned repeat)
{
	panel_flush(frame, PANEL_PIXELS * sizeof(uint32_t));
	for (unsigned i = 0; i < repeat; i++) {
		if (lcdif_pan(panel.lcdif, frame)) {
			return -1;
		}
		ferrari_watchdog_kick();
	}
	return 0;
}

/* Always shut down the voltages, even if a final pan times out. */
int ferrari_panel_update_end(void)
{
	int failed = lcdif_pan(panel.lcdif, logo_frame_blank);
	failed |= lcdif_pan(panel.lcdif, logo_frame_blank);
	dsi_stop(panel.dsi);
	failed |= bridge_pmu(panel.gpio1, 0);
	lcdif_disable(panel.lcdif);
	gpio_out(panel.gpio4, 13, 0);
	ferrari_busy_wait_ms(2);
	gpio_out(panel.gpio4, 21, 0);
	return failed ? -1 : 0;
}

int ferrari_panel_show(const uint32_t *frame, int *step)
{
	uintptr_t lcdif = panel.lcdif;
	uintptr_t dsi = panel.dsi;
	uintptr_t gpio1 = panel.gpio1;
	uintptr_t gpio4 = panel.gpio4;

	/* The outputs of the panel drivers on first and the power of the
	 * panel before them, the order of the driver of the stock system
	 * and with its pause, see g2194_vcom_enable() there; then the
	 * voltages of the panel on, and the chip has to say so within two
	 * hundred milliseconds. */
	if (lcdif_prepare_scan(lcdif, step)) {
		return -1;
	}
	*step = LOGO_PANEL_VOLTAGES;
	gpio_out(gpio4, 21, 1);
	gpio_out(gpio1, 15, 1);
	ferrari_busy_wait_ms(1);
	gpio_out(gpio4, 13, 1);
	int power_good = 0;

	for (int i = 0; i < 2000; i++) {
		if (gpio_in(gpio4, 14) == 1) {
			power_good = 1;
			break;
		}
		wait_us(100);
	}
	PANEL_TRACE("power good", power_good);
	if (!power_good) {
		gpio_out(gpio4, 13, 0);
		return -1;
	}

	*step = LOGO_PANEL_PMU;
	for (size_t i = 0; i < PANEL_PIXELS; i++) {
		logo_frame_prepare[i] = PANEL_PREPARE;
	}
	panel_flush(logo_frame_blank, sizeof(logo_frame_blank));
	panel_flush(logo_frame_prepare, sizeof(logo_frame_prepare));
	panel_flush(frame, PANEL_PIXELS * sizeof(uint32_t));
	ferrari_watchdog_kick();

	/* The host is brought up and starts sending while the panel runs
	 * and the bridge still sleeps: the order of the kernel, whose
	 * bridge of the host is enabled before the bridge of the display,
	 * see the atomic enable of its sec-dsim.c and rm-cumulus-bridge.c.
	 * Until this came before the wake-up of the bridge, the panel never
	 * took the frames. */
	dsi_prepare(dsi, true);
	/* The interface runs on a blank frame before the bridge is woken:
	 * the kernel wakes it without this, but on this tablet the bridge
	 * has never answered with the interface idle — measured, see the
	 * runs of the shell before this order was tried. */
	lcdif_enable(lcdif, logo_frame_blank);
	if (bridge_pmu(gpio1, 1)) {
		PANEL_TRACE("pmu stayed asleep", 0);
		PANEL_TRACE("lanes at pmu", in32(dsi, DSIM_STATUS));
		lcdif_disable(lcdif);
		gpio_out(gpio4, 13, 0);
		ferrari_busy_wait_ms(2);
		gpio_out(gpio4, 21, 0);
		return -1;
	}
	PANEL_TRACE("pmu awake", 1);

	/* With the panel powered, the interface running and the bridge
	 * awake, the host starts to send: with the standby on before the
	 * wake-up the bridge never answered, video frames into a sleeping
	 * bridge. */
	dsi_start(dsi);
	/* Temporary: the host and the clocks as they are when it starts. */
	PANEL_TRACE("mdresol", in32(dsi, DSIM_MDRESOL));
	PANEL_TRACE("clkctrl", in32(dsi, DSIM_CLKCTRL));
	PANEL_TRACE("status", in32(dsi, DSIM_STATUS));
	PANEL_TRACE("intsrc", in32(dsi, DSIM_INTSRC));
	PANEL_TRACE("vdctrl4", in32(lcdif, 0xb0));
	PANEL_TRACE("vdctrl2", in32(lcdif, 0x90));
#ifdef FERRARI_DIAG
	lanes_or = 0;
	lanes_and = 0xffffffffu;
	lanes_samples = 0;
	{
		uintptr_t ccm = ferrari_map_device(0x30380000u, 0x10000);
		uintptr_t anatop = ferrari_map_device(0x30360000u, 0x1000);

		PANEL_TRACE("ccm pix", in32(ccm, 0xa500));
		PANEL_TRACE("ccm axi", in32(ccm, 0x8a00));
		PANEL_TRACE("ccm apb", in32(ccm, 0x8a80));
		PANEL_TRACE("video pll", in32(anatop, 0x2c));
	}
#endif

	/* Before the first picture of a boot the panel is cleared: rounds
	 * of the ink and the paper, the flashing the stock system itself
	 * shows when it brings its picture up, drive every pixel to its
	 * saturation and back, so that nothing of the picture the panel
	 * held shows through the one that comes.  The boot loader washes a
	 * warm panel with its pattern alone; a panel that has held a
	 * picture for long keeps the ghost of it through that, as
	 * measured. */
	*step = LOGO_PANEL_PANS;
	int64_t started = k_uptime_get();

	if (!panel_cleared) {
		panel_cleared = 1;
		for (int round = 0; round < PANEL_CLEAR_ROUNDS; round++) {
			for (size_t i = 0; i < PANEL_PIXELS; i++) {
				logo_frame_prepare[i] = PANEL_WHITEN;
			}
			panel_flush(logo_frame_prepare, sizeof(logo_frame_prepare));
			for (int i = 0; i < PANEL_PREPARE_FRAMES; i++) {
				if (lcdif_pan(lcdif, logo_frame_prepare)) {
					PANEL_TRACE("no frame done", in32(lcdif, LCDIF_CTRL1));
					return -1;
				}
				ferrari_watchdog_kick();
			}
			for (int i = 0; i < PANEL_PREPARE_FRAMES; i++) {
				if (lcdif_pan(lcdif, logo_frame_blank)) {
					PANEL_TRACE("no frame done", in32(lcdif, LCDIF_CTRL1));
					return -1;
				}
				ferrari_watchdog_kick();
			}
		}
	}

	/* The panel is prepared with the pattern and then shown the
	 * picture, eighty frames of each: the pattern is what the boot
	 * loader washes the panel with, and it clears whatever the panel
	 * held before. */
	for (int i = 0; i < PANEL_PREPARE_FRAMES; i++) {
		if (lcdif_pan(lcdif, logo_frame_prepare)) {
			PANEL_TRACE("no frame done", in32(lcdif, LCDIF_CTRL1));
			return -1;
		}
		ferrari_watchdog_kick();
		lanes_sample(dsi);
	}
	/* Temporary: how long a frame took, for the pixel clock that
	 * really runs. */
	PANEL_TRACE("prepare ms", (uint32_t)(k_uptime_get() - started));
#ifdef FERRARI_DIAG
	PANEL_TRACE("prepared", in32(dsi, DSIM_STATUS));
	PANEL_TRACE("lanes ever", lanes_or);
	PANEL_TRACE("lanes always", lanes_and);
#endif
	for (int i = 0; i < PANEL_IMAGE_FRAMES; i++) {
		if (lcdif_pan(lcdif, frame)) {
			PANEL_TRACE("no frame done", in32(lcdif, LCDIF_CTRL1));
			return -1;
		}
		ferrari_watchdog_kick();
	}
	PANEL_TRACE("shown", in32(dsi, DSIM_STATUS));
	/* Temporary: what the host and the interface have to say about the
	 * frames, the sources of the interrupts of the host first among
	 * them, where its errors are told. */
	PANEL_TRACE("dsi intsrc", in32(dsi, 0x34));
	PANEL_TRACE("dsi intmsk", in32(dsi, 0x38));
	PANEL_TRACE("lcdif ctrl", in32(lcdif, LCDIF_CTRL));
	PANEL_TRACE("lcdif ctrl1", in32(lcdif, LCDIF_CTRL1));
	lcdif_pan(lcdif, logo_frame_blank);
	lcdif_pan(lcdif, logo_frame_blank);

	dsi_stop(dsi);
	bridge_pmu(gpio1, 0);
	lcdif_disable(lcdif);
	gpio_out(gpio4, 13, 0);
	/* The outputs of the panel drivers stay on a little after the
	 * voltages, as long as the driver of the stock system keeps them. */
	ferrari_busy_wait_ms(2);
	gpio_out(gpio4, 21, 0);

	*step = 0;
	return 0;
}

/* Bring the pipeline up and put the logo on the panel, for the probes
 * and the shell; the image itself goes step by step, see lib.rs of the
 * Rust part. */
int ferrari_logo_panel(int *step)
{
	int ret = ferrari_panel_bring_up(step);

	if (ret == 0) {
		ret = ferrari_panel_show(rust_logo_frame(), step);
	}

	return ret;
}

/*
 * The bridge FPGA answers on the third bus once it is programmed, at
 * 0x22: a byte a register, the register first.  The stock system writes
 * it one thing after every programming, the total of a line of the
 * mode, see rm-cumulus-bridge.c in its kernel: twice the line, low
 * byte in 0x1e and high byte in 0x1f.  The lines of the third bus are
 * GPIO5_18 and GPIO5_19, as plain GPIO with the settings the boot
 * loader gives them for its own bit-banging.
 */
#define BRIDGE_I2C_ADDR		0x22
#define BRIDGE_HTOTAL_LOW	0x1e
#define BRIDGE_HTOTAL_HIGH	0x1f
#define PAD_I2C3_SCL		0x224	/* I2C3_SCL, mode 5: GPIO5_IO18 */
#define PAD_I2C3_SDA		0x228	/* I2C3_SDA, mode 5: GPIO5_IO19 */
#define PAD_CTL_I2C3_SCL	0x48c
#define PAD_CTL_I2C3_SDA	0x490

static struct pmic_bus bridge_bus = { 0, 18, 19 };

static void bridge_pads(void)
{
	uintptr_t iomuxc = ferrari_map_device(IOMUXC_BASE, 0x1000);

	if (bridge_bus.gpio == 0) {
		bridge_bus.gpio = ferrari_map_device(GPIO5_BASE, 0x1000);
	}
	out32(iomuxc, PAD_I2C3_SCL, PAD_MODE_GPIO);
	out32(iomuxc, PAD_I2C3_SDA, PAD_MODE_GPIO);
	out32(iomuxc, PAD_CTL_I2C3_SCL, 0x1c3);
	out32(iomuxc, PAD_CTL_I2C3_SDA, 0x1c3);
}

/* Returns 0 when the bridge took the byte. */
static int bridge_write(uint8_t reg, uint8_t value)
{
	pmic_start(&bridge_bus);
	int nack = pmic_byte_out(&bridge_bus, (uint8_t)(BRIDGE_I2C_ADDR << 1));

	nack |= pmic_byte_out(&bridge_bus, reg);
	nack |= pmic_byte_out(&bridge_bus, value);
	pmic_stop(&bridge_bus);

	return nack ? -1 : 0;
}

/* Returns 0 when the bridge answered. */
static __unused int bridge_read(uint8_t reg, uint8_t *value)
{
	pmic_start(&bridge_bus);
	int nack = pmic_byte_out(&bridge_bus, (uint8_t)(BRIDGE_I2C_ADDR << 1));

	nack |= pmic_byte_out(&bridge_bus, reg);
	if (nack == 0) {
		pmic_start(&bridge_bus);
		nack = pmic_byte_out(&bridge_bus, (uint8_t)((BRIDGE_I2C_ADDR << 1) | 1));
	}
	if (nack) {
		pmic_stop(&bridge_bus);
		return -1;
	}

	*value = pmic_byte_in(&bridge_bus, 0);
	pmic_stop(&bridge_bus);

	return 0;
}

/* Tell the programmed bridge the total of a line of the mode, the way
 * the kernel of the stock system does after every programming.  Returns
 * 0 on success. */
int ferrari_bridge_set_htotal(void)
{
	uint16_t total = (uint16_t)(2 * (PANEL_HBACK + PANEL_HSYNC + PANEL_HACTIVE + PANEL_HFRONT));

	bridge_pads();
	if (bridge_write(BRIDGE_HTOTAL_LOW, (uint8_t)total) ||
	    bridge_write(BRIDGE_HTOTAL_HIGH, (uint8_t)(total >> 8))) {
		return -1;
	}

	return 0;
}

#ifdef FERRARI_DIAG
/* For the commands of the shell: the registers of the bridge and of the
 * PMIC, and a frame of one pattern for the panel. */

static uint32_t logo_frame_test[PANEL_PIXELS];

int ferrari_bridge_register(uint8_t reg, uint8_t *value)
{
	bridge_pads();

	return bridge_read(reg, value);
}

int ferrari_bridge_set(uint8_t reg, uint8_t value)
{
	bridge_pads();

	return bridge_write(reg, value);
}

int ferrari_pmic_register(uint8_t reg, uint16_t *value)
{
	return pmic_read(&panel_bus, reg, value);
}

int ferrari_pmic_set(uint8_t reg, uint16_t value)
{
	return pmic_write(&panel_bus, reg, 2, value);
}

/* Put a frame of one pattern of 24 pulses on the panel, the pipeline
 * brought up as for the logo. */
int ferrari_logo_pattern(uint32_t pattern, int *step)
{
	int ret = ferrari_panel_bring_up(step);

	if (ret == 0) {
		ret = ferrari_logo_pattern_show(pattern, step);
	}

	return ret;
}

int ferrari_logo_pattern_show(uint32_t pattern, int *step)
{
	for (size_t i = 0; i < PANEL_PIXELS; i++) {
		logo_frame_test[i] = pattern;
	}

	return ferrari_panel_show(logo_frame_test, step);
}

/* Temporary, for the shell: the measuring pattern of the panel, for
 * the scale and the shift of the frame to be read off a photograph. */
int ferrari_logo_bars_show(int *step)
{
	for (uint32_t y = 0; y < PANEL_VACTIVE; y++) {
		int ink = y < 8 || y + 8 >= PANEL_VACTIVE || y % 100 < 4 || y % 50 == 0;

		for (uint32_t x = 0; x < PANEL_HACTIVE; x++) {
			int on = ink || x < 8 || x + 8 >= PANEL_HACTIVE ||
				 (x % 50 < 2 && y % 100 >= 24 && y % 100 < 28);

			logo_frame_test[y * PANEL_HACTIVE + x] = on ? PANEL_WHITEN : PANEL_HOLD;
		}
	}

	return ferrari_panel_show(logo_frame_test, step);
}

/* Temporary, for the shell: the panel powered, the interface sending
 * blank frames, the bridge awake and the host started, and all of it
 * left that way, so that the registers of the tablet can be changed
 * around a pipeline that runs, see dsigo of the shell.  `step`
 * receives the first step that was not reached, or 0 on success.
 * Returns 0 on success. */
int ferrari_dsi_go(int *step)
{
	if (ferrari_panel_bring_up(step) || lcdif_prepare_scan(panel.lcdif, step)) {
		return -1;
	}
	uintptr_t lcdif = panel.lcdif;
	uintptr_t dsi = panel.dsi;
	uintptr_t gpio1 = panel.gpio1;
	uintptr_t gpio4 = panel.gpio4;
	int power_good = 0;

	*step = LOGO_PANEL_VOLTAGES;
	gpio_out(gpio4, 21, 1);
	gpio_out(gpio1, 15, 1);
	ferrari_busy_wait_ms(1);
	gpio_out(gpio4, 13, 1);
	for (int i = 0; i < 2000 && !power_good; i++) {
		power_good = gpio_in(gpio4, 14) == 1;
		wait_us(100);
	}
	if (!power_good) {
		gpio_out(gpio4, 13, 0);
		gpio_out(gpio4, 21, 0);
		return -1;
	}

	panel_flush(logo_frame_blank, sizeof(logo_frame_blank));
	dsi_prepare(dsi, true);
	lcdif_enable(lcdif, logo_frame_blank);
	if (bridge_pmu(gpio1, 1)) {
		lcdif_disable(lcdif);
		gpio_out(gpio4, 13, 0);
		gpio_out(gpio4, 21, 0);
		return -1;
	}
	dsi_start(dsi);

	return 0;
}

/* Temporary: the same put to rest again. */
void ferrari_dsi_off(void)
{
	dsi_stop(panel.dsi);
	bridge_pmu(panel.gpio1, 0);
	lcdif_disable(panel.lcdif);
	gpio_out(panel.gpio4, 13, 0);
	ferrari_busy_wait_ms(2);
	gpio_out(panel.gpio4, 21, 0);
}

/* Temporary: what the lanes of the host did over twenty milliseconds:
 * the bits of the status ever seen above the bits always seen, the
 * stop state of the data lanes in the four low bits and the one of the
 * clock lane in bit 8; the clock lane in the high speed mode leaves
 * its bit out of both. */
uint32_t ferrari_lanes_probe(void)
{
	lanes_or = 0;
	lanes_and = 0xffffffffu;

	for (int i = 0; i < 40; i++) {
		uint32_t status = in32(panel.dsi, DSIM_STATUS) & 0x4ffu;

		lanes_or |= status;
		lanes_and &= status;
		wait_us(500);
	}

	return (lanes_or << 16) | (lanes_and & 0xffffu);
}
#endif /* FERRARI_DIAG */

/* Ink frames start blank. Rust subsequently cleans only the modified
 * 64-byte cache lines before handing a complete back buffer to LCDIF. */
void ferrari_pen_prepare(const uint32_t *frame)
{
	panel_flush(frame, PANEL_PIXELS * sizeof(uint32_t));
}

int ferrari_pen_pan(const uint32_t *frame)
{
	uintptr_t lcdif = panel.lcdif;
	uint32_t addr = (uint32_t)(uintptr_t)frame;

	__asm__ volatile("dsb sy" : : : "memory");
	out32(lcdif, LCDIF_NEXT_BUF, addr);
	out32(lcdif, LCDIF_CTRL1_CLR, LCDIF_CTRL1_CUR_FRAME_DONE_IRQ);
	for (int i = 0; i < 2000; i++) {
		if ((in32(lcdif, LCDIF_CTRL1) & LCDIF_CTRL1_CUR_FRAME_DONE_IRQ) &&
		    in32(lcdif, LCDIF_CUR_BUF) == addr) {
			return 0;
		}
		wait_us(25);
	}
	return -1;
}
