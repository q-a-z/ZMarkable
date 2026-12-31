#define SDP_UUID(value) {BT_SDP_TYPE_SIZE(BT_SDP_UUID16), BT_SDP_ARRAY_16(value)}
#define SDP_BYTE(value) {BT_SDP_TYPE_SIZE(BT_SDP_UINT8), BT_SDP_ARRAY_8(value)}
#define SDP_SEQ(n, ...) {BT_SDP_TYPE_SIZE_VAR(BT_SDP_SEQ8, n), BT_SDP_DATA_ELEM_LIST(__VA_ARGS__)}
static struct bt_sdp_attribute attributes[] = {
	BT_SDP_NEW_SERVICE,
	BT_SDP_LIST(BT_SDP_ATTR_SVCLASS_ID_LIST, BT_SDP_TYPE_SIZE_VAR(BT_SDP_SEQ8, 3),
		    BT_SDP_DATA_ELEM_LIST(SDP_UUID(BT_SDP_OBEX_OBJPUSH_SVCLASS))),
	BT_SDP_LIST(BT_SDP_ATTR_PROTO_DESC_LIST, BT_SDP_TYPE_SIZE_VAR(BT_SDP_SEQ8, 17),
		    BT_SDP_DATA_ELEM_LIST(SDP_SEQ(3, SDP_UUID(BT_SDP_PROTO_L2CAP)),
					  SDP_SEQ(5, SDP_UUID(BT_SDP_PROTO_RFCOMM), SDP_BYTE(9)),
					  SDP_SEQ(3, SDP_UUID(BT_SDP_PROTO_OBEX)))),
	BT_SDP_LIST(BT_SDP_ATTR_PROFILE_DESC_LIST, BT_SDP_TYPE_SIZE_VAR(BT_SDP_SEQ8, 8),
		    BT_SDP_DATA_ELEM_LIST(
			    SDP_SEQ(6, SDP_UUID(BT_SDP_OBEX_OBJPUSH_SVCLASS),
				    {BT_SDP_TYPE_SIZE(BT_SDP_UINT16), BT_SDP_ARRAY_16(0x0100)}))),
	BT_SDP_LIST(BT_SDP_ATTR_SUPPORTED_FORMATS_LIST, BT_SDP_TYPE_SIZE_VAR(BT_SDP_SEQ8, 2),
		    BT_SDP_DATA_ELEM_LIST(SDP_BYTE(0xff))),
	BT_SDP_SERVICE_NAME("ZMarkable Object Push"),
};
static struct bt_sdp_record service = BT_SDP_RECORD(attributes);
NET_BUF_POOL_FIXED_DEFINE(opp_pool, 4, BT_RFCOMM_BUF_SIZE(OPP_MTU),
			  CONFIG_BT_CONN_TX_USER_DATA_SIZE, NULL);
static struct opp transfer;
static uint8_t packet[OPP_MTU];
static unsigned used;
static int transmit(struct bt_rfcomm_dlc *d, const uint8_t *p, unsigned n)
{
	if (!n || n > d->mtu) {
		return -EMSGSIZE;
	}
	struct net_buf *buf = bt_rfcomm_create_pdu(&opp_pool);
	if (!buf) {
		return -ENOMEM;
	}
	net_buf_add_mem(buf, p, n);
	int rc = bt_rfcomm_dlc_send(d, buf);
	if (rc < 0) {
		net_buf_unref(buf);
	}
	return rc < 0 ? rc : 0;
}
static void dlc_open(struct bt_rfcomm_dlc *d)
{
	k_mutex_lock(&files, K_FOREVER);
	transfer = (struct opp){0};
	used = 0;
	if (d->mtu < OPP_MTU) {
		last = -EMSGSIZE;
	} else if (atomic_get(&mode) == PUSH) {
		last = transmit(d, (const uint8_t[]){0x80, 0, 7, 0x10, 0, 0, OPP_MTU}, 7);
	}
	if (last) {
		bt_rfcomm_dlc_disconnect(d);
	}
	k_mutex_unlock(&files);
}
static int handle_packet(struct bt_rfcomm_dlc *d)
{
	uint8_t out[OPP_MTU] = {0xa0, 0, 3};
	if (atomic_get(&mode) == RECEIVE) {
		if (packet[0] == 0x80 && !transfer.connected && used >= 7 &&
		    be16(packet + 5) >= OPP_MTU) {
			transfer.connected = true;
			return transmit(d, (const uint8_t[]){0xa0, 0, 7, 0x10, 0, 0, OPP_MTU}, 7);
		}
		if (packet[0] == 0x81 && transfer.connected) {
			return transmit(d, out, 3);
		}
		if (!opp_put(&transfer, &box, packet, used)) {
			return -EBADMSG;
		}
		if (transfer.done) {
			publish();
		} else {
			out[0] = 0x90;
		}
		return transmit(d, out, 3);
	}
	if (atomic_get(&mode) != PUSH) {
		return -EACCES;
	}
	if (!transfer.connected) {
		if (packet[0] != 0xa0 || used < 7 || be16(packet + 5) < OPP_MTU) {
			return -EPROTO;
		}
		transfer.connected = true;
	} else if (transfer.done) {
		if (packet[0] != 0xa0) {
			return -EPROTO;
		}
		if (transfer.sent > current(&box)->size) {
			return bt_rfcomm_dlc_disconnect(d);
		}
		transfer.sent++;
		out[0] = 0x81;
		return transmit(d, out, 3);
	} else if (packet[0] != 0x90) {
		return -EPROTO;
	}
	unsigned len = opp_next(&transfer, current(&box), out);
	return transmit(d, out, len);
}
static int receive_frame(struct bt_rfcomm_dlc *d, struct net_buf *b)
{
	k_mutex_lock(&files, K_FOREVER);
	for (unsigned i = 0; i < b->len; i++) {
		if (used >= sizeof(packet)) {
			last = -EMSGSIZE;
			break;
		}
		packet[used++] = b->data[i];
		if (used < 3) {
			continue;
		}
		unsigned n = be16(packet + 1);
		if (n < 3 || n > OPP_MTU) {
			last = -EMSGSIZE;
			break;
		}
		if (n == used) {
			last = handle_packet(d);
			used = 0;
			if (last) {
				break;
			}
		}
	}
	if (last) {
		bt_rfcomm_dlc_disconnect(d);
	}
	k_mutex_unlock(&files);
	return 0;
}
static void dlc_close(struct bt_rfcomm_dlc *d)
{
	k_mutex_lock(&files, K_FOREVER);
	if (owner) {
		bt_conn_disconnect(owner, BT_HCI_ERR_REMOTE_USER_TERM_CONN);
	}
	k_mutex_unlock(&files);
}
static struct bt_rfcomm_dlc_ops ops = {
	.recv = receive_frame, .connected = dlc_open, .disconnected = dlc_close};
static struct bt_rfcomm_dlc dlc = {
	.ops = &ops, .mtu = OPP_MTU, .required_sec_level = BT_SECURITY_L3};
static int accept_opp(struct bt_conn *c, struct bt_rfcomm_server *server,
		      struct bt_rfcomm_dlc **result)
{
	if (atomic_get(&mode) != RECEIVE || owner != c || dlc.session) {
		return -EACCES;
	}
	*result = &dlc;
	return 0;
}
static struct bt_rfcomm_server listener = {.channel = 9, .accept = accept_opp};
static enum bt_br_conn_req_rsp accept_br(const bt_addr_t *addr, uint32_t cod)
{
	return atomic_get(&mode) == RECEIVE && !owner ? BT_BR_CONN_REQ_ACCEPT_PERIPHERAL
						      : BT_BR_CONN_REQ_REJECT_SECURITY;
}
static int listen_opp(void)
{
	static bool registered, record;
	int rc;
	if (!registered) {
		rc = bt_rfcomm_server_register(&listener);
		if (rc) {
			return rc;
		}
		registered = true;
	}
	if (!record) {
		rc = bt_sdp_register_service(&service);
		if (rc) {
			return rc;
		}
		record = true;
	}
	rc = bt_br_set_connectable(true, accept_br);
	if (rc) {
		return rc;
	}
	rc = bt_br_set_discoverable(true, false);
	if (rc) {
		bt_br_set_connectable(false, NULL);
	}
	return rc;
}
