CC     := gcc

CFLAGS_BASE    := -Wall -Wextra -Isrc
CFLAGS_debug   := -g -DDEBUG_MODE
CFLAGS_release := -O2

SRC_DIR    := src
BUILD_BASE := build
BIN_BASE   := bin

MODE ?= debug

CFLAGS    := $(CFLAGS_BASE) $(CFLAGS_$(MODE))
BUILD_DIR := $(BUILD_BASE)/$(MODE)
BIN_DIR   := $(BIN_BASE)/$(MODE)

TARGET   := $(BIN_DIR)/clox

SRC := $(wildcard $(SRC_DIR)/*.c)
OBJ := $(SRC:$(SRC_DIR)/%.c=$(BUILD_DIR)/%.o)

all: $(TARGET)

debug release:
	@$(MAKE) MODE=$@

$(TARGET): $(OBJ) | $(BIN_DIR)
		$(CC) $(OBJ) -o $@

$(BUILD_DIR)/%.o: $(SRC_DIR)/%.c | $(BUILD_DIR)
		$(CC) $(CFLAGS) -c $< -o $@

$(BIN_DIR) $(BUILD_DIR):
		mkdir -p $@

clean:
		rm -rf $(BUILD_BASE) $(BIN_BASE)

.PHONY: all clean debug release
