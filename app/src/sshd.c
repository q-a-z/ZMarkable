// SPDX-License-Identifier: Apache-2.0
#include <zephyr/kernel.h>
#include <zephyr/net/net_if.h>
#include <zephyr/net/ssh/keygen.h>
#include <zephyr/net/ssh/server.h>
#include <zephyr/shell/shell.h>
#include <zephyr/shell/shell_ssh.h>
#include <zephyr/random/random.h>
#ifdef ZM_OWNER_PROFILE
#include "binding.h"
#include <string.h>
#else
#include "authorized.h"
#endif
#include "preferences.h"

#define USB_ADDRESS "169.254.11.99"
static atomic_t phase, result;
static char host_public[1024];
extern int radio_entropy_start(void);

#ifdef ZM_OWNER_PROFILE
#include "access.inc"
#endif
static K_MUTEX_DEFINE(ssh_gate);
static int start(void)
{
	struct net_if *link = net_if_lookup_by_dev(DEVICE_DT_GET(DT_NODELABEL(cdc_ecm_eth0)));
	struct net_in_addr ip, mask;
	atomic_set(&phase, 1);
	if (!link || net_addr_pton(NET_AF_INET, USB_ADDRESS, &ip) ||
	    net_addr_pton(NET_AF_INET, "255.255.0.0", &mask)) {
		return -ENODEV;
	}
	if (!net_if_ipv4_addr_add(link, &ip, NET_ADDR_MANUAL, 0)) {
		return -ENOMEM;
	}
	net_if_ipv4_set_netmask_by_addr(link, &ip, &mask);
	int rc = net_if_up(link);
	if (rc && rc != -EALREADY) {
		return rc;
	}
	atomic_set(&phase, 2);
	rc = radio_entropy_start();
	if (rc) {
		return rc;
	}
	uint8_t test[16];
	if (sys_csrand_get(test, sizeof(test))) {
		return -EIO;
	}
	atomic_set(&phase, 3);
	#ifdef ZM_OWNER_PROFILE
	size_t len = strnlen(zm_owner.pem, sizeof(zm_owner.pem));
	while(!prefs_state()) k_msleep(50);
	rc=access_load();
	if(rc)return rc;
	if (len == sizeof(zm_owner.pem)) return -EINVAL;
	if(len)rc = ssh_keygen_import(1, false, SSH_HOST_KEY_FORMAT_PEM, zm_owner.pem, len + 1);
	if(!rc&&policy.length)rc=ssh_keygen_import(2,false,SSH_HOST_KEY_FORMAT_DER,policy.der,policy.length);
#else
	rc = ssh_keygen_import(1, false, SSH_HOST_KEY_FORMAT_PEM, authorized, sizeof(authorized));
#endif
	if (rc) {
		return rc;
	}
	atomic_set(&phase, 4);
	rc = ssh_keygen(0, SSH_HOST_KEY_TYPE_RSA, 3072);
	if (rc) {
		return rc;
	}
	rc = ssh_keygen_export(0, false, SSH_HOST_KEY_FORMAT_PEM, host_public, sizeof(host_public));
	if (rc < 0) {
		return rc;
	}
	atomic_set(&phase, 5);
	return 0;
}
int ssh_state(void)
{
	return atomic_get(&result) ? -1 : atomic_get(&phase);
}
static int listen_ssh(bool on)
{
	int stage = atomic_get(&phase);
	if (stage < 5) {
		return -EAGAIN;
	}
	if (!on) {
		int rc = stage == 6 ? ssh_server_stop(ssh_server_instance(0)) : 0;
		if (!rc) {
			atomic_set(&phase, 7);
		}
		return rc;
	}
	if (stage == 6) {
		return 0;
	}
	int allowed[2]={1};int count=1;
	struct net_sockaddr_in addr = {.sin_family = NET_AF_INET,.sin_port=net_htons(CONFIG_SSH_PORT)};
	const char *user="zmarkable";
#ifdef ZM_OWNER_PROFILE
	count=0;
	if(zm_owner.pem[0]&&!policy.disable_owner)allowed[count++]=1;
	if(policy.length)allowed[count++]=2;
	if(!count){atomic_set(&phase,7);return 0;}
	user=policy.user;addr.sin_port=net_htons(policy.port);
	if(policy.usb_only&&net_addr_pton(NET_AF_INET,USB_ADDRESS,&addr.sin_addr))return -EINVAL;
#endif
	int rc = ssh_server_start(ssh_server_instance(0), (struct net_sockaddr *)&addr, 0,
				  user, NULL, allowed, count,
				  shell_sshd_event_callback, shell_sshd_transport_event_callback,
				  NULL);
	if (!rc) {
		atomic_set(&phase, 6);
	}
	return rc;
}
int ssh_control(bool on)
{
	k_mutex_lock(&ssh_gate,K_FOREVER);
	int rc=listen_ssh(on);
	if(atomic_get(&phase)>=5) atomic_set(&result,rc);
	k_mutex_unlock(&ssh_gate);
	return rc;
}
#ifdef ZM_OWNER_PROFILE
static int change_policy(void){
	bool replace=memcmp(policy.der,proposed.der,sizeof policy.der)!=0;
	int rc=listen_ssh(false);
	if(rc)return rc;
	if(replace){
		if(policy.length && (rc=ssh_keygen_free(2)))return rc;
		if(proposed.length)rc=ssh_keygen_import(2,false,SSH_HOST_KEY_FORMAT_DER,proposed.der,proposed.length);
	}
	bool imported=!rc && replace && proposed.length;
	if(!rc)rc=access_disk(&proposed,sizeof proposed,true);
	if(rc){
		if(imported)ssh_keygen_free(2);
		if(replace&&policy.length&&ssh_keygen_import(2,false,SSH_HOST_KEY_FORMAT_DER,policy.der,policy.length)){
			atomic_set(&phase,-1);return -EIO;
		}
		return rc;
	}
	policy=proposed;
	return 0;
}
#endif
static void boot(void *a, void *b, void *c)
{
	int rc = start();
	if (!rc) {
		if (atomic_get(&phase) == 5) rc = ssh_control(!prefs_value(11, 0));
	}
	atomic_set(&result, rc);
#ifdef ZM_OWNER_PROFILE
	if(rc&&atomic_get(&phase)<5)return;
	for(;;){
		k_sem_take(&access_work,K_FOREVER);
		k_mutex_lock(&ssh_gate,K_FOREVER);
		k_mutex_lock(&access_lock,K_FOREVER);
		last_change=change_policy();
		if(!last_change && expiry && policy.length && !memcmp(policy.fingerprint,incoming.fingerprint,44)){expiry=0;memset(&incoming,0,sizeof incoming);}
		int state=listen_ssh(!prefs_value(11,0));
		atomic_set(&result,state);
		if(!last_change)last_change=state;
		atomic_clear(&applying);atomic_inc(&access_rev);
		k_mutex_unlock(&access_lock);
		k_mutex_unlock(&ssh_gate);
	}
#endif
}
K_THREAD_DEFINE(zssh, 32768, boot, NULL, NULL, NULL, 14, 0, 2000);

static int status(const struct shell *sh, size_t n, char **v)
{
	int stage = atomic_get(&phase);
	int port=CONFIG_SSH_PORT;
#ifdef ZM_OWNER_PROFILE
	port=policy.port;
	shell_print(sh,"ssh owner=%d extra=%d usb_only=%d pending=%d change=%d",!!zm_owner.pem[0]&&!policy.disable_owner,!!policy.length,policy.usb_only,expiry!=0,last_change);
#endif
	shell_print(sh, "ssh stage=%d rc=%d usb=" USB_ADDRESS " port=%d", stage,
		    (int)atomic_get(&result), port);
	if (stage == 6 && n == 2 && !strcmp(v[1], "public")) {
		for (const char *p = host_public; *p;) {
			size_t len = strcspn(p, "\n");
			shell_print(sh, "%.*s", (int)len, p);
			/* Pace the CDC ACM console to avoid overflowing the TX FIFO. */
			k_msleep(30);
			p += len;
			if (*p) {
				p++;
			}
		}
	}
	return 0;
}
SHELL_CMD_ARG_REGISTER(sshd, NULL, "sshd [public]", status, 1, 1);
