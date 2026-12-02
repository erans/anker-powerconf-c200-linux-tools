#ifndef C200_DEVICE_H
#define C200_DEVICE_H

#include <stddef.h>

#define C200_USB_VENDOR_ID 0x291a
#define C200_USB_PRODUCT_ID 0x3369

struct c200_device_entry {
	char path[32];
	char name[64];
};

/*
 * Finds the control nodes (video index 0) of every connected C200, ordered by
 * device number. Returns how many were found; at most max entries are stored.
 */
size_t c200_list_devices(struct c200_device_entry *entries, size_t max);

#endif
