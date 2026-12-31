// SPDX-License-Identifier: Apache-2.0
/* The pen session owns the panel from the handoff after FPGA programming
 * until both readers have stopped. GPIO5 carries SPI and the LED/NFC I2C
 * lines. Serialise their read-modify-writes even on the single A53. */
#include "ferrari.h"
#include "logo.h"
#include "pen.h"
#include "radio.h"
#include "pen_dock.h"
#include <zephyr/drivers/gpio.h>
#include <zephyr/drivers/i2c.h>
#include <zephyr/sys/atomic.h>
#include <zephyr/sys/byteorder.h>
#include <string.h>
#include <stdlib.h>
#ifdef ZM_OWNER_PROFILE
#include "binding.h"
#endif
#ifndef ZM_OWNER_PROFILE
int access_local(void){return 0;}
int access_view(int *v,char *user,char *fp,char *waiting){return 0;}
int access_change(int op,int id,const char *value){return -1;}
#endif
int setup_caps(void)
{
#ifdef ZM_OWNER_PROFILE
	return (!!zm_owner.pem[0]) | ((zm_owner.host[0] && zm_owner.ca_len) << 1)
		| ((!!zm_owner.allow_pair) << 2);
#else
	return 3;
#endif
}
int setup_record(uint8_t *record, int write)
{
#ifdef FERRARI_SETTINGS
	extern int prefs_setup(uint8_t *, int);
	return prefs_setup(record, write);
#else
	return -1;
#endif
}
#ifdef FERRARI_DIAG
#include <zephyr/shell/shell.h>
#endif

static const struct device *const touch = DEVICE_DT_GET(DT_NODELABEL(gpio4));
BUILD_ASSERT(CONFIG_SYS_CLOCK_HW_CYCLES_PER_SEC == 8000000, "Rust pen timestamp scale");
static const struct device *const power = DEVICE_DT_GET(DT_NODELABEL(gpio1));
static const struct device *const nfc = DEVICE_DT_GET(DT_NODELABEL(gpio3));
static const struct device *const i2c = DEVICE_DT_GET(DT_NODELABEL(i2c1_gpio));
enum {
	RESET_N = 17,
	INT_N = 18,
	CS_N = 19,
	TOUCH_EN = 11
};
enum {
	NFC_IRQ = 0,
	NFC_EN = 3,
	HALL_N = 4,
	SELECT_NFC = 21,
	ADDR = 0x28
};
struct report {
	uint32_t seq, cycles;
	uint8_t data[42];
};
K_MSGQ_DEFINE(reports, sizeof(struct report), 512, 4);
K_SEM_DEFINE(wake, 0, 1);
K_SEM_DEFINE(interrupt, 0, 1);
K_SEM_DEFINE(start, 0, 1);
K_SEM_DEFINE(elan_start, 0, 1);
K_SEM_DEFINE(nfc_start, 0, 1);
K_SEM_DEFINE(nfc_wake, 0, 1);
K_SEM_DEFINE(done, 0, 2);
static atomic_t running, stopping, ready, level = ATOMIC_INIT(DETACHED);
static struct {
	atomic_t irq, packets, lost, bad, samples, contacts, pressure, hello, reader_rc;
	atomic_t nfc_state, docked, messages, last_id, last_level, rc, frames, overflow;
	atomic_t nfc_edges, nfc_step, nfc_error, nfc_irq_rc, handshake_ms;
	atomic_t timed, max_us, last_us, polls, under16, under32;
	atomic_t power_pin, hall_changes, idle_pin, active_pin, addr_nacks, addr_only;
	atomic_t header_nacks, body_nacks, device_event, queries, replies, info;
	atomic_t cold, hover, setup_ms, pll_timeout, lane_timeout;
	atomic_t late, batched, first_us, starts;
	atomic_t fresh_us, fresh_lt8, fresh_lt12, close_frames;
	atomic_t pen_steps;
	atomic_t raw_lifts, early_lifts, rejected;
	atomic_t limited, held_ms, held_force;
	atomic_t lifts, final_pressure, prior_pressure;
	atomic_t longest, changes, low, high, tail_us, tail_px, flat, moving;
} stats;
static atomic_t edge;
static uint32_t first, latest, last_pressure, before_last;
static struct {
	uint32_t n, low, high, changes, at, last;
	int x, y, distance;
} stroke;
static unsigned int steady;
static bool timing;
static bool in_contact, new_stroke, consecutive;
static uint32_t flip;
static struct gpio_callback hall_change;

static void hall_irq(const struct device *dev, struct gpio_callback *cb, uint32_t pins)
{
	atomic_inc(&stats.hall_changes);
}
static uintptr_t spi;
extern int rust_pen_run(void);
extern uint32_t rust_ui_transfers(int full);

static void on_irq(const struct device *dev, struct gpio_callback *cb, uint32_t pins)
{
	atomic_set(&edge, k_cycle_get_32());
	atomic_inc(&stats.irq);
	k_sem_give(&interrupt);
}
static struct gpio_callback callback;

/* Mode zero, MSB first. Reuse the board's GPIO setup, FPGA CS high.
 * No controller programming or device firmware writes. */
static void read_spi(uint8_t *data, size_t count)
{
	k_mutex_lock(&ferrari_gpio5_bus, K_FOREVER);
	uint32_t low = (sys_read32(spi) | BIT(13)) & ~(BIT(10) | BIT(11));
	sys_write32(low, spi);
	gpio_pin_set_raw(touch, CS_N, 0);
	for (size_t i = 0; i < count; i++) {
		uint8_t b = 0;
		for (int j = 0; j < 8; j++) {
			sys_write32(low | BIT(10), spi);
			b = (b << 1) | ((sys_read32(spi + 8) >> 12) & 1);
			sys_write32(low, spi);
			(void)sys_read32(spi + 8);
		}
		data[i] = b;
	}
	gpio_pin_set_raw(touch, CS_N, 1);
	k_mutex_unlock(&ferrari_gpio5_bus);
	k_busy_wait(21);
}

#include "touch_controls.inc"
static atomic_t parked, sleeping, naps, folio_ready, nap_reason;
int sync_sleeping(void) { return atomic_get(&sleeping); }
int ferrari_folio(void)
{
	if (!atomic_get(&folio_ready)) return -1;
	int raw = gpio_pin_get_raw(nfc, 1);
	return raw < 0 ? -1 : !raw;
}
int ferrari_stopped(void) {return atomic_get(&stopping);}
int ferrari_park(int reason)
{
	if (reason) {
		atomic_set(&nap_reason, reason);
		atomic_inc(&naps);
	}
	atomic_set(&sleeping, reason != 0);
	k_sem_give(&interrupt);
	for (int i=0; i<100 && !atomic_get(&stopping); ++i) {
		if (atomic_get(&parked)==(reason!=0)) break;
		k_msleep(5);
	}
	k_msgq_purge(&reports);
	return atomic_get(&stopping) ? -1 : 0;
}
static int read_pen(void)
{
	if (!device_is_ready(touch) || !device_is_ready(power) ||
	    gpio_pin_configure(touch, CS_N, GPIO_OUTPUT_HIGH) ||
	    gpio_pin_configure(touch, INT_N, GPIO_INPUT) ||
	    gpio_pin_configure(touch, RESET_N, GPIO_OUTPUT_LOW) ||
	    gpio_pin_configure(power, TOUCH_EN, GPIO_OUTPUT_HIGH)) {
		return -ENODEV;
	}
	k_msleep(2);
	gpio_pin_set_raw(touch, RESET_N, 1);
	k_msleep(20);
	int64_t until = k_uptime_get() + 100;
	while (gpio_pin_get_raw(touch, INT_N) != 0) {
		if (k_uptime_get() >= until) {
			return -ETIMEDOUT;
		}
		k_usleep(500);
	}
	uint8_t hello[4];
	read_spi(hello, 4);
	uint32_t id = sys_get_be32(hello);
	atomic_set(&stats.hello, id);
	if (id != 0x55555555) {
		return -EPROTO;
	}
	gpio_init_callback(&callback, on_irq, BIT(INT_N));
	if (gpio_add_callback(touch, &callback)) {
		return -EIO;
	}
	int rc = gpio_pin_interrupt_configure(touch, INT_N, GPIO_INT_EDGE_FALLING);
	atomic_set(&stats.reader_rc, rc);
	uint32_t seq = 0, touch_seq = 0;
	while (!atomic_get(&stopping) && !atomic_get(&sleeping)) {
		if (gpio_pin_get_raw(touch, INT_N) != 0) {
			k_sem_take(&interrupt, K_MSEC(rc ? 1 : 8));
		}
		/* Falling edges wake immediately. A bounded drain also handles
		 * packets arriving while INT is already low and missed edges. */
		for (int n = 0;
		     n < 8 && !atomic_get(&stopping) && gpio_pin_get_raw(touch, INT_N) == 0; n++) {
			uint32_t tick = atomic_set(&edge, 0);
			if (!tick) {
				atomic_inc(&stats.polls);
			}
			struct report r = {.cycles = tick ? tick : k_cycle_get_32()};
			read_spi(r.data, sizeof(r.data));
			atomic_inc(&stats.packets);
			if (r.data[0] == 7 || r.data[0] == 0x62) {
				if (r.data[0] == 0x62) {
					atomic_inc(&touch_packets);
				}
				r.seq = r.data[0] == 7 ? ++seq : ++touch_seq;
				if (k_msgq_put(&reports, &r, K_NO_WAIT)) {
					atomic_inc(&stats.lost);
				}
				k_sem_give(&wake);
			}
			if (n == 7 || r.data[0] == 0xff) {
				k_usleep(250);
				break;
			}
		}
	}
	gpio_pin_interrupt_configure(touch, INT_N, GPIO_INT_DISABLE);
	gpio_remove_callback(touch, &callback);
	return rc;
}

static void reader(void *a, void *b, void *c)
{
	for (;;) {
		k_sem_take(&elan_start, K_FOREVER);
		if (!spi) {
			spi = ferrari_map_device(GPIO5_BASE, 4096);
		}
		atomic_set(&parked, 0);
		atomic_set(&stats.reader_rc, read_pen());
		if (device_is_ready(touch) && device_is_ready(power)) {
			gpio_pin_set_raw(touch, RESET_N, 0);
			gpio_pin_set_raw(power, TOUCH_EN, 0);
		}
		if (atomic_get(&sleeping) && !atomic_get(&stopping)) {
			atomic_set(&parked, 1);
			while (atomic_get(&sleeping) && !atomic_get(&stopping))
				k_sem_take(&interrupt, K_MSEC(500));
			atomic_set(&edge, 0);
			if (!atomic_get(&stopping)) {
				k_sem_give(&elan_start);
				continue;
			}
		}
		k_sem_give(&done);
	}
}

static void publish(int value)
{
	if (atomic_set(&level, value) != value) {
		if (value >= 0) {
			atomic_set(&stats.last_level, value);
		}
		k_sem_give(&wake);
	}
}

static int nfc_io(uint8_t *data, size_t len, bool read)
{
	k_mutex_lock(&ferrari_gpio5_bus, K_FOREVER);
	gpio_pin_set_raw(nfc, SELECT_NFC, 1);
	k_busy_wait(3);
	int rc = read ? i2c_read(i2c, data, len, ADDR) : i2c_write(i2c, data, len, ADDR);
	gpio_pin_set_raw(nfc, SELECT_NFC, 0);
	k_mutex_unlock(&ferrari_gpio5_bus);
	return rc;
}

static int dock_write(uint8_t *msg, unsigned int len)
{
	if (atomic_get(&stopping) || gpio_pin_get_raw(nfc, HALL_N) != 0) {
		return -ECANCELED;
	}
	atomic_set(&stats.addr_only, len == 0);
	int rc = nfc_io(msg, len, false);
	if (rc == -EIO && !len) {
		atomic_inc(&stats.addr_nacks);
	}
	return rc;
}

static void wake_delay(void)
{
	/* Vendor ctn730_i2c_send() allows 10.5–11.5 ms to wake up. */
	k_msleep(11);
}

static void act(struct dock *d, enum action cmd)
{
	if (cmd == NONE) {
		return;
	}
	if (cmd != OFF) {
		atomic_set(&stats.nfc_step, 2 + cmd);
		int rc = dock_send(cmd, dock_write, wake_delay);
		if (!rc) {
			return;
		}
		atomic_set(&stats.nfc_error, rc);
		dock_fault(d);
	}
	gpio_pin_set_raw(nfc, NFC_EN, 0);
}

/* CTN730 signals a new message with a rising edge. Latch it even
 * during power-up, before the worker gets its first timeslice. */
static struct gpio_callback nfc_event;

static void nfc_irq(const struct device *dev, struct gpio_callback *cb, uint32_t pins)
{
	atomic_inc(&stats.nfc_edges);
	k_sem_give(&nfc_wake);
}

static int dock_read(uint8_t *data, unsigned int len, bool header)
{
	if (atomic_get(&stopping) || gpio_pin_get_raw(nfc, HALL_N) != 0) {
		return -ECANCELED;
	}
	atomic_set(&stats.addr_only, 0);
	atomic_set(&stats.nfc_step, header ? 1 : 2);
	int rc = nfc_io(data, len, true);
	if (rc == -EIO) {
		atomic_inc(header ? &stats.header_nacks : &stats.body_nacks);
	}
	return rc;
}

static void docked(void)
{
	int64_t powered = k_uptime_get();
	struct dock d = dock_init(powered);
	atomic_set(&stats.addr_only, 0);
	atomic_set(&stats.nfc_step, 0);
	atomic_set(&stats.nfc_error, 0);
	atomic_set(&stats.device_event, -1);
	k_sem_reset(&nfc_wake);
	publish(UNKNOWN_CHARGE);
	atomic_set(&stats.idle_pin, gpio_pin_get_raw(nfc, NFC_IRQ));
	int enable_rc = gpio_pin_set_raw(nfc, NFC_EN, 1);
	k_usleep(750);
	atomic_set(&stats.power_pin, gpio_pin_get_raw(nfc, NFC_EN));
	atomic_set(&stats.active_pin, gpio_pin_get_raw(nfc, NFC_IRQ));
	if (enable_rc) {
		atomic_set(&stats.nfc_error, enable_rc);
		act(&d, dock_fault(&d));
	}
	while (!atomic_get(&stopping) && gpio_pin_get_raw(nfc, HALL_N) == 0) {
		uint8_t h[2], p[255];
		bool signaled = k_sem_take(&nfc_wake, K_MSEC(10)) == 0;
		if (atomic_get(&stopping) || gpio_pin_get_raw(nfc, HALL_N) != 0) {
			break;
		}
		if (d.phase != FAULT && (signaled || gpio_pin_get_raw(nfc, NFC_IRQ) == 1)) {
			int rc = dock_receive(&d, h, p, dock_read, wake_delay);
			if (rc == -ECANCELED) {
				break;
			}
			if (rc && rc != -ENODATA) {
				atomic_set(&stats.nfc_error, rc);
				act(&d, dock_fault(&d));
			} else if (!rc) {
				if (d.phase == BOOT) {
					atomic_set(&stats.handshake_ms, k_uptime_get() - powered);
				}
				atomic_inc(&stats.messages);
				atomic_set(&stats.last_id, h[0]);
				if (h[0] == 0x92 && h[1]) {
					atomic_set(&stats.device_event, p[0]);
				} else if (h[0] == 0x4c) {
					atomic_inc(&stats.replies);
				} else if (h[0] == 0x95) {
					atomic_inc(&stats.info);
				}
				act(&d, dock_message(&d, k_uptime_get(), h[0], p, h[1]));
			}
		}
		enum dock_phase phase = d.phase;
		enum action timer = dock_timer(&d, k_uptime_get());
		if (timer == OFF) {
			atomic_set(&stats.nfc_step, 10 + phase);
			atomic_set(&stats.nfc_error, -ETIMEDOUT);
		}
		act(&d, timer);
		if (timer == QUERY && d.phase != FAULT) {
			atomic_inc(&stats.queries);
		}
		atomic_set(&stats.nfc_state, d.phase);
		if (gpio_pin_get_raw(nfc, HALL_N) == 0) {
			publish(d.level);
		}
	}
	gpio_pin_set_raw(nfc, NFC_EN, 0);
	publish(DETACHED);
}

static void dock_worker(void *a, void *b, void *c)
{
	for (;;) {
		k_sem_take(&nfc_start, K_FOREVER);
		if (!device_is_ready(nfc) || !device_is_ready(i2c) ||
		    gpio_pin_configure(nfc, HALL_N, GPIO_INPUT) ||
		    gpio_pin_configure(nfc, NFC_IRQ, GPIO_INPUT) ||
		    gpio_pin_configure(nfc, SELECT_NFC, GPIO_OUTPUT_LOW) ||
		    gpio_pin_configure(nfc, NFC_EN, GPIO_OUTPUT_LOW)) {
			atomic_set(&stats.nfc_state, -ENODEV);
		} else {
			gpio_init_callback(&hall_change, hall_irq, BIT(HALL_N));
			int hall_rc = gpio_add_callback(nfc, &hall_change);
			if (!hall_rc) {
				if (gpio_pin_interrupt_configure(nfc, HALL_N, GPIO_INT_EDGE_BOTH)) {
					atomic_set(&stats.hall_changes, -1);
				}
			} else {
				atomic_set(&stats.hall_changes, -1);
			}
			gpio_init_callback(&nfc_event, nfc_irq, BIT(NFC_IRQ));
			int added = gpio_add_callback(nfc, &nfc_event);
			int rc = added ? added
				       : gpio_pin_interrupt_configure(nfc, NFC_IRQ,
								      GPIO_INT_EDGE_RISING);
			atomic_set(&stats.nfc_irq_rc, rc);
			while (!atomic_get(&stopping)) {
				k_msleep(25);
				if (!atomic_get(&stopping) && gpio_pin_get_raw(nfc, HALL_N) == 0) {
					k_msleep(10);
					if (!atomic_get(&stopping) &&
					    gpio_pin_get_raw(nfc, HALL_N) == 0) {
						atomic_inc(&stats.docked);
						docked();
					}
				}
			}
			if (!hall_rc) {
				gpio_pin_interrupt_configure(nfc, HALL_N, GPIO_INT_DISABLE);
				gpio_remove_callback(nfc, &hall_change);
			}
			if (!added) {
				gpio_pin_interrupt_configure(nfc, NFC_IRQ, GPIO_INT_DISABLE);
				gpio_remove_callback(nfc, &nfc_event);
			}
		}
		k_sem_give(&done);
	}
}

void ferrari_pen_ready(uint32_t steps)
{
#ifdef FERRARI_READER
	atomic_set(&folio_ready, device_is_ready(nfc) && !gpio_pin_configure(nfc, 1, GPIO_INPUT));
#endif
	atomic_set(&stats.pen_steps, steps);
	k_sem_give(&elan_start);
	k_sem_give(&nfc_start);
	atomic_set(&ready, 1);
}

void ferrari_page_ready(void)
{
	k_sem_give(&wake);
}
void ferrari_pen_wait(int32_t timeout_ms)
{
	/* A blank scan may repeat while hovering. It is not a late ink frame. */
	consecutive = false;
	steady = 0;
	/* A binary semaphore may coalesce multiple packets. Never park
	 * while a backlog remains after the bounded 32-report drain. */
	if (!k_msgq_num_used_get(&reports) && !atomic_get(&stopping)) {
		k_sem_take(&wake, timeout_ms < 0 ? K_FOREVER : K_MSEC(timeout_ms));
	}
}

void ferrari_pen_dsi_status(int stable, int lanes)
{
	if (!stable) {
		atomic_inc(&stats.pll_timeout);
	}
	if (!lanes) {
		atomic_inc(&stats.lane_timeout);
	}
}

void ferrari_pen_started(int hover, uint32_t elapsed_ms)
{
	atomic_inc(hover ? &stats.hover : &stats.cold);
	atomic_set(&stats.setup_ms, elapsed_ms);
	consecutive = false;
	steady = 0;
}

/* A scan takes ~11.77 ms. After four consecutive frames with at least
 * ~1.4 ms to spare, sample closer to the flip. Back off immediately on
 * low margin, missed flip or backlog. Never delay a cold start. */
void ferrari_pen_collect(uint32_t pixels)
{
	if (consecutive && pixels <= 16384 && !atomic_get(&stopping) &&
	    k_msgq_num_used_get(&reports) < 8) {
		uint32_t elapsed = k_cyc_to_us_floor32(k_cycle_get_32() - flip);
		uint32_t target = steady == 4 ? (pixels <= 8192 ? 9500 : 8500) : 5500;
		if (elapsed < target) {
			k_usleep(target - elapsed);
			atomic_inc(&stats.batched);
			if (target > 5500) {
				atomic_inc(&stats.close_frames);
			}
		}
	} else {
		steady = 0;
	}
}

int ferrari_pen_poll(struct report *r)
{
	if (atomic_get(&stopping)) {
		return -1;
	}
	return k_msgq_get(&reports, r, K_NO_WAIT) == 0;
}

#ifdef FERRARI_DIAG
struct tap {
	uint32_t n, start, duration, low, high, last, second, weak;
	int span;
};
static struct tap taps[24], raw;
static int xmin, xmax, ymin, ymax;

void ferrari_pen_taps(const struct shell *sh)
{
	unsigned int count = atomic_get(&stats.raw_lifts);
	for (unsigned int i = 0; i < MIN(count, ARRAY_SIZE(taps)); i++) {
		const struct tap *t = &taps[i];
		shell_print(sh, "%u n=%u ms=%u span=%d tx1=%u..%u end=%u/%u weak=%u", i + 1, t->n,
			    t->duration, t->span, t->low, t->high, t->last, t->second, t->weak);
		if (i % 5 == 4) {
			k_msleep(20);
		}
	}
}
#endif

void ferrari_pen_signal(uint32_t flags, uint32_t tx1, uint32_t tx2, int x, int y, uint32_t at,
			uint32_t early, uint32_t rejected)
{
#ifdef FERRARI_DIAG
	atomic_set(&stats.early_lifts, early);
	atomic_set(&stats.rejected, rejected);
	if ((flags & 27) != 3) {
		if (raw.n) {
			unsigned int i = atomic_get(&stats.raw_lifts);
			if (i < ARRAY_SIZE(taps)) {
				taps[i] = raw;
			}
			atomic_inc(&stats.raw_lifts);
			raw.n = 0;
		}
		return;
	}
	if (!raw.n) {
		raw = (struct tap){.start = at, .low = tx1};
		xmin = xmax = x;
		ymin = ymax = y;
	}
	raw.n++;
	raw.duration = k_cyc_to_ms_floor32(at - raw.start);
	raw.low = MIN(raw.low, tx1);
	raw.high = MAX(raw.high, tx1);
	raw.last = tx1;
	raw.second = tx2;
	raw.weak += tx1 < 70;
	xmin = MIN(xmin, x);
	xmax = MAX(xmax, x);
	ymin = MIN(ymin, y);
	ymax = MAX(ymax, y);
	raw.span = MAX(xmax - xmin, ymax - ymin);
#endif
}

static atomic_t used_tools;
void ferrari_pen_tool(uint32_t tool)
{
	if (tool < 9) {
		atomic_or(&used_tools, 1u << tool);
	}
}

void ferrari_pen_held(uint32_t events, uint32_t age, uint32_t pressure)
{
	atomic_set(&stats.limited, events);
	atomic_set(&stats.held_ms, age);
	atomic_set(&stats.held_force, pressure);
}

int ferrari_pen_charge(void)
{
	return atomic_get(&level);
}

/* Only retain aggregate pressure statistics, never a trace of a page.
 * The longest completed tip stroke is independent of eraser pressure. */
static void measure_force(int contact, uint32_t pressure, uint32_t cycles, int x, int y, int erase)
{
	if (contact <= 0 || erase) {
		if (!contact && stroke.n >= 20) {
			atomic_inc(stroke.changes ? &stats.moving : &stats.flat);
			if (stroke.n > atomic_get(&stats.longest)) {
				atomic_set(&stats.low, stroke.low);
				atomic_set(&stats.high, stroke.high);
				atomic_set(&stats.changes, stroke.changes);
				atomic_set(&stats.tail_us,
					   k_cyc_to_us_floor32(stroke.last - stroke.at));
				atomic_set(&stats.tail_px, stroke.distance);
				atomic_set(&stats.longest, stroke.n);
			}
		}
		stroke.n = 0;
		return;
	}
	if (!stroke.n) {
		stroke.low = stroke.high = pressure;
		stroke.changes = 0;
	}
	if (!stroke.n || pressure != last_pressure) {
		stroke.changes += stroke.n != 0;
		stroke.low = MIN(stroke.low, pressure);
		stroke.high = MAX(stroke.high, pressure);
		stroke.at = cycles;
		stroke.x = x;
		stroke.y = y;
	}
	int dx = x - stroke.x, dy = y - stroke.y;
	stroke.distance = MAX(dx < 0 ? -dx : dx, dy < 0 ? -dy : dy);
	stroke.last = cycles;
	stroke.n++;
}

void ferrari_pen_received(int contact, uint32_t pressure, uint32_t cycles, int x, int y, int erase)
{
	measure_force(contact, pressure, cycles, x, y, erase);
	if (!contact && in_contact) {
		atomic_inc(&stats.lifts);
		atomic_set(&stats.final_pressure, last_pressure);
		atomic_set(&stats.prior_pressure, before_last);
	}
	if (contact <= 0) {
		in_contact = false;
	}
	if (contact < 0) {
		atomic_inc(&stats.bad);
		return;
	}
	atomic_inc(&stats.samples);
	if (contact) {
		before_last = in_contact ? last_pressure : 0;
		last_pressure = pressure;
		atomic_inc(&stats.contacts);
		if (!in_contact && contact == 2) {
			new_stroke = true;
		}
		in_contact = true;
		if (pressure > atomic_get(&stats.pressure)) {
			atomic_set(&stats.pressure, pressure);
		}
		if (contact == 2) {
			if (!timing) {
				first = cycles;
			}
			latest = cycles;
			timing = true;
		}
	}
}

int ferrari_pen_submit(const uint32_t *frame, uint32_t overflow)
{
	atomic_set(&stats.overflow, overflow);
	uint32_t prepared = k_cycle_get_32();
	if (ferrari_pen_pan(frame)) {
		return -1;
	}
	uint32_t now = k_cycle_get_32();
	if (consecutive) {
		uint32_t interval = k_cyc_to_us_floor32(now - flip);
		if (interval > 17660) {
			atomic_inc(&stats.late);
		}
		if (interval < 11000 || interval > 12500 ||
		    k_cyc_to_us_floor32(prepared - flip) > 10300) {
			steady = 0;
		} else if (steady < 4) {
			steady++;
		}
	}
	flip = now;
	consecutive = true;
	atomic_inc(&stats.frames);
	if (timing) {
		uint32_t us = k_cyc_to_us_floor32(now - first);
		uint32_t fresh = k_cyc_to_us_floor32(now - latest);
		atomic_set(&stats.fresh_us, fresh);
		if (fresh < 8000) {
			atomic_inc(&stats.fresh_lt8);
		}
		if (fresh < 12000) {
			atomic_inc(&stats.fresh_lt12);
		}
		if (new_stroke) {
			atomic_inc(&stats.starts);
			atomic_set(&stats.first_us, us);
			new_stroke = false;
		}
		atomic_set(&stats.last_us, us);
		if (us > atomic_get(&stats.max_us)) {
			atomic_set(&stats.max_us, us);
		}
		atomic_inc(&stats.timed);
		if (us < 16000) {
			atomic_inc(&stats.under16);
		}
		if (us < 32000) {
			atomic_inc(&stats.under32);
		}
		timing = false;
	}
	return 0;
}

static void writer(void *a, void *b, void *c)
{
	for (;;) {
		k_sem_take(&start, K_FOREVER);
		atomic_set(&stats.rc, rust_pen_run());
		atomic_set(&stopping, 1);
		if (atomic_get(&ready)) {
			k_sem_give(&interrupt);
			k_sem_take(&done, K_FOREVER);
			k_sem_take(&done, K_FOREVER);
		}
		atomic_set(&ready, 0);
		ferrari_display_give();
		atomic_set(&running, 0);
	}
}

K_THREAD_DEFINE(pen_spi, 4096, reader, NULL, NULL, NULL, 0, 0, 0);
K_THREAD_DEFINE(pen_nfc, 4096, dock_worker, NULL, NULL, NULL, 1, 0, 0);
K_THREAD_DEFINE(pen_ink, 32768, writer, NULL, NULL, NULL, 2, 0, 0);

bool ferrari_pen_active(void)
{
	return atomic_get(&ready) != 0;
}

int ferrari_pen_boot(void)
{
#if defined(FERRARI_DIAG) && !defined(FERRARI_RADIO)
	return 0;
#else
	return 1;
#endif
}

int ferrari_pen_start(void)
{
	if (ferrari_display_take()) {
		return -EBUSY;
	}
	if (!atomic_cas(&running, 0, 1)) {
		ferrari_display_give();
		return -EBUSY;
	}
	memset(&stats, 0, sizeof(stats));
#ifdef FERRARI_DIAG
	raw.n = 0;
#endif
	stroke.n = 0;
	atomic_set(&stats.last_level, -1);
	atomic_set(&stats.reader_rc, -EAGAIN);
	atomic_set(&stopping, 0);
	atomic_set(&edge, 0);
	atomic_set(&level, DETACHED);
	timing = in_contact = new_stroke = consecutive = false;
	k_msgq_purge(&reports);
	k_sem_reset(&interrupt);
	k_sem_reset(&wake);
	k_sem_give(&start);
	return 0;
}

void ferrari_pen_stop(void)
{
	atomic_set(&stopping, 1);
	k_sem_give(&wake);
	k_sem_give(&interrupt);
}

#ifdef FERRARI_DIAG
void ferrari_pen_status(const struct shell *sh)
{
#define S(field) ((int)atomic_get(&stats.field))
	shell_print(sh, "pen sleep=%d parked=%d count=%d reason=%d lid=%d uptime=%u",
	(int)atomic_get(&sleeping), (int)atomic_get(&parked), (int)atomic_get(&naps),
	(int)atomic_get(&nap_reason), ferrari_folio(), k_uptime_get_32()/1000);
	shell_print(sh,
		    "pen running=%d ready=%d rc=%d hello=%08x reader=%d irq=%d polls=%d packets=%d",
		    (int)atomic_get(&running), (int)atomic_get(&ready), S(rc), S(hello),
		    S(reader_rc), S(irq), S(polls), S(packets));
	shell_print(sh,
		    "touch packets=%d opens=%d light=%d rotation=%d flight=%d sensor=%d rc=%d "
		    "reads=%d xyz=%d,%d,%d",
		    (int)atomic_get(&touch_packets), (int)atomic_get(&quick_count),
		    (int)atomic_get(&light_level), (int)atomic_get(&rotation_state), radio_flight(),
		    (int)atomic_get(&angle_on), (int)atomic_get(&angle_rc),
		    (int)atomic_get(&angle_samples), (int)atomic_get(&angle_x),
		    (int)atomic_get(&angle_y), (int)atomic_get(&angle_z));
	shell_print(sh, "samples=%d contacts=%d pressure_max=%d bad=%d lost=%d overflow=%d",
		    S(samples), S(contacts), S(pressure), S(bad), S(lost), S(overflow));
	shell_print(sh, "ctn phase=%d docks=%d messages=%d id=%02x level=%d last=%d", S(nfc_state),
		    S(docked), S(messages), S(last_id), ferrari_pen_charge(), S(last_level));
	shell_print(sh, "ctn irq_rc=%d edges=%d step=%d err=%d boot_ms=%d", S(nfc_irq_rc),
		    S(nfc_edges), S(nfc_step), S(nfc_error), S(handshake_ms));
	/* Pace the diagnostic reply on CDC. Long counters used to
	 * truncate the shell prompt after a full writing session. */
	k_msleep(20);
	shell_print(sh, "ctn addr_only=%d addr_nacks=%d", S(addr_only), S(addr_nacks));
	shell_print(sh, "ctn rx_nacks=%d/%d event=%d queries=%d replies=%d info=%d",
		    S(header_nacks), S(body_nacks), S(device_event), S(queries), S(replies),
		    S(info));
	shell_print(sh, "ctn hall_edges=%d power=%d irq_before=%d irq_on=%d", S(hall_changes),
		    S(power_pin), S(idle_pin), S(active_pin));
	shell_print(sh, "pen cold=%d hover=%d setup_ms=%d pll_to=%d lane_to=%d", S(cold), S(hover),
		    S(setup_ms), S(pll_timeout), S(lane_timeout));
	shell_print(sh, "ink starts=%d last_down_us=%d batched=%d long_frames=%d washes=%u deltas=%u note_clears=%u stipple=%u", S(starts),
		    S(first_us), S(batched), S(late), rust_ui_transfers(1), rust_ui_transfers(0), rust_ui_transfers(2), rust_ui_transfers(3));
	k_msleep(20);
	shell_print(sh, "ink lifts=%d pressure=%d/%d flat=%d varying=%d", S(lifts),
		    S(prior_pressure), S(final_pressure), S(flat), S(moving));
	shell_print(sh, "force n=%d range=%d..%d changes=%d tail_us=%d tail_px=%d", S(longest),
		    S(low), S(high), S(changes), S(tail_us), S(tail_px));
	shell_print(sh, "tip raw_lifts=%d early=%d rejected=%d", S(raw_lifts), S(early_lifts),
		    S(rejected));
	shell_print(sh, "brush tools=%03x", (unsigned)atomic_get(&used_tools));
	shell_print(sh, "brush limited=%d held_ms=%d held_force=%d", S(limited), S(held_ms),
		    S(held_force));
	k_msleep(20);
	shell_print(sh, "ink steps=%d close=%d fresh_us=%d fresh_lt8=%d fresh_lt12=%d",
		    S(pen_steps), S(close_frames), S(fresh_us), S(fresh_lt8), S(fresh_lt12));
	shell_print(sh, "frames=%d timed=%d last_us=%d max_us=%d lt16=%d lt32=%d", S(frames),
		    S(timed), S(last_us), S(max_us), S(under16), S(under32));
#undef S
}
#endif

#include "radio.h"
#ifndef FERRARI_RADIO
int radio_flight(void)
{
	return 0;
}
void radio_snapshot(struct radio_state *s)
{
	*s = (struct radio_state){0};
}
int radio_request(int cmd)
{
	return -ENOTSUP;
}
void radio_touch(void)
{
}
int radio_row_at(int kind, int i, struct radio_row *row)
{
	return -ENOTSUP;
}
int radio_join(int i, const uint8_t *password, int len)
{
	return -ENOTSUP;
}
#endif

#if !defined(FERRARI_RADIO) || defined(FERRARI_SCAN_ONLY) || defined(FERRARI_WIFI_ONCE)
void draft_forget(void) {}
void draft_copy(uint8_t *pixels, size_t len, bool save)
{
}
#endif
#ifndef FERRARI_RADIO
void prefs_save(const uint8_t *p, size_t n)
{
}
int network_info(void *out)
{
	return -ENOTSUP;
}
#endif
