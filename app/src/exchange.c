/* Explicit, single-session RAM exchange. Excluded entirely from scan images. */
#include <zephyr/kernel.h>
#include <zephyr/shell/shell.h>
#include <zephyr/sys/byteorder.h>
#include <zephyr/bluetooth/bluetooth.h>
#include <zephyr/bluetooth/conn.h>
#include <zephyr/bluetooth/gatt.h>
#include <zephyr/bluetooth/classic/classic.h>
#include <zephyr/bluetooth/classic/rfcomm.h>
#include <zephyr/bluetooth/classic/sdp.h>
#include <stdlib.h>
#include "opp.h"
#include "radio.h"
#include "draft.h"
static struct inbox box;
static K_MUTEX_DEFINE(files);
enum session {
	CLOSED,
	BLE,
	PUSH,
	RECEIVE
};
static atomic_t mode;
static struct bt_conn *owner;
static uint32_t offset;
static bool metadata;
static unsigned channel;
static int last;
static atomic_t committed;
unsigned exchange_size(void)
{
	return atomic_get(&committed);
}
bool exchange_busy(void)
{
	return atomic_get(&mode) != CLOSED;
}
static void publish(void)
{
	atomic_set(&committed, current(&box)->size);
}

/* Only the pen thread touches the live draft. Import is explicit, and
 * the shell cannot replace an existing drawing or a page being edited. */
static uint8_t snapshot[DRAFT_LEN];
static bool editing, restore, has_ink;
void draft_copy(uint8_t *pixels, size_t len, bool save)
{
	if (len != DRAFT_LEN) {
		return;
	}
	k_mutex_lock(&files, K_FOREVER);
	if (save) {
		memcpy(snapshot, pixels, len);
		has_ink = false;
		for (size_t i = DRAFT_TOP * DRAFT_W / 8; i < len; i++) {
			if (snapshot[i]) {
				has_ink = true;
				break;
			}
		}
		editing = false;
	} else {
		editing = true;
		if (restore) {
			memcpy(pixels, snapshot, len);
			restore = false;
		}
	}
	k_mutex_unlock(&files);
}
void draft_forget(void)
{
	k_mutex_lock(&files, K_FOREVER);
	if (!restore && !editing) {
		has_ink = false;
		memset(snapshot, 0, sizeof(snapshot));
	}
	k_mutex_unlock(&files);
}
static int stage_draft(void)
{
	if (editing || !has_ink) {
		return -EAGAIN;
	}
	if (!begin_file(&box, "draft.pbm", PBM_LEN)) {
		return -EIO;
	}
	pbm_write(staging(&box)->bytes, snapshot);
	box.used = PBM_LEN;
	if (!finish_file(&box)) {
		return -EIO;
	}
	publish();
	return 0;
}
static int restore_draft(void)
{
	if (has_ink || editing || restore) {
		return -EBUSY;
	}
	struct parcel *f = current(&box);
	if (!pbm_load(snapshot, f->bytes, f->size)) {
		return -EINVAL;
	}
	restore = true;
	return 0;
}

/* One authorized GATT connection. Position the next read explicitly, so a
 * short ATT read or a repeated request cannot skip or duplicate bytes. */
static bool allowed(struct bt_conn *c)
{
	return atomic_get(&mode) == BLE && owner == c && bt_conn_get_security(c) >= BT_SECURITY_L3;
}
static ssize_t transfer_read(struct bt_conn *c, const struct bt_gatt_attr *a, void *buf,
			     uint16_t len, uint16_t off)
{
	k_mutex_lock(&files, K_FOREVER);
	int rc = BT_GATT_ERR(BT_ATT_ERR_AUTHORIZATION);
	if (allowed(c)) {
		struct parcel *f = current(&box);
		if (metadata) {
			uint8_t info[68];
			put32(info, f->size);
			size_t n = strlen(f->name);
			memcpy(info + 4, f->name, n);
			rc = bt_gatt_attr_read(c, a, buf, len, off, info, n + 4);
		} else if (offset <= f->size) {
			rc = bt_gatt_attr_read(c, a, buf, len, off, f->bytes + offset,
					       MIN(512u, f->size - offset));
		}
	}
	k_mutex_unlock(&files);
	return rc;
}
static ssize_t transfer_write(struct bt_conn *c, const struct bt_gatt_attr *a, const void *buf,
			      uint16_t n, uint16_t off, uint8_t flags)
{
	const uint8_t *p = buf;
	if (off || !n || flags) {
		return BT_GATT_ERR(BT_ATT_ERR_INVALID_OFFSET);
	}
	k_mutex_lock(&files, K_FOREVER);
	bool ok = false;
	if (allowed(c)) {
		switch (p[0]) {
		case 'I':
			metadata = true;
			ok = n == 1;
			break;
		case 'R':
			if (n == 5) {
				metadata = false;
				offset = be32(p + 1);
				ok = offset < current(&box)->size;
			}
			break;
		case 'P':
			if (n >= 6 && n <= 68 && !memchr(p + 5, 0, n - 5)) {
				char name[64] = {0};
				memcpy(name, p + 5, n - 5);
				ok = begin_file(&box, name, be32(p + 1));
			}
			break;
		case 'W':
			ok = n > 5 && append_file(&box, be32(p + 1), p + 5, n - 5);
			break;
		case 'F':
			ok = n == 1 && finish_file(&box);
			if (ok) {
				publish();
			}
			break;
		}
	}
	k_mutex_unlock(&files);
	return ok ? n : BT_GATT_ERR(BT_ATT_ERR_VALUE_NOT_ALLOWED);
}
#define ZUUID(n) BT_UUID_128_ENCODE(0xc1db5500 + (n), 0x6a2d, 0x45bb, 0x989d, 0x9c30e1250b14)
BT_GATT_SERVICE_DEFINE(zmarkable_files, BT_GATT_PRIMARY_SERVICE(BT_UUID_DECLARE_128(ZUUID(0))),
		       BT_GATT_CHARACTERISTIC(BT_UUID_DECLARE_128(ZUUID(1)),
					      BT_GATT_CHRC_READ | BT_GATT_CHRC_WRITE,
					      BT_GATT_PERM_READ_AUTHEN | BT_GATT_PERM_WRITE_AUTHEN,
					      transfer_read, transfer_write, NULL));
static const struct bt_data advert[] = {
	BT_DATA_BYTES(BT_DATA_FLAGS, BT_LE_AD_GENERAL | BT_LE_AD_NO_BREDR),
	BT_DATA_BYTES(BT_DATA_UUID128_ALL, ZUUID(0))};
#include "classic_opp.inc"

static void release_owner(void)
{
	if (owner) {
		bt_conn_unref(owner);
	}
	owner = NULL;
	box.receiving = false;
	atomic_clear(&mode);
}
static void file_link(struct bt_conn *c, uint8_t error)
{
	struct bt_conn_info info;
	k_mutex_lock(&files, K_FOREVER);
	if (error) {
		if (c == owner) {
			last = -ECONNREFUSED;
			release_owner();
		}
	} else if (!bt_conn_get_info(c, &info)) {
		if ((atomic_get(&mode) == BLE && info.type == BT_CONN_TYPE_LE &&
		     info.role == BT_CONN_ROLE_PERIPHERAL) ||
		    (atomic_get(&mode) == RECEIVE && info.type == BT_CONN_TYPE_BR)) {
			if (!owner) {
				owner = bt_conn_ref(c);
			}
		}
		if (c == owner) {
			last = bt_conn_set_security(c, BT_SECURITY_L3);
			if (last) {
				bt_conn_disconnect(c, BT_HCI_ERR_AUTH_FAIL);
			}
		}
	}
	k_mutex_unlock(&files);
}
static void file_secure(struct bt_conn *c, bt_security_t level, enum bt_security_err err)
{
	k_mutex_lock(&files, K_FOREVER);
	if (owner == c) {
		if (err || level < BT_SECURITY_L3) {
			last = -EACCES;
		} else if (atomic_get(&mode) == PUSH) {
			last = bt_rfcomm_dlc_connect(c, &dlc, channel);
		}
		if (last) {
			bt_conn_disconnect(c, BT_HCI_ERR_AUTH_FAIL);
		}
	}
	k_mutex_unlock(&files);
}
static void file_unlink(struct bt_conn *c, uint8_t why)
{
	k_mutex_lock(&files, K_FOREVER);
	if (owner == c) {
		if (atomic_get(&mode) == RECEIVE) {
			bt_br_set_connectable(false, NULL);
		}
		release_owner();
	}
	k_mutex_unlock(&files);
}
BT_CONN_CB_DEFINE(file_cb) = {
	.connected = file_link, .security_changed = file_secure, .disconnected = file_unlink};

static int share(const struct shell *sh, size_t n, char **v)
{
	int rc = -EINVAL;
	k_mutex_lock(&files, K_FOREVER);
	if (!strcmp(v[1], "status")) {
		shell_print(sh, "mode=%d bytes=%u received=%u rc=%d", (int)atomic_get(&mode),
			    current(&box)->size, box.used, last);
		rc = 0;
	} else if (!strcmp(v[1], "stop")) {
		if (atomic_get(&mode) == BLE && !owner) {
			rc = bt_le_adv_stop();
		} else if (atomic_get(&mode) == RECEIVE) {
			rc = bt_br_set_connectable(false, NULL);
		} else {
			rc = 0;
		}
		if (owner) {
			rc = bt_conn_disconnect(owner, BT_HCI_ERR_REMOTE_USER_TERM_CONN);
		} else if (!rc) {
			release_owner();
		}
	} else if (exchange_busy()) {
		rc = -EBUSY;
	} else if (!strcmp(v[1], "draft")) {
		rc = stage_draft();
	} else if (!strcmp(v[1], "open")) {
		rc = restore_draft();
	} else if(radio_flight()){rc=-EPERM;} else if (!bt_is_ready()) {
		rc = -ENODEV;
	} else {
		last = 0;
		if (!strcmp(v[1], "ble")) {
			metadata = true;
			atomic_set(&mode, BLE);
			rc = bt_le_adv_start(BT_LE_ADV_CONN_FAST_2, advert, ARRAY_SIZE(advert),
					     NULL, 0);
		} else if (!strcmp(v[1], "receive")) {
			atomic_set(&mode, RECEIVE);
			rc = listen_opp();
		} else if (!strcmp(v[1], "send") && n == 4 && current(&box)->name[0]) {
			bt_addr_t address;
			char *end;
			unsigned long port = strtoul(v[3], &end, 10);
			if (!*end && port >= 1 && port <= 30 && !bt_addr_from_str(v[2], &address)) {
				channel = port;
				atomic_set(&mode, PUSH);
				owner = bt_conn_create_br(&address, BT_BR_CONN_PARAM_DEFAULT);
				rc = owner ? 0 : -EIO;
			}
		}
		if (rc) {
			release_owner();
		}
	}
	k_mutex_unlock(&files);
	return rc;
}
SHELL_CMD_ARG_REGISTER(share, NULL, "share status|draft|open|ble|receive|send BD_ADDR CHANNEL|stop",
		       share, 2, 2);
