#define PARCEL_LIMIT 1024
#include "../app/src/opp.h"
#include <assert.h>
int main(void)
{
	struct inbox b = {0};
	uint8_t data[1024], msg[OPP_MTU];
	for (int i = 0; i < 1024; i++) {
		data[i] = i;
	}
	assert(!begin_file(&b, "../danger", 0) && !begin_file(&b, "x", 1025));
	assert(begin_file(&b, "notes.rmdoc", 1024));
	assert(!append_file(&b, 5, data, 5));
	assert(append_file(&b, 0, data, 1024) && finish_file(&b));
	assert(begin_file(&b, "other", 2) && append_file(&b, 0, data, 1) && !finish_file(&b));
	assert(!strcmp(current(&b)->name, "notes.rmdoc"));
	struct opp a = {.connected = true}, r = a;
	while (!a.done) {
		unsigned n = opp_next(&a, current(&b), msg);
		for (unsigned k = 0; k < n; k++) {
			assert(!opp_put(&r, &b, msg, k));
		}
		assert(opp_put(&r, &b, msg, n));
	}
	assert(r.done && b.live == 0 && !memcmp(current(&b)->bytes, data, 1024));
	assert(!opp_put(&r, &b, msg, msg[2]));
	uint8_t bad[] = {0x82, 0, 6, 0x49, 0, 3};
	r = (struct opp){.connected = true};
	assert(!opp_put(&r, &b, bad, sizeof bad));
	assert(begin_file(&b, "empty", 0) && finish_file(&b));
	a = r = (struct opp){.connected = true};
	unsigned n = opp_next(&a, current(&b), msg);
	assert(opp_put(&r, &b, msg, n) && r.done);
}
