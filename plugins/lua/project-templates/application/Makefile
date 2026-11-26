LUA ?= {{lua_binary}}

SRC := src/main.lua
TESTS := tests/main_test.lua

.PHONY: run test clean

run:
	$(LUA) $(SRC)

test:
	$(LUA) $(TESTS)

clean:
	rm -rf build
