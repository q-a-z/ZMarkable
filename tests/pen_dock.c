/* Host tests for the CTN730 state machine compiled into pen.c. */
#include "../app/src/pen_dock.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>
#define EVENT(now, id, ...) dock_message(&d, now, id, (uint8_t[]){__VA_ARGS__}, \
					sizeof((uint8_t[]){__VA_ARGS__}))

static struct dock boot(void)
{
	struct dock d = dock_init(0);
	assert(EVENT(1, 0x80, 1, 0) == RESET_NORMAL);
	assert(EVENT(3, 0x40, 0) == NONE);
	assert(EVENT(5, 0x80, 0, 3, 1) == NOTIFY);
	assert(EVENT(6, 0x47, 0) == DETECTION);
	assert(EVENT(7, 0x50, 0) == NONE && d.phase == DETECT);
	assert(EVENT(8, 0x92, 0) == NONE && d.present);
	assert(dock_timer(&d, 157) == NONE);
	assert(dock_timer(&d, 158) == QUERY);
	return d;
}

static unsigned probes, waits, sent, busy;
static int data_error, probe_error;
static uint8_t bytes[4];

static void delay(void)
{
	waits++;
}

static int tx(uint8_t *data, unsigned len)
{
	if (!len) {
		probes++;
		return probes <= busy ? -EIO : probe_error;
	}
	assert(len <= sizeof(bytes));
	memcpy(bytes, data, len);
	sent++;
	return data_error;
}

static void test_wake(void)
{
	busy = 1;
	assert(dock_send(DETECTION, tx, delay) == 0);
	assert(probes == 2 && waits == 1 && sent == 1);
	assert(!memcmp(bytes, (uint8_t[]){0x10,2,128,0},4));
	busy = 0;
	data_error = -EIO;
	assert(dock_send(QUERY, tx, delay) == -EIO);
	assert(probes == 3 && waits == 1 && sent == 2);
	assert(!memcmp(bytes, (uint8_t[]){12,1,4},3));
	probes = waits = sent = 0;
	busy = 8;
	assert(dock_send(DETECTION, tx, delay) == -EIO);
	assert(probes == 4 && waits == 3 && sent == 0);
	probe_error = -ECANCELED;
	busy = 0;
	assert(dock_send(QUERY, tx, delay) == -ECANCELED);
	assert(probes == 5 && waits == 3 && sent == 0);
	data_error = 0;
	assert(dock_send(NOTIFY, tx, delay) == 0);
	assert(probes == 5 && sent == 1 && bytes[0] == 7);
	assert(dock_send(RESET_NORMAL, tx, delay) == 0);
	assert(probes == 5 && sent == 2 && bytes[0] == 0);
	assert(dock_send(OFF, tx, delay) == -EINVAL);
}

static int head_rc, body_rc;
static unsigned headers, bodies;

static int rx(uint8_t *data, unsigned len, bool header)
{
	if (header) {
		assert(len == 2);
		headers++;
		if (!head_rc) {
			data[0] = 0x4c;
			data[1] = 4;
		}
		return head_rc;
	}
	assert(len == 4);
	bodies++;
	if (bodies == 1) {
		return -EIO;
	}
	memcpy(data, (uint8_t[]){0, 4, 1, 76}, 4);
	return body_rc;
}

static void test_receive(void)
{
	struct dock d = boot();
	uint8_t h[2] = {0}, p[255];
	waits = 0;
	head_rc = -EIO;
	assert(dock_receive(&d, h, p, rx, delay) == -ENODATA);
	assert(headers == 1 && !bodies && !waits && d.pending);
	head_rc = 0;
	assert(!dock_receive(&d, h, p, rx, delay));
	assert(headers == 2 && bodies == 2 && waits == 1 && !d.missed_headers);
	assert(dock_message(&d, 170, h[0], p, h[1]) == NONE && d.level == 76);
	body_rc = -ECANCELED;
	assert(dock_receive(&d, h, p, rx, delay) == -ECANCELED);
	assert(headers == 3 && bodies == 3 && waits == 1);
	body_rc = -EIO;
	assert(dock_receive(&d, h, p, rx, delay) == -EIO);
	assert(headers == 4 && bodies == 7 && waits == 4);
	head_rc = -ECANCELED;
	assert(dock_receive(&d, h, p, rx, delay) == -ECANCELED);
	head_rc = -EIO;
	for (int n = 0; n < 3; n++) {
		assert(dock_receive(&d, h, p, rx, delay) == -ENODATA);
	}
	assert(dock_receive(&d, h, p, rx, delay) == -EIO);
	assert(headers == 9 && bodies == 7 && waits == 4);
}

int main(void)
{
	test_wake();
	test_receive();
	struct dock d = boot();
	assert(EVENT(160, 0x4c, 0, 4, 1, 0xab) == NONE && d.level == -1);
	assert(dock_timer(&d, 258) == QUERY);
	assert(EVENT(260, 0x4c, 0, 4, 1, 64) == NONE && d.level == 64);
	assert(EVENT(270, 0x95, 65, 8) == NONE && d.level == 65);
	assert(EVENT(300, 0x92, 5) == NONE && d.level == -1 && !d.present);
	assert(EVENT(301, 0x95, 78) == NONE && d.level == -1);
	assert(EVENT(302, 0x4c, 0, 4, 1, 67) == NONE && d.level == -1);
	assert(EVENT(310, 0x92, 4) == NONE && d.present && d.level == -1);
	assert(EVENT(315, 0x92, 7) == NONE && d.level == 100);
	assert(EVENT(316, 0x91, 1) == OFF && d.phase == FAULT && d.level == -1);
	assert(EVENT(320, 0x95, 60) == NONE && d.level == -1);
	d = boot();
	assert(EVENT(159, 0x4c, 0, 4, 1) == NONE && d.level == -1);
	assert(EVENT(160, 0x95, 0) == NONE && d.level == 0);
	assert(EVENT(161, 0x92, 6) == OFF);
	d = boot();
	for (int i = 1; i < 11; i++) {
		assert(dock_timer(&d, i * 1000) == QUERY);
		assert(EVENT(1, 0x4c, 0, 4, 1, 101) == NONE && d.level == -1);
	}
	assert(dock_timer(&d, 20000) == NONE);
	d = dock_init(0);
	assert(dock_timer(&d, 500) == OFF);
	d = dock_init(0);
	assert(EVENT(1, 0x80, 1, 1) == OFF);
	puts("CTN730 dock state tests passed");
}
