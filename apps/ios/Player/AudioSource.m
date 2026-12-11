#import "AudioSource.h"
#include <stdatomic.h>
#include <string.h>
#include <time.h>

enum { Busy = 1, Retired = 2 };
_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "Render entry must be lock-free");

@interface TARenderGate : NSObject {
@public
    atomic_uint entry;
}
@end

@implementation TARenderGate
@end

@implementation TAAudioSource {
    TARenderGate *_gate;
}

- (instancetype)initWithPlayer:(TAPlayer *)player format:(AVAudioFormat *)format {
    self = [super init];
    if (!self) return nil;

    TARenderGate *gate = [TARenderGate new];
    atomic_init(&gate->entry, 0);
    _gate = gate;
    _node = [[AVAudioSourceNode alloc] initWithFormat:format
                                        renderBlock:^OSStatus(BOOL *silence,
                                                              const AudioTimeStamp *timestamp,
                                                              AVAudioFrameCount frames,
                                                              AudioBufferList *output) {
        if (output->mNumberBuffers != 2) return kAudio_ParamError;
        AudioBuffer left = output->mBuffers[0];
        AudioBuffer right = output->mBuffers[1];
        uint32_t capacity = MIN(left.mDataByteSize, right.mDataByteSize) / sizeof(float);
        if (left.mNumberChannels != 1 || right.mNumberChannels != 1 ||
            !left.mData || !right.mData || frames > capacity) return kAudio_ParamError;

        // The block keeps the gate, not the player, alive. A late invocation
        // after retirement sees silence and never uses the captured pointer.
        unsigned expected = 0;
        if (!atomic_compare_exchange_strong_explicit(&gate->entry, &expected, Busy,
                                                      memory_order_acquire,
                                                      memory_order_relaxed)) {
            memset(left.mData, 0, (size_t)frames * sizeof(float));
            memset(right.mData, 0, (size_t)frames * sizeof(float));
            *silence = YES;
            return noErr;
        }
        bool rendered = ta_player_render(player, left.mData, right.mData, frames, capacity);
        atomic_fetch_and_explicit(&gate->entry, ~Busy, memory_order_release);
        *silence = NO;
        return rendered ? noErr : kAudio_ParamError;
    }];
    return self;
}

- (void)retire {
    atomic_fetch_or_explicit(&_gate->entry, Retired, memory_order_acq_rel);
    while (atomic_load_explicit(&_gate->entry, memory_order_acquire) & Busy) {
        nanosleep(&(struct timespec){ .tv_nsec = 100000 }, NULL);
    }
}

@end

#if DEBUG
#include <math.h>

@implementation TAMixerProbe {
    atomic_uint _rate;
    atomic_uint _channels;
    atomic_uint _audibleBlocks;
    atomic_uint _quietTails;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        atomic_init(&_rate, 0);
        atomic_init(&_channels, 0);
        atomic_init(&_audibleBlocks, 0);
        atomic_init(&_quietTails, 0);
    }
    return self;
}

- (void)observeMixer:(AVAudioMixerNode *)mixer {
    [mixer installTapOnBus:0 bufferSize:512 format:nil
                     block:^(AVAudioPCMBuffer *buffer, AVAudioTime *time) {
        float *const *planes = buffer.floatChannelData;
        uint32_t frames = buffer.frameLength;
        if (!planes || frames == 0) return;
        AVAudioFormat *format = buffer.format;
        uint32_t channels = format.channelCount;
        NSUInteger stride = buffer.stride;
        atomic_store_explicit(&self->_rate, (uint32_t)format.sampleRate, memory_order_relaxed);
        atomic_store_explicit(&self->_channels, channels, memory_order_relaxed);
        bool audible = false;
        bool quietTail = true;
        // A tap can deliver a large buffer that straddles the fade. Inspect
        // its last 2 ms rather than requiring another entirely quiet buffer.
        uint32_t tailFrames = MIN(frames, (uint32_t)format.sampleRate / 500);
        for (uint32_t channel = 0; channel < channels; channel++) {
            for (uint32_t frame = frames; frame > 0; frame--) {
                if (fabsf(planes[channel][(frame - 1) * stride]) > 0.000001f) {
                    audible = true;
                    if (frame > frames - tailFrames) quietTail = false;
                    break;
                }
            }
        }
        if (audible) atomic_fetch_add_explicit(&self->_audibleBlocks, 1, memory_order_release);
        if (quietTail) atomic_fetch_add_explicit(&self->_quietTails, 1, memory_order_release);
    }];
}

- (TAMixerReading)reading {
    unsigned audible = atomic_load_explicit(&_audibleBlocks, memory_order_acquire);
    unsigned quiet = atomic_load_explicit(&_quietTails, memory_order_acquire);
    return (TAMixerReading){
        .audibleBlocks = audible,
        .quietTails = quiet,
        .rate = atomic_load_explicit(&_rate, memory_order_relaxed),
        .channels = atomic_load_explicit(&_channels, memory_order_relaxed),
    };
}

@end
#endif
