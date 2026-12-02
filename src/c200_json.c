#include "c200_json.h"

void c200_json_write_string(FILE *stream, const char *text)
{
	const unsigned char *p = (const unsigned char *)(text != NULL ? text : "");

	fputc('"', stream);
	for (; *p != '\0'; ++p) {
		switch (*p) {
		case '"':
			fputs("\\\"", stream);
			break;
		case '\\':
			fputs("\\\\", stream);
			break;
		case '\n':
			fputs("\\n", stream);
			break;
		case '\r':
			fputs("\\r", stream);
			break;
		case '\t':
			fputs("\\t", stream);
			break;
		default:
			if (*p < 0x20) {
				fprintf(stream, "\\u%04x", *p);
			} else {
				fputc(*p, stream);
			}
		}
	}
	fputc('"', stream);
}
