#include "wifi_events.h"
static struct net_if other;
static int nets[32];
#include "../app/src/wifi_event.inc"
int main(void)
{
	struct wifi_status result = {0};
	struct net_mgmt_event_callback cb = {&result, sizeof(result)};
	for (int early = 0; early < 2; early++) {
		wf = CONNECTING;
		wifi_event(&cb, NET_EVENT_IPV4_DHCP_BOUND, &other);
		assert(!lease);
		if (early) {
			station.lease_valid = 1;
			wifi_event(&cb, NET_EVENT_IPV4_DHCP_BOUND, sta);
			assert(wf == CONNECTING);
		}
		wifi_event(&cb, NET_EVENT_WIFI_CONNECT_RESULT, sta);
		if (!early) {
			assert(wf == CONNECTED);
			station.lease_valid = 1;
			wifi_event(&cb, NET_EVENT_IPV4_DHCP_BOUND, sta);
		}
		assert(wf == IP);
		wifi_event(&cb, NET_EVENT_WIFI_DISCONNECT_RESULT, sta);
		assert(wf == IDLE && !lease && !bound());
	}
	wf = CONNECTING;
	result.status = WIFI_STATUS_CONN_WRONG_PASSWORD;
	wifi_event(&cb, NET_EVENT_WIFI_CONNECT_RESULT, sta);
	wifi_event(&cb, NET_EVENT_WIFI_DISCONNECT_RESULT, sta);
	assert(wf == -1001);
}
