// swift-tools-version: 6.2

import PackageDescription

let swiftSettings: [SwiftSetting] = [
    .defaultIsolation(MainActor.self),
    .enableUpcomingFeature("NonisolatedNonsendingByDefault"),
    .enableUpcomingFeature("InferIsolatedConformances"),
]

let package = Package(
    name: "Ombra",
    platforms: [.macOS("27.0")],
    targets: [
        .target(name: "OmbraKit", swiftSettings: swiftSettings),
        .executableTarget(name: "Ombra", dependencies: ["OmbraKit"], swiftSettings: swiftSettings),
        // Pictures of the real views for docs/screenshots. The package does not have it. Its folders UI and Views are links to
        // Sources/Ombra: SwiftPM does not let an executable import another one.
        .executableTarget(name: "ombra-shots", dependencies: ["OmbraKit"], path: "Sources/OmbraShots", swiftSettings: swiftSettings),
        .testTarget(name: "OmbraKitTests", dependencies: ["OmbraKit", "Ombra"], swiftSettings: swiftSettings),
    ]
)
