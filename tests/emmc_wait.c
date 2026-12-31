#include <stdint.h>
#include <stdbool.h>
#include <errno.h>
#include <assert.h>
#include <stdio.h>
static uint32_t host, status, cmd, irq, state, ack;
static int64_t now, ready_at;
static int64_t k_uptime_get(void) {return now++;}
static void k_msleep(int n) {now+=n;}
static uint32_t sys_read32(uint32_t off) {
	if(off == 12) return cmd<<24;
	if(off == 0x24) return now<ready_at ? state : 0;
	assert(off==0x30);
	return now<ready_at ? 0 : irq;
}
static void sys_write32(uint32_t mask,uint32_t off) {
	assert(off==0x30); ack=mask;
}
#include "../app/src/emmc_wait.inc"
int main(void) {
	cmd=17; ready_at=101; irq=32;
	assert(wait_irq(32)==0 && late_irqs==1 && ack==32);
	cmd=24; ready_at=now+350; irq=2;
	assert(!wait_irq(2) && longest_write_ms>=349 && ack==2);
	ack=0; ready_at=now+2000;
	assert(wait_irq(2)==-ETIMEDOUT && !ack && fault_cmd==24 && fault_mask==2);
	ready_at=now; irq=2|0x10000;
	assert(wait_irq(2)==-EIO && !ack && fault_irq==irq);
	state=6; ready_at=now+2;
	assert(!wait_idle(7,100,-EBUSY) && !slow_waits);
	ready_at=now+5;
	assert(!wait_idle(7,100,-EBUSY));
	ready_at=now+500;
	assert(wait_idle(7,100,-EBUSY)==-EBUSY && fault_state==6);
	assert(disk_faults==3 && slow_waits==2);
	puts("eMMC deadline, program busy, IRQ error, inhibit OK");
}
