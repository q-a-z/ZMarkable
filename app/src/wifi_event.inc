static void wifi_event(struct net_mgmt_event_callback *cb, uint64_t event, struct net_if *iface)
{
	if (iface != sta) {
		return;
	}
	const struct wifi_status *s = cb->info;
	if (event == NET_EVENT_WIFI_SCAN_RESULT && atomic_get(&wf) == SCANNING && cb->info &&
	    cb->info_length >= sizeof(nets[0])) {
		int n = atomic_get(&wn);
		if (n < ARRAY_SIZE(nets)) {
			memcpy(nets + n, cb->info, sizeof(nets[0]));
			atomic_inc(&wn);
		}
	} else if (event == NET_EVENT_WIFI_SCAN_DONE && atomic_get(&wf) == SCANNING) {
		radio_touch();
		atomic_set(&wf, s && s->status ? -EIO : IDLE);
	} else if (event == NET_EVENT_WIFI_CONNECT_RESULT && atomic_get(&wf) == CONNECTING) {
		if (!s || s->status) {
			atomic_set(&wf, s && s->status == WIFI_STATUS_CONN_WRONG_PASSWORD
						? -1001
						: -ECONNREFUSED);
			return;
		}
		/* The NXP STA already calls net_dhcpv4_restart. A BOUND event can
		 * precede CONNECT_RESULT, especially on a fast local DHCP server. */
		atomic_set(&wf, atomic_get(&lease) && bound() ? IP : CONNECTED);
	} else if (event == NET_EVENT_IPV4_DHCP_BOUND) {
		atomic_set(&lease, 1);
		if (bound()) {
			atomic_cas(&wf, CONNECTED, IP);
		}
	} else if (event == NET_EVENT_WIFI_DISCONNECT_RESULT && atomic_get(&wf) >= CONNECTED) {
		atomic_clear(&lease);
		net_dhcpv4_stop(sta);
		radio_touch();
		atomic_set(&wf, IDLE);
	}
}
