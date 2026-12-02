# eCad — a schematic editor for macOS, built with Rust + GPUI.
# Run `make` (or `make help`) for the list of tasks.

.DEFAULT_GOAL := help
.PHONY: help build release run test check app open cover clean

LIBRARY ?= Library
APP     := eCad.app

# Ask cargo where it is putting binaries (respects CARGO_TARGET_DIR).
TARGET_DIR := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])' 2>/dev/null)
BIN        := $(TARGET_DIR)/release/ecad

help:
	@echo "eCad — common tasks"
	@echo
	@echo "  make build      cargo build --workspace (debug)"
	@echo "  make release    cargo build --release"
	@echo "  make run        build and run the app (make run FILE=drawing.ecad to open one)"
	@echo "  make test       run the cargo tests"
	@echo "  make check      cargo fmt --check, clippy and tests"
	@echo "  make app        build $(APP) (a runnable macOS bundle)"
	@echo "  make open       build the bundle and open it"
	@echo "  make cover      redraw docs/cover.png from the library (needs Pillow)"
	@echo "  make clean      remove $(APP) and build/ (not the cargo cache)"

build:
	cargo build --workspace

release:
	cargo build --release -p ecad-app

run:
	cargo run -p ecad-app -- $(FILE)

test:
	cargo test --workspace

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace

app: release
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	cp "$(BIN)" "$(APP)/Contents/MacOS/eCad"
	cp Resources/Info.plist "$(APP)/Contents/Info.plist"
	cp -f Resources/eCad.icns "$(APP)/Contents/Resources/eCad.icns"
	rm -rf "$(APP)/Contents/Resources/Library"
	cp -R Library "$(APP)/Contents/Resources/Library"
	codesign --force --sign - "$(APP)"
	@echo "Built $(APP)"

open: app
	open "$(APP)"

cover:
	python3 docs/cover.py $(LIBRARY) docs/cover.png

clean:
	rm -rf "$(APP)" build
