import AppKit

guard CommandLine.arguments.count == 3, ["Rain", "Line"].contains(CommandLine.arguments[1]) else {
    fputs("用法  swift scripts/Icon.swift Rain|Line output.iconset\n", stderr)
    exit(2)
}
let app = CommandLine.arguments[1]
let sourcePath = app == "Line" ? "Resources/Line/LineIcon.png" : "Resources/Rain/RainIcon.jpg"
guard let source = NSImage(contentsOfFile: sourcePath),
      let cgImage = source.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fputs("无法读取图标文件 \(sourcePath)\n", stderr)
    exit(1)
}

let iconset = CommandLine.arguments[2]
try FileManager.default.createDirectory(atPath: iconset, withIntermediateDirectories: true)

let box = NSRect(x: 96, y: 96, width: 832, height: 832)
let radius: CGFloat = 186

for scale in [1, 2] {
    for points in [16, 32, 128, 256, 512] {
        let px = points * scale
        guard let img = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: px,
            pixelsHigh: px,
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .deviceRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        ), let context = NSGraphicsContext(bitmapImageRep: img) else {
            throw CocoaError(.fileWriteUnknown)
        }
        NSGraphicsContext.current = context
        let c = context.cgContext
        c.interpolationQuality = .high
        c.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)

        let squircle = NSBezierPath(roundedRect: box, xRadius: radius, yRadius: radius)

        c.saveGState()
        c.setShadow(
            offset: CGSize(width: 0, height: -16),
            blur: 26,
            color: NSColor.black.withAlphaComponent(0.28).cgColor
        )
        let tile = app == "Line"
            ? NSColor(srgbRed: 0.83, green: 0.9, blue: 0.91, alpha: 1)
            : NSColor(srgbRed: 0.78, green: 0.89, blue: 0.99, alpha: 1)
        tile.setFill()
        squircle.fill()
        c.restoreGState()

        c.saveGState()
        squircle.addClip()
        c.draw(cgImage, in: box)
        let rim = NSBezierPath(roundedRect: box.insetBy(dx: 3, dy: 3), xRadius: radius - 3, yRadius: radius - 3)
        NSColor.white.withAlphaComponent(0.52).setStroke()
        rim.lineWidth = 6
        rim.stroke()
        c.restoreGState()

        let suffix = scale == 2 ? "@2x" : ""
        let out = URL(fileURLWithPath: "\(iconset)/icon_\(points)x\(points)\(suffix).png")
        guard let data = img.representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try data.write(to: out)
    }
}
