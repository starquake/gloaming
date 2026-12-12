// Gloaming for macOS: one window with the gallery or the editor, a menu
// bar item for the wallpaper Gloaming keeps, and the Settings window.

import AppKit
import ServiceManagement
import SwiftUI

@main
struct GloamingApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @StateObject private var app = AppModel.shared
    @AppStorage("showMenuBarItem") private var showMenuBarItem = true

    var body: some Scene {
        Window("Gloaming", id: "main") {
            RootView()
                .environmentObject(app)
                .frame(minWidth: 860, minHeight: 540)
        }
        .defaultSize(width: 1180, height: 760)
        .commands { GloamingCommands(app: app) }

        Settings {
            SettingsView()
                .environmentObject(app)
        }

        MenuBarExtra("Gloaming", systemImage: "sun.horizon.fill", isInserted: $showMenuBarItem) {
            MenuBarItems()
                .environmentObject(app)
        }
    }
}

struct RootView: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        Group {
            if let editor = app.editor {
                EditorView(editor: editor)
            } else {
                GalleryView()
            }
        }
        .overlay(alignment: .bottom) {
            if let toast = app.toast {
                ToastView(toast: toast)
                    .padding(.bottom, 20)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.easeOut(duration: 0.2), value: app.toast?.id)
        .background(WindowGuard())
    }
}

/// A short message over the bottom of the window.
private struct ToastView: View {
    @EnvironmentObject var app: AppModel
    let toast: Toast

    var body: some View {
        HStack(spacing: 12) {
            Text(toast.text)
            if let file = toast.file {
                Button("Show in Finder") {
                    NSWorkspace.shared.activateFileViewerSelecting([file])
                    app.toast = nil
                }
                .buttonStyle(.link)
            }
            Button {
                app.toast = nil
            } label: {
                Label("Dismiss", systemImage: "xmark").labelStyle(.iconOnly)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: Capsule())
        .overlay { Capsule().strokeBorder(.separator, lineWidth: 0.5) }
        .shadow(color: .black.opacity(0.2), radius: 10, y: 3)
    }
}

// --- The menus ---------------------------------------------------------------------

private struct GloamingCommands: Commands {
    @ObservedObject var app: AppModel

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Menu("New Wallpaper") {
                ForEach(app.kinds) { kind in
                    Button(kind.title) { newWallpaper(kind.id) }
                }
            }
            Button("New Wallpaper") {
                newWallpaper(app.category ?? app.kinds.first?.id ?? "synth")
            }
            .keyboardShortcut("n")
        }
        CommandGroup(replacing: .saveItem) {
            Button("Save to Gallery…") { app.editor?.saveToGallery() }
                .keyboardShortcut("s")
                .disabled(app.editor?.canSave != true)
            Button("Use as Wallpaper") { app.editor?.useAsWallpaper() }
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(app.editor == nil)
            Divider()
            Button("Export Picture…") { if let editor = app.editor { ExportPanel.present(editor) } }
                .keyboardShortcut("e", modifiers: [.command, .shift])
                .disabled(app.editor == nil)
            Button("Export Day Cycle…") { app.editor?.exportingCycle = true }
                .disabled(app.editor?.cycles != true)
        }
        CommandGroup(after: .toolbar) {
            Button("Gallery") { app.editor?.back() }
                .keyboardShortcut("[")
                .disabled(app.editor == nil)
            Divider()
            Button("Preview") { app.editor?.variations = false }
                .keyboardShortcut("1")
                .disabled(app.editor == nil)
            Button("Variations") { app.editor?.variations = true }
                .keyboardShortcut("2")
                .disabled(app.editor == nil)
            Button("Actual Size") { app.editor?.actualSize.toggle() }
                .keyboardShortcut("0")
                .disabled(app.editor == nil || app.editor?.variations == true)
            Divider()
            Button(inspectorShows ? "Hide Inspector" : "Show Inspector") {
                if let editor = app.editor {
                    editor.showSettings.toggle()
                } else {
                    app.showInspector.toggle()
                }
            }
            .keyboardShortcut("i", modifiers: [.command, .option])
            Divider()
        }
        CommandMenu("Wallpaper") {
            Button("Random Seed") { app.editor?.randomSeed() }
                .keyboardShortcut("r")
                .disabled(app.editor == nil)
            Button("Previous Seeds") { app.editor?.stepSeeds(-variationCount) }
                .keyboardShortcut(.leftArrow, modifiers: [.command, .option])
                .disabled(app.editor?.variations != true)
            Button("Next Seeds") { app.editor?.stepSeeds(variationCount) }
                .keyboardShortcut(.rightArrow, modifiers: [.command, .option])
                .disabled(app.editor?.variations != true)
            Divider()
            DesktopItems(app: app)
            Divider()
            Button("Choose What Surprise Me Picks…") { app.choosingSurprise = true }
                .disabled(app.editor != nil)
        }
    }

    private var inspectorShows: Bool { app.editor?.showSettings ?? app.showInspector }

    private func newWallpaper(_ generator: String) {
        if let editor = app.editor {
            editor.leaving { app.newWallpaper(generator) }
        } else {
            app.newWallpaper(generator)
        }
    }
}

/// Next, Stop and Resume: in the Wallpaper menu and the menu bar item.
private struct DesktopItems: View {
    @ObservedObject var app: AppModel

    var body: some View {
        Button("Next Wallpaper") { Bridge.service("next") }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(!app.managing || !app.rotates)
        if app.managing {
            Button("Stop Making the Wallpaper") { Bridge.service("stop") }
        } else {
            Button("Resume Making the Wallpaper") { Bridge.service("resume") }
                .disabled(app.ticked.isEmpty)
        }
    }
}

private struct MenuBarItems: View {
    @EnvironmentObject var app: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        if app.managing {
            Text(app.snapshot["status_line"].string ?? "Rendering…")
        } else {
            Text("Gloaming is not making the wallpaper")
        }
        Divider()
        DesktopItems(app: app)
        Divider()
        Button("Open Gloaming") {
            openWindow(id: "main")
            NSApp.activate(ignoringOtherApps: true)
        }
        SettingsLink { Text("Settings…") }
        Divider()
        Button("Quit Gloaming") { NSApp.terminate(nil) }
    }
}

// --- Settings ----------------------------------------------------------------------

private struct SettingsView: View {
    @EnvironmentObject var app: AppModel
    @AppStorage("showMenuBarItem") private var showMenuBarItem = true
    @State private var atLogin = SMAppService.mainApp.status == .enabled
    @State private var loginError: String?

    var body: some View {
        Form {
            Section {
                Toggle(
                    isOn: Binding(
                        get: { atLogin },
                        set: { on in
                            do {
                                if on {
                                    try SMAppService.mainApp.register()
                                } else {
                                    try SMAppService.mainApp.unregister()
                                }
                                loginError = nil
                            } catch {
                                loginError = error.localizedDescription
                            }
                            atLogin = SMAppService.mainApp.status == .enabled
                        })
                ) {
                    Text("Open at Login")
                    Text(
                        "Gloaming keeps the wallpaper up to date while it runs: the daily change, the time of day, and other screens."
                    )
                }
                if let loginError {
                    Label(loginError, systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.red)
                }
                Toggle(isOn: $showMenuBarItem) {
                    Text("Show in Menu Bar")
                    Text("Next, Stop and Resume without opening the window.")
                }
                Note(
                    text:
                        "While Gloaming makes the wallpaper, closing the window leaves it running. Quit stops it; the wallpaper stays as it is."
                )
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .fixedSize(horizontal: false, vertical: true)
    }
}

// --- The application and its window ------------------------------------------------

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSWindow.allowsAutomaticWindowTabbing = false
        AppModel.shared.start()
        DevAids.run()
    }

    /// With a wallpaper to keep, Gloaming stays when its window closes.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        !AppModel.shared.managing
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let editor = AppModel.shared.editor, editor.dirty else { return .terminateNow }
        return WindowGuard.confirmDiscard() ? .terminateNow : .terminateCancel
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        true
    }
}

/// Asks before the window closes with changes in the editor, and shows the
/// dot in the close button while there are any.
private struct WindowGuard: NSViewRepresentable {
    @EnvironmentObject var app: AppModel

    final class Coordinator: NSObject, NSWindowDelegate {
        weak var original: NSWindowDelegate?

        func windowShouldClose(_ sender: NSWindow) -> Bool {
            if let editor = AppModel.shared.editor, editor.dirty, !WindowGuard.confirmDiscard() {
                return false
            }
            return original?.windowShouldClose?(sender) ?? true
        }

        // Everything else is SwiftUI's own delegate's business.
        override func responds(to selector: Selector!) -> Bool {
            super.responds(to: selector) || (original?.responds(to: selector) ?? false)
        }

        override func forwardingTarget(for selector: Selector!) -> Any? {
            original
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeNSView(context: Context) -> NSView { NSView() }

    func updateNSView(_ view: NSView, context: Context) {
        let dirty = app.editor?.dirty ?? false
        let coordinator = context.coordinator
        DispatchQueue.main.async {
            guard let window = view.window else { return }
            window.isDocumentEdited = dirty
            if window.delegate !== coordinator {
                coordinator.original = window.delegate
                window.delegate = coordinator
            }
        }
    }

    static func confirmDiscard() -> Bool {
        let alert = NSAlert()
        alert.messageText = "Discard Changes?"
        alert.informativeText = "Your changes to the wallpaper in the editor will be lost."
        alert.addButton(withTitle: "Discard").hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
        return alert.runModal() == .alertFirstButtonReturn
    }
}

/// Aids for trying the application out: GLOAMING_GENERATOR opens the editor
/// with a generator, GLOAMING_SCREENSHOT writes a picture of the window to
/// that file after a few seconds and quits.
enum DevAids {
    /// A picture of a window as it is on screen. False when it could not
    /// be taken.
    private static func capture(_ window: NSWindow, to path: String) -> Bool {
        try? FileManager.default.removeItem(atPath: path)
        let tool = Process()
        tool.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        tool.arguments = ["-x", "-o", "-l", String(window.windowNumber), path]
        tool.standardError = FileHandle.nullDevice
        do {
            try tool.run()
        } catch {
            return false
        }
        tool.waitUntilExit()
        return tool.terminationStatus == 0 && FileManager.default.fileExists(atPath: path)
    }

    static func run() {
        let environment = ProcessInfo.processInfo.environment
        if let generator = environment["GLOAMING_GENERATOR"] {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                MainActor.assumeIsolated {
                    AppModel.shared.newWallpaper(generator)
                    if environment["GLOAMING_VARIATIONS"] != nil {
                        AppModel.shared.editor?.variations = true
                    }
                }
            }
        }
        if environment["GLOAMING_SURPRISE"] != nil {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                MainActor.assumeIsolated { AppModel.shared.choosingSurprise = true }
            }
        }
        if let key = environment["GLOAMING_SHOW"] {
            DispatchQueue.main.asyncAfter(deadline: .now() + 1) {
                MainActor.assumeIsolated { AppModel.shared.show(key) }
            }
        }
        if let dialog = environment["GLOAMING_DIALOG"] {
            DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
                MainActor.assumeIsolated {
                    guard let editor = AppModel.shared.editor else { return }
                    switch dialog {
                    case "cycle": editor.exportingCycle = true
                    case "picture": ExportPanel.present(editor)
                    case "export":
                        // A small picture and a small day cycle, with its
                        // dynamic wallpaper, into GLOAMING_EXPORT.
                        guard let folder = environment["GLOAMING_EXPORT"] else { return }
                        let url = URL(fileURLWithPath: folder)
                        editor.exportPicture(
                            to: url.appendingPathComponent("picture.jpg"), width: 1280, height: 720)
                        editor.exportCycle(
                            into: url, width: 640, height: 360, dense: 0, format: "jpg",
                            dynamic: true)
                    case "save":
                        editor.randomSeed()
                        editor.saveToGallery()
                    default: break
                    }
                }
            }
        }
        guard let path = environment["GLOAMING_SCREENSHOT"] else { return }
        let wait = Double(environment["GLOAMING_WAIT"] ?? "") ?? 8
        DispatchQueue.main.asyncAfter(deadline: .now() + wait) {
            let main = NSApp.windows.filter { $0.isVisible && $0.canBecomeMain }
            // The system's own tool draws the window as it is on screen,
            // sheet and glass included. It needs the permission to record
            // the screen, so without it the views draw themselves below;
            // the sidebar and the inspector come out black that way.
            if let window = main.first, DevAids.capture(window, to: path) { exit(0) }
            // A sheet is a window of its own.
            let windows = main + main.compactMap(\.attachedSheet)
            for (index, window) in windows.enumerated() {
                guard let view = window.contentView?.superview ?? window.contentView,
                    let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)
                else { continue }
                view.cacheDisplay(in: view.bounds, to: bitmap)
                let file = index == 0 ? path : path.replacingOccurrences(of: ".png", with: "-\(index).png")
                try? bitmap.representation(using: .png, properties: [:])?
                    .write(to: URL(fileURLWithPath: file))
            }
            // Not `terminate`: a question on screen would hold it up.
            exit(0)
        }
    }
}
