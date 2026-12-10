// The editor's scene and what happens to it: rendering the preview and the
// variations, saving to the gallery, and exporting.

import AppKit
import SwiftUI

enum Origin: Equatable {
    case new
    /// "Edit" on a built-in wallpaper: saved as a copy.
    case copy(String)
    /// "Edit" on one of your own.
    case own(String)

    var json: JSON {
        switch self {
        case .new: return ["kind": "new"]
        case .copy(let name): return ["kind": "copy", "name": .string(name)]
        case .own(let name): return ["kind": "own", "name": .string(name)]
        }
    }
}

/// A question the editor asks before it goes on.
enum Question: Identifiable {
    /// Leaving with changes; then what was asked for.
    case discard(body: String, then: () -> Void)
    /// One of your own was changed: replace it, or save a new one.
    case saveChanges(name: String, body: String, use: Bool)
    case name
    case delete(name: String)

    var id: String {
        switch self {
        case .discard: return "discard"
        case .saveChanges: return "save"
        case .name: return "name"
        case .delete: return "delete"
        }
    }

    var title: String {
        switch self {
        case .discard: return "Discard Changes?"
        case .saveChanges: return "Save Changes?"
        case .name: return "Save to Gallery"
        case .delete(let name): return "Delete “\(name)”?"
        }
    }
}

let variationCount = 12

@MainActor
final class EditorModel: ObservableObject {
    unowned let app: AppModel
    let generator: String
    @Published private(set) var settings: JSON
    @Published private(set) var seed: Int
    @Published private(set) var origin: Origin
    /// The groups of controls for the settings as they are.
    @Published private(set) var groups: [JSON] = []
    @Published private(set) var label = ""
    @Published private(set) var cycles = false
    private(set) var fileStem = "gloaming"
    /// The scene as it was opened or last saved.
    private var saved: SceneSpec
    private var savedLabel = ""

    @Published var variations = false { didSet { render() } }
    @Published var actualSize = false { didSet { render() } }
    @Published var showDividers: Bool {
        didSet { app.remember { $0["show_dividers"] = .bool(showDividers) } }
    }
    @Published var showSettings = true
    @Published private(set) var preview: CGImage?
    @Published private(set) var rendering = false
    @Published private(set) var failure: String?
    @Published private(set) var variationImages: [Int: CGImage] = [:]
    @Published var question: Question?
    @Published var newName = ""
    @Published var exportingCycle = false
    /// A day cycle being built: frames done and in all.
    @Published var building: (done: Int, total: Int)?
    /// A picture being exported.
    @Published var exporting = false

    /// How many pixels wide the preview is on screen.
    var previewPixels = 0 {
        didSet { if draft(previewPixels) != draft(oldValue) { render() } }
    }

    private let previewPool = RenderPool(threads: 1)
    private let variationsPool = RenderPool(threads: RenderPool.sideThreads, qos: .utility)
    private var exportCancel: CancelFlag?
    private var debounce: Timer?

    init(app: AppModel, scene: SceneSpec, origin: Origin) {
        self.app = app
        generator = scene.generator
        settings = scene.settings
        seed = scene.seed
        self.origin = origin
        saved = scene
        showDividers = app.state["show_dividers"].bool ?? true
        describe()
        saved = self.scene
        savedLabel = label
        render()
    }

    var scene: SceneSpec { SceneSpec(generator: generator, settings: settings, seed: seed) }
    var dirty: Bool { scene != saved }
    var title: String { app.kind(generator)?.title ?? "" }

    /// The line under the title: where the scene came from.
    var subtitle: String {
        switch origin {
        case .new: return "New wallpaper"
        case .copy(let name): return dirty ? "From “\(name)”" : name
        case .own(let name): return dirty ? "\(name) — edited" : name
        }
    }

    var ownName: String? {
        if case .own(let name) = origin { return name }
        return nil
    }

    /// "Save to Gallery" has something to do.
    var canSave: Bool { ownName == nil || dirty }

    func stop() {
        debounce?.invalidate()
        previewPool.cancelAll()
        variationsPool.cancelAll()
        exportCancel?.cancel()
        remember()
    }

    // --- Changing the scene -------------------------------------------------------

    /// Ask the Rust side what the settings are in full and which controls
    /// go with them.
    private func describe() {
        let described = Bridge.ask("describe", scene.json)
        if !described["settings"].isNull { settings = described["settings"] }
        groups = described["groups"].array
        label = described["label"].string ?? ""
        fileStem = described["file_stem"].string ?? "gloaming"
        cycles = described["cycles"].bool ?? false
    }

    func value(_ key: String) -> JSON { settings[key] }

    func set(_ key: String, _ value: JSON) {
        guard settings[key] != value else { return }
        settings[key] = value
        describe()
        later()
    }

    func setSeed(_ seed: Int) {
        let seed = min(max(seed, 0), maxSeed)
        guard seed != self.seed else { return }
        self.seed = seed
        describe()
        later()
    }

    func randomSeed() { setSeed(Int.random(in: 0...maxSeed)) }

    /// A change may be one of many (a slider being dragged): render when
    /// they stop coming.
    private func later() {
        debounce?.invalidate()
        debounce = Timer.scheduledTimer(withTimeInterval: 0.15, repeats: false) { [weak self] _ in
            Task { @MainActor in
                self?.render()
                self?.remember()
            }
        }
    }

    /// The next new wallpaper of this generator starts from these settings,
    /// and Surprise Me uses them.
    private func remember() {
        app.remember { state in
            state["generator"] = .string(generator)
            state["seed"] = .number(Double(seed))
            var all = state["settings"]
            if all.isNull { all = .object([:]) }
            all[generator] = settings
            state["settings"] = all
        }
    }

    // --- Rendering ----------------------------------------------------------------

    /// Drafts come in steps, so resizing the window a little does not
    /// render again.
    private func draft(_ pixels: Int) -> Int {
        max((pixels + 479) / 480, 1) * 480
    }

    private func request(seed: Int, draft: Int?) -> RenderRequest {
        let size = app.nativeSize
        let draft = draft.flatMap { $0 < size.width ? $0 : nil }
        return RenderRequest(
            scene: SceneSpec(generator: generator, settings: settings, seed: seed),
            width: size.width, height: size.height, draft: draft)
    }

    var variationSeeds: [Int] {
        Array(seed...min(seed + variationCount - 1, maxSeed))
    }

    func stepSeeds(_ by: Int) { setSeed(seed + by) }

    func render() {
        debounce?.invalidate()
        if variations {
            previewPool.cancelAll()
            let seeds = variationSeeds
            variationImages = variationImages.filter { seeds.contains($0.key) }
            var images: [Int: CGImage] = [:]
            var tasks: [RenderTask] = []
            for seed in seeds {
                let request = request(seed: seed, draft: 768)
                if let cached = PictureCache.shared.get(request.key) {
                    images[seed] = cached
                } else {
                    tasks.append(
                        RenderTask(request: request) { [weak self] result in
                            if case .success(let image) = result {
                                self?.variationImages[seed] = image
                            }
                        })
                }
            }
            variationImages = images
            variationsPool.replace(tasks)
            return
        }
        variationsPool.cancelAll()
        guard previewPixels > 0 else { return }
        let request = request(seed: seed, draft: actualSize ? nil : draft(previewPixels))
        if let cached = PictureCache.shared.get(request.key) {
            previewPool.cancelAll()
            preview = cached
            rendering = false
            failure = nil
            return
        }
        rendering = true
        previewPool.replace([
            RenderTask(request: request) { [weak self] result in
                guard let self else { return }
                rendering = false
                switch result {
                case .success(let image):
                    preview = image
                    failure = nil
                case .failure(let error):
                    failure = error.localizedDescription
                }
            }
        ])
    }

    // --- Leaving ------------------------------------------------------------------

    /// Do `then`, after asking when there are changes to lose.
    func leaving(_ then: @escaping () -> Void) {
        guard dirty else { return then() }
        let body = plan()["discard_body"].string ?? "Your changes will be lost."
        question = .discard(body: body, then: then)
    }

    func back() {
        leaving { [app] in app.closeEditor() }
    }

    // --- Saving -------------------------------------------------------------------

    private func plan() -> JSON {
        var arguments = scene.json
        arguments["origin"] = origin.json
        arguments["dirty"] = .bool(dirty)
        return Bridge.ask("save_plan", arguments)
    }

    /// Save the scene as one of your own under `name`; the tile's key.
    private func savePreset(_ name: String) -> String? {
        var arguments = scene.json
        arguments["name"] = .string(name)
        do {
            let made = try Bridge.call("preset_save", arguments)
            let key = made["key"].string ?? ""
            // A wallpaper of that name may be on the desktop.
            Bridge.service("preset_changed", ["key": .string(key)])
            origin = .own(name)
            saved = scene
            savedLabel = label
            app.reloadGallery()
            return key
        } catch {
            app.say(error.localizedDescription)
            return nil
        }
    }

    /// Save to the gallery when that is needed, put it on the desktop, and
    /// go back to the gallery.
    func useAsWallpaper() {
        let plan = plan()
        switch plan["plan"]["plan"].string {
        case "keep":
            show(plan["plan"]["key"].string ?? "")
        case "ask":
            question = .saveChanges(
                name: plan["plan"]["name"].string ?? "", body: plan["plan"]["body"].string ?? "",
                use: true)
        default:
            if let key = savePreset(plan["new_name"].string ?? label) { show(key) }
        }
    }

    private func show(_ key: String) {
        app.show(key)
        app.closeEditor()
    }

    func saveToGallery() {
        let plan = plan()
        switch plan["plan"]["plan"].string {
        case "keep":
            break
        case "ask":
            question = .saveChanges(
                name: plan["plan"]["name"].string ?? "", body: plan["plan"]["body"].string ?? "",
                use: false)
        default:
            newName = plan["new_name"].string ?? label
            question = .name
        }
    }

    /// The answer to "Save Changes?".
    func saveChanges(name: String, replace: Bool, use: Bool) {
        var arguments = scene.json
        arguments["name"] = .string(name)
        arguments["old_label"] = .string(savedLabel)
        arguments["answer"] = replace ? "replace" : "new"
        let target = Bridge.ask("save_target", arguments).string ?? name
        guard let key = savePreset(target) else { return }
        if use {
            show(key)
        } else {
            app.say(
                replace
                    ? "Saved the changes to “\(target)”" : "Saved to the gallery as “\(target)”")
        }
    }

    /// The answer to "Save to Gallery".
    func saveNamed() {
        let name = newName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, savePreset(name) != nil else { return }
        app.say("Saved to the gallery as “\(name)”")
    }

    func askDelete() {
        if let name = ownName { question = .delete(name: name) }
    }

    func delete(_ name: String) {
        Bridge.service("delete_preset", ["key": .string("\(generator)/own/\(name)")])
        app.closeEditor()
    }

    // --- Exporting ----------------------------------------------------------------

    /// The sizes a picture can be exported at.
    func sizes() -> JSON { Bridge.ask("sizes", ["screens": Desktop.screens()]) }

    func exportPicture(to url: URL, width: Int, height: Int) {
        let request = RenderRequest(scene: scene, width: width, height: height, draft: nil)
        let cancel = CancelFlag()
        exportCancel = cancel
        exporting = true
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try request.export(to: url, cancel: cancel) }
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self.exporting = false
                    switch result {
                    case .success(let file?):
                        self.app.say("Saved as “\(file.lastPathComponent)”", file: file)
                    case .success(nil):
                        break
                    case .failure(let error):
                        self.app.say("Could not save the picture: \(error.localizedDescription)")
                    }
                }
            }
        }
    }

    func cancelExport() { exportCancel?.cancel() }

    func cycleInfo(dense: Int) -> JSON {
        var arguments = scene.json
        arguments["dense"] = .number(Double(dense))
        return Bridge.ask("cycle_info", arguments)
    }

    func exportCycle(
        into folder: URL, width: Int, height: Int, dense: Int, format: String, dynamic: Bool
    ) {
        let request = RenderRequest(scene: scene, width: width, height: height, draft: nil)
        let cancel = CancelFlag()
        exportCancel = cancel
        building = (0, 0)
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { () -> (BuiltCycle, URL?)? in
                let built = try request.exportCycle(
                    into: folder, dense: dense, format: format, cancel: cancel
                ) { done, total in
                    DispatchQueue.main.async {
                        MainActor.assumeIsolated {
                            if self.building != nil { self.building = (done, total) }
                        }
                    }
                }
                guard let built else { return nil }
                let heic = dynamic ? try DynamicWallpaper.write(built) : nil
                return (built, heic)
            }
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self.building = nil
                    switch result {
                    case .success(let made?):
                        self.app.say(
                            "Saved as “\(made.0.folder.lastPathComponent)”",
                            file: made.1 ?? made.0.folder)
                    case .success(nil):
                        break
                    case .failure(let error):
                        self.app.say("Could not build the day cycle: \(error.localizedDescription)")
                    }
                }
            }
        }
    }
}
