int ferrari_wlan_enable(void)
{
	ferrari_wlan_start();
	return s_nxp_wifi_State == NXP_WIFI_STARTED ? 0 : -EIO;
}
int ferrari_wlan_shutdown(void)
{
	if (s_nxp_wifi_State != NXP_WIFI_STARTED) {
		return -EBUSY;
	}
	if (wlan_stop() != WM_SUCCESS) {
		return -EIO;
	}
	wlan_deinit(0);
	s_nxp_wifi_State = NXP_WIFI_NOT_INITIALIZED;
	return nxp_wifi_cpu_reset(false);
}

/* The two flags recorded by WLCM on the firmware response. */
int ferrari_wlan_flags(void)
{
	uint8_t mask = 0;
	if (s_nxp_wifi_State != NXP_WIFI_STARTED) {
		return -ENODEV;
	}
	return wlan_get_ps_mode_cfg(&mask) == WM_SUCCESS ? mask : -EIO;
}
