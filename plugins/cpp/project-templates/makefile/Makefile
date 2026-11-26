CXX     ?= {{compiler}}
CXXFLAGS ?= -std=c++{{cpp_standard}} -Wall -Wextra -pedantic
BUILD   := build
TARGET  := $(BUILD)/{{project_name}}

.PHONY: all run clean

all: $(TARGET)

$(TARGET): src/main.cpp | $(BUILD)
	$(CXX) $(CXXFLAGS) -o $@ $<

$(BUILD):
	mkdir -p $(BUILD)

run: all
	./$(TARGET)

clean:
	rm -rf $(BUILD)
