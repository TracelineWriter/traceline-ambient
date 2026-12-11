#import <AVFAudio/AVFAudio.h>
@import TracelineAmbientBridge;

NS_ASSUME_NONNULL_BEGIN

@interface TAAudioSource : NSObject
@property(nonatomic, readonly) AVAudioSourceNode *node;
- (instancetype)initWithPlayer:(TAPlayer *)player format:(AVAudioFormat *)format;
// Call on the control thread before releasing the player or handing it to a new source.
- (void)retire;
- (instancetype)init NS_UNAVAILABLE;
@end

#if DEBUG
typedef struct {
    uint32_t rate;
    uint32_t channels;
    uint32_t audibleBlocks;
    uint32_t quietTails;
} TAMixerReading;

@interface TAMixerProbe : NSObject
- (void)observeMixer:(AVAudioMixerNode *)mixer NS_SWIFT_NAME(observe(_:));
- (TAMixerReading)reading;
@end
#endif

NS_ASSUME_NONNULL_END
