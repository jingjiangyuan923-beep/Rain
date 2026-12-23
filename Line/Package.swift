// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "Line",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.6")
    ],
    targets: [
        .executableTarget(name: "Line", dependencies: ["SwiftTerm"], resources: [.copy("Markdown")]),
        .testTarget(name: "LineTests", dependencies: ["Line"])
    ],
    swiftLanguageModes: [.v5]
)
