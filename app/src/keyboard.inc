/* BLE HID boot protocol. Never subscribe before authenticated encryption.
 * Only navigation keys are retained (no history or key logging). */
static struct bt_conn *keyboard;
static struct bt_gatt_discover_params discover, ccc;
static struct bt_gatt_subscribe_params subscription;
static uint8_t previous[6];
static uint16_t mode_handle, report_handle;
static atomic_t code;
static uint8_t notify_keys(struct bt_conn *conn, struct bt_gatt_subscribe_params *params,
			   const void *data, uint16_t len)
{
	if (!data) {
		return BT_GATT_ITER_STOP;
	}
	if (conn != keyboard || len != 8) {
		return BT_GATT_ITER_CONTINUE;
	}
	const uint8_t *keys = (const uint8_t *)data + 2;
	for (int i = 0; i < 6; i++) {
		if (keys[i] && !memchr(previous, keys[i], 6)) {
			switch (keys[i]) {
			case 0x3a:
			case 0x3b:
			case 0x3c:
			case 0x29:
			case 0x50:
			case 0x4f:
				atomic_set(&key, keys[i]);
				break;
			}
		}
	}
	memcpy(previous, keys, 6);
	return BT_GATT_ITER_CONTINUE;
}
static void subscribed(struct bt_conn *c, uint8_t err, struct bt_gatt_subscribe_params *p)
{
	if (c == keyboard) {
		atomic_set(&bt, err ? -EACCES : CONNECTED);
	}
}
static uint8_t characteristic(struct bt_conn *c, const struct bt_gatt_attr *a,
			      struct bt_gatt_discover_params *p)
{
	if (c != keyboard) {
		return BT_GATT_ITER_STOP;
	}
	if (a) {
		const struct bt_gatt_chrc *ch = a->user_data;
		if (!bt_uuid_cmp(ch->uuid, BT_UUID_HIDS_PROTOCOL_MODE)) {
			mode_handle = ch->value_handle;
		}
		if (!bt_uuid_cmp(ch->uuid, BT_UUID_HIDS_BOOT_KB_IN_REPORT)) {
			report_handle = ch->value_handle;
		}
		return BT_GATT_ITER_CONTINUE;
	}
	uint8_t boot = 0;
	int rc = (!mode_handle || !report_handle)
			 ? -ENOTSUP
			 : bt_gatt_write_without_response(c, mode_handle, &boot, 1, false);
	if (!rc) {
		subscription = (struct bt_gatt_subscribe_params){.value_handle = report_handle,
								 .end_handle = 0xffff,
								 .disc_params = &ccc,
								 .notify = notify_keys,
								 .subscribe = subscribed,
								 .value = BT_GATT_CCC_NOTIFY,
								 .min_security = BT_SECURITY_L3};
		atomic_set_bit(subscription.flags, BT_GATT_SUBSCRIBE_FLAG_VOLATILE);
		rc = bt_gatt_subscribe(c, &subscription);
	}
	if (rc) {
		atomic_set(&bt, rc);
	}
	return BT_GATT_ITER_STOP;
}
static void security(struct bt_conn *c, bt_security_t level, enum bt_security_err err)
{
	atomic_set(&code, 0);
	if (c != keyboard) {
		return;
	}
	if (err || level < BT_SECURITY_L3) {
		atomic_set(&bt, -EACCES);
		return;
	}
	mode_handle = report_handle = 0;
	memset(previous, 0, sizeof(previous));
	discover = (struct bt_gatt_discover_params){.start_handle = 1,
						    .end_handle = 0xffff,
						    .type = BT_GATT_DISCOVER_CHARACTERISTIC,
						    .func = characteristic};
	int rc = bt_gatt_discover(c, &discover);
	if (rc) {
		atomic_set(&bt, rc);
	}
}
static void linked(struct bt_conn *c, uint8_t err)
{
	if (c != keyboard) {
		return;
	}
	if (err) {
		atomic_set(&bt, -ECONNREFUSED);
		keyboard = NULL;
		bt_conn_unref(c);
		return;
	}
	int rc = bt_conn_set_security(c, BT_SECURITY_L3);
	if (rc) {
		atomic_set(&bt, rc);
	}
}
static void unlinked(struct bt_conn *c, uint8_t reason)
{
	if (c != keyboard) {
		return;
	}
	keyboard = NULL;
	bt_conn_unref(c);
	atomic_set(&code, 0);
	atomic_set(&bt, IDLE);
}
BT_CONN_CB_DEFINE(desk_hid) = {
	.connected = linked, .disconnected = unlinked, .security_changed = security};
static void show_code(struct bt_conn *c, unsigned int digits)
{
	atomic_set(&code, digits + 1);
}
static void cancel_code(struct bt_conn *c)
{
	atomic_set(&code, 0);
}
static struct bt_conn_auth_cb auth_cb = {.passkey_display = show_code, .cancel = cancel_code};
static int pair_keyboard(int index)
{
	if (exchange_busy() || atomic_get(&bt) != IDLE || index < 0 || index >= atomic_get(&bn) ||
	    keyboard) {
		return -EINVAL;
	}
	int rc = bt_conn_le_create(devices + index, BT_CONN_LE_CREATE_CONN,
				   BT_LE_CONN_PARAM_DEFAULT, &keyboard);
	if (!rc) {
		atomic_set(&bt, CONNECTING);
	}
	return rc;
}
