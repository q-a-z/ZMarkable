/* Host doubles of the fields used by prepare_request(). The target build
 * checks these same accesses against the actual Zephyr headers. */
#include <assert.h>
#include <stdint.h>
enum wifi_security_type {
	WIFI_SECURITY_TYPE_PSK,
	WIFI_SECURITY_TYPE_PSK_SHA256,
	WIFI_SECURITY_TYPE_SAE,
	WIFI_SECURITY_TYPE_SAE_AUTO,
	WIFI_SECURITY_TYPE_SAE_H2E,
	WIFI_SECURITY_TYPE_OWE,
	WIFI_SECURITY_TYPE_WPA_AUTO_PERSONAL,
	WIFI_SECURITY_TYPE_EAP,
	WIFI_SECURITY_TYPE_NONE,
	WEP
};
enum {
	WIFI_MFP_OPTIONAL = 1,
	WIFI_MFP_REQUIRED = 2
};
struct wifi_scan_result {
	int rssi;
	uint8_t ssid[33], ssid_length, band, channel, mac[6], mfp;
	enum wifi_security_type security;
};
struct wifi_connect_req_params {
	const uint8_t *ssid, *psk, *sae_password;
	uint8_t ssid_length, psk_length, sae_password_length, band, channel, bssid[6], mfp;
	enum wifi_security_type security;
	int timeout;
};
#include "../app/src/wifi_request.h"
