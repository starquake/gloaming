// Exporting: a picture through the save panel, with its size and format
// under the file name; a day cycle through a sheet of its own.

import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// A size to export at, as the Rust side lists them (`sizes`).
struct SizeChoice: Identifiable, Hashable {
    var name: String
    var label: String
    var width: Int
    var height: Int
    var custom: Bool
    var id: String { name }
}

/// The size chosen for an export; remembered between runs.
@MainActor
final class SizeOptions: ObservableObject {
    let choices: [SizeChoice]
    let limits: ClosedRange<Int>
    @Published var name: String
    @Published var customWidth: Int
    @Published var customHeight: Int
    @Published var format = "png" { didSet { formatChanged?() } }
    var formatChanged: (() -> Void)?

    init(_ editor: EditorModel) {
        let sizes = editor.sizes()
        choices = sizes["choices"].array.map {
            SizeChoice(
                name: $0["name"].string ?? "", label: $0["label"].string ?? "",
                width: $0["width"].int ?? 0, height: $0["height"].int ?? 0,
                custom: $0["custom"].bool ?? false)
        }
        limits = (sizes["min"].int ?? 16)...(sizes["max"].int ?? 16384)
        let state = editor.app.state
        let remembered = state["size_name"].string ?? ""
        name = choices.contains { $0.name == remembered } ? remembered : choices.first?.name ?? ""
        let native = editor.app.nativeSize
        customWidth = state["custom_width"].int.flatMap { $0 > 0 ? $0 : nil } ?? native.width
        customHeight = state["custom_height"].int.flatMap { $0 > 0 ? $0 : nil } ?? native.height
    }

    var choice: SizeChoice? { choices.first { $0.name == name } }
    var isCustom: Bool { choice?.custom ?? false }

    var size: (width: Int, height: Int) {
        let clamp = { (value: Int) in min(max(value, self.limits.lowerBound), self.limits.upperBound) }
        if let choice, !choice.custom { return (choice.width, choice.height) }
        return (clamp(customWidth), clamp(customHeight))
    }

    func remember(_ app: AppModel) {
        app.remember { state in
            state["size_name"] = .string(name)
            state["custom_width"] = .number(Double(customWidth))
            state["custom_height"] = .number(Double(customHeight))
        }
    }
}

/// The rows that choose a size, for a form.
struct SizeRows: View {
    @ObservedObject var options: SizeOptions

    var body: some View {
        Picker("Size", selection: $options.name) {
            ForEach(options.choices) { choice in
                Text(choice.label).tag(choice.name)
            }
        }
        if options.isCustom {
            LabeledContent("Width") {
                TextField("Width", value: $options.customWidth, format: .number.grouping(.never))
                    .labelsHidden()
                    .frame(width: 80)
            }
            LabeledContent("Height") {
                TextField("Height", value: $options.customHeight, format: .number.grouping(.never))
                    .labelsHidden()
                    .frame(width: 80)
            }
        }
    }
}

@MainActor
enum ExportPanel {
    /// "Export Picture…": the scene in the editor as a PNG or JPEG file,
    /// at any size.
    static func present(_ editor: EditorModel) {
        guard let window = NSApp.keyWindow ?? NSApp.mainWindow else { return }
        let options = SizeOptions(editor)
        let panel = NSSavePanel()
        panel.title = "Export Picture"
        panel.message = "The scene in the editor as a PNG or JPEG file, at any size."
        panel.prompt = "Export"
        panel.nameFieldStringValue = editor.fileStem
        panel.allowedContentTypes = [.png]
        panel.canCreateDirectories = true
        if let folder = editor.app.state["folder"].string {
            panel.directoryURL = URL(fileURLWithPath: folder)
        }
        options.formatChanged = { [weak panel, weak options] in
            panel?.allowedContentTypes = [options?.format == "jpg" ? .jpeg : .png]
        }
        let accessory = NSHostingView(
            rootView: Form {
                SizeRows(options: options)
                Picker("Format", selection: Binding(get: { options.format }, set: { options.format = $0 })) {
                    Text("PNG picture").tag("png")
                    Text("JPEG picture").tag("jpg")
                }
            }
            .padding(12)
            .frame(width: 420))
        accessory.frame.size = accessory.fittingSize
        panel.accessoryView = accessory
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            options.remember(editor.app)
            editor.app.remember {
                $0["folder"] = .string(url.deletingLastPathComponent().path)
            }
            let size = options.size
            editor.exportPicture(to: url, width: size.width, height: size.height)
        }
    }
}

/// "Export Day Cycle…": the scene for every hour of the day.
struct CycleSheet: View {
    @ObservedObject var editor: EditorModel
    @StateObject private var options: SizeOptions
    @State private var dense = 10
    @State private var dynamic = true
    @Environment(\.dismiss) private var dismiss

    init(editor: EditorModel) {
        self.editor = editor
        _options = StateObject(wrappedValue: SizeOptions(editor))
    }

    var body: some View {
        let info = editor.cycleInfo(dense: dense)
        VStack(spacing: 0) {
            Form {
                Section {
                    SizeRows(options: options)
                    LabeledContent {
                        HStack(spacing: 6) {
                            Text(dense == 0 ? "Hourly only" : "\(dense) minutes")
                                .monospacedDigit()
                            Stepper("Extra Frames Every", value: $dense, in: 0...30, step: 5)
                                .labelsHidden()
                        }
                    } label: {
                        Text("Extra Frames Every")
                        Text("Around sunrise and sunset")
                    }
                    Picker("Format", selection: $options.format) {
                        Text("JPEG (about 2.5 MB a frame)").tag("jpg")
                        Text("PNG (about 16 MB a frame)").tag("png")
                    }
                    LabeledContent {
                        Text("\(info["sunrise"].string ?? "") – \(info["sunset"].string ?? "")")
                            .monospacedDigit()
                    } label: {
                        Text("Sun Times")
                        Text("Change them under Time of Day")
                    }
                    LabeledContent("Frames") {
                        Text("\(info["frames"].int ?? 0)").monospacedDigit()
                    }
                } header: {
                    Text("Export Day Cycle")
                        .font(.headline)
                        .foregroundStyle(.primary)
                }
                Section {
                    Note(
                        text:
                            "Saves this scene for every hour of the day, in a folder of its own. For a wallpaper that follows the clock by itself, choose Day Cycle in the gallery instead."
                    )
                }
                Section {
                    Toggle(isOn: $dynamic) {
                        Text("Also Make a Dynamic Wallpaper")
                        Text(
                            "One HEIC file with all the frames. Added in System Settings > Wallpaper, macOS changes it with the time of day."
                        )
                    }
                }
            }
            .formStyle(.grouped)
            Divider()
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button("Choose Folder…") { choose() }
                    .keyboardShortcut(.defaultAction)
            }
            .padding()
        }
        .frame(width: 480)
        .onAppear { options.format = "jpg" }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.title = "Folder for the Day Cycle"
        panel.message = "The day cycle gets a folder of its own inside the one you choose."
        panel.prompt = "Build Here"
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        if let folder = editor.app.state["folder"].string {
            panel.directoryURL = URL(fileURLWithPath: folder)
        }
        guard panel.runModal() == .OK, let folder = panel.url else { return }
        options.remember(editor.app)
        editor.app.remember { $0["folder"] = .string(folder.path) }
        let size = options.size
        dismiss()
        editor.exportCycle(
            into: folder, width: size.width, height: size.height, dense: dense,
            format: options.format, dynamic: dynamic)
    }
}

struct BuildingSheet: View {
    @ObservedObject var editor: EditorModel

    var body: some View {
        let building = editor.building ?? (0, 0)
        VStack(alignment: .leading, spacing: 12) {
            Text("Building Day Cycle").font(.headline)
            if building.total > 0 {
                ProgressView(value: Double(building.done), total: Double(building.total)) {
                    Text("\(building.done) of \(building.total) frames").monospacedDigit()
                }
            } else {
                ProgressView { Text("Starting…") }
                    .progressViewStyle(.linear)
            }
            Text("Frames that are finished are kept if you stop.")
                .font(.footnote)
                .foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("Stop") { editor.cancelExport() }
                    .keyboardShortcut(.cancelAction)
            }
        }
        .padding(20)
        .frame(width: 380)
    }
}
