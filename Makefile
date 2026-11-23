# Convenience wrapper around xcodebuild and the library/cover scripts.
# Run `make` (or `make help`) for the list. LIBRARY=... sets where the
# starter library is written (default: Library, in this repo).

.DEFAULT_GOAL := help
.PHONY: help build run open library footprints cover clean

LIBRARY ?= Library
APP := build/Release/eCad.app

help:
	@echo "eCad — common tasks"
	@echo
	@echo "  make build      build $(APP) with xcodebuild"
	@echo "  make run        build, then open the app"
	@echo "  make open       open the project in Xcode"
	@echo "  make library    write the starter parts library to $(LIBRARY)"
	@echo "  make footprints write the starter footprints to $(LIBRARY)/Footprints"
	@echo "  make cover      redraw docs/cover.png from that library (needs Pillow)"
	@echo "  make clean      remove build/"

build:
	xcodebuild -project eCad.xcodeproj -target eCad -configuration Release SYMROOT=$(CURDIR)/build -quiet
run: build
	open $(APP)
open:
	open eCad.xcodeproj
library:
	python3 Tools/make_starter_library.py $(LIBRARY)
footprints:
	python3 Tools/make_footprints.py $(LIBRARY)
cover:
	python3 docs/cover.py $(LIBRARY) docs/cover.png
clean:
	rm -rf build
