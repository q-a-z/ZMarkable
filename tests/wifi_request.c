#include "wifi_types.h"
int main(void)
{
	struct wifi_scan_result n = {
		.ssid = "abc", .ssid_length = 3, .mac = {1, 2, 3, 4, 5, 6}, .channel = 11};
	struct wifi_connect_req_params r;
	uint8_t key[64] = {0};
	for (int mode = 0; mode <= WEP; mode++) {
		n.security = mode;
		int rc = prepare_request(&n, key, 8, &r);
		if (mode == WIFI_SECURITY_TYPE_OWE) {
			assert(rc < 0 && prepare_request(&n, NULL, 0, &r) == 0);
			assert(!r.sae_password && !r.psk && r.security == WIFI_SECURITY_TYPE_OWE &&
			       r.mfp == WIFI_MFP_REQUIRED);
		} else if (mode >= WIFI_SECURITY_TYPE_EAP) {
			assert(rc < 0 && prepare_request(&n, NULL, 0, &r) < 0);
			continue;
		} else if (mode == WIFI_SECURITY_TYPE_PSK ||
			   mode == WIFI_SECURITY_TYPE_PSK_SHA256) {
			assert(!rc && r.psk == key && !r.sae_password && r.psk_length == 8);
			assert(r.mfp == (mode == WIFI_SECURITY_TYPE_PSK ? WIFI_MFP_OPTIONAL
									: WIFI_MFP_REQUIRED));
		} else {
			assert(!rc && r.sae_password == key && !r.psk &&
			       r.sae_password_length == 8);
			assert(r.security == (mode == WIFI_SECURITY_TYPE_SAE_H2E
						      ? WIFI_SECURITY_TYPE_SAE_H2E
						      : WIFI_SECURITY_TYPE_SAE_AUTO));
			assert(r.mfp == WIFI_MFP_REQUIRED);
		}
		assert(!memcmp(n.mac, r.bssid, 6) && r.channel == 11);
	}
	n.security = WIFI_SECURITY_TYPE_PSK;
	n.mfp = WIFI_MFP_REQUIRED;
	assert(!prepare_request(&n, key, 63, &r) && r.mfp == WIFI_MFP_REQUIRED);
	assert(prepare_request(&n, NULL, 8, &r) < 0);
	n.ssid[1] = 0;
	assert(prepare_request(&n, key, 8, &r) < 0);
}
