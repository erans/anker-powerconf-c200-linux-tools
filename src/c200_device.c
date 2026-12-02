#define _POSIX_C_SOURCE 200809L

#include "c200_device.h"

#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define SYSFS_VIDEO_DIR "/sys/class/video4linux"

static int read_sysfs_line(int number, const char *attribute, char *buffer, size_t size)
{
	char path[128];
	FILE *file = NULL;
	size_t length = 0;

	snprintf(path, sizeof(path), SYSFS_VIDEO_DIR "/video%d/%s", number, attribute);
	file = fopen(path, "r");
	if (file == NULL) {
		return -1;
	}

	if (fgets(buffer, (int)size, file) == NULL) {
		fclose(file);
		return -1;
	}
	fclose(file);

	length = strlen(buffer);
	while (length > 0 && (buffer[length - 1] == '\n' || buffer[length - 1] == '\r')) {
		buffer[--length] = '\0';
	}

	return 0;
}

static int read_sysfs_number(int number, const char *attribute, int base, long *value)
{
	char buffer[32];
	char *end = NULL;

	if (read_sysfs_line(number, attribute, buffer, sizeof(buffer)) < 0) {
		return -1;
	}

	*value = strtol(buffer, &end, base);
	return end == buffer ? -1 : 0;
}

static int is_c200_control_node(int number)
{
	long index = 0;
	long vendor = 0;
	long product = 0;

	/* "device" links to the USB interface; its parent is the USB device. */
	if (read_sysfs_number(number, "index", 10, &index) < 0 || index != 0) {
		return 0;
	}

	if (read_sysfs_number(number, "device/../idVendor", 16, &vendor) < 0 ||
	    read_sysfs_number(number, "device/../idProduct", 16, &product) < 0) {
		return 0;
	}

	return vendor == C200_USB_VENDOR_ID && product == C200_USB_PRODUCT_ID;
}

static int compare_ints(const void *a, const void *b)
{
	return *(const int *)a - *(const int *)b;
}

size_t c200_list_devices(struct c200_device_entry *entries, size_t max)
{
	int numbers[256];
	size_t number_count = 0;
	size_t found = 0;
	size_t i = 0;
	DIR *dir = opendir(SYSFS_VIDEO_DIR);
	struct dirent *item = NULL;

	if (dir == NULL) {
		return 0;
	}

	while ((item = readdir(dir)) != NULL && number_count < sizeof(numbers) / sizeof(numbers[0])) {
		int number = 0;
		char trailing = '\0';

		if (sscanf(item->d_name, "video%d%c", &number, &trailing) == 1) {
			numbers[number_count++] = number;
		}
	}
	closedir(dir);

	qsort(numbers, number_count, sizeof(numbers[0]), compare_ints);

	for (i = 0; i < number_count; ++i) {
		if (!is_c200_control_node(numbers[i])) {
			continue;
		}

		if (entries != NULL && found < max) {
			snprintf(entries[found].path, sizeof(entries[found].path), "/dev/video%d", numbers[i]);
			if (read_sysfs_line(numbers[i], "name", entries[found].name, sizeof(entries[found].name)) < 0) {
				entries[found].name[0] = '\0';
			}
		}
		++found;
	}

	return found;
}
