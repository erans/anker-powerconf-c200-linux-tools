#include "c200_fov.h"
#include "c200_vendor.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

int c200_fov_get(int fd, uint16_t *value)
{
	uint8_t payload[C200_FOV_PAYLOAD_SIZE];
	uint16_t size = 0;

	if (value == NULL) {
		errno = EINVAL;
		return -1;
	}

	if (c200_vendor_get_payload(fd, C200_FOV_SELECTOR, payload, &size) < 0) {
		return -1;
	}

	*value = c200_fov_decode_payload(payload);
	return 0;
}

int c200_fov_set(int fd, uint16_t value)
{
	uint8_t payload[C200_FOV_PAYLOAD_SIZE];
	uint16_t size = 0;

	if (c200_vendor_get_payload(fd, C200_FOV_SELECTOR, payload, &size) < 0) {
		return -1;
	}

	/* FOV and microphone pickup share selector 0x10; keep the pickup bytes. */
	c200_fov_encode_set_payload(payload, value);
	return c200_vendor_set_payload(fd, C200_FOV_SELECTOR, payload, size);
}

void c200_fov_encode_set_payload(uint8_t payload[C200_FOV_PAYLOAD_SIZE], uint16_t value)
{
	payload[0] = 0x00;
	payload[1] = 0x01;
	payload[2] = value & 0xff;
	payload[3] = value >> 8;
	payload[4] = 0x00;
}

uint16_t c200_fov_decode_payload(const uint8_t payload[C200_FOV_PAYLOAD_SIZE])
{
	return (uint16_t)payload[2] | ((uint16_t)payload[3] << 8);
}

bool c200_fov_parse_value(const char *text, uint16_t *value)
{
	char *end = NULL;
	unsigned long parsed = 0;

	if (text == NULL || value == NULL) {
		return false;
	}

	if (strcasecmp(text, "narrow") == 0) {
		*value = 65;
		return true;
	}

	if (strcasecmp(text, "medium") == 0) {
		*value = 78;
		return true;
	}

	if (strcasecmp(text, "wide") == 0) {
		*value = 95;
		return true;
	}

	errno = 0;
	parsed = strtoul(text, &end, 10);
	if (errno != 0 || end == text || *end != '\0' || parsed > UINT16_MAX) {
		return false;
	}

	*value = (uint16_t)parsed;
	return true;
}

const char *c200_fov_describe_value(uint16_t value)
{
	static char buffer[32];

	switch (value) {
	case 65:
		return "65 (narrow)";
	case 78:
		return "78 (medium)";
	case 95:
		return "95 (wide)";
	default:
		snprintf(buffer, sizeof(buffer), "%u", value);
		return buffer;
	}
}

static int c200_pickup_read_payload(int fd, uint8_t payload[C200_FOV_PAYLOAD_SIZE], uint16_t *size)
{
	if (c200_vendor_get_payload(fd, C200_FOV_SELECTOR, payload, size) < 0) {
		return -1;
	}

	if (*size < C200_PICKUP_OFFSET + 2) {
		errno = EMSGSIZE;
		return -1;
	}

	return 0;
}

int c200_pickup_get(int fd, uint16_t *value)
{
	uint8_t payload[C200_FOV_PAYLOAD_SIZE];
	uint16_t size = 0;

	if (value == NULL) {
		errno = EINVAL;
		return -1;
	}

	if (c200_pickup_read_payload(fd, payload, &size) < 0) {
		return -1;
	}

	*value = c200_pickup_decode_payload(payload);
	return 0;
}

int c200_pickup_set(int fd, uint16_t value)
{
	uint8_t payload[C200_FOV_PAYLOAD_SIZE];
	uint16_t size = 0;

	if (c200_pickup_read_payload(fd, payload, &size) < 0) {
		return -1;
	}

	c200_pickup_encode_payload(payload, value);
	return c200_vendor_set_payload(fd, C200_FOV_SELECTOR, payload, size);
}

uint16_t c200_pickup_decode_payload(const uint8_t payload[C200_FOV_PAYLOAD_SIZE])
{
	return (uint16_t)payload[C200_PICKUP_OFFSET] | ((uint16_t)payload[C200_PICKUP_OFFSET + 1] << 8);
}

void c200_pickup_encode_payload(uint8_t payload[C200_FOV_PAYLOAD_SIZE], uint16_t value)
{
	payload[C200_PICKUP_OFFSET] = value & 0xff;
	payload[C200_PICKUP_OFFSET + 1] = value >> 8;
}

bool c200_pickup_parse_value(const char *text, uint16_t *value)
{
	char *end = NULL;
	unsigned long parsed = 0;

	if (text == NULL || value == NULL) {
		return false;
	}

	if (strcasecmp(text, "directional") == 0) {
		*value = 90;
		return true;
	}

	if (strcasecmp(text, "omnidirectional") == 0 || strcasecmp(text, "omni") == 0) {
		*value = 0;
		return true;
	}

	errno = 0;
	parsed = strtoul(text, &end, 10);
	if (errno != 0 || end == text || *end != '\0' || parsed > UINT16_MAX) {
		return false;
	}

	*value = parsed == 360 ? 0 : (uint16_t)parsed;
	return true;
}

const char *c200_pickup_describe_value(uint16_t value)
{
	static char buffer[32];

	switch (value) {
	case 0:
	case 360:
		return "360 (omnidirectional)";
	case 90:
		return "90 (directional)";
	default:
		snprintf(buffer, sizeof(buffer), "%u", value);
		return buffer;
	}
}
