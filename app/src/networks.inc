#include "join_result.inc"
static int disconnect_wifi(void)
{
	if (!sta || atomic_get(&wf) < CONNECTING) {
		return -ENOTCONN;
	}
	int rc = net_mgmt(NET_REQUEST_WIFI_DISCONNECT, sta, NULL, 0);
	if (rc && rc != -EALREADY && rc != -ENOTCONN) {
		return rc;
	}
	net_dhcpv4_stop(sta);
	atomic_clear(&lease);
	atomic_set(&wf, IDLE);
	radio_touch();
	finish_join();
	return 0;
}
#include "reconnect.inc"
#include "auto_join.inc"
static int profile_request(int cmd)
{
	if (cmd == 11) {
		return disconnect_wifi();
	}
	if (cmd == 17) {
		struct wifi_ps_params ps = {.type = WIFI_PS_PARAM_STATE,
					    .enabled = atomic_get(&saving) == 2 ? WIFI_PS_DISABLED
										: WIFI_PS_ENABLED};
		int rc = net_mgmt(NET_REQUEST_WIFI_PS, sta, &ps, sizeof(ps));
		if (!rc) {
			rc = read_ps();
		}
		return rc;
	}
	if (cmd >= 40) {
		if (atomic_get(&active) == cmd - 40) {
			int rc = disconnect_wifi();
			if (rc) {
				return rc;
			}
		}
		return profile_change(cmd - 40, true);
	}
	if (cmd >= 30) {
		return profile_change(cmd - 30, false);
	}
	if (atomic_get(&wf) >= CONNECTING) {
		int rc = disconnect_wifi();
		if (rc) {
			return rc;
		}
	}
	return begin_saved_scan(cmd - 20);
}
struct connection {
	struct radio_row current;
	uint8_t ip[4], mask[4], gateway[4], mac[6], bssid[6];
	int32_t active, error;
};
int network_info(struct connection *out)
{
	memset(out, 0, sizeof(*out));
	out->active = atomic_get(&active);
	out->error = atomic_get(&network_error);
	if (!sta) {
		return -ENODEV;
	}
	const struct net_linkaddr *addr = net_if_get_link_addr(sta);
	if (addr && addr->len == 6) {
		memcpy(out->mac, addr->addr, 6);
	}
	struct net_in_addr *ip = net_if_ipv4_get_global_addr(sta, NET_ADDR_PREFERRED);
	if (ip && bound()) {
		struct net_in_addr gw = net_if_ipv4_get_gw(sta),
				   mask = net_if_ipv4_get_netmask_by_addr(sta, ip);
		memcpy(out->ip, ip, 4);
		memcpy(out->mask, &mask, 4);
		memcpy(out->gateway, &gw, 4);
	}
	if (atomic_get(&wf) >= CONNECTED) {
		struct wifi_iface_status s = {0};
		if (!net_mgmt(NET_REQUEST_WIFI_IFACE_STATUS, sta, &s, sizeof(s)) && s.ssid_len) {
			out->current.length = MIN(s.ssid_len, 32);
			memcpy(out->current.label, s.ssid, out->current.length);
			out->current.rssi = s.rssi;
			out->current.auth = auth_mode(s.security);
			out->current.channel = s.channel;
			memcpy(out->bssid, s.bssid, 6);
		} else if (choice >= 0 && choice < atomic_get(&wn)) {
			radio_row_at(1, choice, &out->current);
			memcpy(out->bssid, nets[choice].mac, 6);
		}
	}
	return 0;
}
