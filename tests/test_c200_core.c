#include "c200_controls.h"
#include "c200_fov.h"
#include "c200_json.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static void test_find_control(void)
{
	size_t count = 0;
	const struct c200_control_info *controls = c200_all_controls(&count);
	size_t i = 0;

	assert(count == 21);
	for (i = 0; i < count; ++i) {
		assert(c200_find_control(controls[i].name) == &controls[i]);
	}

	assert(c200_find_control("HDR") == c200_find_control("hdr"));
	assert(c200_find_control("banana") == NULL);
}

static void test_parse_bool(void)
{
	bool value = false;

	assert(c200_parse_bool("on", &value) && value);
	assert(c200_parse_bool("TRUE", &value) && value);
	assert(c200_parse_bool("1", &value) && value);
	assert(c200_parse_bool("off", &value) && !value);
	assert(c200_parse_bool("No", &value) && !value);
	assert(!c200_parse_bool("maybe", &value));
	assert(!c200_parse_bool(NULL, &value));
	assert(strcmp(c200_format_bool(true), "on") == 0);
	assert(strcmp(c200_format_bool(false), "off") == 0);
}

static void test_fov_presets(void)
{
	size_t count = 0;
	const struct c200_fov_preset *presets = c200_fov_presets(&count);
	uint16_t value = 0;
	size_t i = 0;

	assert(count == 3);
	for (i = 0; i < count; ++i) {
		assert(c200_fov_parse_value(presets[i].name, &value));
		assert(value == presets[i].value);
	}
}

static void assert_json_string(const char *input, const char *expected)
{
	char buffer[128] = {0};
	FILE *file = tmpfile();

	assert(file != NULL);
	c200_json_write_string(file, input);
	rewind(file);
	assert(fgets(buffer, sizeof(buffer), file) != NULL);
	fclose(file);
	assert(strcmp(buffer, expected) == 0);
}

static void test_json_string(void)
{
	assert_json_string("50 Hz", "\"50 Hz\"");
	assert_json_string("a\"b\\c", "\"a\\\"b\\\\c\"");
	assert_json_string("tab\there", "\"tab\\there\"");
	assert_json_string("\x01", "\"\\u0001\"");
	assert_json_string(NULL, "\"\"");
}

int main(void)
{
	test_find_control();
	test_parse_bool();
	test_fov_presets();
	test_json_string();
	return 0;
}
