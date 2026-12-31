# MDOxide Build Makefile
# Simple build automation for local development

.PHONY: build release run run-release clean check fmt fmt-check clippy test lint precommit size help all

# Default target
all: check build

# Debug build (fast compilation)
build:
	cargo build

# Release build (optimized)
release:
	cargo build --release

# Run debug build
run:
	cargo run

# Run release build
run-release:
	cargo run --release

# Check for errors without building
check:
	cargo check

# Format code
fmt:
	cargo fmt

# Check code formatting
fmt-check:
	cargo fmt --all -- --check

# Run clippy lints
clippy:
	cargo clippy --locked --all-targets -- -D warnings -A unknown_lints -A float_literal_f32_fallback

# Run tests
test:
	cargo test

# Clean build artifacts
clean:
	cargo clean

# Full lint check (format check + clippy)
lint: fmt-check clippy

# Pre-commit check (format check, clippy, test, build)
precommit: fmt-check clippy test build
	@echo "All checks passed!"

# Show binary size after release build
size: release
ifeq ($(OS),Windows_NT)
	@dir /s target\release\mdoxide.exe 2>nul || echo "Binary not found"
else
	@ls -lh target/release/mdoxide 2>/dev/null || echo "Binary not found"
endif

# Help
help:
	@echo "MDOxide Build Targets:"
	@echo "  make build      - Debug build"
	@echo "  make release    - Release build (optimized)"
	@echo "  make run        - Run debug build"
	@echo "  make run-release- Run release build"
	@echo "  make check      - Check for errors"
	@echo "  make fmt        - Format code"
	@echo "  make fmt-check  - Check code formatting"
	@echo "  make clippy     - Run lints"
	@echo "  make test       - Run tests"
	@echo "  make clean      - Clean build artifacts"
	@echo "  make lint       - Format + clippy"
	@echo "  make precommit  - Full pre-commit check"
	@echo "  make size       - Show release binary size"
