// swift-tools-version:{{swift_version}}
import PackageDescription

let package = Package(
    name: "{{project_name}}",
    targets: [
        .executableTarget(
            name: "{{project_name:snake}}"
        ),
    ]
)
