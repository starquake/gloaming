// What the whole application knows: the generators, the gallery's tiles,
// what the background service reports, and which screen is showing.

import AppKit
import SwiftUI

struct OptionList: Identifiable, Hashable {
    var key: String
    var title: String
    var names: [(value: String, title: String)]
    var id: String { key }

    static func == (a: OptionList, b: OptionList) -> Bool { a.key == b.key }
    func hash(into hasher: inout Hasher) { hasher.combine(key) }
}

struct Kind: Identifiable, Hashable {
    var id: String
    var title: String
    var timed: Bool
    var options: [OptionList]

    /// The generator's picture in the sidebar and the menus.
    var symbol: String {
        switch id {
        case "synth": return "sun.horizon"
        case "trip": return "hurricane"
        case "neon": return "triangle"
        case "planet": return "globe.europe.africa"
        case "flow": return "wind"
        case "topo": return "mountain.2"
        case "metropolis": return "building.2"
        case "relief": return "square.stack.3d.up"
        case "tangle": return "scribble.variable"
        case "dunes": return "sun.dust"
        case "karst": return "mountain.2.fill"
        case "reliquary": return "circle.hexagongrid"
        case "bismuth": return "cube"
        case "medusa": return "drop"
        case "lanterns": return "light.beacon.max"
        case "vault": return "server.rack"
        case "habitat": return "circle.circle"
        case "paradox": return "stairs"
        case "orrery": return "gearshape.2"
        case "koi": return "fish"
        case "silk": return "water.waves"
        case "storm": return "cloud.bolt.rain"
        case "meadow": return "leaf"
        case "ice": return "snowflake"
        case "canyon": return "square.split.2x1"
        case "poster": return "square.on.circle"
        case "atoll": return "sun.horizon"
        case "blossom": return "camera.macro"
        case "circuit": return "cpu"
        case "cats": return "pawprint"
        case "lasers": return "rays"
        case "cosmos": return "sparkles"
        case "outpost": return "moon.stars"
        case "arcade": return "gamecontroller"
        case "voxels": return "cube.transparent"
        case "prompt": return "chevron.right.square"
        case "terminal": return "terminal"
        case "micro": return "desktopcomputer"
        case "vacuum": return "fan.floor"
        default: return "photo"
        }
    }
}

/// A tile of the gallery: a built-in wallpaper or one of your own.
struct Tile: Identifiable, Hashable {
    var key: String
    var name: String
    var own: Bool
    var title: String
    var label: String
    var scene: SceneSpec
    var id: String { key }
}

/// The tile that makes a new scene every time.
let randomKey = "random"
let maxSeed = 999_999_999

struct Toast: Identifiable {
    let id = UUID()
    var text: String
    /// A file to show in the Finder.
    var file: URL?
}

@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    let kinds: [Kind]
    @Published var tiles: [Tile] = []
    @Published var snapshot: JSON = .null
    @Published var editor: EditorModel?
    /// The generator whose wallpapers the gallery shows; `nil` for all.
    @Published var category: String?
    @Published var search = ""
    @Published var toast: Toast?
    @Published var choosingSurprise = false
    @Published var showInspector = true
    @Published var deleting: Tile?
    /// What the application remembers between runs (`state.json`).
    var state: JSON

    let thumbs = ThumbStore()
    let desktop = Desktop()
    private var toastTimer: Timer?

    private init() {
        kinds = Bridge.ask("kinds").array.map { kind in
            Kind(
                id: kind["id"].string ?? "",
                title: kind["title"].string ?? "",
                timed: kind["timed"].bool ?? false,
                options: kind["options"].array.map { list in
                    OptionList(
                        key: list["key"].string ?? "",
                        title: list["title"].string ?? "",
                        names: list["names"].array.map {
                            ($0["value"].string ?? "", $0["title"].string ?? "")
                        })
                })
        }
        state = Bridge.ask("state_load")
        reloadGallery()
    }

    func kind(_ id: String) -> Kind? { kinds.first { $0.id == id } }

    func start() {
        Bridge.startService { [weak self] event in self?.handle(event) }
        snapshot = Bridge.ask("snapshot")
        desktop.start()
    }

    func reloadGallery() {
        let gallery = Bridge.ask("gallery").array
        thumbs.bundled = Dictionary(
            gallery.compactMap { tile in
                tile["thumbnail"].string.map { (AppModel.scene(tile), $0) }
            }, uniquingKeysWith: { first, _ in first })
        tiles = gallery.map { tile in
            Tile(
                key: tile["key"].string ?? "",
                name: tile["name"].string ?? "",
                own: tile["own"].bool ?? false,
                title: tile["title"].string ?? "",
                label: tile["label"].string ?? "",
                scene: AppModel.scene(tile))
        }
    }

    private static func scene(_ tile: JSON) -> SceneSpec {
        SceneSpec(
            generator: tile["generator"].string ?? "",
            settings: tile["settings"],
            seed: tile["seed"].int ?? 0)
    }

    private func handle(_ event: JSON) {
        switch event["type"].string {
        case "changed":
            snapshot = event["snapshot"]
            desktop.managing = managing
        case "wallpaper":
            if let file = event["file"].string {
                // The service only hands a picture over while it makes the
                // wallpaper.
                desktop.managing = true
                desktop.show(
                    URL(fileURLWithPath: file),
                    width: event["width"].int ?? 0, height: event["height"].int ?? 0,
                    atStart: event["at_start"].bool ?? false,
                    frames: event["frames"].array.compactMap { frame in
                        guard let minutes = frame["minutes"].int, let file = frame["file"].string
                        else { return nil }
                        return (minutes, URL(fileURLWithPath: file))
                    })
            }
        case "presets":
            reloadGallery()
        case "error":
            say(event["message"].string ?? "Something went wrong")
        default:
            break
        }
    }

    // --- What the service reports ---------------------------------------------

    var config: JSON { snapshot["config"] }
    var managing: Bool { config["managing"].bool ?? false }
    var ticked: [String] { snapshot["ticked"].strings }
    var showing: String? { snapshot["showing"].string }
    var rotates: Bool { snapshot["rotates"].bool ?? false }
    var time: String { snapshot["time"].string ?? "fixed" }
    /// Whether the Time of Day choice changes anything for the wallpapers
    /// that can come up.
    var timeApplies: Bool { snapshot["time_applies"].bool ?? true }
    var daily: Bool { config["daily"].bool ?? false }

    /// The size a wallpaper is made at: that of the screens together.
    var nativeSize: (width: Int, height: Int) {
        let native = snapshot["native"]
        if let width = native[0].int, let height = native[1].int { return (width, height) }
        return (3840, 2160)
    }

    /// Where the screens meet, as fractions of the picture's width.
    var dividers: [Double] { snapshot["dividers"].array.compactMap(\.double) }

    /// The part of a picture's width a thumbnail shows.
    var crop: (Double, Double) {
        (snapshot["crop"][0].double ?? 0, snapshot["crop"][1].double ?? 1)
    }

    // --- The gallery --------------------------------------------------------------

    var shownTiles: [Tile] {
        let words = search.lowercased().split(separator: " ")
        return tiles.filter { tile in
            if words.isEmpty {
                return category == nil || tile.scene.generator == category
            }
            // A search looks through everything, whatever the category.
            let text = "\(tile.name) \(tile.title) \(tile.label)".lowercased()
            return words.allSatisfy { text.contains($0) }
        }
    }

    var searching: Bool { !search.trimmingCharacters(in: .whitespaces).isEmpty }

    func show(_ key: String) { Bridge.service("show", ["key": .string(key)]) }
    func toggle(_ key: String) { Bridge.service("toggle", ["key": .string(key)]) }

    func duplicate(_ tile: Tile) {
        do {
            let made = try Bridge.call("duplicate", ["key": .string(tile.key)])
            reloadGallery()
            say("Duplicated as “\(made["name"].string ?? "")”")
        } catch {
            say(error.localizedDescription)
        }
    }

    func delete(_ tile: Tile) {
        // The service takes it out of the ticked ones too, and reports that
        // the presets changed.
        Bridge.service("delete_preset", ["key": .string(tile.key)])
    }

    // --- The editor ---------------------------------------------------------------

    func edit(_ tile: Tile) {
        editor = EditorModel(
            app: self, scene: tile.scene,
            origin: tile.own ? .own(tile.name) : .copy(tile.name))
    }

    /// A new wallpaper with a generator: the settings last used with it,
    /// and a seed of its own.
    func newWallpaper(_ generator: String) {
        let settings = state["settings"][generator]
        let seed = Int.random(in: 0...maxSeed)
        editor = EditorModel(
            app: self, scene: SceneSpec(generator: generator, settings: settings, seed: seed),
            origin: .new)
    }

    func closeEditor() {
        editor?.stop()
        editor = nil
        reloadGallery()
    }

    // --- Remembering and telling --------------------------------------------------

    func remember(_ change: (inout JSON) -> Void) {
        change(&state)
        _ = Bridge.ask("state_save", ["state": state])
    }

    func say(_ text: String, file: URL? = nil) {
        toast = Toast(text: text, file: file)
        toastTimer?.invalidate()
        toastTimer = Timer.scheduledTimer(withTimeInterval: file == nil ? 4 : 8, repeats: false) {
            [weak self] _ in
            Task { @MainActor in self?.toast = nil }
        }
    }
}

/// The thumbnails of the gallery: rendered a few at a time, for the tiles
/// that are wanted now.
@MainActor
final class ThumbStore: ObservableObject {
    @Published private(set) var images: [String: CGImage] = [:]
    private let pool = RenderPool(threads: RenderPool.sideThreads, qos: .utility)
    /// The pictures that came with the application, by scene: the files,
    /// and those that were read. They are pictures of a whole 16:10
    /// screen, not of the screens here, and are shown as they are.
    var bundled: [SceneSpec: String] = [:]
    private var bundledImages: [SceneSpec: CGImage] = [:]

    func image(_ request: RenderRequest) -> CGImage? {
        images[request.key] ?? PictureCache.shared.get(request.key)
    }

    /// The picture of a built-in wallpaper that came with the application;
    /// `nil` for any other scene, or when the file cannot be read (it is
    /// rendered then, like the others).
    func bundledImage(_ scene: SceneSpec) -> CGImage? {
        if let image = bundledImages[scene] { return image }
        guard let path = bundled[scene] else { return nil }
        let url = URL(fileURLWithPath: path) as CFURL
        guard let source = CGImageSourceCreateWithURL(url, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else {
            bundled[scene] = nil
            return nil
        }
        bundledImages[scene] = image
        return image
    }

    /// Render these, in this order, instead of what was wanted before.
    func want(_ requests: [RenderRequest]) {
        var seen = Set<String>()
        let tasks = requests.compactMap { request -> RenderTask? in
            let key = request.key
            guard bundledImage(request.scene) == nil else { return nil }
            guard images[key] == nil, seen.insert(key).inserted else { return nil }
            return RenderTask(request: request) { [weak self] result in
                if case .success(let image) = result { self?.images[key] = image }
            }
        }
        pool.replace(tasks)
    }
}

extension AppModel {
    /// How a tile's thumbnail is rendered: the wallpaper as it would be on
    /// the desktop, as a draft.
    func thumbRequest(_ scene: SceneSpec) -> RenderRequest {
        let size = nativeSize
        let scale = Int(NSScreen.main?.backingScaleFactor ?? 2)
        let plan = Bridge.ask(
            "thumb_plan",
            [
                "width": .number(Double(size.width)), "height": .number(Double(size.height)),
                "crop": [.number(crop.0), .number(crop.1)], "scale": .number(Double(scale)),
            ])
        return RenderRequest(
            scene: scene, width: size.width, height: size.height, draft: plan["draft"].int,
            saved: true)
    }
}
