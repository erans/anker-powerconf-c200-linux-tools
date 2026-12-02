#ifndef C200_JSON_H
#define C200_JSON_H

#include <stdio.h>

/* Writes text as a quoted JSON string, escaping what JSON requires. */
void c200_json_write_string(FILE *stream, const char *text);

#endif
