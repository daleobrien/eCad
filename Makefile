# eCad — a schematic editor for macOS, built with Rust + GPUI.
# Run `make` (or `make help`) for the list of tasks.

.DEFAULT_GOAL := help
.PHONY: help build release run test check app open library footprints convert cover git-diff clean

LIBRARY ?= Library
APP     := build/eCad.app

# Ask cargo where it is putting binaries (respects CARGO_TARGET_DIR).
TARGET_DIR := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])' 2>/dev/null)
BIN        := $(TARGET_DIR)/release/ecad

help:
	@echo "eCad — common tasks"
	@echo
	@echo "  make build      cargo build --workspace (debug)"
	@echo "  make release    cargo build --release"
	@echo "  make run        build and run the app (make run FILE=drawing.ecad.new to open one)"
	@echo "  make test       run the cargo tests"
	@echo "  make check      cargo fmt --check, clippy and tests"
	@echo "  make app        build $(APP) (a runnable macOS bundle)"
	@echo "  make open       build the bundle and open it"
	@echo "  make library    write the starter parts library to $(LIBRARY)"
	@echo "  make footprints write the starter footprints to $(LIBRARY)/Footprints"
	@echo "  make convert    convert old files: make convert FILES='a.ecad Library/'"
	@echo "  make cover      redraw docs/cover.png from that library (needs Pillow)"
	@echo "  make git-diff   let git diff show eCad files as JSON (this clone only)"
	@echo "  make clean      remove build/ (not the cargo cache)"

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
	cargo clippy --workspace --all-targets
	cargo test --workspace

app: release
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	cp "$(BIN)" "$(APP)/Contents/MacOS/eCad"
	cp Resources/Info.plist "$(APP)/Contents/Info.plist"
	cp -f Resources/eCad.icns "$(APP)/Contents/Resources/eCad.icns"
	codesign --force --sign - "$(APP)"
	@echo "Built $(APP)"

open: app
	open "$(APP)"

library:
	python3 Tools/make_starter_library.py $(LIBRARY)

footprints:
	python3 Tools/make_footprints.py $(LIBRARY)

convert:
	python3 Tools/ecad_convert.py $(FILES)

cover:
	python3 docs/cover.py $(LIBRARY) docs/cover.png

git-diff:
	git config diff.ecad.textconv "$(CURDIR)/Tools/ecad-textconv"
	git config diff.ecad.cachetextconv true

clean:
	rm -rf build
