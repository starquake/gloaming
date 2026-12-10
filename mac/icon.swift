// Makes the macOS icon from the GNOME one: the same picture on the rounded
// plate macOS icons have. Usage: swift icon.swift <icon.svg> <out.iconset>

import AppKit

let arguments = CommandLine.arguments
guard arguments.count == 3, let picture = NSImage(contentsOfFile: arguments[1]) else {
    FileHandle.standardError.write(Data("usage: swift icon.swift <icon.svg> <out.iconset>\n".utf8))
    exit(1)
}
let folder = URL(fileURLWithPath: arguments[2])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

func icon(_ pixels: Int) -> Data? {
    guard
        let bitmap = NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8,
            samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
            bytesPerRow: 0, bitsPerPixel: 0),
        let context = NSGraphicsContext(bitmapImageRep: bitmap)
    else { return nil }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    context.imageInterpolation = .high
    let size = CGFloat(pixels)
    // The plate: 824 of 1024 across, as Apple's icon grid has it.
    let plate = NSRect(x: 0, y: 0, width: size, height: size).insetBy(dx: size * 100 / 1024, dy: size * 100 / 1024)
    let radius = plate.width * 0.2237
    let shape = NSBezierPath(roundedRect: plate, xRadius: radius, yRadius: radius)
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.3)
    shadow.shadowBlurRadius = size * 0.02
    shadow.shadowOffset = NSSize(width: 0, height: -size * 0.01)
    NSGraphicsContext.saveGraphicsState()
    shadow.set()
    NSColor(red: 0.10, green: 0.08, blue: 0.16, alpha: 1).setFill()
    shape.fill()
    NSGraphicsContext.restoreGraphicsState()
    NSGradient(colors: [
        NSColor(red: 0.20, green: 0.14, blue: 0.30, alpha: 1),
        NSColor(red: 0.08, green: 0.07, blue: 0.14, alpha: 1),
    ])?.draw(in: shape, angle: -90)
    picture.draw(in: plate.insetBy(dx: plate.width * 0.07, dy: plate.width * 0.07))
    NSGraphicsContext.restoreGraphicsState()
    return bitmap.representation(using: .png, properties: [:])
}

for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = scale == 1 ? "icon_\(points)x\(points).png" : "icon_\(points)x\(points)@2x.png"
        try icon(points * scale)?.write(to: folder.appendingPathComponent(name))
    }
}
