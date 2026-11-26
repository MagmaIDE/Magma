const std = @import("std");

pub fn main() !void {
    const stdout = std.io.getStdOut().writer();
    try stdout.print("Hello, {{project_name}}!\n", .{});
}

test "basic" {
    try std.testing.expectEqual(@as(i32, 4), 2 + 2);
}
