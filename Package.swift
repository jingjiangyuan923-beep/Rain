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
        .target(name: "AppCore", dependencies: ["SwiftTerm"]),
        .target(name: "RainSyntax", dependencies: ["AppCore"] + syntaxProducts),
        .executableTarget(
            name: "Rain",
            dependencies: shared + ["RainSyntax"],
            resources: [.copy("Assets/Markdown"), .copy("Assets/Office")]
        ),
        .executableTarget(
            name: "Line",
            dependencies: shared,
            resources: [.copy("Assets/Markdown")]
        ),
        .testTarget(name: "AppCoreTests", dependencies: ["AppCore"]),
        .testTarget(name: "RainSyntaxTests", dependencies: ["RainSyntax"]),
        .testTarget(name: "RainTests", dependencies: ["Rain", "RainSyntax", "AppCore"]),
        .testTarget(name: "LineTests", dependencies: ["Line", "AppCore"])
    ],
    swiftLanguageModes: [.v5]
)
