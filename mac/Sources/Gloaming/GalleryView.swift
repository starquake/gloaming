// The gallery: the wallpapers as tiles, the generators in the sidebar, and
// how the desktop is kept in the inspector.

import SwiftUI

struct GalleryView: View {
    @EnvironmentObject var app: AppModel

    private var selection: Binding<String?> {
        Binding(
            get: { app.category ?? "all" },
            set: { app.category = $0 == "all" ? nil : $0 })
    }

    var body: some View {
        NavigationSplitView {
            List(selection: selection) {
                Label("All Wallpapers", systemImage: "square.grid.2x2").tag("all")
                Section("Generators") {
                    ForEach(app.kinds) { kind in
                        Label(kind.title, systemImage: kind.symbol).tag(kind.id)
                    }
                }
            }
            .navigationSplitViewColumnWidth(min: 170, ideal: 190, max: 260)
        } detail: {
            TileGrid()
                .navigationTitle(title)
                .navigationSubtitle(subtitle)
                .inspector(isPresented: $app.showInspector) {
                    DesktopInspector()
                        .inspectorColumnWidth(min: 260, ideal: 300, max: 380)
                }
        }
        .searchable(text: $app.search, placement: .toolbar, prompt: "Search wallpapers")
        .toolbar {
            ToolbarItemGroup {
                Menu {
                    ForEach(app.kinds) { kind in
                        Button {
                            app.newWallpaper(kind.id)
                        } label: {
                            Label(kind.title, systemImage: kind.symbol)
                        }
                    }
                } label: {
                    Label("New Wallpaper", systemImage: "plus")
                } primaryAction: {
                    app.newWallpaper(app.category ?? app.kinds.first?.id ?? "synth")
                }
                .help("New wallpaper")
                Button {
                    Bridge.service("next")
                } label: {
                    Label("Next", systemImage: "forward.end")
                }
                .help("Show the next ticked wallpaper now")
                .disabled(!app.managing || !app.rotates)
                Button {
                    app.showInspector.toggle()
                } label: {
                    Label("Desktop and Timing", systemImage: "sidebar.trailing")
                }
                .help("Show or hide how the desktop is kept")
            }
        }
        .sheet(isPresented: $app.choosingSurprise) { SurpriseSheet() }
        .alert(
            "Delete “\(app.deleting?.name ?? "")”?",
            isPresented: Binding(get: { app.deleting != nil }, set: { if !$0 { app.deleting = nil } }),
            presenting: app.deleting
        ) { tile in
            Button("Delete", role: .destructive) { app.delete(tile) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text(
                "It is removed from the gallery. A wallpaper made from it stays on the desktop until the next one."
            )
        }
    }

    private var title: String {
        if app.searching { return "Search Results" }
        return app.category.flatMap(app.kind)?.title ?? "All Wallpapers"
    }

    private var subtitle: String {
        let count = app.shownTiles.count
        return count == 1 ? "1 wallpaper" : "\(count) wallpapers"
    }
}

private struct TileGrid: View {
    @EnvironmentObject var app: AppModel
    @ObservedObject private var thumbs = AppModel.shared.thumbs

    private let columns = [GridItem(.adaptive(minimum: 190, maximum: 300), spacing: 20)]

    var body: some View {
        let tiles = app.shownTiles
        ScrollView {
            if tiles.isEmpty, app.searching {
                ContentUnavailableView.search(text: app.search)
                    .padding(.top, 80)
            } else {
                LazyVGrid(columns: columns, alignment: .leading, spacing: 22) {
                    if !app.searching {
                        SurpriseTile()
                    }
                    ForEach(tiles) { tile in
                        WallpaperTile(tile: tile, request: app.thumbRequest(tile.scene))
                    }
                    if !app.searching {
                        NewTile()
                    }
                }
                .padding(20)
            }
        }
        .background(Color(nsColor: .windowBackgroundColor))
        .onAppear(perform: want)
        .onChange(of: tiles) { want() }
        .onChange(of: app.snapshot["native"]) { want() }
        .onChange(of: app.snapshot["crop"]) { want() }
    }

    /// Ask for the thumbnails of the tiles that show, and those of the
    /// Surprise Me tile.
    private func want() {
        var scenes = app.shownTiles.map(\.scene)
        scenes += SurpriseTile.scenes(app)
        thumbs.want(scenes.map(app.thumbRequest))
    }
}

/// The part of a wallpaper a tile shows: that of one screen.
struct Thumb: View {
    @EnvironmentObject var app: AppModel
    @ObservedObject private var thumbs = AppModel.shared.thumbs
    let request: RenderRequest

    var body: some View {
        Color(nsColor: .quaternaryLabelColor)
            .overlay {
                if let image = part {
                    Image(decorative: image, scale: 1)
                        .resizable()
                        .aspectRatio(contentMode: .fill)
                        .transition(.opacity)
                } else {
                    ProgressView().controlSize(.small)
                }
            }
            .clipped()
    }

    private var part: CGImage? {
        if let whole = thumbs.bundledImage(request.scene) { return whole }
        guard let image = thumbs.image(request) else { return nil }
        let (left, right) = app.crop
        if left <= 0, right >= 1 { return image }
        let width = Double(image.width)
        let rect = CGRect(
            x: (left * width).rounded(), y: 0,
            width: max(((right - left) * width).rounded(), 1), height: Double(image.height))
        return image.cropping(to: rect) ?? image
    }
}

/// What every tile has: a picture to click, a box to tick, and two lines of
/// text.
private struct TileFrame<Picture: View, Corner: View>: View {
    @EnvironmentObject var app: AppModel
    let key: String
    let name: String
    let detail: String
    @ViewBuilder var picture: Picture
    /// The buttons that show at the top right while the pointer is over
    /// the tile.
    @ViewBuilder var corner: Corner
    @State private var hovering = false

    private var ticked: Bool { app.ticked.contains(key) }
    private var showing: Bool { app.showing == key }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button {
                app.show(key)
            } label: {
                picture
                    .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay {
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .strokeBorder(.separator, lineWidth: 0.5)
                    }
                    .padding(3)
                    .overlay {
                        if showing {
                            RoundedRectangle(cornerRadius: 12.5, style: .continuous)
                                .strokeBorder(Color.accentColor, lineWidth: 3)
                        }
                    }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help("Choose \(name)")
            .accessibilityLabel("Choose \(name)")
            .accessibilityAddTraits(showing ? .isSelected : [])
            .overlay(alignment: .topLeading) {
                if hovering || ticked {
                    Toggle(
                        "Take Turns: \(name)",
                        isOn: Binding(get: { ticked }, set: { _ in app.toggle(key) })
                    )
                    .toggleStyle(.checkbox)
                    .labelsHidden()
                    .padding(5)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 6))
                    .padding(10)
                    .help("Take turns on the desktop")
                }
            }
            .overlay(alignment: .topTrailing) {
                if hovering {
                    HStack(spacing: 6) { corner }
                        .padding(10)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                if showing {
                    Label("On the desktop", systemImage: "desktopcomputer")
                        .labelStyle(.iconOnly)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.white)
                        .padding(5)
                        .background(Color.accentColor, in: Circle())
                        .padding(10)
                        .help("On your desktop now")
                }
            }
            VStack(alignment: .leading, spacing: 1) {
                Text(name)
                    .font(.callout.weight(.medium))
                    .lineLimit(1)
                Text(detail)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            .padding(.horizontal, 5)
        }
        .onHover { hovering = $0 }
    }
}

/// A round button over a tile's picture.
private struct CornerButton: View {
    let title: String
    let symbol: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.callout.weight(.medium))
                .frame(width: 26, height: 26)
                .background(.regularMaterial, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .help(title)
        .accessibilityLabel(title)
    }
}

private struct WallpaperTile: View {
    @EnvironmentObject var app: AppModel
    let tile: Tile
    let request: RenderRequest

    var body: some View {
        TileFrame(key: tile.key, name: tile.name, detail: detail) {
            Thumb(request: request)
                .aspectRatio(16 / 10, contentMode: .fit)
        } corner: {
            CornerButton(title: "Edit \(tile.name)", symbol: "slider.horizontal.3") { app.edit(tile) }
        }
        .contextMenu {
            Button("Use as Wallpaper") { app.show(tile.key) }
            Button(app.ticked.contains(tile.key) ? "Stop Taking Turns" : "Take Turns on the Desktop") {
                app.toggle(tile.key)
            }
            Divider()
            Button("Edit") { app.edit(tile) }
            Button("Duplicate") { app.duplicate(tile) }
            if tile.own {
                Divider()
                Button("Delete…", role: .destructive) { app.deleting = tile }
            }
        }
    }

    private var detail: String {
        tile.own ? "\(tile.title) · yours" : tile.title
    }
}

private struct SurpriseTile: View {
    @EnvironmentObject var app: AppModel

    /// One built-in wallpaper of every generator, for the picture.
    static func scenes(_ app: AppModel) -> [SceneSpec] {
        app.kinds.compactMap { kind in
            app.tiles.first { $0.scene.generator == kind.id && !$0.own }?.scene
        }
    }

    var body: some View {
        TileFrame(
            key: randomKey, name: "Surprise Me",
            detail: app.daily ? "A new scene every day" : "A new scene when you click Next"
        ) {
            let scenes = SurpriseTile.scenes(app)
            Color.black
                .aspectRatio(16 / 10, contentMode: .fit)
                .overlay {
                    HStack(spacing: 0) {
                        ForEach(scenes, id: \.self) { scene in
                            Thumb(request: app.thumbRequest(scene))
                        }
                    }
                    .overlay(.black.opacity(0.25))
                    .overlay {
                        Image(systemName: "dice")
                            .font(.system(size: 34, weight: .medium))
                            .foregroundStyle(.white)
                            .shadow(radius: 6)
                    }
                }
                .clipped()
        } corner: {
            CornerButton(title: "Choose What Surprise Me Picks", symbol: "slider.horizontal.3") {
                app.choosingSurprise = true
            }
        }
        .contextMenu {
            Button("Use as Wallpaper") { app.show(randomKey) }
            Button(app.ticked.contains(randomKey) ? "Stop Taking Turns" : "Take Turns on the Desktop") {
                app.toggle(randomKey)
            }
            Divider()
            Button("Choose What Surprise Me Picks…") { app.choosingSurprise = true }
        }
    }
}

private struct NewTile: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Group {
                if let category = app.category {
                    Button {
                        app.newWallpaper(category)
                    } label: {
                        picture
                    }
                    .buttonStyle(.plain)
                } else {
                    Menu {
                        ForEach(app.kinds) { kind in
                            Button {
                                app.newWallpaper(kind.id)
                            } label: {
                                Label(kind.title, systemImage: kind.symbol)
                            }
                        }
                    } label: {
                        picture
                    }
                    .menuStyle(.button)
                    .buttonStyle(.plain)
                    .menuIndicator(.hidden)
                }
            }
            .help(name)
            .accessibilityLabel(name)
            VStack(alignment: .leading, spacing: 1) {
                Text("New Wallpaper").font(.callout.weight(.medium))
                Text(app.category.flatMap(app.kind)?.title ?? "Choose a generator")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 5)
        }
    }

    private var name: String {
        if let kind = app.category.flatMap(app.kind) { return "New \(kind.title) wallpaper" }
        return "New wallpaper"
    }

    private var picture: some View {
        RoundedRectangle(cornerRadius: 10, style: .continuous)
            .strokeBorder(.tertiary, style: StrokeStyle(lineWidth: 1.5, dash: [6, 4]))
            .aspectRatio(16 / 10, contentMode: .fit)
            .overlay {
                Image(systemName: "plus")
                    .font(.system(size: 26, weight: .light))
                    .foregroundStyle(.secondary)
            }
            .padding(3)
            .contentShape(Rectangle())
    }
}
