#ifndef TRACELINE_AMBIENT_H
#define TRACELINE_AMBIENT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct TAPlayer TAPlayer;

// Prepare from a self-contained UTF-8 score. Returns NULL on invalid input.
// The score bytes need only stay alive for this call. Starts paused.
TAPlayer *ta_player_create(const uint8_t *score, size_t length,
                           uint32_t rate, uint64_t seed, uint32_t fade_frames);

// One control thread may publish commands and read snapshots during render.
void ta_player_set_running(TAPlayer *player, bool running);
uint64_t ta_player_frames(const TAPlayer *player);
bool ta_player_is_quiet(const TAPlayer *player);

// One callback at a time. Both planes must be writable and disjoint,
// with space for capacity floats. No writes on invalid arguments.
bool ta_player_render(TAPlayer *player, float *left, float *right,
                      uint32_t frames, uint32_t capacity);

// Close callback entry and wait for an in-flight call before destroying.
void ta_player_destroy(TAPlayer *player);

#endif
