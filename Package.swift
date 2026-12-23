// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "Rain",
    platforms: [.macOS(.v14)],
    dependencies: [.package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.6")],
    targets: [.executableTarget(name: "Rain", dependencies: ["SwiftTerm"])],
    swiftLanguageModes: [.v5]
)
