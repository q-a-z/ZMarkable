// Use the idle index buffer only during large GETs. No changes to work.tail
// until the entire object has been received and verified from disk.
#define CHUNK 32768u
static uint32_t stream_pos, stream_fill;
static int stream_chunk(const uint8_t *p, size_t n, bool final)
{
	if (!stream_pos) {
		return -EPERM;
	}
	while (n) {
		size_t take = MIN(n, CHUNK - stream_fill);
		memcpy(buf + stream_fill, p, take);
		stream_fill += take;
		p += take;
		n -= take;
		if (stream_fill == CHUNK) {
			TRY(cloud_io(stream_pos, buf, stream_fill, true));
			stream_pos += stream_fill;
			stream_fill = 0;
			stream_pause();
		}
	}
	if (final && stream_fill) {
		TRY(cloud_io(stream_pos, buf, stream_fill, true));
		stream_pos += stream_fill;
		stream_fill = 0;
	}
	return 0;
}
