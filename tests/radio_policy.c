#include <assert.h>
#include "../app/src/wireless_policy.h"
int main(void)
{
	assert(valid_password(OWE, 0) && !valid_password(OWE, 1));
	assert(!valid_password(SAE, 7) && valid_password(SAE, 8) && valid_password(SAE, 63) &&
	       !valid_password(SAE, 64));
	assert(!valid_password(PSK, 7) && valid_password(PSK256, 8));
	assert(!valid_password(ENTERPRISE, 8) && !valid_password(OPEN_NET, 0));
	assert(idle_expired(2, 60, 60000, false));
	assert(!idle_expired(2, 60, 59999, false));
	assert(!idle_expired(2, 0, 500000, false));
	assert(!idle_expired(2, 60, 60000, true));
	for (int w = 3; w <= 6; w++) {
		assert(!idle_expired(w, 60, 60000, false));
	}
	for (int w = -1; w <= 6; w++) {
		for (int b = -1; b <= 6; b++) {
			assert(may_power_down(w, b, false) == (w == 1 && b == 1));
			assert(!may_power_down(w, b, true));
		}
	}
}
