// Rendering off the main thread.
//
// A pool renders a few pictures at a time and always works on the latest
// request only: giving it new work cancels what it was doing (the
// generators check a flag between their stages), so dragging a slider
// cannot pile up renders. What is on screen is rendered as a draft at about
// the size it is shown; the full size only when a picture is exported or
// looked at pixel for pixel. Every result goes into the cache.

import AppKit
import Foundation

/// Rendered pictures, kept while the application runs so the same picture
/// with the same settings is rendered once.
final class PictureCache: @unchecked Sendable {
    static let shared = PictureCache()
    private let cache = NSCache<NSString, CGImage>()

    private init() {
        // About as much as four pictures for two 4K screens.
        cache.totalCostLimit = 1 << 28
    }

    func get(_ key: String) -> CGImage? { cache.object(forKey: key as NSString) }

    func put(_ key: String, _ image: CGImage) {
        cache.setObject(image, forKey: key as NSString, cost: image.bytesPerRow * image.height)
    }
}

struct RenderTask {
    let request: RenderRequest
    /// Called on the main thread with the picture, or with why there is
    /// none. Not called for a cancelled render.
    let deliver: (Result<CGImage, Error>) -> Void
}

final class RenderPool: @unchecked Sendable {
    private let lock = NSLock()
    private let threads: Int
    private var queue: [RenderTask] = []
    private var running = 0
    /// Cancels every task started since the last `replace`.
    private var cancel = CancelFlag()
    private let qos: DispatchQoS.QoSClass

    init(threads: Int, qos: DispatchQoS.QoSClass = .userInitiated) {
        self.threads = max(1, threads)
        self.qos = qos
    }

    /// How many pictures to render at once besides the preview.
    static var sideThreads: Int {
        min(max(ProcessInfo.processInfo.activeProcessorCount / 2, 1), 4)
    }

    /// Cancel the renders in progress and drop the ones not started.
    func cancelAll() { replace([]) }

    /// Cancel everything and start on `tasks` instead.
    func replace(_ tasks: [RenderTask]) {
        lock.lock()
        cancel.cancel()
        cancel = CancelFlag()
        queue = tasks
        lock.unlock()
        pump()
    }

    private func pump() {
        lock.lock()
        defer { lock.unlock() }
        while running < threads, !queue.isEmpty {
            let task = queue.removeFirst()
            let cancel = cancel
            running += 1
            DispatchQueue.global(qos: qos).async { [self] in
                run(task, cancel)
                lock.lock()
                running -= 1
                lock.unlock()
                pump()
            }
        }
    }

    private func run(_ task: RenderTask, _ cancel: CancelFlag) {
        let key = task.request.key
        let result: Result<CGImage, Error>
        if let cached = PictureCache.shared.get(key) {
            result = .success(cached)
        } else {
            do {
                guard let image = try task.request.render(cancel: cancel) else { return }
                PictureCache.shared.put(key, image)
                result = .success(image)
            } catch {
                result = .failure(error)
            }
        }
        DispatchQueue.main.async {
            // Asked for something else meanwhile: nobody wants this one.
            if cancel === self.current { task.deliver(result) }
        }
    }

    private var current: CancelFlag {
        lock.lock()
        defer { lock.unlock() }
        return cancel
    }
}
