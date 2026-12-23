import Foundation

// iconutil expands indexed PNGs to RGBA. Quantize the large PNGs after packaging.
func quantize(_ png: Data) throws -> Data {
    let file = FileManager.default.temporaryDirectory.appendingPathComponent("\(UUID()).png")
    try png.write(to: file)
    defer { try? FileManager.default.removeItem(at: file) }

    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
    process.arguments = ["pngquant", "--speed", "1", "--quality", "90-100", "--strip",
                         "--force", "--ext", ".png", file.path]
    try process.run()
    process.waitUntilExit()
    switch process.terminationStatus {
    case 0:
        let indexed = try Data(contentsOf: file)
        return indexed.count < png.count ? indexed : png
    case 99: return png  // Below the requested minimum quality.
    default: exit(process.terminationStatus)
    }
}

// Each ICNS chunk starts with a four-byte type and its total length in big-endian order.
func chunk(_ type: String, _ payload: Data) -> Data {
    let length = UInt32(payload.count + 8).bigEndian
    return Data(type.utf8) + withUnsafeBytes(of: length) { Data($0) } + payload
}

let url = URL(fileURLWithPath: CommandLine.arguments[1])
let icon = try Data(contentsOf: url)
guard icon.starts(with: "icns".utf8), icon.count >= 8 else { throw CocoaError(.fileReadCorruptFile) }
var contents = Data()
var offset = 8
while offset < icon.count {
    guard icon.count - offset >= 8 else { throw CocoaError(.fileReadCorruptFile) }
    let type = String(decoding: icon[offset..<(offset + 4)], as: UTF8.self)
    let length = icon[(offset + 4)..<(offset + 8)].reduce(0) { $0 * 256 + Int($1) }
    guard (8...(icon.count - offset)).contains(length) else { throw CocoaError(.fileReadCorruptFile) }
    let payload = icon.subdata(in: (offset + 8)..<(offset + length))
    if ["ic07", "ic08", "ic09", "ic10", "ic13", "ic14"].contains(type),
       payload.starts(with: [0x89, 0x50, 0x4e, 0x47]) {
        contents.append(chunk(type, try quantize(payload)))
    } else {
        contents.append(icon[offset..<(offset + length)])
    }
    offset += length
}
try chunk("icns", contents).write(to: url, options: .atomic)
