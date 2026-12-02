#include "c200_controls.h"
#include "c200_device.h"
#include "c200_fov.h"
#include "c200_json.h"
#include "c200_vendor.h"

#include <errno.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <linux/videodev2.h>
#include <sys/ioctl.h>
#include <unistd.h>

static void usage(FILE *stream, const char *argv0)
{
	fprintf(stream, "Usage: %s [options] list-controls\n", argv0);
	fprintf(stream, "       %s [options] list-devices\n", argv0);
	fprintf(stream, "       %s [options] dump\n", argv0);
	fprintf(stream, "       %s [options] get <control>\n", argv0);
	fprintf(stream, "       %s [options] set <control> <value>\n", argv0);
	fprintf(stream, "Options:\n");
	fprintf(stream, "       --device /dev/videoN   use this node instead of the first C200 found\n");
	fprintf(stream, "       --json                 machine-readable output (dump always prints JSON)\n");
	fprintf(stream, "Compatibility aliases:\n");
	fprintf(stream, "       %s [options] get-fov\n", argv0);
	fprintf(stream, "       %s [options] set-fov <65|78|95|narrow|medium|wide|raw>\n", argv0);
}

static int open_device(const char *path, int flags)
{
	int fd = open(path, flags);

	if (fd < 0) {
		fprintf(stderr, "failed to open %s: %s\n", path, strerror(errno));
	}

	return fd;
}

static int v4l2_get_value(int fd, uint32_t id, int32_t *value)
{
	struct v4l2_control control = {.id = id};

	if (value == NULL) {
		errno = EINVAL;
		return -1;
	}

	if (ioctl(fd, VIDIOC_G_CTRL, &control) < 0) {
		return -1;
	}

	*value = control.value;
	return 0;
}

static int v4l2_set_value(int fd, uint32_t id, int32_t value)
{
	struct v4l2_control control = {.id = id, .value = value};

	return ioctl(fd, VIDIOC_S_CTRL, &control);
}

static int parse_i32(const char *text, int32_t *value)
{
	char *end = NULL;
	long parsed = 0;

	if (text == NULL || value == NULL) {
		return -1;
	}

	errno = 0;
	parsed = strtol(text, &end, 10);
	if (errno != 0 || end == text || *end != '\0') {
		errno = EINVAL;
		return -1;
	}

	*value = (int32_t)parsed;
	return 0;
}

static int handle_get_control(int fd, const struct c200_control_info *control)
{
	bool bool_value = false;
	uint8_t u8_value = 0;
	uint16_t u16_value = 0;
	int32_t v4l2_value = 0;

	switch (control->kind) {
	case C200_CONTROL_KIND_VENDOR_BOOL:
		if (c200_vendor_get_bool(fd, (uint8_t)control->id, &bool_value) < 0) {
			return -1;
		}
		printf("%s\n", c200_format_bool(bool_value));
		return 0;
	case C200_CONTROL_KIND_VENDOR_U8:
		if (c200_vendor_get_u8(fd, (uint8_t)control->id, &u8_value) < 0) {
			return -1;
		}
		printf("%u\n", u8_value);
		return 0;
	case C200_CONTROL_KIND_VENDOR_FOV:
		if (c200_fov_get(fd, &u16_value) < 0) {
			return -1;
		}
		printf("%s\n", c200_fov_describe_value(u16_value));
		return 0;
	case C200_CONTROL_KIND_V4L2_BOOL:
		if (v4l2_get_value(fd, control->id, &v4l2_value) < 0) {
			return -1;
		}
		printf("%s\n", c200_format_bool(v4l2_value != 0));
		return 0;
	case C200_CONTROL_KIND_V4L2_INT:
	case C200_CONTROL_KIND_V4L2_MENU:
		if (v4l2_get_value(fd, control->id, &v4l2_value) < 0) {
			return -1;
		}
		printf("%d\n", v4l2_value);
		return 0;
	}

	errno = EINVAL;
	return -1;
}

static int handle_set_control(int fd, const struct c200_control_info *control, const char *value_text)
{
	bool bool_value = false;
	uint8_t u8_value = 0;
	uint16_t u16_value = 0;
	int32_t v4l2_value = 0;

	switch (control->kind) {
	case C200_CONTROL_KIND_VENDOR_BOOL:
		if (!c200_parse_bool(value_text, &bool_value)) {
			errno = EINVAL;
			return -1;
		}
		return c200_vendor_set_bool(fd, (uint8_t)control->id, bool_value);
	case C200_CONTROL_KIND_VENDOR_U8:
		if (parse_i32(value_text, &v4l2_value) < 0 || v4l2_value < 0 || v4l2_value > 255) {
			errno = EINVAL;
			return -1;
		}
		u8_value = (uint8_t)v4l2_value;
		return c200_vendor_set_u8(fd, (uint8_t)control->id, u8_value);
	case C200_CONTROL_KIND_VENDOR_FOV:
		if (!c200_fov_parse_value(value_text, &u16_value)) {
			errno = EINVAL;
			return -1;
		}
		return c200_fov_set(fd, u16_value);
	case C200_CONTROL_KIND_V4L2_BOOL:
		if (!c200_parse_bool(value_text, &bool_value)) {
			errno = EINVAL;
			return -1;
		}
		return v4l2_set_value(fd, control->id, bool_value ? 1 : 0);
	case C200_CONTROL_KIND_V4L2_INT:
	case C200_CONTROL_KIND_V4L2_MENU:
		if (parse_i32(value_text, &v4l2_value) < 0) {
			errno = EINVAL;
			return -1;
		}
		return v4l2_set_value(fd, control->id, v4l2_value);
	}

	errno = EINVAL;
	return -1;
}

static int read_control_value(int fd, const struct c200_control_info *control, int32_t *value)
{
	bool bool_value = false;
	uint8_t u8_value = 0;
	uint16_t u16_value = 0;

	switch (control->kind) {
	case C200_CONTROL_KIND_VENDOR_BOOL:
		if (c200_vendor_get_bool(fd, (uint8_t)control->id, &bool_value) < 0) {
			return -1;
		}
		*value = bool_value ? 1 : 0;
		return 0;
	case C200_CONTROL_KIND_VENDOR_U8:
		if (c200_vendor_get_u8(fd, (uint8_t)control->id, &u8_value) < 0) {
			return -1;
		}
		*value = u8_value;
		return 0;
	case C200_CONTROL_KIND_VENDOR_FOV:
		if (c200_fov_get(fd, &u16_value) < 0) {
			return -1;
		}
		*value = u16_value;
		return 0;
	case C200_CONTROL_KIND_V4L2_BOOL:
	case C200_CONTROL_KIND_V4L2_INT:
	case C200_CONTROL_KIND_V4L2_MENU:
		return v4l2_get_value(fd, control->id, value);
	}

	errno = EINVAL;
	return -1;
}

static bool control_is_vendor(const struct c200_control_info *control)
{
	return control->kind == C200_CONTROL_KIND_VENDOR_BOOL ||
	       control->kind == C200_CONTROL_KIND_VENDOR_U8 ||
	       control->kind == C200_CONTROL_KIND_VENDOR_FOV;
}

static bool control_is_bool(const struct c200_control_info *control)
{
	return control->kind == C200_CONTROL_KIND_VENDOR_BOOL || control->kind == C200_CONTROL_KIND_V4L2_BOOL;
}

static void json_write_value(const struct c200_control_info *control, int32_t value)
{
	if (control_is_bool(control)) {
		printf("%s", value != 0 ? "true" : "false");
	} else {
		printf("%d", value);
	}
}

static void json_write_v4l2_menu(int fd, const struct v4l2_queryctrl *query)
{
	struct v4l2_querymenu item;
	int32_t index = 0;
	bool first = true;

	printf(",\"choices\":[");
	for (index = query->minimum; index <= query->maximum; ++index) {
		memset(&item, 0, sizeof(item));
		item.id = query->id;
		item.index = (uint32_t)index;
		if (ioctl(fd, VIDIOC_QUERYMENU, &item) < 0) {
			continue;
		}

		printf("%s{\"value\":%d,\"label\":", first ? "" : ",", index);
		c200_json_write_string(stdout, (const char *)item.name);
		printf("}");
		first = false;
	}
	printf("]");
}

static void json_write_fov_choices(void)
{
	size_t count = 0;
	size_t i = 0;
	const struct c200_fov_preset *presets = c200_fov_presets(&count);

	printf(",\"choices\":[");
	for (i = 0; i < count; ++i) {
		printf("%s{\"value\":%u,\"label\":", i == 0 ? "" : ",", presets[i].value);
		c200_json_write_string(stdout, presets[i].name);
		printf("}");
	}
	printf("]");
}

/*
 * A control is reported as unavailable, instead of failing the whole dump,
 * when the device does not answer for it: firmware revisions differ.
 */
static void json_write_control(int fd, const struct c200_control_info *control)
{
	struct v4l2_queryctrl query;
	int32_t value = 0;
	bool available = true;
	const char *type = "int";

	memset(&query, 0, sizeof(query));
	if (!control_is_vendor(control)) {
		query.id = control->id;
		if (ioctl(fd, VIDIOC_QUERYCTRL, &query) < 0 || (query.flags & V4L2_CTRL_FLAG_DISABLED) != 0) {
			available = false;
		}
	}

	if (available && read_control_value(fd, control, &value) < 0) {
		available = false;
	}

	if (control_is_bool(control)) {
		type = "bool";
	} else if (control->kind == C200_CONTROL_KIND_VENDOR_FOV || control->kind == C200_CONTROL_KIND_V4L2_MENU) {
		type = "choice";
	}

	printf("{\"name\":");
	c200_json_write_string(stdout, control->name);
	printf(",\"source\":\"%s\",\"type\":\"%s\",\"description\":", control_is_vendor(control) ? "vendor" : "v4l2", type);
	c200_json_write_string(stdout, control->description);
	printf(",\"available\":%s", available ? "true" : "false");

	if (!available) {
		printf("}");
		return;
	}

	printf(",\"value\":");
	json_write_value(control, value);

	switch (control->kind) {
	case C200_CONTROL_KIND_VENDOR_BOOL:
		break;
	case C200_CONTROL_KIND_VENDOR_U8:
		printf(",\"min\":0,\"max\":255,\"step\":1");
		break;
	case C200_CONTROL_KIND_VENDOR_FOV:
		json_write_fov_choices();
		break;
	case C200_CONTROL_KIND_V4L2_INT:
		printf(",\"min\":%d,\"max\":%d,\"step\":%d", query.minimum, query.maximum, query.step);
		break;
	case C200_CONTROL_KIND_V4L2_MENU:
		json_write_v4l2_menu(fd, &query);
		break;
	case C200_CONTROL_KIND_V4L2_BOOL:
		break;
	}

	if (!control_is_vendor(control)) {
		printf(",\"default\":");
		json_write_value(control, query.default_value);
		printf(",\"inactive\":%s", (query.flags & V4L2_CTRL_FLAG_INACTIVE) != 0 ? "true" : "false");
	}

	printf("}");
}

static void json_dump(int fd, const char *device)
{
	size_t count = 0;
	size_t i = 0;
	const struct c200_control_info *controls = c200_all_controls(&count);

	printf("{\"device\":");
	c200_json_write_string(stdout, device);
	printf(",\"controls\":[");
	for (i = 0; i < count; ++i) {
		if (i > 0) {
			printf(",");
		}
		json_write_control(fd, &controls[i]);
	}
	printf("]}\n");
}

static void list_devices(bool json)
{
	struct c200_device_entry entries[16];
	size_t max = sizeof(entries) / sizeof(entries[0]);
	size_t count = c200_list_devices(entries, max);
	size_t i = 0;

	if (count > max) {
		count = max;
	}

	if (json) {
		printf("[");
	}
	for (i = 0; i < count; ++i) {
		if (json) {
			printf("%s{\"path\":", i == 0 ? "" : ",");
			c200_json_write_string(stdout, entries[i].path);
			printf(",\"name\":");
			c200_json_write_string(stdout, entries[i].name);
			printf("}");
		} else {
			printf("%-16s %s\n", entries[i].path, entries[i].name);
		}
	}
	if (json) {
		printf("]\n");
	}
}

static void list_controls(void)
{
	size_t count = 0;
	size_t i = 0;
	const struct c200_control_info *controls = c200_all_controls(&count);

	for (i = 0; i < count; ++i) {
		printf("%-28s %s\n", controls[i].name, controls[i].description);
	}
}

int main(int argc, char **argv)
{
	static struct c200_device_entry detected;
	const char *device = NULL;
	const char *command = NULL;
	const struct c200_control_info *control = NULL;
	const char *control_name = "fov";
	const char *value_text = NULL;
	bool json = false;
	bool is_set = false;
	int argi = 1;
	int fd = -1;

	for (; argi < argc; ++argi) {
		if (strcmp(argv[argi], "--device") == 0) {
			if (argi + 1 >= argc) {
				usage(stderr, argv[0]);
				return 2;
			}
			device = argv[++argi];
		} else if (strcmp(argv[argi], "--json") == 0) {
			json = true;
		} else {
			break;
		}
	}

	if (argi >= argc) {
		usage(stderr, argv[0]);
		return 2;
	}

	command = argv[argi++];
	if (strcmp(command, "list-controls") == 0 || strcmp(command, "list-devices") == 0) {
		if (argi != argc) {
			usage(stderr, argv[0]);
			return 2;
		}

		if (strcmp(command, "list-controls") == 0) {
			list_controls();
		} else {
			list_devices(json);
		}
		return 0;
	}

	if (strcmp(command, "get-fov") == 0) {
		command = "get";
		control = c200_find_control("fov");
	} else if (strcmp(command, "set-fov") == 0) {
		command = "set";
		control = c200_find_control("fov");
	}

	if (strcmp(command, "dump") == 0) {
		if (argi != argc) {
			usage(stderr, argv[0]);
			return 2;
		}
	} else if (strcmp(command, "get") == 0 || strcmp(command, "set") == 0) {
		is_set = strcmp(command, "set") == 0;
		if (control == NULL) {
			if (argi >= argc) {
				usage(stderr, argv[0]);
				return 2;
			}
			control_name = argv[argi++];
			control = c200_find_control(control_name);
		}

		if (is_set) {
			if (argi >= argc) {
				usage(stderr, argv[0]);
				return 2;
			}
			value_text = argv[argi++];
		}

		if (argi != argc) {
			usage(stderr, argv[0]);
			return 2;
		}

		if (control == NULL) {
			fprintf(stderr, "unknown control: %s\n", control_name);
			return 2;
		}
	} else {
		usage(stderr, argv[0]);
		return 2;
	}

	/* Without --device use the first C200 found, else the historical default. */
	if (device == NULL) {
		device = c200_list_devices(&detected, 1) > 0 ? detected.path : "/dev/video0";
	}

	fd = open_device(device, O_RDWR);
	if (fd < 0) {
		return 1;
	}

	if (is_set && handle_set_control(fd, control, value_text) < 0) {
		fprintf(stderr, "failed to set %s on %s: %s\n", control->name, device, strerror(errno));
		close(fd);
		return 1;
	}

	if (control == NULL || (is_set && json)) {
		/* After a write the whole state is reported: other controls may have changed. */
		json_dump(fd, device);
	} else if (json) {
		json_write_control(fd, control);
		printf("\n");
	} else if (handle_get_control(fd, control) < 0) {
		if (is_set) {
			fprintf(stderr, "warning: set succeeded but readback for %s failed: %s\n", control->name, strerror(errno));
		} else {
			fprintf(stderr, "failed to read %s from %s: %s\n", control->name, device, strerror(errno));
		}
		close(fd);
		return 1;
	}

	close(fd);
	return 0;
}
