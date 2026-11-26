// swift-tools-version:{{swift_version}}
import PackageDescription

let package = Package(
    name: "{{project_name}}",
    targets: [
        .target(
            name: "{{project_name:snake}}"
        ),
        .testTarget(
            name: "{{project_name:snake}}Tests",
            dependencies: ["{{project_name:snake}}"]
        ),
    ]
)
