#pragma once
#include <stdint.h>
struct radio_state {
	int32_t wifi, bt;
	uint32_t found_wifi, found_bt, key, bytes;
	int32_t saving, rail;
	uint32_t code;
	int32_t idle_seconds, scan_only, ssh;
	uint32_t revision;
	int32_t storage;
};
void radio_snapshot(struct radio_state *out);
int radio_request(int cmd);
struct radio_row {
	uint8_t label[32];
	int8_t rssi;
	uint8_t length, auth, channel;
};
int radio_row_at(int kind, int index, struct radio_row *row);
int radio_join(int index, const uint8_t *password, int len);

void radio_touch(void);

int radio_flight(void);
