#include <errno.h>
#include "radio.h"
#include "preferences.h"
extern void rust_idle_change(int seconds);
#ifdef FERRARI_SSH
extern int ssh_state(void);
extern int ssh_control(bool on);
#else
static int ssh_state(void)
{
	return 0;
}
static int ssh_control(bool on)
{
	return -ENOTSUP;
}
#endif
#include <zephyr/drivers/gpio.h>
#include <zephyr/kernel.h>
#include <zephyr/shell/shell.h>
#include <zephyr/net/net_if.h>
#include <zephyr/net/net_mgmt.h>
#include <zephyr/net/wifi_mgmt.h>
#include <zephyr/net/dhcpv4.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/uuid.h>
#include <string.h>
#include "wireless_policy.h"
enum {
	UNAVAILABLE,
	OFF,
	IDLE,
	SCANNING,
	CONNECTING,
	CONNECTED,
	IP
};
static atomic_t flight;
int radio_flight(void)
{
	return (int)atomic_get(&flight);
}
static atomic_t wf = OFF, bt = OFF, wn, bn, key;
static struct net_if *sta;
static struct net_mgmt_event_callback events, ip_events;
static struct wifi_scan_result nets[32];
static bt_addr_le_t devices[32];
K_MSGQ_DEFINE(commands, sizeof(int), 6, 4);
K_MUTEX_DEFINE(lock);
static int64_t wifi_deadline, bt_deadline;
static bool powered, shut_down;
static atomic_t attempted, lease;
static bool bound(void)
{
	return sta && sta->config.dhcpv4.state == NET_DHCPV4_BOUND &&
	       net_if_ipv4_get_global_addr(sta, NET_ADDR_PREFERRED) != NULL;
}
#define SCAN_ONLY IS_ENABLED(FERRARI_SCAN_ONLY)
#if defined(FERRARI_SCAN_ONLY) || defined(FERRARI_WIFI_ONCE)
static unsigned exchange_size(void)
{
	return 0;
}
static bool exchange_busy(void)
{
	return false;
}
#else

extern unsigned exchange_size(void);
extern bool exchange_busy(void);
#endif
extern volatile int radio_stage, radio_err, radio_offset;
static atomic_t busy, idle_seconds = 300, activity;
void radio_touch(void)
{
	atomic_set(&activity, k_uptime_get());
}
#include "wifi_join.inc"
#include "keyboard.inc"
#include "wifi_event.inc"
static void seen(const bt_addr_le_t *addr, int8_t rssi, uint8_t type, struct net_buf_simple *ad)
{
	if (atomic_get(&bt) != SCANNING) {
		return;
	}
	int n = atomic_get(&bn);
	for (int i = 0; i < n; i++) {
		if (!bt_addr_le_cmp(devices + i, addr)) {
			return;
		}
	}
	if (n < ARRAY_SIZE(devices)) {
		bt_addr_le_copy(devices + n, addr);
		peers[n] = (struct radio_row){.rssi = rssi};
		bt_data_parse(ad, ad_name, peers + n);
		atomic_inc(&bn);
	}
}
extern int ferrari_wlan_enable(void);
extern int ferrari_wlan_flags(void);
extern int ferrari_wlan_shutdown(void);
static int bring_up(void)
{
	if (shut_down) {
		return -ESHUTDOWN;
	}
	if (powered) {
		return 0;
	}
	const struct device *sd = DEVICE_DT_GET(DT_NODELABEL(radio_sdio));
	int rc = device_is_ready(sd) ? 0 : device_init(sd);
	if (rc) {
		return rc;
	}
	rc = ferrari_wlan_enable();
	if (!rc) {
		powered = true;
		atomic_set(&rail, 1);
	} else {
		atomic_set(&rail, rc);
	}
	return rc;
}
static int enable_bt(void)
{
	if (bt_is_ready()) {
		return 0;
	}
	const struct device *uart = DEVICE_DT_GET(DT_NODELABEL(uart3));
	int rc = bring_up();
	if (rc) {
		return rc;
	}
	if (!device_is_ready(uart)) {
		rc = device_init(uart);
		if (rc) {
			return rc;
		}
	}
	const struct device *hci = DEVICE_DT_GET(DT_NODELABEL(hci3));
	if (!device_is_ready(hci)) {
		rc = device_init(hci);
		if (rc) {
			return rc;
		}
	}
	rc = bt_enable(NULL);
	atomic_set(&bt, rc ? rc : IDLE);
	return rc;
}
static int scan_wifi(void)
{
	if (radio_flight()) {
		return -EPERM;
	}
	if (!sta) {
		return -ENODEV;
	}
	if (atomic_get(&pending) || atomic_get(&wf) >= SCANNING) {
		return -EBUSY;
	}
	int rc = bring_up();
	if (rc) {
		return rc;
	}
	rc = net_if_up(sta);
	if (rc && rc != -EALREADY) {
		return rc;
	}
	read_ps();
	struct wifi_scan_params params = {.scan_type = WIFI_SCAN_TYPE_PASSIVE};
	atomic_set(&wn, 0);
	atomic_set(&wf, SCANNING);
	wifi_deadline = k_uptime_get() + 22000;
	rc = net_mgmt(NET_REQUEST_WIFI_SCAN, sta, &params, sizeof(params));
	if (rc) {
		atomic_cas(&wf, SCANNING, rc);
	}
	return rc;
}
static int scan_bt(void)
{
	if (radio_flight()) {
		return -EPERM;
	}
	if (exchange_busy() || atomic_get(&bt) >= SCANNING) {
		return -EBUSY;
	}
	int rc = enable_bt();
	if (rc) {
		return rc;
	}
	atomic_set(&bn, 0);
	atomic_set(&bt, SCANNING);
	bt_deadline = k_uptime_get() + 8000;
	return bt_le_scan_start(BT_LE_SCAN_PASSIVE, seen);
}
#include "networks.inc"
static int stop_wifi(void)
{
	if (atomic_get(&wf) == SCANNING) {
		return -EBUSY;
	}
	if (!sta) {
		return -ENODEV;
	}
	if (atomic_get(&wf) >= CONNECTING) {
		int error = disconnect_wifi();
		if (error) {
			return error;
		}
	}
	int rc = net_if_down(sta);
	if (rc && rc != -EALREADY) {
		return rc;
	}
	atomic_set(&wn, 0);
	atomic_set(&wf, OFF);
	return 0;
}
static int stop_bt(void)
{
#ifdef FERRARI_SSH
	// The controller supplies secure random bytes while SSH is available.
	if (bt_is_ready()) {
		return -EBUSY;
	}
#endif
	if (exchange_busy()) {
		return -EBUSY;
	}
	if (atomic_get(&bt) == SCANNING) {
		bt_le_scan_stop();
	}
	int rc = bt_is_ready() ? bt_disable() : 0;
	if (!rc) {
		atomic_set(&bn, 0);
		atomic_set(&bt, OFF);
	}
	return rc;
}
static void worker(void *a, void *b, void *c)
{
#ifdef FERRARI_SETTINGS
	while (!prefs_state()) {
		k_msleep(10);
	}
#endif
	bt_conn_auth_cb_register(&auth_cb);
	sta = net_if_get_wifi_sta();
	net_mgmt_init_event_callback(&events, wifi_event,
				     NET_EVENT_WIFI_SCAN_RESULT | NET_EVENT_WIFI_SCAN_DONE |
					     NET_EVENT_WIFI_CONNECT_RESULT |
					     NET_EVENT_WIFI_DISCONNECT_RESULT);
	net_mgmt_add_event_callback(&events);
	net_mgmt_init_event_callback(&ip_events, wifi_event, NET_EVENT_IPV4_DHCP_BOUND);
	net_mgmt_add_event_callback(&ip_events);
	if (!sta) {
		atomic_set(&wf, -ENODEV);
	}
	atomic_set(&idle_seconds, ((int[]){60, 300, 0})[MIN(prefs_value(10, 1), 2)]);
#if !defined(FERRARI_SCAN_ONLY) && !defined(FERRARI_WIFI_ONCE)
	k_mutex_lock(&lock, K_FOREVER);
	boot_auto_join();
	k_mutex_unlock(&lock);
#endif
	for (;;) {
		finish_join();
		auto_join_tick();
		int cmd, rc = 0;
		bool timed = joining || requested != NO_SCAN || atomic_get(&bt) == SCANNING ||
			     atomic_get(&wf) == SCANNING ||
			     (atomic_get(&wf) == CONNECTING || atomic_get(&wf) == CONNECTED);
		bool idle = atomic_get(&wf) == IDLE && atomic_get(&idle_seconds);
		k_timeout_t wait = timed ? K_MSEC(250) : (idle ? K_SECONDS(1) : K_FOREVER);
		if (!k_msgq_get(&commands, &cmd, wait)) {
			k_mutex_lock(&lock, K_FOREVER);
			atomic_set(&busy, cmd);
			atomic_clear(&network_error);
			if (radio_flight() == 1 && (cmd == 1 || cmd == 2 || cmd == 7 ||
						    cmd >= 100 || (cmd >= 20 && cmd < 28))) {
				if (cmd == 7) {
					forget();
				}
				atomic_set(&network_error, -EPERM);
			} else {
				switch (cmd) {
				case 51:
				case 52: {
					int error = 0;
					if (cmd == 51) {
						atomic_set(&flight, 2);
						if (exchange_busy() || keyboard ||
						    atomic_get(&pending) || joining ||
						    atomic_get(&wf) == SCANNING) {
							error = -EBUSY;
						}
						if (!error && atomic_get(&bt) == SCANNING) {
							error = bt_le_scan_stop();
							if (!error) {
								atomic_set(&bt, IDLE);
							}
						}
						if (!error && atomic_get(&wf) != OFF) {
							error = stop_wifi();
						}
						if (!error) {
							requested = NO_SCAN;
						}
						atomic_set(&flight, error ? 0 : 1);
					} else {
						atomic_clear(&flight);
#if !defined(FERRARI_SCAN_ONLY) && !defined(FERRARI_WIFI_ONCE)
						boot_auto_join();
#endif
					}
					atomic_set(&network_error, error);
					break;
				}
				case 53:
#if !defined(FERRARI_SCAN_ONLY) && !defined(FERRARI_WIFI_ONCE)
					if (!radio_flight()) {
						boot_auto_join();
					}
#endif
					if (!radio_flight() && requested == NO_SCAN &&
					    atomic_get(&wf) == OFF) {
						rc = scan_wifi();
					}
					break;
				case 1:
					rc = scan_wifi();
					break;
				case 2:
					rc = scan_bt();
					break;
				case 3:
					rc = stop_wifi();
					break;
				case 4:
					rc = stop_bt();
					break;
				case 5:
					atomic_set(&idle_seconds, 60);
					radio_touch();
					break;
				case 6:
					atomic_set(&idle_seconds, 300);
					radio_touch();
					break;
				case 9:
					atomic_clear(&idle_seconds);
					break;
				case 7:
					rc = start_join();
					break;
				case 8:
					if (!powered ||
					    !may_power_down(atomic_get(&wf), atomic_get(&bt),
							    bt_is_ready())) {
						break;
					}
					rc = ferrari_wlan_shutdown();
					if (!rc) {
						powered = false;
						shut_down = true;
						atomic_clear(&saving);
					}
					atomic_set(&rail, rc);
					rc = 0;
					break;
				case 13:
				case 15:
					atomic_set(&network_error, ssh_control(cmd == 13));
					break;
				default:
					if (cmd < 100) {
						atomic_set(&network_error, profile_request(cmd));
						break;
					}
					rc = pair_keyboard(cmd - 100);
					break;
				}
			}
			if (rc && rc != -EBUSY) {
				atomic_set((cmd < 100 && (cmd & 1)) ? &wf : &bt, rc);
			}
			if (cmd == 5 || cmd == 6 || cmd == 9) {
				rust_idle_change(atomic_get(&idle_seconds));
			}
			atomic_clear(&busy);
			k_mutex_unlock(&lock);
		}
		if (atomic_get(&wf) == IDLE) {
			if (atomic_get(&saving) != 2) {
				read_ps();
			}
			if (idle_expired(IDLE, atomic_get(&idle_seconds),
					 k_uptime_get() - atomic_get(&activity),
					 atomic_get(&pending))) {
				int error = stop_wifi();
				if (error) {
					atomic_set(&wf, error);
				}
			}
		}
		if (atomic_get(&bt) == SCANNING && k_uptime_get() >= bt_deadline) {
			rc = bt_le_scan_stop();
			atomic_set(&bt, rc ? rc : IDLE);
		}
		if (atomic_get(&wf) == CONNECTED && atomic_get(&lease) && bound()) {
			atomic_cas(&wf, CONNECTED, IP);
		}
		if (k_uptime_get() >= wifi_deadline) {
			atomic_cas(&wf, SCANNING, -ETIMEDOUT);
			if (atomic_cas(&wf, CONNECTING, -ETIMEDOUT) ||
			    atomic_cas(&wf, CONNECTED, -1002)) {
				net_mgmt(NET_REQUEST_WIFI_DISCONNECT, sta, NULL, 0);
			}
		}
	}
}
K_THREAD_DEFINE(zradio, 16384, worker, NULL, NULL, NULL, 7, 0, 500);
int radio_request(int cmd)
{
#if defined(FERRARI_SCAN_ONLY) || defined(FERRARI_WIFI_ONCE)
	if (cmd >= 100) {
		return -EPERM;
	}
#endif
	if (cmd != 51 && cmd != 52 && cmd != 53 && cmd != 11 && cmd != 13 && cmd != 15 &&
	    cmd != 17 && !(cmd >= 20 && cmd < 48 && cmd % 10 < 8) && cmd != 9 &&
	    (cmd < 1 || cmd > 6) && (cmd < 100 || cmd >= 132)) {
		return -EINVAL;
	}
	return k_msgq_put(&commands, &cmd, K_NO_WAIT);
}
#ifdef FERRARI_CLOUD
extern unsigned cloud_revision(void);
#else
#define cloud_revision() 0
#endif
void radio_snapshot(struct radio_state *s)
{
 unsigned access_updates=0;
#ifdef ZM_OWNER_PROFILE
 extern int access_revision(void);
 access_updates=access_revision();
#endif
	*s = (struct radio_state){atomic_get(&wf),
				  atomic_get(&bt),
				  atomic_get(&wn),
				  atomic_get(&bn),
				  atomic_set(&key, 0),
				  exchange_size(),
				  atomic_get(&saving),
				  atomic_get(&rail),
				  atomic_get(&code),
				  atomic_get(&idle_seconds),
				  SCAN_ONLY,
				  ssh_state(),
				  access_updates + cloud_revision() + prefs_revision() + 16 * radio_flight() +
					  (uint32_t)atomic_get(&network_error),
				  prefs_state()};
}
static int radio_cmd(const struct shell *sh, size_t argc, char **argv)
{
	if (!strcmp(argv[1], "cold-off")) {
		int cmd = 8;
		if (!may_power_down(atomic_get(&wf), atomic_get(&bt), bt_is_ready())) {
			return -EBUSY;
		}
		return k_msgq_put(&commands, &cmd, K_NO_WAIT);
	}
	const char *names[] = {"status", "wifi", "bt", "woff", "boff", "minute", "five"};
	for (int i = 0; i < ARRAY_SIZE(names); i++) {
		if (!strcmp(argv[1], names[i])) {
			int rc = i ? radio_request(i) : 0;
			struct radio_state s;
			radio_snapshot(&s);
			int en = gpio_pin_get_raw(DEVICE_DT_GET(DT_NODELABEL(gpio1)), 6);
			char address[16];
			const struct net_in_addr *ip =
				bound() ? net_if_ipv4_get_global_addr(sta, NET_ADDR_PREFERRED)
					: NULL;
			const char *wifi_ip =
				ip ? net_addr_ntop(NET_AF_INET, ip, address, sizeof(address))
				   : NULL;
			shell_print(sh,
				    "radio queued=%d wifi=%d aps=%u bt=%d peers=%u ps=%d power=%d "
				    "en=%d busy=%d idle=%d loader=%d/%d/%d modes=%d join=%d "
				    "lease=%d ipv4=%d gw=%d wifi_ip=%s",
				    rc, s.wifi, s.found_wifi, s.bt, s.found_bt, s.saving, s.rail,
				    en, (int)atomic_get(&busy), (int)atomic_get(&idle_seconds),
				    radio_stage, radio_err, radio_offset,
				    powered ? ferrari_wlan_flags() : 0, (int)atomic_get(&attempted),
				    (int)atomic_get(&lease), bound(),
				    sta && net_if_ipv4_get_gw(sta).s_addr != 0,
				    wifi_ip ? wifi_ip : "-");
			return rc;
		}
	}
	return -EINVAL;
}
SHELL_CMD_ARG_REGISTER(radio, NULL, "radio status|wifi|bt|woff|boff|minute|five|cold-off",
		       radio_cmd, 2, 0);

#ifdef FERRARI_SSH
int radio_entropy_start(void)
{
	k_mutex_lock(&lock, K_FOREVER);
	int rc = enable_bt();
	k_mutex_unlock(&lock);
	return rc;
}
#endif
#ifdef FERRARI_CLOUD
bool cloud_online(void)
{
	return atomic_get(&wf) == IP && bound();
}
#endif

#ifdef FERRARI_READER
void web_wifi(char out[16])
{
 const struct net_in_addr *ip=bound()?net_if_ipv4_get_global_addr(sta,NET_ADDR_PREFERRED):NULL;
 if(!ip || !net_addr_ntop(NET_AF_INET,ip,out,16))out[0]=0;
}
#endif
