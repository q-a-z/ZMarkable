/* Compile the application callback against an in-memory event source. */
#include <assert.h>
#include <errno.h>
#include <stdint.h>
#include <string.h>
struct net_if {
	int lease_valid;
};
struct net_mgmt_event_callback {
	void *info;
	size_t info_length;
};
struct wifi_status {
	int status;
};
enum {
	IDLE = 2,
	SCANNING,
	CONNECTING,
	CONNECTED,
	IP
};
enum {
	NET_EVENT_WIFI_SCAN_RESULT,
	NET_EVENT_WIFI_SCAN_DONE,
	NET_EVENT_WIFI_CONNECT_RESULT,
	NET_EVENT_IPV4_DHCP_BOUND,
	NET_EVENT_WIFI_DISCONNECT_RESULT,
	WIFI_STATUS_CONN_WRONG_PASSWORD
};
static struct net_if station, *sta = &station;
static int wf, wn, lease;
#define ARRAY_SIZE(x)    32
#define atomic_get(p)    (*(p))
#define atomic_set(x, y) (*(x) = (y))
#define atomic_inc(p)    (++*(p))
#define atomic_clear(x)  (*(x) = 0)
static int atomic_cas(int *x, int old, int next)
{
	if (*x != old) {
		return 0;
	}
	*x = next;
	return 1;
}
static int bound(void)
{
	return sta->lease_valid;
}
static void net_dhcpv4_stop(struct net_if *iface)
{
	iface->lease_valid = 0;
}
static void radio_touch(void)
{
}
