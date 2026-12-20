# eCad — a schematic editor for macOS, built with Rust + GPUI.
# Run `make` (or `make help`) for the list of tasks.

.DEFAULT_GOAL := help
.PHONY: help build release run test check app open cover clean

LIBRARY ?= Library
APP     := eCad.app

# Ask cargo where it is putting binaries (respects CARGO_TARGET_DIR).
TARGET_DIR := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -c 'import json,sys;print(json.load(sys.stdin)["target_directory"])' 2>/dev/null)
BIN        := $(TARGET_DIR)/release/ecad

.PHONY: help
help: ## Show this help message
	@echo "Usage: make [target]"
	@echo ""
	@echo "Targets:"
	@awk 'BEGIN {FS = ":.*?## "} /^[a-zA-Z0-9_-]+:.*?## / {printf "  \033[36m%-15s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

build: ## Build debug: cargo build --workspace (debug)
	cargo build --workspace

release: ## Build release: cargo build --release
	cargo build --release -p ecad-app

run: ## Build and run the app (make run FILE=drawing.ecad to open one)
	cargo run -p ecad-app -- $(FILE)

test: ## Run tests
	cargo test --workspace

fmt: ## Apply formatting
	cargo fmt --all

check: ## Check formatting, clipply and run tests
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

cover: ## Redraw docs/cover.png from the library
	python3 docs/cover.py $(LIBRARY) docs/cover.png

# The routing eval on an EC2 spot box (scripts/aws/eval_ec2.sh; E1c of
# docs/routing_evals_plan.md). NAME is the run's folder under evals/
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

clean: ## Remove the OSX APP and build files but keeps the cargo cache
	rm -rf "$(APP)" build
