#pragma once
#include <stdbool.h>
#include <stdint.h>
enum auth {
	UNSUPPORTED,
	PSK,
	PSK256,
	SAE,
	OWE,
	ENTERPRISE,
	TRANSITION,
	OPEN_NET
};
/* No downgrade to plaintext and no fall-through from enterprise to PSK. */
static inline bool valid_password(enum auth mode, int len)
{
	if (len < 0 || len > 63) {
		return false;
	}
	switch (mode) {
	case OWE:
		return len == 0;
	case SAE:
	case TRANSITION:
		return len >= 8;
	case PSK:
	case PSK256:
		return len >= 8;
	default:
		return false;
	}
}
static inline bool may_power_down(int wifi, int bluetooth, bool hci)
{
	return wifi == 1 && bluetooth == 1 && !hci;
}

static inline bool idle_expired(int state, int seconds, int64_t elapsed_ms, bool joining)
{
	return state == 2 && !joining && seconds > 0 && elapsed_ms >= seconds * 1000LL;
}
