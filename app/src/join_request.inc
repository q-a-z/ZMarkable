static uint8_t secret[64];
static int choice, length;
static atomic_t pending;
static void forget(void)
{
	for (size_t i = 0; i < sizeof(secret); i++) {
		((volatile uint8_t *)secret)[i] = 0;
	}
	length = 0;
	atomic_clear(&pending);
}
int radio_join(int i, const uint8_t *password, int len)
{
#ifdef FERRARI_SCAN_ONLY
	return -EPERM;
#endif
	if (IS_ENABLED(FERRARI_WIFI_ONCE) && atomic_get(&attempted)) {
		return -EPERM;
	}
	if ((len && !password) || atomic_get(&wf) != IDLE || i < 0 || i >= atomic_get(&wn) ||
	    !nets[i].ssid_length || !valid_password(auth_mode(nets[i].security), len)) {
		return -EINVAL;
	}
	if (!atomic_cas(&pending, 0, 1)) {
		return -EBUSY;
	}
	choice = i;
	length = len;
	if (len) {
		memcpy(secret, password, len);
	}
	int cmd = 7;
	int rc = k_msgq_put(&commands, &cmd, K_NO_WAIT);
	if (rc) {
		forget();
	}
	return rc;
}
static int join(void)
{
	if (!atomic_get(&pending) || atomic_get(&wf) != IDLE || choice >= atomic_get(&wn)) {
		return -EINVAL;
	}
	const struct wifi_scan_result *n = nets + choice;
	struct wifi_connect_req_params req;
	int error = prepare_request(n, secret, length, &req);
	if (error) {
		return error;
	}
	if (IS_ENABLED(FERRARI_WIFI_ONCE) && atomic_get(&attempted)) {
		return -EPERM;
	}
	atomic_inc(&attempted);
	atomic_clear(&lease);
	atomic_set(&wf, CONNECTING);
	wifi_deadline = k_uptime_get() + 45000;
	return net_mgmt(NET_REQUEST_WIFI_CONNECT, sta, &req, sizeof(req));
}
