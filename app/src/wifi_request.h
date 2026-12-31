#pragma once
#include "wireless_policy.h"
#include <errno.h>
#include <string.h>
static enum auth auth_mode(enum wifi_security_type s)
{
	switch (s) {
	case WIFI_SECURITY_TYPE_PSK:
		return PSK;
	case WIFI_SECURITY_TYPE_PSK_SHA256:
		return PSK256;
	case WIFI_SECURITY_TYPE_SAE:
	case WIFI_SECURITY_TYPE_SAE_H2E:
	case WIFI_SECURITY_TYPE_SAE_AUTO:
		return SAE;
	case WIFI_SECURITY_TYPE_OWE:
		return OWE;
	case WIFI_SECURITY_TYPE_WPA_AUTO_PERSONAL:
		return TRANSITION;
	case WIFI_SECURITY_TYPE_EAP:
		return ENTERPRISE;
	case WIFI_SECURITY_TYPE_NONE:
		return OPEN_NET;
	default:
		return UNSUPPORTED;
	}
}

/* This is the only constructor used by the Zephyr worker. An SAE transition
 * AP is always requested as SAE. Never retry as PSK after a failed SAE join. */
static inline int prepare_request(const struct wifi_scan_result *n, const uint8_t *secret,
				  int length, struct wifi_connect_req_params *req)
{
	if (!n->ssid_length || n->ssid_length > 32 || memchr(n->ssid, 0, n->ssid_length) ||
	    (length && !secret)) {
		return -EINVAL;
	}
	enum auth a = auth_mode(n->security);
	if (!valid_password(a, length)) {
		return -EINVAL;
	}
	*req = (struct wifi_connect_req_params){.ssid = n->ssid,
						.ssid_length = n->ssid_length,
						.channel = n->channel,
						.band = n->band,
						.security = n->security,
						.mfp = WIFI_MFP_REQUIRED,
						.timeout = 25};
	memcpy(req->bssid, n->mac, sizeof(req->bssid));
	if (a == SAE || a == TRANSITION) {
		req->security = n->security == WIFI_SECURITY_TYPE_SAE_H2E
					? WIFI_SECURITY_TYPE_SAE_H2E
					: WIFI_SECURITY_TYPE_SAE_AUTO;
		req->sae_password = secret;
		req->sae_password_length = length;
	} else if (a == PSK || a == PSK256) {
		req->psk = secret;
		req->psk_length = length;
		if (n->mfp != WIFI_MFP_REQUIRED && a == PSK) {
			req->mfp = WIFI_MFP_OPTIONAL;
		}
	}
	return 0;
}
