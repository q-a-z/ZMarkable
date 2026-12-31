#include <zephyr/kernel.h>
/* Included in the build-local copy of the upstream iUART implementation.
 * NXP H:4 switches between boot-loader and HCI rates with RX IRQ masked. */
static int radio_uart_configure(const struct device *dev, const struct uart_config *cfg)
{
	const struct mcux_iuart_config *cc = dev->config;
	UART_Type *base = get_base(dev);
	uint32_t hz = 0;
	if (!cfg->baudrate || cfg->data_bits != UART_CFG_DATA_BITS_8 ||
	    cfg->stop_bits != UART_CFG_STOP_BITS_1 || cfg->parity != UART_CFG_PARITY_NONE ||
	    (cfg->flow_ctrl != UART_CFG_FLOW_CTRL_NONE &&
	     cfg->flow_ctrl != UART_CFG_FLOW_CTRL_RTS_CTS)) {
		return -ENOTSUP;
	}
	if (clock_control_get_rate(cc->clock_dev, cc->clock_subsys, &hz) || !hz) {
		return -EIO;
	}
	/* uart_poll_out only places the final byte into the TX FIFO.
	 * Wait for the stop bit of CMD5 before changing the divisor. */
	if (!WAIT_FOR(UART_GetStatusFlag(base, kUART_TxCompleteFlag), 20000, k_busy_wait(2))) {
		return -ETIMEDOUT;
	}
	if (UART_SetBaudRate(base, cfg->baudrate, hz) != kStatus_Success) {
		return -EINVAL;
	}
	UART_SetRxRTSWatermark(base, 20);
	uint32_t ctrl =
		base->UCR2 & ~(UART_UCR2_IRTS_MASK | UART_UCR2_CTSC_MASK | UART_UCR2_CTS_MASK);
	base->UCR2 = ctrl | (cfg->flow_ctrl == UART_CFG_FLOW_CTRL_RTS_CTS
				     ? UART_UCR2_CTSC_MASK
				     : (UART_UCR2_IRTS_MASK | UART_UCR2_CTS_MASK));
	return 0;
}
static int radio_line_set(const struct device *dev, uint32_t ctrl, uint32_t val)
{
	if (ctrl != UART_LINE_CTRL_RTS) {
		return -ENOTSUP;
	}
	UART_Type *base = get_base(dev);
	base->UCR2 = (base->UCR2 & ~(UART_UCR2_CTSC_MASK | UART_UCR2_CTS_MASK)) |
		     (val ? UART_UCR2_CTS_MASK : 0);
	return 0;
}
