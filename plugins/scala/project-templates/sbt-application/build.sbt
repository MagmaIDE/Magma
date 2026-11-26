ThisBuild / version := "0.1.0"
ThisBuild / scalaVersion := "{{scala_version}}"

lazy val root = (project in file("."))

name := "{{project_name}}"

scalacOptions ++= Seq("-deprecation", "-feature", "-unchecked")

libraryDependencies += "org.scalameta" %% "munit" % "1.0.0" % Test
