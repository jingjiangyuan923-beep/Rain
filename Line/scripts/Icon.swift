import AppKit

let sourceURL = URL(fileURLWithPath: "Resources/LineIcon.png")
guard let source = NSImage(contentsOf: sourceURL),
      let artwork = source.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    throw CocoaError(.fileReadCorruptFile, userInfo: [NSURLErrorKey: sourceURL])
}

func icon(_ pixels: Int) -> Data {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    let graphics = NSGraphicsContext(bitmapImageRep: bitmap)!
    NSGraphicsContext.current = graphics
    let context = graphics.cgContext
    context.interpolationQuality = .high
    context.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)

    let box = CGRect(x: 96, y: 96, width: 832, height: 832)
    let tile = NSBezierPath(roundedRect: box, xRadius: 186, yRadius: 186)
    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -16), blur: 26,
                      color: NSColor.black.withAlphaComponent(0.28).cgColor)
    NSColor(srgbRed: 0.83, green: 0.9, blue: 0.91, alpha: 1).setFill()
    tile.fill()
    context.restoreGState()

    tile.addClip()
    context.draw(artwork, in: box)
    let rim = NSBezierPath(roundedRect: box.insetBy(dx: 3, dy: 3), xRadius: 183, yRadius: 183)
    NSColor.white.withAlphaComponent(0.52).setStroke()
    rim.lineWidth = 6
    rim.stroke()
    return bitmap.representation(using: .png, properties: [:])!
}

let directory = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon_\(size)x\(size)" + (scale == 2 ? "@2x" : "") + ".png"
        try icon(size * scale).write(to: directory.appendingPathComponent(name))
    }
}
