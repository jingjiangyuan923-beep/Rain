import AppKit

let arguments = CommandLine.arguments.dropFirst()
let sourcePath = arguments.first { $0 != "--compact" } ?? "Resources/RainIcon.jpg"
guard let source = NSImage(contentsOfFile: sourcePath),
      let cgImage = source.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fputs("Failed to load icon source image: \(sourcePath)\n", stderr)
    exit(1)
}

let iconset = ".build/Rain.iconset"
try FileManager.default.createDirectory(atPath: iconset, withIntermediateDirectories: true)

let box = NSRect(x: 96, y: 96, width: 832, height: 832)
let radius: CGFloat = 186

for scale in [1, 2] {
    for points in [16, 32, 128, 256, 512] {
        let px = points * scale
        let img = NSBitmapImageRep(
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
        )!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: img)
        let c = NSGraphicsContext.current!.cgContext
        c.interpolationQuality = .high
        c.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)

        let squircle = NSBezierPath(roundedRect: box, xRadius: radius, yRadius: radius)

        c.saveGState()
        c.setShadow(
            offset: CGSize(width: 0, height: -16),
            blur: 26,
            color: NSColor.black.withAlphaComponent(0.28).cgColor
        )
        NSColor(srgbRed: 0.78, green: 0.89, blue: 0.99, alpha: 1).setFill()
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
        try img.representation(using: .png, properties: [:])!.write(to: out)
    }
}

func run(_ tool: String, _ args: [String]) throws {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
    process.arguments = [tool] + args
    try process.run()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
        fputs("\(tool) failed with status \(process.terminationStatus)\n", stderr)
        exit(1)
    }
}

// ICNS chunks have a four-byte type and a big-endian length including the header.
func chunk(_ type: Data, _ payload: Data) -> Data {
    let length = UInt32(payload.count + 8).bigEndian
    return type + withUnsafeBytes(of: length) { Data($0) } + payload
}

// iconutil expands indexed PNGs to RGBA, so compress only after packaging.
// Leave the native small icons and metadata untouched.
func compact(_ original: Data) throws -> Data {
    let png = URL(fileURLWithPath: ".build/Rain-compact.png")
    defer { try? FileManager.default.removeItem(at: png) }
    var contents = Data()
    var offset = 8
    while offset < original.count {
        guard original.count - offset >= 8 else { throw CocoaError(.fileReadCorruptFile) }
        let type = original.subdata(in: offset..<(offset + 4))
        let length = original[(offset + 4)..<(offset + 8)].reduce(0) { $0 * 256 + Int($1) }
        guard (8...(original.count - offset)).contains(length) else { throw CocoaError(.fileReadCorruptFile) }
        var payload = original.subdata(in: (offset + 8)..<(offset + length))
        if ["ic07", "ic08", "ic09", "ic10", "ic13", "ic14"].contains(String(decoding: type, as: UTF8.self)) {
            try payload.write(to: png)
            try run("pngquant", ["--speed", "1", "--quality", "90-100", "--strip",
                                 "--force", "--ext", ".png", png.path])
            let indexed = try Data(contentsOf: png)
            if indexed.count < payload.count { payload = indexed }
        }
        contents.append(chunk(type, payload))
        offset += length
    }
    return chunk(Data("icns".utf8), contents)
}

let output = URL(fileURLWithPath: ".build/Rain.icns")
try run("/usr/bin/iconutil", ["-c", "icns", iconset, "-o", output.path])
let original = try Data(contentsOf: output)
let packed = arguments.contains("--compact") ? try compact(original) : original
try packed.write(to: URL(fileURLWithPath: "Resources/Rain.icns"), options: .atomic)
print("Generated Resources/Rain.icns")
