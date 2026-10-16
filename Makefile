.DEFAULT_GOAL := help
.PHONY: help build fmt lint test docs-check check run run-system preview headless hooks

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-10s\033[0m %s\n", $$1, $$2}'

build: ## Build all crates
	cargo build --workspace

fmt: ## Format all crates
	cargo fmt --all

lint: ## Check formatting and run clippy
	cargo fmt --all --check
	scripts/check-unsafe
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test: ## Run the test suite
	cargo test --workspace --all-features

docs-check: ## Check the visual guide's sheets against the viewer's source
	docs/scripts/visual-guide --check

check: lint test docs-check ## Run every quality gate

run: ## Build and run the collector and viewer as you (your own processes)
	scripts/run

run-system: ## Build, install to /usr/local/bin and run privileged (every user's processes; asks for sudo)
	scripts/run --system

preview: ## Run the viewer in a window with the dev control socket
	cargo run -p procscape --features dev

headless: ## Run the viewer offscreen (1600x900) with the dev control socket
	cargo run -p procscape --features dev -- --headless 1600x900

hooks: ## Run make lint before every commit in this clone
	git config core.hooksPath .githooks
