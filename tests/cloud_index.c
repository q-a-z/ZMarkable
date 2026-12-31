#include <assert.h>
#include "../app/src/cloud_index.h"
int main(void)
{
	char b[512];
	struct entry e[2] = {{.name = "a", .count = 2, .size = 50},
			     {.name = "b", .count = 1, .size = 2}},
		     out[2] = {0};
	memset(e[0].hash, 'a', 64);
	memset(e[1].hash, 'b', 64);
	for (int v = 3; v <= 4; v++) {
		for (int root = 0; root <= 1; root++) {
			int schema = 0, n = encode_index(b, sizeof(b), root, e, 2, v);
			assert(n > 0 && parse_index(b, n, root, out, 2, &schema) == 2 &&
			       v == schema);
			assert(!memcmp(e, out, sizeof(e)));
			n = encode_index(b, sizeof(b), root, e, 2, v);
			assert(parse_index(b, n - 1, root, out, 2, &schema) < 0);
			n = encode_index(b, sizeof(b), root, e, 2, v);
			assert(parse_index(b, n, root, out, 1, &schema) == -E2BIG);
		}
	}
	uint8_t bytes[32];
	assert(!unhex(e[0].hash, bytes) && bytes[0] == 170);
	assert(unhex("bogus", bytes) < 0);
	uint32_t x;
	assert(number("4294967296", &x) < 0);
	assert(decide("a", "b", "a") == KEEP_LOCAL);
	assert(decide("a", "b", "c") == CONFLICT);
	assert(decide("a", "a", "b") == TAKE_REMOTE);
	assert(decide("a", "b", "b") == TAKE_REMOTE);
	assert(decide("a", "a", "") == CONFLICT);
}
