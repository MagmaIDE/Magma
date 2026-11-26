plugins {
    kotlin("jvm") version "{{kotlin_version}}"
    application
}

repositories {
    mavenCentral()
}

dependencies {
    testImplementation(kotlin("test"))
}

kotlin {
    jvmToolchain({{jvm_target}})
}

application {
    mainClass.set("MainKt")
}

tasks.test {
    useJUnitPlatform()
}
