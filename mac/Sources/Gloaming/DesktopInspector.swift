// How the desktop is kept: what is on it now, how the wallpaper goes with
// the clock, and when it changes. Also what Surprise Me picks from.

import SwiftUI

/// A few words of explanation, as a row of a form's section.
struct Note: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .fixedSize(horizontal: false, vertical: true)
    }
}

struct DesktopInspector: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        Form {
            Section("On Your Desktop") { status }
            Section {
                Picker("Time of Day", selection: time) {
                    Text("Fixed").tag("fixed")
                    Text("Live").tag("live")
                    Text("Day Cycle").tag("cycle")
                }
                .pickerStyle(.radioGroup)
                .labelsHidden()
                // Dimmed, not hidden, while no wallpaper in use has a time
                // of day: the choice stays where it is and the note says
                // why it cannot be made now.
                .disabled(!app.timeApplies)
                Note(text: app.timeApplies ? "\(timeNote) \(timedNote)" : unavailableNote)
            } header: {
                Text("Time of Day")
            }
            Section {
                Picker("Change", selection: daily) {
                    Text("Only When I Say").tag(false)
                    Text("Every Day").tag(true)
                }
                .pickerStyle(.radioGroup)
                .labelsHidden()
                Note(text: changeNote)
            } header: {
                Text("Change")
            }
        }
        .formStyle(.grouped)
    }


    // --- On Your Desktop ----------------------------------------------------------

    @ViewBuilder private var status: some View {
        let size = app.nativeSize
        VStack(alignment: .leading, spacing: 6) {
            if app.managing {
                if let line = app.snapshot["status_line"].string {
                    Text(line)
                } else {
                    Text("Rendering…")
                }
                if app.snapshot["rendering"].bool == true, !app.snapshot["status_line"].isNull,
                    app.snapshot["building"].isNull
                {
                    HStack(spacing: 6) {
                        ProgressView().controlSize(.small)
                        Text("Rendering a new one…").foregroundStyle(.secondary)
                    }
                }
            } else {
                Text("Click a wallpaper to put it on your desktop")
                if !app.ticked.isEmpty {
                    Text(
                        "Another wallpaper was chosen in System Settings. Resume puts Gloaming’s back."
                    )
                    .foregroundStyle(.secondary)
                }
            }
            Text(
                "At \(String(size.width)) × \(String(size.height)), the size of your \(screens == 1 ? "screen" : "screens")"
            )
            .font(.footnote)
            .foregroundStyle(.secondary)
            if app.managing, let error = app.snapshot["error"].string {
                Label("Could not finish: \(error)", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        let building = app.snapshot["building"]
        if !building.isNull {
            HStack {
                ProgressView(
                    value: Double(building["done"].int ?? 0),
                    total: Double(max(building["total"].int ?? 1, 1))
                ) {
                    Text(
                        building["ahead"].bool == true
                            ? "Building Tomorrow’s Day Cycle" : "Building Day Cycle")
                }
                Button("Stop") { Bridge.service("stop_build") }
                    .help("Stop building the day cycle")
            }
        }
        HStack {
            Button("Next") { Bridge.service("next") }
                .help("Show the next ticked wallpaper now")
                .disabled(!app.managing || !app.rotates)
            if app.managing {
                Button("Stop") { Bridge.service("stop") }
                    .help("Gloaming stops making the wallpaper")
            } else {
                Button("Resume") { Bridge.service("resume") }
                    .help("Gloaming makes the wallpaper again")
                    .disabled(app.ticked.isEmpty)
            }
            Spacer()
        }
    }

    private var screens: Int { app.snapshot["screens"].int ?? 1 }

    // --- Time of Day --------------------------------------------------------------

    private var time: Binding<String> {
        Binding(
            get: { app.time },
            set: { Bridge.service("set_time", ["time": .string($0)]) })
    }

    private var timeNote: String {
        switch app.time {
        case "live":
            return app.snapshot["power_saver"].bool == true
                ? "Follows the clock: a new picture every hour while the Mac is in Low Power Mode."
                : "Follows the clock: a new picture every 10 minutes while Gloaming runs."
        case "cycle":
            return
                "Follows the clock: a whole day made in advance (a few minutes), which macOS then plays by itself."
        default:
            return "The hour set in the editor."
        }
    }

    /// Why the choice cannot be made now.
    private var unavailableNote: String {
        let timed = app.kinds.filter(\.timed).map(\.title)
        let names = ListFormatter.localizedString(byJoining: timed)
        let which = app.rotates ? "None of your wallpapers has" : "This wallpaper has no"
        return "\(which) time of day. Only \(names) scenes can have one."
    }

    private var timedNote: String {
        let timed = app.kinds.filter(\.timed).map(\.title)
        let names = ListFormatter.localizedString(byJoining: timed)
        return "For \(names) scenes; the other generators have no time of day."
    }

    // --- Change -------------------------------------------------------------------

    private var daily: Binding<Bool> {
        Binding(
            get: { app.daily },
            set: { Bridge.service("set_daily", ["daily": .bool($0)]) })
    }

    private var changeNote: String {
        let turns = "Tick the wallpapers that take turns."
        guard app.daily else { return "It changes when you click Next. \(turns)" }
        let what =
            app.ticked == [randomKey]
            ? "A new surprise after midnight." : "The next ticked wallpaper after midnight."
        return "\(what) \(turns)"
    }
}

/// What Surprise Me may pick: which generators, and which of their themes,
/// palettes and so on.
struct SurpriseSheet: View {
    @EnvironmentObject var app: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    Text(
                        "When it is its turn, Surprise Me makes a new scene with a generator and a seed of its own choosing. Its other settings are the ones last used in the editor."
                    )
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                } header: {
                    Text("Surprise Me").font(.headline).foregroundStyle(.primary)
                }
                ForEach(app.kinds) { kind in
                    Section {
                        Toggle(isOn: enabled(kind)) {
                            Label(kind.title, systemImage: kind.symbol)
                        }
                        .disabled(isEnabled(kind) && enabledCount == 1)
                        if isEnabled(kind) {
                            ForEach(kind.options) { list in
                                LabeledContent(list.title) {
                                    Menu(summary(kind, list)) {
                                        ForEach(list.names, id: \.value) { name in
                                            Toggle(name.title, isOn: allowed(kind, list, name.value))
                                        }
                                        Divider()
                                        Button("All") { setAllowed(kind, list, []) }
                                    }
                                    .fixedSize()
                                }
                            }
                        }
                    }
                }
            }
            .formStyle(.grouped)
            Divider()
            HStack {
                Spacer()
                Button("Done") { dismiss() }
                    .keyboardShortcut(.defaultAction)
            }
            .padding()
        }
        .frame(width: 460, height: 560)
        .navigationTitle("Surprise Me")
    }

    private var random: JSON { app.config["random"] }

    private func isEnabled(_ kind: Kind) -> Bool {
        random[kind.id]["enabled"].bool ?? true
    }

    private var enabledCount: Int { app.kinds.filter(isEnabled).count }

    private func change(_ edit: (inout JSON) -> Void) {
        var random = random
        if random.isNull { random = .object([:]) }
        edit(&random)
        // Shown at once; the service says the same a moment later.
        app.snapshot["config"]["random"] = random
        Bridge.service("set_random", ["random": random])
    }

    private func entry(_ random: JSON, _ kind: Kind) -> JSON {
        let entry = random[kind.id]
        return entry.isNull ? ["enabled": true, "allowed": .object([:])] : entry
    }

    private func enabled(_ kind: Kind) -> Binding<Bool> {
        Binding(
            get: { isEnabled(kind) },
            set: { on in
                change { random in
                    var entry = entry(random, kind)
                    entry["enabled"] = .bool(on)
                    random[kind.id] = entry
                }
            })
    }

    /// The names ticked in a list; none ticked means all of them.
    private func names(_ kind: Kind, _ list: OptionList) -> [String] {
        random[kind.id]["allowed"][list.key].strings
    }

    private func setAllowed(_ kind: Kind, _ list: OptionList, _ names: [String]) {
        change { random in
            var entry = entry(random, kind)
            var allowed = entry["allowed"]
            if allowed.isNull { allowed = .object([:]) }
            // Every name ticked is the same as none: all of them.
            let all = names.count >= list.names.count
            allowed[list.key] = .array(all ? [] : names.map(JSON.string))
            entry["allowed"] = allowed
            random[kind.id] = entry
        }
    }

    private func allowed(_ kind: Kind, _ list: OptionList, _ name: String) -> Binding<Bool> {
        Binding(
            get: {
                let ticked = names(kind, list)
                return ticked.isEmpty || ticked.contains(name)
            },
            set: { on in
                var ticked = names(kind, list)
                if ticked.isEmpty { ticked = list.names.map(\.value) }
                ticked.removeAll { $0 == name }
                if on { ticked.append(name) }
                // In the order of the list; and never none at all.
                let ordered = list.names.map(\.value).filter(ticked.contains)
                setAllowed(kind, list, ordered)
            })
    }

    private func summary(_ kind: Kind, _ list: OptionList) -> String {
        let ticked = names(kind, list)
        if ticked.isEmpty { return "All" }
        if ticked.count == 1 {
            return list.names.first { $0.value == ticked[0] }?.title ?? ticked[0]
        }
        return "\(ticked.count) of \(list.names.count)"
    }
}
