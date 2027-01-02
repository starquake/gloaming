// The way to the Rust library: questions and commands by name, rendering,
// exporting, and what the background service reports.

import AppKit
import CGloaming
import Foundation

struct BridgeError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

enum Bridge {
    private static func answer(_ pointer: UnsafeMutablePointer<CChar>?) throws -> JSON {
        guard let pointer else { throw BridgeError(message: "No answer") }
        defer { gloaming_free_string(pointer) }
        let answer = JSON(parsing: String(cString: pointer))
        if let message = answer["error"].string { throw BridgeError(message: message) }
        return answer["ok"]
    }

    /// Ask the Rust side something quick (`mac/src/api.rs`).
    static func call(_ method: String, _ arguments: JSON = .null) throws -> JSON {
        try answer(gloaming_call(method, arguments.text))
    }

    /// The same when a failure only means there is nothing to show.
    static func ask(_ method: String, _ arguments: JSON = .null) -> JSON {
        (try? call(method, arguments)) ?? .null
    }

    /// Tell the background service something.
    static func service(_ command: String, _ arguments: JSON = .object([:])) {
        var arguments = arguments
        arguments["cmd"] = .string(command)
        _ = ask("service", arguments)
    }

    /// Start the background service; `report` is called on the main thread
    /// with what it reports.
    static func startService(_ report: @escaping (JSON) -> Void) {
        ServiceEvents.report = report
        gloaming_service_start({ event, _ in
            guard let event else { return }
            let json = JSON(parsing: String(cString: event))
            DispatchQueue.main.async { ServiceEvents.report?(json) }
        }, nil)
    }
}

private enum ServiceEvents {
    static var report: ((JSON) -> Void)?
}

/// A flag that stops a render or an export between its stages.
final class CancelFlag: @unchecked Sendable {
    let pointer = gloaming_cancel_new()
    func cancel() { gloaming_cancel_set(pointer) }
    deinit { gloaming_cancel_free(pointer) }
}

/// A scene: a generator, its settings and a seed.
struct SceneSpec: Hashable {
    var generator: String
    var settings: JSON
    var seed: Int

    var json: JSON { ["generator": .string(generator), "settings": settings, "seed": .number(Double(seed))] }
}

/// What to render: a scene at a size, as a draft about so many pixels wide
/// or at full size.
struct RenderRequest: Hashable {
    var scene: SceneSpec
    var width: Int
    var height: Int
    var draft: Int?
    /// One of the gallery's thumbnails: kept on disk, so the next start
    /// shows it without rendering it.
    var saved = false

    var json: JSON {
        var json = scene.json
        json["width"] = .number(Double(width))
        json["height"] = .number(Double(height))
        json["draft"] = draft.map { .number(Double($0)) } ?? .null
        if saved { json["saved"] = .bool(true) }
        return json
    }

    /// Names this exact picture in the cache.
    var key: String { json.text }

    /// Render it; blocks, so not on the main thread. `nil` when cancelled.
    func render(cancel: CancelFlag) throws -> CGImage? {
        let image = gloaming_render(json.text, cancel.pointer)
        if let error = image.error {
            defer { gloaming_free_string(error) }
            throw BridgeError(message: String(cString: error))
        }
        guard let data = image.data else { return nil }
        // The picture keeps the bytes Rust made, and gives them back when
        // it goes.
        let provider = CGDataProvider(
            dataInfo: nil, data: data, size: image.len,
            releaseData: { _, data, size in
                gloaming_image_free(UnsafeMutablePointer(mutating: data.assumingMemoryBound(to: UInt8.self)), size)
            })
        guard let provider else {
            gloaming_image_free(data, image.len)
            return nil
        }
        return CGImage(
            width: Int(image.width), height: Int(image.height),
            bitsPerComponent: 8, bitsPerPixel: 24, bytesPerRow: Int(image.width) * 3,
            space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
            provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }

    /// Render it at full size into a PNG or JPEG file; blocks. `nil` when
    /// cancelled.
    func export(to url: URL, cancel: CancelFlag) throws -> URL? {
        var json = json
        json["path"] = .string(url.path)
        json["draft"] = .null
        let pointer = gloaming_export(json.text, cancel.pointer)
        guard let pointer else { throw BridgeError(message: "No answer") }
        defer { gloaming_free_string(pointer) }
        let answer = JSON(parsing: String(cString: pointer))
        if let message = answer["error"].string { throw BridgeError(message: message) }
        return answer["ok"].string.map(URL.init(fileURLWithPath:))
    }
}

/// A day cycle that was built: its folder and its frames, by minute of the
/// day.
struct BuiltCycle {
    var folder: URL
    var name: String
    var title: String
    var frames: [(minutes: Int, file: URL)]
}

private final class ProgressBox {
    let report: (Int, Int) -> Void
    init(_ report: @escaping (Int, Int) -> Void) { self.report = report }
}

extension RenderRequest {
    /// Build a day cycle of the scene in a folder of its own inside
    /// `folder`; blocks. `progress` is called from other threads. `nil`
    /// when cancelled.
    func exportCycle(
        into folder: URL, dense: Int, format: String, cancel: CancelFlag,
        progress: @escaping (Int, Int) -> Void
    ) throws -> BuiltCycle? {
        var json = json
        json["folder"] = .string(folder.path)
        json["dense"] = .number(Double(dense))
        json["format"] = .string(format)
        json["draft"] = .null
        let box = Unmanaged.passRetained(ProgressBox(progress))
        defer { box.release() }
        let pointer = gloaming_export_cycle(
            json.text, cancel.pointer,
            { done, total, context in
                guard let context else { return }
                Unmanaged<ProgressBox>.fromOpaque(context).takeUnretainedValue().report(done, total)
            }, box.toOpaque())
        guard let pointer else { throw BridgeError(message: "No answer") }
        defer { gloaming_free_string(pointer) }
        let answer = JSON(parsing: String(cString: pointer))
        if let message = answer["error"].string { throw BridgeError(message: message) }
        let built = answer["ok"]
        guard let folder = built["folder"].string else { return nil }
        return BuiltCycle(
            folder: URL(fileURLWithPath: folder),
            name: built["name"].string ?? "",
            title: built["title"].string ?? "",
            frames: built["frames"].array.compactMap { frame in
                guard let minutes = frame["minutes"].int, let file = frame["file"].string
                else { return nil }
                return (minutes, URL(fileURLWithPath: file))
            })
    }
}
