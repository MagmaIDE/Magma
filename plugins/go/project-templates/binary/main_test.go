package main

import "testing"

func TestGreet(t *testing.T) {
	got := greet("world")
	want := "Hello, world!"
	if got != want {
		t.Fatalf("got %q, want %q", got, want)
	}
}
