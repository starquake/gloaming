// What the Swift application calls in the Rust library (`mac/src/lib.rs`,
// where each function is described).

#ifndef GLOAMING_H
#define GLOAMING_H

#include <stddef.h>
#include <stdint.h>

// Quick questions and commands by name; JSON in, `{"ok": …}` or
// `{"error": "…"}` out. Free the answer with gloaming_free_string.
char *gloaming_call(const char *method, const char *args);
void gloaming_free_string(char *text);

// A flag that stops a render or an export between its stages.
typedef struct GloamingCancel GloamingCancel;
const GloamingCancel *gloaming_cancel_new(void);
void gloaming_cancel_set(const GloamingCancel *cancel);
void gloaming_cancel_free(const GloamingCancel *cancel);

// A rendered picture: width * height * 3 bytes of RGB, or an error. A
// cancelled render has neither.
typedef struct {
    uint8_t *data;
    size_t len;
    uint32_t width;
    uint32_t height;
    char *error;
} GloamingImage;

// Blocks until the picture is rendered or the render is cancelled.
GloamingImage gloaming_render(const char *request, const GloamingCancel *cancel);
void gloaming_image_free(uint8_t *data, size_t len);

// Blocks until the picture is written to the request's path.
char *gloaming_export(const char *request, const GloamingCancel *cancel);

typedef void (*GloamingProgress)(size_t done, size_t total, void *context);
// Blocks until the day cycle is built in the request's folder.
char *gloaming_export_cycle(const char *request, const GloamingCancel *cancel,
                            GloamingProgress progress, void *context);

typedef void (*GloamingEvent)(const char *event, void *context);
// Starts the background service, once. `event` is called from its thread.
void gloaming_service_start(GloamingEvent event, void *context);

#endif
