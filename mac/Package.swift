// swift-tools-version:5.9
// Gloaming for macOS: the SwiftUI application. The scenes, the rules and
// the rendering are Rust (the `gloaming-mac` crate next to this file),
// linked as a static library; `mac/build.sh` builds both and makes
// `Gloaming.app`.

import Foundation
import PackageDescription

// Where the Rust library and cairo are; `build.sh` sets these.
let environment = ProcessInfo.processInfo.environment
let rustLibraries = environment["GLOAMING_RUST_LIB_DIR"] ?? "../target/release"
let cairoLibraries = environment["GLOAMING_CAIRO_LIB_DIR"] ?? "/opt/homebrew/lib"

// The application has to say which macOS SDK it was built with: macOS
// decides by that how to draw it. Without this the linker writes the
// oldest macOS the application runs on (14), and a newer macOS then draws
// the window the old way, with a toolbar that does not meet the sidebar.
// `build.sh` gives the version of the SDK.
let sdkVersion = environment["GLOAMING_SDK_VERSION"]
let builtWith: [String] = sdkVersion.map {
    ["-Xlinker", "-platform_version", "-Xlinker", "macos", "-Xlinker", "14.0", "-Xlinker", $0]
} ?? []

let package = Package(
    name: "Gloaming",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "CGloaming", path: "Sources/CGloaming"),
        .executableTarget(
            name: "Gloaming",
            dependencies: ["CGloaming"],
            path: "Sources/Gloaming",
            linkerSettings: [
                .unsafeFlags(["-L\(rustLibraries)", "-L\(cairoLibraries)"] + builtWith),
                .linkedLibrary("gloaming_mac"),
                .linkedLibrary("cairo"),
                .linkedLibrary("iconv"),
                .linkedFramework("ServiceManagement"),
            ]
        ),
    ],
    swiftLanguageVersions: [.v5]
)
