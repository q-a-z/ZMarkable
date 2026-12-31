static struct radio_row peers[32];
#include "wifi_request.h"
static bool ad_name(struct bt_data *d, void *user)
{
	if (d->type != BT_DATA_NAME_COMPLETE && d->type != BT_DATA_NAME_SHORTENED) {
		return true;
	}
	struct radio_row *r = user;
	r->length = MIN(32, d->data_len);
	memcpy(r->label, d->data, r->length);
	return false;
}
int radio_row_at(int kind, int i, struct radio_row *out)
{
	if (i < 0 || i >= 32) {
		return -EINVAL;
	}
	if (kind == 3) {
		struct profile p = {0};
		int rc = profile_read(i, &p);
		if (!rc) {
			*out = (struct radio_row){
				.length = p.len, .auth = p.auth, .channel = p.automatic};
			memcpy(out->label, p.name, p.len);
		}
		for (size_t j = 0; j < sizeof(p); j++) {
			((volatile uint8_t *)&p)[j] = 0;
		}
		return rc;
	}
	if (kind == 2) {
		if (i >= atomic_get(&bn)) {
			return -ENOENT;
		}
		*out = peers[i];
		return 0;
	}
	if (i >= atomic_get(&wn)) {
		return -ENOENT;
	}
	const struct wifi_scan_result *n = nets + i;
	*out = (struct radio_row){.length = MIN(n->ssid_length, 32),
				  .rssi = n->rssi,
				  .channel = n->channel,
				  .auth = auth_mode(n->security)};
	memcpy(out->label, n->ssid, out->length);
	return 0;
}
static atomic_t saving, rail;
static int read_ps(void)
{
	struct wifi_ps_config cfg = {0};
	int rc = net_mgmt(NET_REQUEST_WIFI_PS_CONFIG, sta, &cfg, sizeof(cfg));
	atomic_set(&saving, rc ? rc : (cfg.ps_params.enabled == WIFI_PS_ENABLED ? 2 : 1));
	return rc;
}
#include "join_request.inc"
