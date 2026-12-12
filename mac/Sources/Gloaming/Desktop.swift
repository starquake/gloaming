// Everything that touches the desktop: which screens there are, putting a
// picture on them, and noticing that another wallpaper was chosen.
//
// macOS has a wallpaper per screen (and per Space). Gloaming makes one
// picture for all screens together; here every screen gets its part of it.

import AppKit
import CryptoKit
import ImageIO
import UniformTypeIdentifiers

@MainActor
final class Desktop {
    /// With GLOAMING_DRY_RUN set nothing on the real desktop changes; the
    /// files for it are still made.
    private let dryRun = ProcessInfo.processInfo.environment["GLOAMING_DRY_RUN"] != nil
    /// Gloaming makes the wallpaper (as the service last reported).
    var managing = false {
        didSet { if !managing { baseline = [:]; strikes = 0 } }
    }
    /// The picture on the desktop, and its size.
    private var current: (file: URL, width: Int, height: Int)?
    /// The frames of the day cycle the picture is one of, by minutes after
    /// midnight; none for a picture that stands alone.
    private var frames: [(minutes: Int, file: URL)] = []
    /// A day cycle as one file for each screen, which macOS plays by
    /// itself, and the cycle and screens it was made for.
    private var dynamic: (key: String, files: [UInt32: URL])?
    /// The cycle whose files are being made.
    private var making: String?
    /// The cycle the desktop is to show now, if it is one.
    private var wanted: String?
    /// The cycles whose files could not be made; they are not tried again.
    private var failed: Set<String> = []
    private let heavyWork = DispatchQueue(label: "desktop.dynamic", qos: .utility)
    /// What macOS says each screen shows after Gloaming set its picture.
    private var baseline: [UInt32: URL] = [:]
    private var strikes = 0
    /// The picture in hand is the one Gloaming started with, and the
    /// desktop was not looked at yet.
    private var starting = false
    private let verbose = ProcessInfo.processInfo.environment["GLOAMING_VERBOSE"] != nil
    private var watch: Timer?
    private let work = DispatchQueue(label: "desktop", qos: .utility)
    /// Counts the pictures handed over, so a late one cannot replace a
    /// newer one.
    private var generation = 0

    private var folder: URL {
        let data = Bridge.ask("paths")["data"].string ?? NSTemporaryDirectory()
        return URL(fileURLWithPath: data).appendingPathComponent("background/screens")
    }

    /// Where the day cycles for macOS to play are.
    private var dynamicFolder: URL {
        folder.deletingLastPathComponent().appendingPathComponent("dynamic")
    }

    func start() {
        let center = NotificationCenter.default
        center.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in Task { @MainActor in self?.reportScreens() } }
        center.addObserver(
            forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main
        ) { [weak self] _ in Task { @MainActor in self?.reportPower() } }
        // A wallpaper is set for the Space that shows; another Space gets
        // it when it comes up.
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in Task { @MainActor in self?.again() } }
        NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didWakeNotification, object: nil, queue: .main
        ) { [weak self] _ in Task { @MainActor in self?.reportScreens() } }
        reportScreens()
        reportPower()
        watch = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.look() }
        }
    }

    // --- The screens --------------------------------------------------------------

    private static func number(_ screen: NSScreen) -> UInt32 {
        let key = NSDeviceDescriptionKey("NSScreenNumber")
        return (screen.deviceDescription[key] as? NSNumber)?.uint32Value ?? 0
    }

    /// The screens as the Rust side wants them: in points, from the top
    /// left.
    static func screens() -> JSON {
        // AppKit counts from the bottom left of the first screen.
        let top = NSScreen.screens.first?.frame.maxY ?? 0
        return .array(
            NSScreen.screens.map { screen in
                let frame = screen.frame
                return [
                    "id": .number(Double(number(screen))),
                    "x": .number(frame.minX), "y": .number(top - frame.maxY),
                    "width": .number(frame.width), "height": .number(frame.height),
                    "scale": .number(screen.backingScaleFactor),
                ]
            })
    }

    private func reportScreens() {
        Bridge.service("screens", ["screens": Desktop.screens()])
    }

    private func reportPower() {
        Bridge.service("power_saver", ["on": .bool(ProcessInfo.processInfo.isLowPowerModeEnabled)])
    }

    // --- Putting a picture on the desktop -----------------------------------------

    /// The service made this picture for the desktop.
    /// `atStart`: it is the picture Gloaming starts with, not one that was
    /// asked for just now.
    /// `frames`: it is a frame of this day cycle.
    func show(
        _ file: URL, width: Int, height: Int, atStart: Bool = false,
        frames: [(minutes: Int, file: URL)] = []
    ) {
        current = (file, width, height)
        self.frames = frames
        starting = atStart
        apply()
    }

    /// Another Space came up: it gets the picture now, and is looked at
    /// once more when the change of Space is over.
    private func again() {
        say("another Space came up, managing: \(managing)")
        guard managing else { return }
        apply()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) { [weak self] in
            MainActor.assumeIsolated {
                if self?.managing == true { self?.apply() }
            }
        }
    }

    private func apply() {
        guard let current else { return }
        generation += 1
        let generation = generation
        let parts = Bridge.ask(
            "parts",
            [
                "screens": Desktop.screens(), "width": .number(Double(current.width)),
                "height": .number(Double(current.height)),
            ]
        ).array
        let folder = folder
        let whole = CGRect(x: 0, y: 0, width: current.width, height: current.height)
        var rects: [(id: UInt32, rect: CGRect)] = []
        for part in parts {
            guard let id = part["id"].int else { continue }
            let rect = CGRect(
                x: part["x"].int ?? 0, y: part["y"].int ?? 0,
                width: part["width"].int ?? 0, height: part["height"].int ?? 0)
            rects.append((UInt32(id), rect))
        }
        // A day cycle is given to macOS as a whole, once it is made; the
        // frame for this moment is on the desktop until then.
        wanted = cycleKey(rects)
        if let key = wanted {
            if dynamic?.key != key {
                // Made in an earlier run: they are used as they are.
                let dynamicFolder = dynamicFolder
                let made = Dictionary(
                    uniqueKeysWithValues: rects.map {
                        ($0.id, dynamicFolder.appendingPathComponent("\(key)-\($0.id).heic"))
                    })
                if !made.isEmpty { dynamic = (key, made) }
            }
            if let dynamic, dynamic.key == key,
                dynamic.files.values.allSatisfy({ FileManager.default.fileExists(atPath: $0.path) })
            {
                set(dynamic.files, folder: folder)
                return
            }
            if making != key, !failed.contains(key) { makeDynamic(key, rects, whole: whole) }
        }
        work.async {
            var files: [UInt32: URL] = [:]
            for (id, rect) in rects {
                if let url = Desktop.slice(current.file, rect, whole: whole, into: folder) {
                    files[id] = url
                }
            }
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    if generation == self.generation { self.set(files, folder: folder) }
                }
            }
        }
    }

    /// What tells one day cycle on these screens from another; nil for a
    /// picture that stands alone.
    private func cycleKey(_ rects: [(id: UInt32, rect: CGRect)]) -> String? {
        guard let first = frames.first else { return nil }
        let attributes = try? FileManager.default.attributesOfItem(atPath: first.file.path)
        let stamp = (attributes?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        let text =
            frames.map { "\($0.minutes)=\($0.file.path)" }.joined(separator: "|")
            + "|\(stamp)|" + rects.map { "\($0.id):\($0.rect)" }.joined(separator: "|")
        return SHA256.hash(data: Data(text.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
    }

    /// Make the day cycle as one file for each screen, then put those on
    /// the desktop. It takes a while; when it cannot be done, Gloaming
    /// goes on changing the picture itself at each frame's time.
    private func makeDynamic(_ key: String, _ rects: [(id: UInt32, rect: CGRect)], whole: CGRect) {
        making = key
        let frames = frames
        let folder = dynamicFolder
        say("making the day cycle for macOS to play, \(frames.count) frames")
        heavyWork.async {
            let manager = FileManager.default
            try? manager.createDirectory(at: folder, withIntermediateDirectories: true)
            var files: [UInt32: URL] = [:]
            var targets: [(url: URL, part: CGRect?)] = []
            var partial: [(from: URL, to: URL)] = []
            for (id, rect) in rects {
                let url = folder.appendingPathComponent("\(key)-\(id).heic")
                files[id] = url
                if manager.fileExists(atPath: url.path) { continue }
                // Under another name first: a file that is there is whole.
                let part = folder.appendingPathComponent("\(key)-\(id).part")
                targets.append((part, rect.isEmpty || rect == whole ? nil : rect))
                partial.append((part, url))
            }
            var made = true
            if !targets.isEmpty {
                do {
                    try DynamicWallpaper.write(frames, to: targets)
                    for (from, to) in partial { try manager.moveItem(at: from, to: to) }
                } catch {
                    made = false
                    for (from, _) in partial { try? manager.removeItem(at: from) }
                }
            }
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    if self.making == key { self.making = nil }
                    // Another wallpaper was chosen meanwhile: these files
                    // are not for the desktop, and the folder is no longer
                    // this cycle's to tidy.
                    guard self.wanted == key else {
                        for file in files.values { try? manager.removeItem(at: file) }
                        return
                    }
                    guard made else {
                        self.say("the day cycle could not be made for macOS; Gloaming plays it")
                        self.failed.insert(key)
                        return
                    }
                    self.dynamic = (key, files)
                    // The files of earlier cycles are not needed any more.
                    let keep = Set(files.values.map(\.lastPathComponent))
                    for name in (try? manager.contentsOfDirectory(atPath: folder.path)) ?? []
                    where !keep.contains(name) {
                        try? manager.removeItem(at: folder.appendingPathComponent(name))
                    }
                    self.apply()
                }
            }
        }
    }

    /// The file with a screen's part of the picture; the picture itself
    /// when the screen shows all of it. macOS does not look again at a file
    /// it already shows, so every picture has a name of its own.
    nonisolated private static func slice(_ file: URL, _ rect: CGRect, whole: CGRect, into folder: URL)
        -> URL?
    {
        let manager = FileManager.default
        let attributes = try? manager.attributesOfItem(atPath: file.path)
        let stamp = (attributes?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        let name = "\(file.path)|\(stamp)|\(rect)"
        let digest = SHA256.hash(data: Data(name.utf8)).prefix(8).map { String(format: "%02x", $0) }
        let ext = file.pathExtension.lowercased()
        let url = folder.appendingPathComponent("\(digest.joined()).\(ext)")
        if manager.fileExists(atPath: url.path) { return url }
        try? manager.createDirectory(at: folder, withIntermediateDirectories: true)
        if rect.isEmpty || rect == whole {
            do {
                try manager.copyItem(at: file, to: url)
                return url
            } catch {
                return file
            }
        }
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
            let part = image.cropping(to: rect)
        else { return nil }
        let type = ext == "png" ? UTType.png : UTType.jpeg
        // Written under another name first: a half-written file is never
        // on the desktop.
        let partial = url.appendingPathExtension("part")
        guard
            let destination = CGImageDestinationCreateWithURL(
                partial as CFURL, type.identifier as CFString, 1, nil)
        else { return nil }
        let options = [kCGImageDestinationLossyCompressionQuality: 0.95] as CFDictionary
        CGImageDestinationAddImage(destination, part, options)
        guard CGImageDestinationFinalize(destination) else { return nil }
        do {
            try manager.moveItem(at: partial, to: url)
        } catch {
            return manager.fileExists(atPath: url.path) ? url : nil
        }
        return url
    }

    private func set(_ files: [UInt32: URL], folder: URL) {
        guard managing else { return }
        if dryRun {
            let names = files.values.map(\.lastPathComponent).sorted().joined(separator: ", ")
            print("gloaming: dry run, the desktop would show \(names)")
        } else {
            if starting {
                starting = false
                // Another wallpaper was chosen while Gloaming was not
                // running: it stays, as it would have if Gloaming had seen
                // it happen.
                if chosenElsewhere(files, folder: folder) {
                    say("another wallpaper was chosen while Gloaming was away; it stays")
                    Bridge.service("foreign")
                    return
                }
            }
            let options: [NSWorkspace.DesktopImageOptionKey: Any] = [
                .imageScaling: NSImageScaling.scaleProportionallyUpOrDown.rawValue,
                .allowClipping: true,
            ]
            for screen in NSScreen.screens {
                let number = Desktop.number(screen)
                guard let url = files[number] else { continue }
                let shown = NSWorkspace.shared.desktopImageURL(for: screen)
                // macOS answers for the Space that shows, so a Space that
                // already has the picture is left alone.
                if shown == url { continue }
                do {
                    try NSWorkspace.shared.setDesktopImageURL(url, for: screen, options: options)
                    say("screen \(number): \(shown?.lastPathComponent ?? "-") -> \(url.lastPathComponent)")
                } catch {
                    print("gloaming: could not set the wallpaper: \(error.localizedDescription)")
                }
            }
            // Every other Space of the screens, where macOS offers a way.
            if let given = SpaceWallpapers.put(files), given > 0 {
                say("the picture was given to \(given) more of the Spaces")
            }
            // What macOS says it shows now is what to expect from here on.
            strikes = 0
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
                MainActor.assumeIsolated { self?.note() }
            }
        }
        // The parts of earlier pictures are not needed any more.
        let keep = Set(files.values.map(\.lastPathComponent))
        // Nor is the day cycle of before, when this is not one.
        let stale = frames.isEmpty ? dynamicFolder : nil
        if frames.isEmpty { dynamic = nil }
        work.async {
            let manager = FileManager.default
            if let stale { try? manager.removeItem(at: stale) }
            for name in (try? manager.contentsOfDirectory(atPath: folder.path)) ?? []
            where !keep.contains(name) {
                try? manager.removeItem(at: folder.appendingPathComponent(name))
            }
        }
    }

    /// With GLOAMING_VERBOSE set, what happens to the desktop is printed.
    private func say(_ text: @autoclosure () -> String) {
        guard verbose else { return }
        print("gloaming: \(text())")
        // Printed into a file, a line would wait for a full buffer.
        fflush(stdout)
    }

    /// A screen shows a picture that is not one of Gloaming's.
    private func chosenElsewhere(_ files: [UInt32: URL], folder: URL) -> Bool {
        NSScreen.screens.contains { screen in
            guard let shown = NSWorkspace.shared.desktopImageURL(for: screen) else { return false }
            if shown == files[Desktop.number(screen)] { return false }
            // Gloaming's pictures are in the folders next to `folder`.
            let own = folder.deletingLastPathComponent().standardizedFileURL.path + "/"
            return !shown.standardizedFileURL.path.hasPrefix(own)
        }
    }

    private func note() {
        baseline = [:]
        guard managing else { return }
        for screen in NSScreen.screens {
            baseline[Desktop.number(screen)] = NSWorkspace.shared.desktopImageURL(for: screen)
        }
    }

    // --- Another wallpaper --------------------------------------------------------

    /// Somebody chose another wallpaper in System Settings: Gloaming stops
    /// making it, rather than fight over the desktop. Only after two looks
    /// in a row, since the desktop may be between two pictures.
    private func look() {
        guard managing, !dryRun, !baseline.isEmpty else { return }
        let other = NSScreen.screens.contains { screen in
            guard let expected = baseline[Desktop.number(screen)] else { return false }
            return NSWorkspace.shared.desktopImageURL(for: screen) != expected
        }
        strikes = other ? strikes + 1 : 0
        if strikes >= 2 {
            strikes = 0
            baseline = [:]
            say("another wallpaper was chosen; Gloaming stops making it")
            Bridge.service("foreign")
        }
    }
}
