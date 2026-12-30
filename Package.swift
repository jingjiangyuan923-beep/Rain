// swift-tools-version: 6.2
import PackageDescription

// Keep the grammar versions and their SwiftPM product names together.
let syntaxPackages: [(repository: String, product: String, version: Version)] = [
    ("tree-sitter", "TreeSitter", "0.25.10"),
    ("tree-sitter-swift", "TreeSitterSwift", "0.7.1-with-generated-files"),
    ("tree-sitter-python", "TreeSitterPython", "0.23.6"),
    ("tree-sitter-javascript", "TreeSitterJavaScript", "0.23.1"),
    ("tree-sitter-typescript", "TreeSitterTypeScript", "0.23.2"),
    ("tree-sitter-c", "TreeSitterC", "0.24.2"),
    ("tree-sitter-cpp", "TreeSitterCPP", "0.23.4"),
    ("tree-sitter-go", "TreeSitterGo", "0.25.0"),
    ("tree-sitter-rust", "TreeSitterRust", "0.24.0"),
    ("tree-sitter-bash", "TreeSitterBash", "0.25.0"),
    ("tree-sitter-json", "TreeSitterJSON", "0.24.8")
]
let syntaxDependencies: [Package.Dependency] = syntaxPackages.map {
    let owner = $0.repository == "tree-sitter-swift" ? "alex-pinkus" : "tree-sitter"
    return .package(url: "https://github.com/\(owner)/\($0.repository).git", exact: $0.version)
}
let syntaxProducts: [Target.Dependency] = syntaxPackages.map {
    .product(name: $0.product, package: $0.repository)
}
let shared: [Target.Dependency] = ["AppCore", "SwiftTerm"]
// Library targets compile in the Swift 6 language mode with complete concurrency checking.
// The two AppKit executables keep Swift 5 mode: their UI types are main-actor isolated
// through AppKit, and the remaining GCD callbacks are documented where they hop threads.
let swift6: [SwiftSetting] = [.swiftLanguageMode(.v6)]

let package = Package(
    name: "RainIDE",
    platforms: [.macOS(.v14)],
    products: [
        .executable(name: "Rain", targets: ["Rain"]),
        .executable(name: "Line", targets: ["Line"])
    ],
    dependencies: [
        .package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.6")
    ] + syntaxDependencies,
    targets: [
        // Shared by both apps: launch, menus, file IO, terminal hosting and previews.
        .target(
            name: "AppCore",
            dependencies: ["SwiftTerm"],
            resources: [.copy("Assets/Markdown")],
            swiftSettings: swift6
        ),
        // Tree-sitter highlighting and incremental text indexes for Rain's editor.
        .target(name: "RainSyntax", dependencies: ["AppCore"] + syntaxProducts, swiftSettings: swift6),
        // Rain's AppKit-free models: persistence, Git status, project files, search and layout math.
        .target(name: "RainKit", dependencies: ["AppCore", "RainSyntax"], swiftSettings: swift6),
        .executableTarget(
            name: "Rain",
            dependencies: shared + ["RainSyntax", "RainKit"],
            resources: [.copy("Assets/Markdown"), .copy("Assets/Office")]
        ),
        .executableTarget(
            name: "Line",
            dependencies: shared
        ),
        .testTarget(name: "AppCoreTests", dependencies: ["AppCore"], swiftSettings: swift6),
        .testTarget(name: "RainSyntaxTests", dependencies: ["RainSyntax"], swiftSettings: swift6),
        .testTarget(name: "RainKitTests", dependencies: ["RainKit", "RainSyntax", "AppCore"], swiftSettings: swift6),
        .testTarget(name: "RainTests", dependencies: ["Rain", "RainKit", "AppCore"]),
        .testTarget(name: "LineTests", dependencies: ["Line", "AppCore"])
    ],
    swiftLanguageModes: [.v5]
)
