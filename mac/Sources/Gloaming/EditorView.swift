// The editor: the picture large, a run of seeds to choose from, and the
// generator's settings beside it.

import SwiftUI

struct EditorView: View {
    @EnvironmentObject var app: AppModel
    @ObservedObject var editor: EditorModel

    var body: some View {
        Group {
            if editor.variations {
                VariationsView(editor: editor)
            } else {
                PreviewView(editor: editor)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(nsColor: .underPageBackgroundColor))
        .inspector(isPresented: $editor.showSettings) {
            SettingsForm(editor: editor)
                .inspectorColumnWidth(min: 300, ideal: 340, max: 440)
        }
        .navigationTitle(editor.label.isEmpty ? editor.title : editor.label)
        .navigationSubtitle(editor.subtitle)
        .toolbar { toolbar }
        .alert(
            editor.question?.title ?? "",
            isPresented: Binding(
                get: { editor.question != nil }, set: { if !$0 { editor.question = nil } }),
            presenting: editor.question
        ) { question in
            switch question {
            case .discard(_, let then):
                Button("Discard", role: .destructive, action: then)
                Button("Cancel", role: .cancel) {}
            case .saveChanges(let name, _, let use):
                Button("Save as New") { editor.saveChanges(name: name, replace: false, use: use) }
                    .keyboardShortcut(.defaultAction)
                Button("Replace", role: .destructive) {
                    editor.saveChanges(name: name, replace: true, use: use)
                }
                Button("Cancel", role: .cancel) {}
            case .name:
                TextField("Name", text: $editor.newName)
                Button("Save") { editor.saveNamed() }
                    .keyboardShortcut(.defaultAction)
                Button("Cancel", role: .cancel) {}
            case .delete(let name):
                Button("Delete", role: .destructive) { editor.delete(name) }
                Button("Cancel", role: .cancel) {}
            }
        } message: { question in
            switch question {
            case .discard(let body, _): Text(body)
            case .saveChanges(_, let body, _): Text(body)
            case .name:
                Text(
                    "The seed and the generator’s settings are saved as one of your own wallpapers. One with the same name is replaced."
                )
            case .delete:
                Text(
                    "It is removed from the gallery. A wallpaper made from it stays on the desktop until the next one."
                )
            }
        }
        .sheet(isPresented: $editor.exportingCycle) { CycleSheet(editor: editor) }
        .sheet(isPresented: Binding(get: { editor.building != nil }, set: { _ in })) {
            BuildingSheet(editor: editor)
        }
        .sheet(isPresented: Binding(get: { editor.exporting }, set: { _ in })) {
            VStack(spacing: 14) {
                ProgressView()
                Text("Rendering at full size…")
                Button("Cancel", role: .cancel) { editor.cancelExport() }
                    .keyboardShortcut(.cancelAction)
            }
            .padding(28)
            .frame(minWidth: 260)
        }
    }

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .navigation) {
            Button {
                editor.back()
            } label: {
                Label("Gallery", systemImage: "chevron.backward")
            }
            .help("Back to the gallery")
        }
        ToolbarItem(placement: .principal) {
            Picker("View", selection: $editor.variations) {
                Label("Preview", systemImage: "photo").tag(false)
                Label("Variations", systemImage: "square.grid.3x2").tag(true)
            }
            .pickerStyle(.segmented)
            .help("The picture, or a run of seeds to choose from")
        }
        ToolbarItemGroup {
            if !app.dividers.isEmpty {
                Toggle(isOn: $editor.showDividers) {
                    Label("Screen Edges", systemImage: "rectangle.split.2x1")
                }
                .help("Show where the screens meet")
                .disabled(editor.variations)
            }
            Toggle(isOn: $editor.actualSize) {
                Label("Actual Size", systemImage: "1.magnifyingglass")
            }
            .help("Actual size")
            .disabled(editor.variations)
            Menu {
                Button("Save to Gallery…") { editor.saveToGallery() }
                    .disabled(!editor.canSave)
                Divider()
                Button("Export Picture…") { ExportPanel.present(editor) }
                Button("Export Day Cycle…") { editor.exportingCycle = true }
                    .disabled(!editor.cycles)
                if editor.ownName != nil {
                    Divider()
                    Button("Delete from Gallery…", role: .destructive) { editor.askDelete() }
                }
            } label: {
                Label("Save and Export", systemImage: "square.and.arrow.up")
            }
            .help("Save and export")
            Button("Use as Wallpaper") { editor.useAsWallpaper() }
                .buttonStyle(.borderedProminent)
                .help("Save to the gallery and put it on the desktop")
            Button {
                editor.showSettings.toggle()
            } label: {
                Label("Settings", systemImage: "sidebar.trailing")
            }
            .help("Show or hide the settings")
        }
    }
}

// --- The preview -------------------------------------------------------------------

private struct PreviewView: View {
    @EnvironmentObject var app: AppModel
    @ObservedObject var editor: EditorModel
    @Environment(\.displayScale) private var scale

    var body: some View {
        GeometryReader { area in
            ZStack {
                if let image = editor.preview {
                    if editor.actualSize, image.width >= app.nativeSize.width {
                        ScrollView([.horizontal, .vertical]) {
                            Image(decorative: image, scale: scale)
                                .interpolation(.none)
                        }
                    } else {
                        Image(decorative: image, scale: 1)
                            .resizable()
                            .aspectRatio(
                                CGFloat(app.nativeSize.width) / CGFloat(app.nativeSize.height),
                                contentMode: .fit
                            )
                            .overlay { if editor.showDividers { dividers } }
                            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                            .shadow(color: .black.opacity(0.3), radius: 12, y: 4)
                            .padding(24)
                    }
                }
                if let failure = editor.failure {
                    ContentUnavailableView(
                        "Could Not Render", systemImage: "exclamationmark.triangle",
                        description: Text(failure))
                } else if editor.rendering {
                    status
                }
            }
            .frame(width: area.size.width, height: area.size.height)
            .onAppear { measure(area.size) }
            .onChange(of: area.size) { measure(area.size) }
            .onChange(of: scale) { measure(area.size) }
        }
    }

    private func measure(_ size: CGSize) {
        // As wide as the picture gets inside the area and its margins.
        let aspect = CGFloat(app.nativeSize.width) / CGFloat(max(app.nativeSize.height, 1))
        let width = min(size.width - 48, (size.height - 48) * aspect)
        editor.previewPixels = Int(max(width, 1) * scale)
    }

    /// Lines where one screen ends and the next begins.
    private var dividers: some View {
        GeometryReader { picture in
            ForEach(app.dividers, id: \.self) { at in
                Rectangle()
                    .fill(.white.opacity(0.85))
                    .frame(width: 1)
                    .shadow(color: .black, radius: 1)
                    .offset(x: picture.size.width * at)
            }
        }
        .allowsHitTesting(false)
    }

    private var status: some View {
        VStack {
            Spacer()
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(editor.actualSize ? "Rendering at full size…" : "Rendering…")
                    .font(.callout)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(.regularMaterial, in: Capsule())
            .padding(.bottom, 32)
        }
    }
}

// --- The variations ----------------------------------------------------------------

private struct VariationsView: View {
    @EnvironmentObject var app: AppModel
    @ObservedObject var editor: EditorModel

    private let columns = Array(repeating: GridItem(.flexible(), spacing: 16), count: 3)

    var body: some View {
        let seeds = editor.variationSeeds
        VStack(spacing: 0) {
            HStack {
                Button {
                    editor.stepSeeds(-variationCount)
                } label: {
                    Label("Previous Seeds", systemImage: "chevron.backward")
                }
                .disabled(editor.seed <= 0)
                .help("Previous seeds")
                Spacer()
                Text(
                    seeds.count > 1
                        ? "Seeds \(String(seeds[0])) – \(String(seeds[seeds.count - 1]))"
                        : "Seed \(String(editor.seed))"
                )
                .font(.headline)
                .monospacedDigit()
                Spacer()
                Button {
                    editor.stepSeeds(variationCount)
                } label: {
                    Label("Next Seeds", systemImage: "chevron.forward")
                        .labelStyle(TrailingIcon())
                }
                .disabled(editor.seed + variationCount > maxSeed)
                .help("Next seeds")
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 10)
            Divider()
            ScrollView {
                LazyVGrid(columns: columns, spacing: 16) {
                    ForEach(seeds, id: \.self) { seed in
                        Button {
                            editor.setSeed(seed)
                            editor.variations = false
                        } label: {
                            VStack(spacing: 5) {
                                Color(nsColor: .quaternaryLabelColor)
                                    .aspectRatio(aspect, contentMode: .fit)
                                    .overlay {
                                        if let image = editor.variationImages[seed] {
                                            Image(decorative: image, scale: 1)
                                                .resizable()
                                                .aspectRatio(contentMode: .fill)
                                        } else {
                                            ProgressView().controlSize(.small)
                                        }
                                    }
                                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                                    .overlay {
                                        if seed == editor.seed {
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .strokeBorder(Color.accentColor, lineWidth: 3)
                                        }
                                    }
                                Text(String(seed))
                                    .font(.caption)
                                    .monospacedDigit()
                                    .foregroundStyle(.secondary)
                            }
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .help("Open seed \(String(seed))")
                        .accessibilityLabel("Open seed \(String(seed))")
                    }
                }
                .padding(20)
            }
        }
    }

    private var aspect: CGFloat {
        CGFloat(app.nativeSize.width) / CGFloat(max(app.nativeSize.height, 1))
    }
}

private struct TrailingIcon: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 4) {
            configuration.title
            configuration.icon
        }
    }
}

// --- The settings ------------------------------------------------------------------

private struct SettingsForm: View {
    @ObservedObject var editor: EditorModel

    var body: some View {
        Form {
            Section("Picture") {
                LabeledContent("Seed") {
                    HStack(spacing: 6) {
                        TextField(
                            "Seed",
                            value: Binding(get: { editor.seed }, set: { editor.setSeed($0) }),
                            format: .number.grouping(.never)
                        )
                        .labelsHidden()
                        .multilineTextAlignment(.trailing)
                        .monospacedDigit()
                        .frame(minWidth: 90)
                        Stepper(
                            "Seed",
                            value: Binding(get: { editor.seed }, set: { editor.setSeed($0) }),
                            in: 0...maxSeed
                        )
                        .labelsHidden()
                        Button {
                            editor.randomSeed()
                        } label: {
                            Label("Random Seed", systemImage: "dice")
                                .labelStyle(.iconOnly)
                        }
                        .help("Random seed")
                    }
                }
            }
            ForEach(Array(editor.groups.enumerated()), id: \.offset) { _, group in
                Section(group["title"].string ?? "") {
                    Group {
                        ForEach(group["controls"].array, id: \.self) { control in
                            ControlRow(editor: editor, control: control)
                                .disabled(control["enabled"].bool == false)
                        }
                    }
                    .disabled(group["enabled"].bool == false)
                    if let description = group["description"].string, !description.isEmpty {
                        Note(text: description)
                    }
                }
            }
        }
        .formStyle(.grouped)
    }
}

/// A title with a smaller line under it, when there is one.
private struct RowLabel: View {
    let control: JSON

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(control["title"].string ?? "")
            if let subtitle = control["subtitle"].string, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

func clockText(hours: Double) -> String {
    let minutes = Int((hours * 60).rounded()) % 1440
    return String(format: "%02d:%02d", minutes / 60, minutes % 60)
}

/// One control of a generator's settings, as the Rust side describes it
/// (`mac/src/controls.rs`).
private struct ControlRow: View {
    @ObservedObject var editor: EditorModel
    let control: JSON

    private var key: String { control["key"].string ?? "" }
    private var value: JSON { editor.value(key) }

    var body: some View {
        switch control["type"].string {
        case "choice":
            Picker(
                selection: Binding(
                    get: { value.string ?? "" }, set: { editor.set(key, .string($0)) })
            ) {
                ForEach(control["options"].array, id: \.self) { option in
                    Text(option["title"].string ?? "").tag(option["value"].string ?? "")
                }
            } label: {
                RowLabel(control: control)
            }
        case "toggle":
            Toggle(
                isOn: Binding(get: { value.bool ?? false }, set: { editor.set(key, .bool($0)) })
            ) {
                RowLabel(control: control)
            }
        case "slider":
            slider
        case "number":
            let range = (control["min"].int ?? 0)...(control["max"].int ?? 100)
            let number = Binding(
                get: { value.int ?? range.lowerBound },
                set: { editor.set(key, .number(Double(min(max($0, range.lowerBound), range.upperBound)))) })
            LabeledContent {
                HStack(spacing: 6) {
                    TextField(control["title"].string ?? "", value: number, format: .number)
                        .labelsHidden()
                        .multilineTextAlignment(.trailing)
                        .frame(width: 60)
                    Stepper(control["title"].string ?? "", value: number, in: range)
                        .labelsHidden()
                }
            } label: {
                RowLabel(control: control)
            }
        case "minutes":
            minutes
        case "set":
            ForEach(control["options"].array, id: \.self) { option in
                Toggle(isOn: member(option["value"].string ?? "")) {
                    RowLabel(control: option)
                }
                .disabled(option["enabled"].bool == false)
            }
        default:
            EmptyView()
        }
    }

    private var slider: some View {
        let low = control["min"].double ?? 0
        let high = control["max"].double ?? 1
        let step = control["step"].double ?? 0.01
        let number = Binding(
            get: { min(max(value.double ?? low, low), high) },
            set: { new in
                // Whole steps, without the noise of adding fractions.
                let stepped = ((new - low) / step).rounded() * step + low
                editor.set(key, .number((stepped * 10000).rounded() / 10000))
            })
        let clock = control["format"].string == "clock"
        return VStack(alignment: .leading, spacing: 4) {
            HStack {
                RowLabel(control: control)
                Spacer()
                Text(
                    clock
                        ? clockText(hours: number.wrappedValue)
                        : number.wrappedValue.formatted(.number.precision(.fractionLength(2)))
                )
                .monospacedDigit()
                .foregroundStyle(.secondary)
            }
            Slider(value: number, in: low...high) {
                Text(control["title"].string ?? "")
            }
            .labelsHidden()
        }
        .contextMenu {
            if let mark = control["mark"].double {
                Button("Reset to Default") { editor.set(key, .number(mark)) }
            }
        }
    }

    /// A time of the day, kept as minutes after midnight.
    private var minutes: some View {
        let low = control["min"].int ?? 0
        let high = max(control["max"].int ?? 1439, low)
        let day = Calendar.current.startOfDay(for: Date(timeIntervalSinceReferenceDate: 0))
        func date(_ minutes: Int) -> Date { day.addingTimeInterval(Double(minutes) * 60) }
        let time = Binding(
            get: { date(min(max(value.int ?? low, low), high)) },
            set: { new in
                let minutes = Int((new.timeIntervalSince(day) / 60).rounded())
                editor.set(key, .number(Double(min(max(minutes, low), high))))
            })
        return DatePicker(selection: time, in: date(low)...date(high), displayedComponents: .hourAndMinute) {
            RowLabel(control: control)
        }
    }

    /// Whether a name is one of a set. With `empty_means_all`, none named
    /// is all of them.
    private func member(_ name: String) -> Binding<Bool> {
        let all = control["options"].array.compactMap { $0["value"].string }
        let emptyIsAll = control["empty_means_all"].bool ?? false
        return Binding(
            get: {
                let named = value.strings
                return (emptyIsAll && named.isEmpty) || named.contains(name)
            },
            set: { on in
                var named = value.strings
                if emptyIsAll, named.isEmpty { named = all }
                named.removeAll { $0 == name }
                if on { named.append(name) }
                var ordered = all.filter(named.contains)
                if emptyIsAll, ordered.count == all.count { ordered = [] }
                // The last one cannot be switched off: none would be all.
                if emptyIsAll, ordered.isEmpty, !on { return }
                editor.set(key, .array(ordered.map(JSON.string)))
            })
    }
}
