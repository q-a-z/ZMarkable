// Called under disk_lock. Status is latched until acknowledged. A thread
// can be descheduled between sampling the controller and reading uptime.
static uint32_t late_irqs, idle_waits, slow_waits, disk_faults, fault_irq, fault_state;
static uint32_t fault_cmd, fault_mask, longest_write_ms;
static int fault_rc;
static int host_fault(int rc, uint32_t mask)
{
	disk_faults++;
	fault_rc = rc;
	fault_cmd = sys_read32(host + 12) >> 24;
	fault_state = sys_read32(host + 0x24);
	fault_irq = sys_read32(host + 0x30);
	fault_mask = mask;
	return rc;
}

static int wait_idle(uint32_t bits, int ms, int error)
{
	if (!(sys_read32(host + 0x24) & bits)) return 0;
	idle_waits++;
	// CMD6 usually releases the lines within microseconds. Avoid adding
	// a scheduler tick to every partition switch on that common path.
	int64_t start = k_uptime_get();
	int64_t end = start + ms;
	bool sleeping = false;
	for (;;) {
		if (!(sys_read32(host + 0x24) & bits)) return 0;
		int64_t now = k_uptime_get();
		if (now >= end) break;
		if (now - start >= 2) {
			if (!sleeping) slow_waits++;
			sleeping = true;
			k_msleep(1);
		}
	}
	return (sys_read32(host + 0x24) & bits) ? host_fault(error, 0) : 0;
}

static int wait_irq(uint32_t mask)
{
	// A single-block write may still be programming after the FIFO drained.
	bool programming = mask == 2 && (sys_read32(host + 12) >> 24) == 24;
	int64_t start = k_uptime_get();
	int64_t end = start + (programming ? 1000 : 100);
	bool final = false;
	for (;;) {
		status = sys_read32(host + 0x30);
		if (status & 0x117f0000) return host_fault(-EIO, mask);
		if (status & mask) {
			sys_write32(mask, host + 0x30);
			if (final) late_irqs++;
			if (programming) {
				uint32_t elapsed = k_uptime_get() - start;
				if (elapsed > longest_write_ms) longest_write_ms = elapsed;
			}
			return 0;
		}
		if (final) return host_fault(-ETIMEDOUT, mask);
		int64_t now = k_uptime_get();
		final = now >= end;
		if (!final && programming && now - start >= 2) k_msleep(1);
	}
}
