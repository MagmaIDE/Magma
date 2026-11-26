// swift-tools-version:{{swift_version}}
import PackageDescription

let package = Package(
    name: "{{project_name}}",
    targets: [
        .target(
            name: "{{project_name}}"
        ),
        .testTarget(
            name: "{{project_name}}Tests",
            dependencies: ["{{project_name}}"]
        ),
    ]
)
