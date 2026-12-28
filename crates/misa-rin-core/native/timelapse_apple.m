// MisaRin2 Native Apple (macOS & iOS) H.264 MP4 Hardware Encoder via AVAssetWriter + VideoToolbox.
// Zero third-party dependencies (~30 KB compiled).

#import <AVFoundation/AVFoundation.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#include <stdint.h>
#include <string.h>

@interface MisaRinAppleMp4Writer : NSObject
@property(nonatomic, strong) AVAssetWriter *writer;
@property(nonatomic, strong) AVAssetWriterInput *input;
@property(nonatomic, strong) AVAssetWriterInputPixelBufferAdaptor *adaptor;
@property(nonatomic, assign) uint32_t width;
@property(nonatomic, assign) uint32_t height;
@property(nonatomic, assign) uint32_t fps;
@property(nonatomic, assign) int64_t frameCount;
@property(nonatomic, copy) NSString *lastError;
@end

@implementation MisaRinAppleMp4Writer
@end

static void copy_err(char *err_buf, size_t err_cap, NSString *msg) {
    if (!err_buf || err_cap == 0) return;
    const char *utf8 = msg ? [msg UTF8String] : "unknown Apple encoder error";
    if (!utf8) utf8 = "unknown Apple encoder error";
    strncpy(err_buf, utf8, err_cap - 1);
    err_buf[err_cap - 1] = '\0';
}

void *misarin_apple_mp4_create(
    const char *output_path_utf8,
    uint32_t width,
    uint32_t height,
    uint32_t fps,
    uint32_t bitrate,
    char *err_buf,
    size_t err_cap
) {
    @autoreleasepool {
        if (!output_path_utf8 || width < 2 || height < 2 || fps == 0) {
            copy_err(err_buf, err_cap, @"Invalid MP4 encoder parameters");
            return NULL;
        }
        NSString *path = [NSString stringWithUTF8String:output_path_utf8];
        if (!path) {
            copy_err(err_buf, err_cap, @"Invalid UTF-8 output path");
            return NULL;
        }
        NSString *parentDir = [path stringByDeletingLastPathComponent];
        if (parentDir.length > 0) {
            NSError *dirErr = nil;
            if (![[NSFileManager defaultManager] createDirectoryAtPath:parentDir
                                           withIntermediateDirectories:YES
                                                            attributes:nil
                                                                 error:&dirErr]) {
                copy_err(err_buf, err_cap, dirErr.localizedDescription ?: @"Failed to create output directory");
                return NULL;
            }
        }
        if ([[NSFileManager defaultManager] fileExistsAtPath:path]) {
            NSError *rmErr = nil;
            if (![[NSFileManager defaultManager] removeItemAtPath:path error:&rmErr]) {
                copy_err(err_buf, err_cap, rmErr.localizedDescription ?: @"Failed to remove existing output file");
                return NULL;
            }
        }
        NSURL *url = [NSURL fileURLWithPath:path];

        NSError *error = nil;
        AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url
                                                         fileType:AVFileTypeMPEG4
                                                            error:&error];
        if (!writer || error) {
            copy_err(err_buf, err_cap, error.localizedDescription ?: @"AVAssetWriter init failed");
            return NULL;
        }
        writer.shouldOptimizeForNetworkUse = YES;

        uint32_t targetBitrate = bitrate > 0 ? bitrate : (uint32_t)(width * height * 4);
        NSDictionary *compression = @{
            AVVideoAverageBitRateKey : @(targetBitrate),
            AVVideoProfileLevelKey : AVVideoProfileLevelH264HighAutoLevel,
            AVVideoExpectedSourceFrameRateKey : @(fps),
            AVVideoMaxKeyFrameIntervalKey : @(fps * 2),
        };
        NSDictionary *settings = @{
            AVVideoCodecKey : AVVideoCodecTypeH264,
            AVVideoWidthKey : @(width),
            AVVideoHeightKey : @(height),
            AVVideoCompressionPropertiesKey : compression,
        };
        AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo
                                                                       outputSettings:settings];
        input.expectsMediaDataInRealTime = NO;
        if (![writer canAddInput:input]) {
            copy_err(err_buf, err_cap, @"Cannot add H.264 video input to AVAssetWriter");
            return NULL;
        }
        [writer addInput:input];

        NSDictionary *pbAttrs = @{
            (NSString *)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_32BGRA),
            (NSString *)kCVPixelBufferWidthKey : @(width),
            (NSString *)kCVPixelBufferHeightKey : @(height),
            (NSString *)kCVPixelBufferCGImageCompatibilityKey : @YES,
            (NSString *)kCVPixelBufferCGBitmapContextCompatibilityKey : @YES,
        };
        AVAssetWriterInputPixelBufferAdaptor *adaptor =
            [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input
                                                                             sourcePixelBufferAttributes:pbAttrs];

        if (![writer startWriting]) {
            copy_err(err_buf, err_cap, writer.error.localizedDescription ?: @"AVAssetWriter startWriting failed");
            return NULL;
        }
        [writer startSessionAtSourceTime:kCMTimeZero];

        MisaRinAppleMp4Writer *ctx = [[MisaRinAppleMp4Writer alloc] init];
        ctx.writer = writer;
        ctx.input = input;
        ctx.adaptor = adaptor;
        ctx.width = width;
        ctx.height = height;
        ctx.fps = fps;
        ctx.frameCount = 0;
        return (__bridge_retained void *)ctx;
    }
}

int32_t misarin_apple_mp4_push_rgba(
    void *handle,
    const uint8_t *rgba_ptr,
    size_t rgba_len,
    char *err_buf,
    size_t err_cap
) {
    @autoreleasepool {
        if (!handle || !rgba_ptr) {
            copy_err(err_buf, err_cap, @"Null handle or pixel buffer");
            return -1;
        }
        MisaRinAppleMp4Writer *ctx = (__bridge MisaRinAppleMp4Writer *)handle;
        size_t expected = (size_t)ctx.width * (size_t)ctx.height * 4;
        if (rgba_len < expected) {
            copy_err(err_buf, err_cap, @"RGBA buffer too small");
            return -2;
        }

        // Wait briefly for encoder readiness (backpressure)
        int spins = 0;
        while (!ctx.input.readyForMoreMediaData && spins < 500) {
            if (ctx.writer.status == AVAssetWriterStatusFailed) {
                copy_err(err_buf, err_cap, ctx.writer.error.localizedDescription ?: @"Writer failed");
                return -3;
            }
            [NSThread sleepForTimeInterval:0.002];
            spins++;
        }
        if (!ctx.input.readyForMoreMediaData) {
            copy_err(err_buf, err_cap, @"AVAssetWriterInput timed out waiting for readiness");
            return -4;
        }

        CVPixelBufferRef pb = NULL;
        CVReturn status = kCVReturnError;
        if (ctx.adaptor.pixelBufferPool) {
            status = CVPixelBufferPoolCreatePixelBuffer(kCFAllocatorDefault, ctx.adaptor.pixelBufferPool, &pb);
        } else {
            NSDictionary *attrs = @{
                (NSString *)kCVPixelBufferCGImageCompatibilityKey : @YES,
                (NSString *)kCVPixelBufferCGBitmapContextCompatibilityKey : @YES,
            };
            status = CVPixelBufferCreate(
                kCFAllocatorDefault,
                ctx.width,
                ctx.height,
                kCVPixelFormatType_32BGRA,
                (__bridge CFDictionaryRef)attrs,
                &pb
            );
        }
        if (status != kCVReturnSuccess || !pb) {
            copy_err(err_buf, err_cap, @"Failed to allocate CVPixelBuffer");
            return -5;
        }

        CVPixelBufferLockBaseAddress(pb, 0);
        uint8_t *dstBase = (uint8_t *)CVPixelBufferGetBaseAddress(pb);
        size_t dstStride = CVPixelBufferGetBytesPerRow(pb);
        size_t srcStride = (size_t)ctx.width * 4;
        for (uint32_t y = 0; y < ctx.height; y++) {
            const uint8_t *s = rgba_ptr + (size_t)y * srcStride;
            uint8_t *d = dstBase + (size_t)y * dstStride;
            for (uint32_t x = 0; x < ctx.width; x++) {
                // RGBA -> BGRA
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
                s += 4;
                d += 4;
            }
        }
        CVPixelBufferUnlockBaseAddress(pb, 0);

        CMTime pts = CMTimeMake(ctx.frameCount, (int32_t)ctx.fps);
        BOOL ok = [ctx.adaptor appendPixelBuffer:pb withPresentationTime:pts];
        CVPixelBufferRelease(pb);
        if (!ok) {
            copy_err(err_buf, err_cap, ctx.writer.error.localizedDescription ?: @"appendPixelBuffer failed");
            return -6;
        }
        ctx.frameCount += 1;
        return 0;
    }
}

int32_t misarin_apple_mp4_finish(void *handle, char *err_buf, size_t err_cap) {
    @autoreleasepool {
        if (!handle) return 0;
        MisaRinAppleMp4Writer *ctx = (__bridge_transfer MisaRinAppleMp4Writer *)handle;
        [ctx.input markAsFinished];
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [ctx.writer finishWritingWithCompletionHandler:^{
            dispatch_semaphore_signal(sem);
        }];
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(30 * NSEC_PER_SEC)));
        if (ctx.writer.status != AVAssetWriterStatusCompleted) {
            copy_err(err_buf, err_cap, ctx.writer.error.localizedDescription ?: @"finishWriting incomplete");
            return -1;
        }
        return 0;
    }
}

void misarin_apple_mp4_abort(void *handle) {
    @autoreleasepool {
        if (!handle) return;
        MisaRinAppleMp4Writer *ctx = (__bridge_transfer MisaRinAppleMp4Writer *)handle;
        [ctx.writer cancelWriting];
    }
}
