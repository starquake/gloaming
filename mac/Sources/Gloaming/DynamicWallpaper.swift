// A day cycle as one file macOS can play by itself: a HEIC picture with all
// the frames and the hour each belongs to, as macOS's own dynamic
// wallpapers have. As the wallpaper it follows the clock by itself, with a
// fade from one picture to the next, and without Gloaming running.

import Foundation
import ImageIO
import UniformTypeIdentifiers

enum DynamicWallpaper {
    /// Write `<name>.heic` into the cycle's folder; the file.
    static func write(_ cycle: BuiltCycle) throws -> URL {
        let url = cycle.folder.appendingPathComponent("\(cycle.name).heic")
        try write(cycle.frames, to: [(url, nil)])
        return url
    }

    /// Write the frames as dynamic wallpapers: one file for each of `files`,
    /// with that part of every frame (all of it without a part). Each
    /// frame is read once, whatever the number of files.
    static func write(
        _ frames: [(minutes: Int, file: URL)], to files: [(url: URL, part: CGRect?)]
    ) throws {
        guard !frames.isEmpty, !files.isEmpty else {
            throw BridgeError(message: "Could not make the dynamic wallpaper file")
        }
        let destinations = try files.map { file in
            guard
                let destination = CGImageDestinationCreateWithURL(
                    file.url as CFURL, UTType.heic.identifier as CFString, frames.count, nil)
            else { throw BridgeError(message: "Could not make the dynamic wallpaper file") }
            return destination
        }

        // Which picture goes with which time: `t` is the part of the day
        // that has passed, `i` the picture's place in the file.
        let times = frames.enumerated().map { index, frame in
            ["i": index, "t": Double(frame.minutes) / 1440.0] as [String: Any]
        }
        // The pictures at noon and at midnight stand in for the light and
        // the dark appearance.
        func nearest(_ minutes: Int) -> Int {
            frames.enumerated().min { a, b in
                abs(a.element.minutes - minutes) < abs(b.element.minutes - minutes)
            }?.offset ?? 0
        }
        let list: [String: Any] = ["ti": times, "ap": ["l": nearest(12 * 60), "d": nearest(0)]]
        let plist = try PropertyListSerialization.data(
            fromPropertyList: list, format: .binary, options: 0)

        let metadata = CGImageMetadataCreateMutable()
        let namespace = "http://ns.apple.com/namespace/1.0/" as CFString
        let prefix = "apple_desktop" as CFString
        guard CGImageMetadataRegisterNamespaceForPrefix(metadata, namespace, prefix, nil),
            let tag = CGImageMetadataTagCreate(
                namespace, prefix, "h24" as CFString, .string,
                plist.base64EncodedString() as CFString),
            CGImageMetadataSetTagWithPath(metadata, nil, "apple_desktop:h24" as CFString, tag)
        else { throw BridgeError(message: "Could not describe the dynamic wallpaper") }

        let options = [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary
        // A frame of several screens is large: it is not kept once it is
        // in the files.
        let once = [kCGImageSourceShouldCache: false] as CFDictionary
        for (index, frame) in frames.enumerated() {
            guard let source = CGImageSourceCreateWithURL(frame.file as CFURL, once),
                let whole = CGImageSourceCreateImageAtIndex(source, 0, once)
            else { throw BridgeError(message: "Could not read \(frame.file.lastPathComponent)") }
            for (file, destination) in zip(files, destinations) {
                guard let image = file.part.map({ whole.cropping(to: $0) }) ?? .some(whole) else {
                    throw BridgeError(message: "Could not cut \(frame.file.lastPathComponent)")
                }
                if index == 0 {
                    CGImageDestinationAddImageAndMetadata(destination, image, metadata, options)
                } else {
                    CGImageDestinationAddImage(destination, image, options)
                }
            }
        }
        for destination in destinations where !CGImageDestinationFinalize(destination) {
            throw BridgeError(message: "Could not write the dynamic wallpaper")
        }
    }
}
