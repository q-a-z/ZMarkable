// The transport and RTOS queue are doubles. Exercise the firmware code on
// both sides of that queue, including the production DHCP callback.
#include "profile_fixture.h"
#include "wifi_types.h"
#include "wifi_events.h"
static struct wifi_scan_result nets[32];
static int attempted, queued, sends, wifi_deadline;
#define IS_ENABLED(x)         0
#define k_uptime_get()        0
#define MIN(a, b)             ((a) < (b) ? (a) : (b))
#define k_msgq_put(q, cmd, t) enqueue(*(cmd))
static int enqueue(int cmd)
{
	assert(!queued);
	queued = cmd;
	return 0;
}
#define net_mgmt(id, iface, params, len) send_request(params)
static int send_request(const struct wifi_connect_req_params *r)
{
	assert(r->security == WIFI_SECURITY_TYPE_SAE_AUTO && r->mfp == WIFI_MFP_REQUIRED);
	assert(r->sae_password_length == 8 && !memcmp(r->sae_password, "12345678", 8));
	assert(r->ssid_length == 4 && !memcmp(r->ssid, "Test", 4) && r->channel == 11);
	sends++;
	return 0;
}
#include "../app/src/wifi_event.inc"
#include "../app/src/join_request.inc"
#include "../app/src/join_result.inc"
#include "../app/src/reconnect.inc"
static int scan_wifi(void)
{
	wn = 0;
	wf = SCANNING;
	return 0;
}
#include "../app/src/auto_join.inc"
static void event(int type, int code)
{
	struct wifi_status s = {.status = code};
	struct net_mgmt_event_callback cb = {&s, sizeof(s)};
	wifi_event(&cb, type, sta);
	finish_join();
}
static void results(void)
{
	struct wifi_scan_result ap = {.ssid = "Test",
				      .ssid_length = 4,
				      .security = WIFI_SECURITY_TYPE_SAE,
				      .channel = 11,
				      .rssi = -55};
	struct net_mgmt_event_callback cb = {&ap, sizeof(ap)};
	wifi_event(&cb, NET_EVENT_WIFI_SCAN_RESULT, sta);
	ap.security = WIFI_SECURITY_TYPE_NONE;
	ap.channel = 1;
	ap.rssi = -10;
	wifi_event(&cb, NET_EVENT_WIFI_SCAN_RESULT, sta);
	event(NET_EVENT_WIFI_SCAN_DONE, 0);
}
static void dispatch(void)
{
	assert(queued == 7);
	queued = 0;
	assert(!start_join());
	assert(wf == CONNECTING && joining && !pending && !length);
	uint8_t cleared[sizeof(secret)] = {0};
	assert(!memcmp(secret, cleared, sizeof(secret)));
}
int main(void)
{
	storage = 1;
	scan_wifi();
	results();
	for (int failed = 1; failed >= 0; failed--) {
		assert(!radio_join(0, (const uint8_t *)"12345678", 8));
		dispatch();
		event(NET_EVENT_WIFI_CONNECT_RESULT, failed ? WIFI_STATUS_CONN_WRONG_PASSWORD : 0);
		assert(profile_find(nets[0].ssid, 4, SAE) < 0);
		if (failed) {
			assert(!joining && !candidate.length);
			scan_wifi();
			results();
		}
	}
	station.lease_valid = 1;
	event(NET_EVENT_IPV4_DHCP_BOUND, 0);
	assert(wf == IP && active == 0 && config.profiles[0].automatic);
	event(NET_EVENT_WIFI_DISCONNECT_RESULT, 0);
	assert(active == -1);
	memset(nets, 0, sizeof(nets));
	boot_auto_join();
	auto_join_tick();
	assert(!queued);
	results();
	auto_join_tick();
	dispatch();
	station.lease_valid = 1;
	event(NET_EVENT_IPV4_DHCP_BOUND, 0);
	assert(active == -1);
	event(NET_EVENT_WIFI_CONNECT_RESULT, 0);
	assert(sends == 3 && wf == IP && active == 0 && !network_error);
	assert(prefs_revision() == 1);
}
