// swift-tools-version:5.3

import PackageDescription

let package = Package(
  name: "tauri-plugin-bedrock-native",
  platforms: [.iOS(.v13)],
  products: [
    .library(name: "tauri-plugin-bedrock-native", type: .static, targets: ["tauri-plugin-bedrock-native"])
  ],
  dependencies: [
    .package(name: "Tauri", path: "../.tauri/tauri-api")
  ],
  targets: [
    .target(name: "tauri-plugin-bedrock-native", dependencies: [.byName(name: "Tauri")], path: "Sources")
  ]
)
