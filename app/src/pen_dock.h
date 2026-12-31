/* CTN730 normal operating commands only. No firmware or persistent writes. */
#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <errno.h>

enum { DETACHED = -2, UNKNOWN_CHARGE = -1 };
enum dock_phase { BOOT, NORMAL, EVENTS, ENABLE, DETECT, FAULT };
enum action { NONE, RESET_NORMAL, NOTIFY, DETECTION, QUERY, OFF };
/* A sleeping CTN730 may NACK its address. Zephyr i2c_bitbang
 * returns -EIO for either an address or a data NACK. Probe with no
 * payload before detection and status. Never replay a command after
 * an ambiguous data-phase error. The bus is free during the wait. */
typedef int (*dock_write_fn)(uint8_t *msg, unsigned int len);
typedef void (*dock_wait_fn)(void);

static inline int dock_send(enum action cmd, dock_write_fn send, dock_wait_fn wait)
{
	uint8_t commands[][4] = {
		[RESET_NORMAL] = {0, 1, 0},
		[NOTIFY] = {7, 2, 0, 1},
		[DETECTION] = {0x10, 2, 128, 0},
		[QUERY] = {0x0c, 1, 4},
	};
	if (cmd < RESET_NORMAL || cmd > QUERY) {
		return -EINVAL;
	}
	uint8_t *msg = commands[cmd];
	if (cmd == DETECTION || cmd == QUERY) {
		for (unsigned int attempt = 0; ; attempt++) {
			int rc = send(msg, 0);
			if (!rc) {
				break;
			}
			if (rc != -EIO || attempt == 3) {
				return rc;
			}
			wait();
		}
	}
	return send(msg, msg[1] + 2);
}

struct dock {
	enum dock_phase phase;
	bool present;
	int level;
	uint64_t deadline;
	unsigned int tries;
	bool pending;
	unsigned int missed_headers;
};

/* A latched edge can outlive the message. Like the stock threaded IRQ,
 * return to the event loop on a header NACK. The worker waits up to
 * 10 ms for a new edge, then checks the level. Bound persistent faults.
 * On this board i2c_bitbang READ returns -EIO only before the first byte.
 * Once the header is consumed, retry only the payload, never the header. */
typedef int (*dock_read_fn)(uint8_t *buf, unsigned int len, bool header);

static inline int dock_receive(struct dock *d, uint8_t *h, uint8_t *p,
			       dock_read_fn read_part, dock_wait_fn wait)
{
	int rc = read_part(h, 2, true);
	if (rc == -EIO && ++d->missed_headers <= 3) {
		return -ENODATA;
	}
	if (rc) {
		return rc;
	}
	d->missed_headers = 0;
	if (!h[1]) {
		return 0;
	}
	for (unsigned int attempt = 0; ; attempt++) {
		rc = read_part(p, h[1], false);
		if (rc != -EIO || attempt == 3) {
			return rc;
		}
		wait();
	}
}

static inline struct dock dock_init(uint64_t now)
{
	return (struct dock){.level = UNKNOWN_CHARGE, .deadline = now + 500};
}

static inline enum action dock_fault(struct dock *d)
{
	d->phase = FAULT;
	d->level = UNKNOWN_CHARGE;
	d->present = false;
	return OFF;
}

static inline enum action dock_message(struct dock *d, uint64_t now, uint8_t id,
				       const uint8_t *p, unsigned int len)
{
	if (!len || d->phase == FAULT) {
		return NONE;
	}
	if (id == 0x91) { /* disabled, including overtemperature */
		return dock_fault(d);
	}
	if (id == 0x80) {
		if (d->phase == BOOT && len >= 2 && p[0] == 1 && p[1] == 0) {
			d->phase = NORMAL;
			d->deadline = now + 500;
			return RESET_NORMAL;
		}
		if ((d->phase == NORMAL || d->phase == BOOT) && len >= 3 && p[0] == 0) {
			d->phase = EVENTS;
			d->deadline = now + 1000;
			return NOTIFY;
		}
		return dock_fault(d);
	}
	if (d->phase == EVENTS && id == 0x47) {
		if (p[0]) {
			return dock_fault(d);
		}
		d->phase = ENABLE;
		d->deadline = now + 1000;
		return DETECTION;
	}
	if (d->phase == ENABLE && id == 0x50) {
		if (p[0]) {
			return dock_fault(d);
		}
		d->phase = DETECT;
		return NONE;
	}
	if (d->phase != DETECT) {
		return NONE;
	}
	if (id == 0x92) {
		switch (p[0]) {
		case 0: /* detected */
		case 4: /* docked */
			if (!d->present) {
				d->present = true;
				d->deadline = now + 150;
				d->tries = 0;
			}
			break;
		case 7: /* full */
			d->present = true;
			d->level = 100;
			d->pending = false;
			break;
		case 1:
		case 2:
		case 5:
			d->present = false;
			d->level = UNKNOWN_CHARGE;
			d->pending = false;
			break;
		default:
			return dock_fault(d);
		}
	} else if (id == 0x95 && d->present) {
		d->level = p[0] <= 100 ? p[0] : UNKNOWN_CHARGE;
		d->pending = false;
	} else if (id == 0x4c && d->present && d->pending) {
		d->pending = false;
		/* Status, tag, length, percentage. 0xab means unavailable. */
		if (len == 4 && !p[0] && p[1] == 4 && p[2] == 1 && p[3] <= 100) {
			d->level = p[3];
		}
	}
	return NONE;
}

static inline enum action dock_timer(struct dock *d, uint64_t now)
{
	if (d->phase == FAULT || now < d->deadline) {
		return NONE;
	}
	if (d->phase != DETECT) {
		return dock_fault(d);
	}
	if (d->present && d->level < 0 && d->tries < 11) {
		d->pending = true;
		d->deadline = now + (d->tries < 4 ? (100U << d->tries) : 1000U);
		d->tries++;
		return QUERY;
	}
	return NONE;
}
