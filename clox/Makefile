CC     := gcc
CFLAGS := -Wall -Wextra -Isrc

SRC_DIR   := src
BUILD_DIR := build
BIN_DIR   := bin

TARGET := $(BIN_DIR)/clox

SRC := $(wildcard $(SRC_DIR)/*.c)
OBJ := $(SRC:$(SRC_DIR)/%.c=$(BUILD_DIR)/%.o)

all: $(TARGET)

$(TARGET): $(OBJ) | $(BIN_DIR)
		$(CC) $(OBJ) -o $@

$(BUILD_DIR)/%.o: $(SRC_DIR)/%.c | $(BUILD_DIR)
		$(CC) $(CFLAGS) -c $< -o $@

$(BIN_DIR) $(BUILD_DIR):
		mkdir -p $@

clean:
		rm -rf $(BUILD_DIR) $(BIN_DIR)

.PHONY: all clean
