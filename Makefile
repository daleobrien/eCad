# eCad — a schematic editor for macOS, built with Rust + GPUI.
# Run `make` (or `make help`) for the list of tasks.

.DEFAULT_GOAL := help
.PHONY: help build release quick run test check app open install macos linux cover clean web serve-web site deploy-web

LIBRARY ?= Library
APP     := eCad.app

# Ask cargo where it is putting binaries (respects CARGO_TARGET_DIR).
TARGET_DIR := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
BIN        := $(TARGET_DIR)/release/ecad

# CRANELIFT=1 on build or run: our code compiled by Cranelift, quicker than
# LLVM but making slower code, in a folder of its own. Dependencies stay on
# LLVM, as Cranelift lacks some of the SIMD they use. Not for tests: on macOS a
# panic in its code ends the program, even one that would be caught.
CRANELIFT ?=
DEV_CARGO := cargo
ifneq ($(CRANELIFT),)
DEV_CARGO = $(RUSTUP_CARGO) -Z codegen-backend \
	--config 'profile.dev.codegen-backend="cranelift"' \
	--config 'profile.dev.package."*".codegen-backend="llvm"' \
	--config 'build.target-dir="target/cranelift"'
build run: cranelift
endif

.PHONY: cranelift
cranelift:
	@rustup component add --toolchain $(NIGHTLY) rustc-codegen-cranelift

.PHONY: help
help: ## Show this help message
	@echo "Usage: make [target]"
	@echo ""
	@echo "Targets:"
	@awk 'BEGIN {FS = ":.*?## "} /^[a-zA-Z0-9_-]+:.*?## / {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

build: ## Build debug: cargo build --workspace (CRANELIFT=1 to compile faster)
	$(DEV_CARGO) build --workspace

release: ## Build release: cargo build --release
	cargo build --release -p ecad-app

quick: ## Build and run the app optimised, faster to build than a release (FILE=)
	cargo run --profile quick -p ecad-app -- $(FILE)

run: ## Build and run the app (make run FILE=drawing.ecad to open one)
	$(DEV_CARGO) run -p ecad-app -- $(FILE)

.PHONY: record-routing
OUT ?= build/routing.mp4
record-routing: release ## Film eCad clearing and routing a board (FILE= OUT= STOP=route|improve|combine)
	swift scripts/record_routing.swift "$(BIN)" "$(or $(FILE),$(HOME)/Documents/36Keys-2-layer.ecad)" "$(OUT)"

test: ## Run tests
	cargo test --workspace

fmt: ## Apply formatting
	cargo fmt --all

check: ## Check formatting, clippy and run tests
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace

app: release ## Build a OSX app (release build)
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	cp "$(BIN)" "$(APP)/Contents/MacOS/eCad"
	cp Resources/Info.plist "$(APP)/Contents/Info.plist"
	cp -f Resources/eCad.icns "$(APP)/Contents/Resources/eCad.icns"
	rm -rf "$(APP)/Contents/Resources/Library"
	cp -R Library "$(APP)/Contents/Resources/Library"
	codesign --force --sign - "$(APP)"
	@echo "Built $(APP)"

open: app ## Build the OSX app and open
	open "$(APP)"

# Copied beside the old app first and then swapped in, so a copy that fails
# leaves the old one as it was. A running eCad stays the old one until reopened.
INSTALL_DIR ?= /Applications
install: app ## Build the OSX app and install it in /Applications (INSTALL_DIR=)
	@test -d "$(INSTALL_DIR)" || { echo "make install: no folder $(INSTALL_DIR)"; exit 2; }
	rm -rf "$(INSTALL_DIR)/.$(APP).new"
	ditto "$(APP)" "$(INSTALL_DIR)/.$(APP).new"
	rm -rf "$(INSTALL_DIR)/$(APP)"
	mv "$(INSTALL_DIR)/.$(APP).new" "$(INSTALL_DIR)/$(APP)"
	@echo "Installed $(INSTALL_DIR)/$(APP)"

# A disk image with the app beside a shortcut to Applications, to drag it to,
# put together in a new temporary folder. `hdiutil` now and then finds the disk
# busy on GitHub's Macs, so it gets three tries.
macos: app ## Pack the OSX app into build/ecad-macos-<arch>.dmg
	@set -e; mkdir -p build; \
	dmg="build/ecad-macos-$$(uname -m).dmg"; \
	folder="$$(mktemp -d)"; chmod 755 "$$folder"; \
	ditto --norsrc "$(APP)" "$$folder/eCad.app"; \
	ln -s /Applications "$$folder/Applications"; \
	for try in 1 2 3; do \
		if hdiutil create -volname eCad -srcfolder "$$folder" -fs HFS+ -format UDZO -ov "$$dmg"; then \
			echo "Built $$dmg"; exit 0; \
		fi; \
		sleep 5; \
	done; \
	exit 1

# On Linux, for the machine it's run on. The program needs a glibc at least as
# new as the one it was built with, so build on an old release to share it.
linux: ## Build eCad for Linux into build/ecad-linux-<arch>.tar.gz (on Linux)
	@test "$$(uname -s)" = Linux || { echo "make linux: run this on Linux"; exit 2; }
	cargo build --release --locked -p ecad-app
	cargo run --release --locked -p ecad-package -- linux "$(BIN)" "$(LIBRARY)" "build/ecad-linux-$$(uname -m).tar.gz"

# The plugin and the program it runs, in one folder for KiCad's plugins folder
# (docs/kicad-plugin.md).
KICAD_PLUGIN := build/kicad-plugin/ecad-router
.PHONY: kicad-plugin
kicad-plugin: ## Build the KiCad plugin into build/kicad-plugin/ecad-router
	cargo build --release -p ecad-kicad
	rm -rf "$(KICAD_PLUGIN)"
	mkdir -p "$(KICAD_PLUGIN)"
	cp crates/ecad-kicad/plugin/*.json crates/ecad-kicad/plugin/*.py crates/ecad-kicad/plugin/*.png \
		crates/ecad-kicad/plugin/requirements.txt "$(TARGET_DIR)/release/ecad-kicad" "$(KICAD_PLUGIN)/"
	@echo "Built $(KICAD_PLUGIN)"

cover: ## Redraw docs/cover.png from the library
	cargo run -q -p ecad-examples -- cover $(LIBRARY) docs/cover.png

# The routing eval on an EC2 spot box (scripts/aws/eval_ec2.sh; E1c of
# docs/evals.md). NAME is the run's folder under evals/
# (git-ignored); ARGS go to `ecad-eval run` (every core is used
# unless they set --jobs; without TYPE the box is sized to the jobs at
# once). Needs ECAD_CORPUS and AWS credentials.
#   make eval-ec2 NAME=core TYPE=c8g.24xlarge HOURS=3 ARGS='--split core --jobs 64 --pictures failed'
#   make eval-ec2 NAME=full HOURS=30
#   make eval-ec2 NAME=quick TYPE=c8g.4xlarge HOURS=1 ARGS='--boards PAW3222 --steps 600'
#   make eval-ec2 NAME=full HOURS=30 RESUME=1    # after spot took the box
NAME   ?=
ARGS   ?=
HOURS  ?= 30
TYPE   ?=
RESUME ?=
YES    ?=
.PHONY: eval-ec2 eval-ec2-sweep
eval-ec2: ## Run the routing eval on EC2 spot (NAME= ARGS= HOURS= TYPE= RESUME=1 YES=1)
	@test -n "$(NAME)" || { echo "make eval-ec2: NAME= is required"; exit 2; }
	./scripts/aws/eval_ec2.sh --name "$(NAME)" --hours "$(HOURS)" --eval-args "$(ARGS)" \
		$(if $(TYPE),--type "$(TYPE)") $(if $(RESUME),--resume) $(if $(YES),--yes)

eval-ec2-sweep: ## Delete security groups earlier EC2 runs left to delete later
	./scripts/aws/eval_ec2.sh --sweep-only

# eCad in a browser, into build/web. The wasm-bindgen CLI
# must be the version Cargo.lock has of the crate; both it and the wasm32
# target are installed if they're missing. `rustup run` rather than plain
# `cargo`, which can be Homebrew's, with no wasm32 to build for.
WEB          := build/web
WEB_PORT     ?= 8000
WASM_TARGET  := wasm32-unknown-unknown
WASM_BINDGEN := $(shell awk '/^name = "wasm-bindgen"$$/ {getline; gsub(/"/, "", $$3); print $$3}' Cargo.lock)
NIGHTLY      := $(shell awk -F'"' '/^channel/ {print $$2}' rust-toolchain.toml)
RUSTUP_CARGO := rustup run $(NIGHTLY) cargo
# Threads: memory the workers share (at most 4 GiB, so all wasm can address),
# and what wasm-bindgen needs to give each a stack and thread locals. The `std`
# rustup has is built without atomics, so ours is built from source.
WASM_FLAGS   := -C target-feature=+atomics,+bulk-memory,+mutable-globals \
	-C link-arg=--shared-memory -C link-arg=--import-memory -C link-arg=--max-memory=4294967296 \
	-C link-arg=--export=__wasm_init_tls -C link-arg=--export=__tls_size \
	-C link-arg=--export=__tls_align -C link-arg=--export=__tls_base

web: ## Build eCad for the browser into build/web
	rustup target add --toolchain $(NIGHTLY) $(WASM_TARGET)
	rustup component add --toolchain $(NIGHTLY) rust-src
	@wasm-bindgen --version 2>/dev/null | grep -qF " $(WASM_BINDGEN)" || \
		$(RUSTUP_CARGO) install wasm-bindgen-cli --version $(WASM_BINDGEN) --locked
	RUSTFLAGS="$(WASM_FLAGS)" $(RUSTUP_CARGO) build --profile web -p ecad-app -Z build-std=std,panic_abort \
		--target $(WASM_TARGET) --target-dir target/web
	rm -rf $(WEB)
	wasm-bindgen --target web --no-typescript --out-dir $(WEB) \
		--remove-name-section --remove-producers-section \
		target/web/$(WASM_TARGET)/web/ecad.wasm
	sed "s/const LENGTH = 0;/const LENGTH = $$(wc -c < $(WEB)/ecad_bg.wasm | tr -d ' ');/" web/index.html > $(WEB)/index.html
	cp web/files.js $(WEB)/
	$(RUSTUP_CARGO) run -q -p ecad-package -- library $(LIBRARY) $(WEB)/library.pack
	@echo "Built $(WEB). Serve it (make serve-web) and open it in a browser."

serve-web: web ## Build eCad for the browser and serve it at localhost:8000 (WEB_PORT=)
	$(RUSTUP_CARGO) run -q -p ecad-package -- serve $(WEB) $(WEB_PORT)

# What Cloudflare serves: build/web with files named after their contents.
site: web ## Build the website into build/site
	$(RUSTUP_CARGO) run -q -p ecad-package -- site $(WEB) build/site

# Needs CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID.
deploy-web: site ## Build the website and publish it at ecad.do.id.au
	npx --yes wrangler@4 deploy --config web/wrangler.jsonc
	web/check_site.sh https://ecad.do.id.au

clean: ## Remove the OSX APP and build files but keeps the cargo cache
	rm -rf "$(APP)" build
