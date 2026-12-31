// Access the frontlight/accelerometer side of the I2C mux only under
// the same lock as the CTN730 and Elan SPI pin transitions.
static atomic_t angle_samples, angle_x, angle_y, angle_z, angle_rc, angle_on;
static atomic_t touch_packets, quick_count, light_level, rotation_state;
void touch_opened(void)
{
	atomic_inc(&quick_count);
}
int touch_light(int level)
{
	if (level < 0 || level > 10) {
		return -EINVAL;
	}
	int rc = k_mutex_lock(&ferrari_gpio5_bus, K_MSEC(15));
	if (rc) {
		return rc;
	}
	rc = gpio_pin_set_raw(nfc, SELECT_NFC, 0);
	// AW99703. Preserve bootloader channel and current limits.
	uint16_t value = 2047 * level / 10;
	if (!rc && !level) {
		rc = i2c_reg_write_byte(i2c, 0x36, 0x02, 0x10);
	}
	if (!rc) {
		rc = i2c_reg_write_byte(i2c, 0x36, 0x06, value & 7);
	}
	if (!rc) {
		rc = i2c_reg_write_byte(i2c, 0x36, 0x07, value >> 3);
	}
	if (!rc && level) {
		rc = i2c_reg_write_byte(i2c, 0x36, 0x02, 0x11);
	}
	k_mutex_unlock(&ferrari_gpio5_bus);
	if (!rc) {
		atomic_set(&light_level, level);
	}
	return rc;
}
#ifdef FERRARI_READER
static uint8_t turned[1620 * 2160];
uint8_t *sleep_buffer(void) {return turned;}
void touch_rotate(uint8_t *image, int dir)
{
	if (!dir) {
		return;
	}
	if (dir == 2) {
		for (unsigned i = 0; i < sizeof(turned); i++) {
			turned[i] = image[sizeof(turned) - 1 - i];
		}
	} else {
		memset(turned, 0, sizeof(turned));
		for (int y = 0; y < 1215; y++) {
			for (int x = 0; x < 1620; x++) {
				int a = y * 4 / 3, b = x * 4 / 3;
				turned[(y + 472) * 1620 + x] =
					dir == 1 ? image[(2159 - b) * 1620 + a]
						 : image[b * 1620 + 1619 - a];
			}
		}
	}
	memcpy(image, turned, sizeof(turned));
}
static bool enabled;
static int read_angle(int on)
{
	if (!on && !enabled) {
		return 0;
	}
	int rc = k_mutex_lock(&ferrari_gpio5_bus, K_MSEC(10));
	if (rc) {
		return rc;
	}
	rc = gpio_pin_set_raw(nfc, SELECT_NFC, 0);
	uint8_t id = 0, data[6];
	if (!rc && !enabled) {
		rc = i2c_reg_read_byte(i2c, 0x19, 0x0f, &id);
		if (!rc && id != 0x44) {
			rc = -ENODEV;
		}
	}
	if (!rc && enabled != !!on) {
		rc = i2c_reg_write_byte(i2c, 0x19, 0x20, on ? 0x20 : 0);
		if (!rc) {
			enabled = !!on;
			atomic_set(&angle_on, on);
		}
		k_mutex_unlock(&ferrari_gpio5_bus);
		return rc ? rc : 4;
	}
	if (!rc) {
		rc = i2c_burst_read(i2c, 0x19, 0x28, data, sizeof(data));
	}
	k_mutex_unlock(&ferrari_gpio5_bus);
	if (rc) {
		return rc;
	}
	int x = (int16_t)sys_get_le16(data + 2), y = (int16_t)sys_get_le16(data);
	atomic_inc(&angle_samples);
	atomic_set(&angle_x, x);
	atomic_set(&angle_y, y);
	atomic_set(&angle_z, (int16_t)sys_get_le16(data + 4));
	if (abs(x) > 12000 && abs(y) < 8500) {
		return x > 0 ? 1 : 3;
	}
	if (abs(y) > 12000 && abs(x) < 8500) {
		return y > 0 ? 0 : 2;
	}
	return 4;
}
#else
uint8_t *sleep_buffer(void) {return NULL;}
void touch_rotate(uint8_t *image, int dir)
{
}
static int read_angle(int on)
{
	return -ENOTSUP;
}
#endif
void touch_orientation(int value)
{
	atomic_set(&rotation_state, value);
}

int touch_angle(int on)
{
	int rc = read_angle(on);
	atomic_set(&angle_rc, rc);
	return rc;
}
